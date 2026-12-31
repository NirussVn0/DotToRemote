#!/usr/bin/env python3
"""Transfer one file over an owner-configured, project-scoped MCP stdio connection."""
import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import queue
import re
import stat
import subprocess
import sys
import uuid
import threading

CAP = 64 * 1024
FRAME = 256 * 1024
PART = re.compile(r"[A-Za-z0-9_][A-Za-z0-9_.-]{0,127}\Z")


DOS = {"CON", "PRN", "AUX", "NUL"} | {f"{p}{n}" for p in ("COM", "LPT") for n in range(1, 10)}


def portable(part):
    return PART.fullmatch(part) and not part.endswith(".") and part.split(".")[0].upper() not in DOS


def rel(path):
    parts = path.split("/")
    if len(parts) > 32 or any(not portable(p) for p in parts):
        raise ValueError("expected portable relative file path")
    return path


def private_dir(path):
    if os.name != "posix" or not path.is_absolute() or ".." in path.parts:
        raise ValueError("exchange requires an absolute owner-private POSIX directory")
    flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
    fd = os.open("/", flags)
    try:
        for part in path.parts[1:]:
            child = os.open(part, flags, dir_fd=fd)
            os.close(fd)
            fd = child
            info = os.fstat(fd)
            if info.st_uid not in (0, os.getuid()) or (info.st_mode & 0o022 and
                    not (info.st_uid == 0 and info.st_mode & stat.S_ISVTX)):
                raise ValueError("directory ancestry is writable by another principal")
        info = os.fstat(fd)
        if info.st_uid != os.getuid() or info.st_mode & 0o077:
            raise ValueError("directory must be owned by the caller and private (0700)")
        return fd
    except BaseException:
        os.close(fd)
        raise


def snapshot(directory, name, limit, private=False):
    flags = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK
    with os.fdopen(os.open(name, flags, dir_fd=directory), "rb") as file:
        seen = os.fstat(file.fileno())
        if not stat.S_ISREG(seen.st_mode) or seen.st_nlink != 1 or seen.st_uid != os.getuid():
            raise ValueError("source must be an owned regular single-link file")
        if private and seen.st_mode & 0o077:
            raise ValueError("registry must be private (0600)")
        data = file.read(limit + 1)
        after = os.fstat(file.fileno())
    if len(data) > limit or (seen.st_size, seen.st_mtime_ns) != (after.st_size, after.st_mtime_ns):
        raise ValueError("source too large or changed")
    return data


def registry(path):
    fd = private_dir(path.parent)
    try:
        items = json.loads(snapshot(fd, path.name, 32768, private=True))
    finally:
        os.close(fd)
    if not isinstance(items, dict) or not 1 <= len(items) <= 32:
        raise ValueError("expected 1–32 configured aliases")
    roots = []
    for name, spec in items.items():
        if not PART.fullmatch(name) or not isinstance(spec, dict) or set(spec) != {"argv", "workspace"}:
            raise ValueError("invalid alias entry")
        argv = spec["argv"]
        if not isinstance(argv, list) or not 1 <= len(argv) <= 32 or any(
            not isinstance(arg, str) or not 0 < len(arg) <= 2048 for arg in argv
        ):
            raise ValueError("invalid transport argv")
        if not Path(argv[0]).is_absolute():
            raise ValueError("transport executable must use an absolute path")
        root = Path(spec["workspace"])
        if not root.is_absolute() or not root.is_dir() or root.resolve(strict=True) != root:
            raise ValueError("workspace must be an existing absolute directory without symlinks")
        if path.is_relative_to(root) or root.is_relative_to(path.parent):
            raise ValueError("registry and workspaces must be separate")
        if any(root.is_relative_to(other) or other.is_relative_to(root) for other in roots):
            raise ValueError("workspace roots must not overlap")
        os.close(private_dir(root))
        roots.append(root)
    return items


