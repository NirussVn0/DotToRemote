#!/usr/bin/env python3
"""Measure the local Dotlink stdio backend, never network or real profiles."""
import argparse
import json
import os
from pathlib import Path
import select
import statistics
import subprocess
import tempfile
import time

def sample(binary, root, count, width, idle):
    config = root / "fixture.jsonc"
    config.write_text(json.dumps({
        "version": 10,
        "transports": {"openai": False, "stdio": True, "http": False,
                       "http_bind": "127.0.0.1:3000", "http_ephemeral_url": False,
                       "ngrok": False, "ngrok_domain": None, "ngrok_ephemeral_url": False},
        "oauth": {"enabled": False, "public_url": None},
        "permissions": {"default_allow": False, "allow_read": ["."],
                        "allow_write": [], "allow_rw": [], "deny_read": [],
                        "deny_write": [], "deny_rw": [], "allow_shell": False,
                        "allow_network": False},
        "caches": [], "tunnel_id": None, "organization_id": None,
        "base_url": "https://api.openai.com", "max_shell_timeout_secs": 30,
        "max_output_bytes": 65536, "max_read_bytes": 65536, "max_write_bytes": 65536,
    }))
    env = {"PATH": os.defpath, "HOME": str(root), "DOTLINK_CONFIG_FILE": str(config)}
    for key in ("CONFIG", "STATE", "CACHE", "DATA"):
        env["XDG_" + key + "_HOME"] = str(root / key.lower())
    started = time.perf_counter()
    with subprocess.Popen([str(binary), "--stdio", "--no-tunnel"], cwd=root,
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                          env=env, bufsize=0) as proc:
        try:
            def send(payload):
                proc.stdin.write((json.dumps({"jsonrpc": "2.0", **payload}) + "\n").encode())
            def reply():
                if not select.select([proc.stdout], [], [], 8)[0]:
                    raise RuntimeError("Timed out waiting for MCP response")
                line = proc.stdout.readline()
                if not line:
                    raise RuntimeError(f"stdio closed before response (process status {proc.poll()})")
                obj = json.loads(line)
                if "error" in obj:
                    raise RuntimeError(f"MCP error: {obj['error']}")
                return obj
            send({"id": 0, "method": "initialize", "params": {
                "protocolVersion": "2025-06-18", "capabilities": {},
                "clientInfo": {"name": "dottoremote-benchmark", "version": "1.0"},
            }})
            if "serverInfo" not in reply().get("result", {}):
                raise RuntimeError("Unexpected MCP initialize response")
            startup_ms = (time.perf_counter() - started) * 1000
            send({"method": "notifications/initialized"})
            def procstat():
                stat = Path(f"/proc/{proc.pid}/stat").read_text().rsplit(")", 1)[1].split()
                return (int(stat[11]) + int(stat[12])) / os.sysconf("SC_CLK_TCK")
            def rss():
                line = next(x for x in Path(f"/proc/{proc.pid}/status").read_text().splitlines() if x.startswith("VmRSS:"))
                return int(line.split()[1]) / 1024
            if idle:
                start_ticks = procstat()
                t0 = time.perf_counter()
                time.sleep(idle)
                cpu = 100 * (procstat() - start_ticks) / (time.perf_counter() - t0)
            else:
                cpu = None
            timings = []
            for i in range(1, count + 1, width):
                pending = {}
                for n in range(i, min(i + width, count + 1)):
                    pending[n] = time.perf_counter()
                    send({"id": n, "method": "tools/list", "params": {}})
                while pending:
                    result = reply()
                    if "id" not in result:
                        continue
                    if not isinstance(result.get("result", {}).get("tools"), list):
                        raise RuntimeError("Malformed tools/list response")
                    timings.append((time.perf_counter() - pending.pop(result["id"])) * 1000)
            return startup_ms, rss(), cpu, timings
        finally:
            proc.stdin.close()
            try:
                proc.wait(timeout=3)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()

def stats(data):
    s = sorted(data)
    return {"p50_ms": round(statistics.median(s), 3), "p95_ms": round(s[max(0, (95 * len(s) + 99)//100 - 1)], 3)}

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("binary", type=Path)
    p.add_argument("--idle", type=int, default=60, help="seconds; must be nonnegative")
    a = p.parse_args()
    if a.idle < 0: p.error("--idle must be nonnegative")
    binary = a.binary.resolve(strict=True)
    starts = []
    with tempfile.TemporaryDirectory(prefix="dtr-bench-") as tmp:
        base = Path(tmp)
        for n in range(10):
            root = base / str(n); root.mkdir()
            starts.append(sample(binary, root, 0, 1, 0)[0])
        result = {"startup": stats(starts), "binary_MiB": round(binary.stat().st_size / 1048576, 1), "idle_seconds": a.idle}
        for width in (1, 4):
            root = base / f"calls-{width}"; root.mkdir()
            _, rss, cpu, timings = sample(binary, root, 200, width, a.idle if width == 1 else 0)
            result[f"tools_list_concurrency_{width}"] = stats(timings)
            if width == 1:
                result["rss_after_calls_MiB"] = round(rss, 1)
                result["idle_cpu_percent"] = None if cpu is None else round(cpu, 3)
    print(json.dumps(result, indent=2, sort_keys=True))

if __name__ == "__main__":
    main()

