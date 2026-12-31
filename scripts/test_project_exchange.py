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
        owner_open = {"version": 1, "paused": False,
                      "windows": [{"weekday": n, "start": 0, "end": 1440} for n in range(1, 8)]}
        policies = {}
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
            policy = target / "state/abird/dotlink/access-policy-v1/policy.json"
            policy.parent.mkdir(mode=0o700, parents=True)
            policy.parent.chmod(0o700)
            policy.write_text(json.dumps(owner_open))
            policy.chmod(0o600)
            policies[name] = (policy, target)
            wrapper = target / "start.py"
            wrapper.write_text(
                "import os\n"
                f"os.chdir({str(project)!r})\n"
                f"os.environ['DOTLINK_CONFIG_FILE']={str(profile)!r}\n"
                f"os.environ['XDG_STATE_HOME']={str(target / 'state')!r}\n"
                f"os.environ['DOTRM_ACCESS_POLICY']={str(policy)!r}\n"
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
        # Owner policy settings must restrict the actual exchange entry.
        policy, target = policies["alpha"]
        paused = {**owner_open, "paused": True}
        candidate = private / "candidate.json"
        candidate.write_text(json.dumps(paused))
        candidate.chmod(0o600)
        env = {**os.environ, "DOTRM_ACCESS_POLICY": str(policy), "XDG_STATE_HOME": str(target / "state")}

        def access(*args):
            result = subprocess.run([str(binary), *args], env=env,
                                    capture_output=True, text=True, timeout=10)
            assert result.returncode == 0, result.stderr
            return result.stdout

        access("access-preview", str(candidate))
        assert json.loads(policy.read_text()) == owner_open
        access("access-apply", str(candidate))
        assert json.loads(access("access-export")) == paused
        run("pull", "alpha", "input.bin", "blocked.bin", ok=False)
        run("push", "alpha", "blocked.bin", "result.bin", ok=False)
        assert not (base / "local-alpha/blocked.bin").exists()
        assert not (base / "target-alpha/workspace/blocked.bin").exists()
        run("pull", "beta", "input.bin", "still-open.bin")
        candidate.write_text(json.dumps(owner_open))
        access("access-apply", str(candidate))
        assert json.loads(access("access-export")) == owner_open
        run("pull", "alpha", "input.bin", "restored.bin")
        run("push", "alpha", "restored.bin", "result.bin")
        assert (base / "target-alpha/workspace/restored.bin").read_bytes() == (base / "local-alpha/result.bin").read_bytes()
        print("PASS: actual stdio transfer, binary receipts, selection, no-clobber, independent projects, policy preview/apply/export and deny/reopen")
        # Optional browser fixture. The page is authored here, not untrusted remote code.
        browser = os.environ.get("DOTRM_TEST_BROWSER")
        if browser:
            html = b"<!doctype html><title>fixture</title><p id='proof'></p><script>document.querySelector('#proof').textContent='DTR_RENDERED';</script>"
            original = base / "target-alpha/workspace/demo.html"
            original.write_bytes(html)
            run("pull", "alpha", "demo.html", "demo.html")
            local = base / "local-alpha/demo.html"
            profile = base / "chromium-profile"
            # Keep Chromium sandbox enabled. Only the known fixture is loaded.
            result = subprocess.run([browser, "--headless", "--disable-gpu",
                                    "--disable-background-networking", "--no-first-run",
                                    f"--user-data-dir={profile}", "--dump-dom", local.as_uri()],
                                    capture_output=True, text=True, timeout=30)
            assert result.returncode == 0, result.stderr[-1000:]
            assert '<p id="proof">DTR_RENDERED</p>' in result.stdout
            assert original.read_bytes() == html
            print("PASS: pulled HTML fixture rendered locally in Chromium; target bytes unchanged")


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve(strict=True))