class Client:
    def __init__(self, argv):
        import pwd
        env = {"HOME": pwd.getpwuid(os.getuid()).pw_dir, "PATH": os.defpath, "LANG": "C"}
        self.proc = subprocess.Popen(argv, cwd="/", env=env, stdin=subprocess.PIPE,
                                     stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        self.frames = queue.Queue(8)
        self.counter = 0
        self.closed = threading.Event()
        self.worker = threading.Thread(target=self.read_frames, daemon=True)
        self.worker.start()
        self.deadline = threading.Timer(35, self.kill)
        self.deadline.daemon = True
        self.deadline.start()

    def kill(self):
        if self.proc.poll() is None:
            self.proc.kill()

    def read_frames(self):
        try:
            while not self.closed.is_set():
                line = self.proc.stdout.readline(FRAME + 1)
                if not line or len(line) > FRAME:
                    self.frames.put(None, timeout=1)
                    break
                self.frames.put(line, timeout=1)
        except (OSError, queue.Full):
            pass

    def send(self, method, params, ident=None):
        body = {"jsonrpc": "2.0", "method": method, "params": params}
        if ident is not None:
            body["id"] = ident
        self.proc.stdin.write(json.dumps(body).encode() + b"\n")
        self.proc.stdin.flush()

    def rpc(self, method, params):
        self.counter += 1
        ident = self.counter
        self.send(method, params, ident)
        for _ in range(8):
            try:
                frame = self.frames.get(timeout=10)
            except queue.Empty as exc:
                raise ValueError("peer timeout") from exc
            if frame is None:
                break
            reply = json.loads(frame)
            if reply.get("id") == ident:
                if "error" in reply or "result" not in reply:
                    raise ValueError("MCP refused request")
                return reply["result"]
        raise ValueError("missing or oversized MCP response")

    def initialize(self):
        result = self.rpc("initialize", {"protocolVersion": "2025-11-25", "capabilities": {},
                          "clientInfo": {"name": "dotrm-project-exchange", "version": "1"}})
        if "tools" not in result.get("capabilities", {}):
            raise ValueError("peer does not advertise MCP tools")
        self.send("notifications/initialized", {})

    def close(self):
        self.closed.set()
        self.deadline.cancel()
        try:
            self.proc.stdin.close()
        except BrokenPipeError:
            pass
        try:
            self.proc.wait(timeout=1)
        except subprocess.TimeoutExpired:
            self.kill()
            self.proc.wait()
        self.worker.join(timeout=1)
        if not self.worker.is_alive():
            self.proc.stdout.close()

    def call(self, name, args):
        result = self.rpc("tools/call", {"name": name, "arguments": args})
        content = result.get("content", [])
        if result.get("isError") or len(content) != 1 or content[0].get("type") != "text":
            raise ValueError("peer refused exchange or publication unconfirmed")
        return content[0]["text"]

    def pull(self, path):
        result = json.loads(self.call("bread", {"path": path, "limit": CAP, "format": "base64"}))
        data = base64.b64decode(result["data"], validate=True)
        if (result.get("truncated") is not False or result.get("offset") != 0
                or result.get("total_size") != len(data) or len(data) > CAP):
            raise ValueError("file exceeds single response; no partial copy")
        return data

    def push(self, path, data):
        tools = self.rpc("tools/list", {}).get("tools", [])
        if not any(t.get("name") == "bwrite" and
                   t.get("inputSchema", {}).get("properties", {}).get("create_only", {}).get("type") == "boolean"
                   for t in tools):
            raise ValueError("peer does not advertise create-only writes")
        if self.call("bwrite", {"path": path, "encoding": "base64",
                               "data": base64.b64encode(data).decode(), "create_only": True}) != "ok":
            raise ValueError("peer publication not confirmed")


def copy_local(directory, name, data):
    temporary = ".exchange-" + uuid.uuid4().hex
    fd = os.open(temporary, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW,
                 0o600, dir_fd=directory)
    try:
        with os.fdopen(fd, "wb") as file:
            file.write(data)
            file.flush()
            os.fsync(file.fileno())
        os.link(temporary, name, src_dir_fd=directory, dst_dir_fd=directory,
                follow_symlinks=False)
    finally:
        os.unlink(temporary, dir_fd=directory)


def execute(args):
    # Set in a trusted operator launch environment, never from a job/tool input.
    path = Path(os.environ["DOTRM_PROJECT_REGISTRY"])
    projects = registry(path)
    if args.command == "list":
        print(json.dumps(sorted(projects)))
        return
    spec = projects[args.project]
    remote = rel(args.remote)
    if not portable(args.local):
        raise ValueError("local file must be a single portable filename")
    directory = private_dir(Path(spec["workspace"]))
    try:
        data = snapshot(directory, args.local, CAP) if args.command == "push" else None
        client = Client(spec["argv"])
        try:
            client.initialize()
            if data is None:
                data = client.pull(remote)
                copy_local(directory, args.local, data)
            else:
                client.push(remote, data)
        finally:
            client.close()
    finally:
        os.close(directory)
    print(json.dumps({"direction": args.command, "project": args.project, "path": remote,
                      "bytes": len(data), "sha256": hashlib.sha256(data).hexdigest(),
                      "sha256_basis": "submitted_bytes" if args.command == "push" else "received_bytes"}))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.epilog = "Set DOTRM_PROJECT_REGISTRY in the trusted operator environment."
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("list")
    for direction in ("pull", "push"):
        command = sub.add_parser(direction)
        command.add_argument("project")
        command.add_argument("remote")
        command.add_argument("local", help="filename in the registered local workspace")
    try:
        execute(parser.parse_args())
    except (OSError, ValueError, KeyError, TypeError, AttributeError) as exc:
        # Do not reflect untrusted peer messages, configuration or local paths.
        print(f"Project exchange failed ({type(exc).__name__}); check scope and peer support.",
              file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
