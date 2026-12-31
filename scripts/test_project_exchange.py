#!/usr/bin/env python3
"""Exercise the exchange CLI over actual DotToRemote stdio using disposable projects."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from project_exchange import copy_local, private_dir

CLIENT = Path(__file__).with_name("project_exchange.py").resolve()


def main(binary):
    with tempfile.TemporaryDirectory() as directory:
        base = Path(directory).resolve()
        projects = {}
        for name in ("alpha", "beta"):
            target = base / f"target-{name}"
            project = target / "workspace"
            local = base / f"local-{name}"
            project.mkdir(parents=True)
            local.mkdir(mode=0o700)
            (project / "input.bin").write_bytes(name.encode() + b"\x00\xff")
            profile = target / "profile.json"
            profile.write_text(json.dumps({
                "version": 10,
                "transports": {"openai": False, "stdio": True, "http": False,
                               "http_bind": "127.0.0.1:3000", "ngrok": False},
                "oauth": {"enabled": False},
                "permissions": {"default_allow": False, "allow_rw": [str(project)],
                                "allow_shell": False, "allow_network": False},
                "caches": [], "base_url": "https://api.openai.com",
                "max_read_bytes": 65536, "max_write_bytes": 65536,
                "max_output_bytes": 65536,
            }))
            wrapper = target / "start.py"
            wrapper.write_text(
                "import os\n"
                f"os.chdir({str(project)!r})\n"
                f"os.environ['DOTLINK_CONFIG_FILE']={str(profile)!r}\n"
                f"os.environ['XDG_STATE_HOME']={str(target / 'state')!r}\n"
                f"os.environ['XDG_CONFIG_HOME']={str(target / 'config')!r}\n"
                f"os.environ['XDG_CACHE_HOME']={str(target / 'cache')!r}\n"
                "os.environ.pop('DOTLINK_API_KEY',None)\n"
                f"os.execv({str(binary)!r},[{str(binary)!r},'--stdio','--no-http','--no-tunnel',"
                "'--deny-shell','--deny-network'])\n")
            projects[name] = {"argv": [sys.executable, str(wrapper)], "workspace": str(local)}
        private = base / "configuration"
        private.mkdir(mode=0o700)
        registry = private / "projects.json"
        registry.write_text(json.dumps(projects))
        registry.chmod(0o600)

        def run(*args, ok=True, config=registry):
            result = subprocess.run([sys.executable, str(CLIENT), *args],
                                    env={**os.environ, "DOTRM_PROJECT_REGISTRY": str(config)},
                                    capture_output=True, text=True, timeout=45)
            assert (result.returncode == 0) == ok, (args, result.stdout, result.stderr)
            return json.loads(result.stdout) if ok else None

        assert run("list") == ["alpha", "beta"]
        registry.chmod(0o666)
        run("list", ok=False)
        registry.chmod(0o600)
        embedded = base / "local-alpha" / "projects.json"
        embedded.write_text(json.dumps(projects))
        embedded.chmod(0o600)
        run("list", ok=False, config=embedded)
        link = private / "link.json"
        link.symlink_to(registry)
        run("list", ok=False, config=link)
        run("pull", "unknown", "input.bin", "input.bin", ok=False)
        run("pull", "alpha", "CON.bin", "blocked.bin", ok=False)
        # A path replacement must not redirect the publish to the substituted directory.
        pin = base / "pin"
        pin.mkdir(mode=0o700)
        handle = private_dir(pin)
        moved = base / "moved"
        try:
            pin.rename(moved)
            pin.mkdir(mode=0o700)
            copy_local(handle, "check.bin", b"proof")
            assert (moved / "check.bin").read_bytes() == b"proof"
            assert not (pin / "check.bin").exists()
        finally:
            os.close(handle)
        for name in ("alpha", "beta"):
            expected = name.encode() + b"\x00\xff"
            receipt = run("pull", name, "input.bin", "input.bin")
            assert receipt["sha256"] == hashlib.sha256(expected).hexdigest()
            local = base / f"local-{name}"
            assert (local / "input.bin").read_bytes() == expected
            run("pull", name, "input.bin", "input.bin", ok=False)
            run("pull", name, "../private.bin", "bad.bin", ok=False)
            out = expected[::-1]
            (local / "result.bin").write_bytes(out)
            receipt = run("push", name, "result.bin", "result.bin")
            assert receipt["sha256"] == hashlib.sha256(out).hexdigest()
            assert receipt["sha256_basis"] == "submitted_bytes"
            target = base / f"target-{name}" / "workspace"
            assert (target / "result.bin").read_bytes() == out
            assert (target / "input.bin").read_bytes() == expected
            run("push", name, "result.bin", "result.bin", ok=False)
        print("PASS: actual stdio transfer, binary receipts, selection, no-clobber and independent project bytes")


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve(strict=True))
