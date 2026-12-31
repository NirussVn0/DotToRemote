#!/usr/bin/env python3
"""Exercise the real DotToRemote dashboard in a POSIX pseudo-terminal.

Usage: python3 scripts/test_tui_pty.py [target/debug/dotrm]
The mouse clicks and wheel are SGR terminal input, not physical hardware.
"""

import argparse
import os
from pathlib import Path
import re
import select
import signal
import struct
import subprocess
import tempfile
import time
import unicodedata
from contextlib import contextmanager

if os.name != "posix":
    raise SystemExit("This test requires a POSIX pseudo-terminal.")

import fcntl
import termios


TIMEOUT = 5
CSI = re.compile(r"\x1b\[([0-?]*)([ -/]*)([@-~])")
COLOR_SGR = re.compile(rb"\x1b\[(?:[0-9;]*;)?(?:3[0-8]|4[0-8]|9[0-7]|10[0-7])(?:[;:][0-9;:]*)?m")
TABS = ("Overview", "Doctor", "Help")


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def screen(output, width, height):
    """Replay only the CSI cursor positioning and clear used by this TUI."""
    cells = [[" "] * width for _ in range(height)]
    row = col = 0

    def print_cells(span):
        nonlocal row, col
        for char in span:
            if char == "\r":
                col = 0
            elif char == "\n":
                row += 1
            elif char.isprintable() and not unicodedata.combining(char):
                if 0 <= row < height and 0 <= col < width:
                    cells[row][col] = char
                col += 2 if unicodedata.east_asian_width(char) in ("W", "F") else 1

    text = output.decode("utf-8", errors="replace")
    end = 0
    for match in CSI.finditer(text):
        print_cells(text[end : match.start()])
        param, _, command = match.groups()
        if command in ("H", "f"):
            position = param.split(";") + [""]
            row = int(position[0] or "1") - 1
            col = int(position[1] or "1") - 1
        elif command == "J" and param == "2":
            cells = [[" "] * width for _ in range(height)]
        end = match.end()
    print_cells(text[end:])
    return ["".join(line) for line in cells]


def tab_row(lines):
    return next(
        (row for row, line in enumerate(lines) if all(name in line for name in TABS)),
        None,
    )


def sgr_mouse(button, column, row, suffix="M"):
    return f"\x1b[<{button};{column + 1};{row + 1}{suffix}".encode("ascii")


class Terminal:
    def __init__(self, child, master, slave, before, width, height):
        self.child = child
        self.master = master
        self.slave = slave
        self.before = before
        self.width = width
        self.height = height
        self.output = bytearray()

    def read(self, timeout):
        while select.select([self.master], [], [], timeout)[0]:
            chunk = os.read(self.master, 65536)
            if not chunk:
                break
            self.output.extend(chunk)
            require(len(self.output) < 1_000_000, "terminal output exceeded 1 MiB")
            timeout = 0

    def wait(self, description, check, start=0):
        deadline = time.monotonic() + TIMEOUT
        lines = []
        while time.monotonic() < deadline:
            lines = screen(self.output[start:], self.width, self.height)
            if len(self.output) > start and check(lines):
                return lines
            require(self.child.poll() is None, f"TUI exited waiting for {description}")
            self.read(0.05)
        raise RuntimeError(f"no {description}; final screen:\n" + "\n".join(lines))

    def panel(self, name, start=0):
        def visible(lines):
            row = tab_row(lines)
            return (
                row is not None
                and f"[>{TABS.index(name) + 1} {name}]" in lines[row]
                and any(name.upper() in line for line in lines[row + 1 :])
            )

        return self.wait(f"{name} panel", visible, start)

    def send(self, data):
        checkpoint = len(self.output)
        os.write(self.master, data)
        return checkpoint

    def mouse(self, button, column, row):
        return self.send(sgr_mouse(button, column, row))

    def click_tab(self, lines, title):
        row = tab_row(lines)
        require(row is not None, f"cannot find tab {title}")
        column = lines[row].index(title) + len(title) // 2
        return self.send(sgr_mouse(0, column, row) + sgr_mouse(0, column, row, "m"))

    def resize(self, width, height):
        checkpoint = len(self.output)
        self.width, self.height = width, height
        set_size(self.slave, width, height)
        self.child.send_signal(signal.SIGWINCH)
        return checkpoint

    def assert_entered_modes(self):
        for code in (b"\x1b[?1049h", b"\x1b[?1000h", b"\x1b[?1006h"):
            require(code in self.output, f"TUI did not enable terminal mode {code!r}")
        flags = termios.tcgetattr(self.slave)[3]
        require(flags & (termios.ICANON | termios.ECHO | termios.ISIG) == 0, "TTY is not raw")

    def quit(self, key):
        checkpoint = self.send(key)
        status = self.child.wait(timeout=TIMEOUT)
        self.read(0)
        require(status == 0, f"TUI exited {status} on {key!r}")
        for code in (b"\x1b[?1006l", b"\x1b[?1000l", b"\x1b[?1049l", b"\x1b[?25h"):
            require(code in self.output[checkpoint:], f"TUI did not restore mode {code!r}")
        require(termios.tcgetattr(self.slave) == self.before, "TTY attributes were not restored")


def set_size(slave, width, height):
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", height, width, 0, 0))


@contextmanager
def start(binary, temporary_home, *args, extra_env=None):
    master, slave = os.openpty()
    try:
        set_size(slave, 96, 24)
        before = termios.tcgetattr(slave)
        with subprocess.Popen(
            [binary, "tui", *args],
            stdin=slave,
            stdout=slave,
            stderr=slave,
            cwd=temporary_home,
            env={"HOME": temporary_home, "TERM": "xterm-256color", **(extra_env or {})},
            start_new_session=True,
        ) as child:
            try:
                yield Terminal(child, master, slave, before, 96, 24)
            finally:
                if child.poll() is None:
                    child.kill()
    finally:
        os.close(slave)
        os.close(master)


def run(binary):
    with tempfile.TemporaryDirectory(prefix="dotrm-tui-") as home:
        with start(binary, home, "--no-color") as tui:
            tui.wait("initial dashboard tabs", lambda lines: tab_row(lines) is not None)
            tui.assert_entered_modes()
            overview = tui.panel("Overview")

            # Put the no-op mouse inputs before a keyboard redraw in one batch.
            # The resulting single clear is a synchronization point, not a
            # timing-based guess that the mouse events have been consumed.
            row = tab_row(overview)
            help_column = overview[row].index("Help")
            first_action = tui.send(
                sgr_mouse(35, help_column, row)
                + sgr_mouse(0, help_column, row + 3)
                + sgr_mouse(0, help_column, row + 3, "m")
                + b"2"
            )
            doctor = tui.panel("Doctor", first_action)
            require(
                tui.output[first_action:].count(b"\x1b[2J") == 1,
                "mouse movement or clicking outside the tab caused a redraw",
            )
            tui.panel("Help", tui.click_tab(doctor, "Help"))
            narrow = tui.panel("Help", tui.resize(64, 10))

            # A wheel event over the body must scroll it, without selecting a tab.
            body_start = tab_row(narrow) + 1
            body = narrow[body_start:-1]
            current_nav = narrow[body_start - 1]

            def scrolled(lines):
                viewport = lines[body_start:-1]
                return (
                    lines[body_start - 1] == current_nav
                    and any(char.isalnum() for line in viewport for char in line)
                    and viewport != body
                )

            tui.wait("wheel scroll on Help", scrolled, tui.mouse(65, 8, body_start + 1))
            restored = tui.wait(
                "wheel scroll back to top",
                lambda lines: lines[body_start:-1] == body,
                tui.mouse(64, 8, body_start + 1),
            )
            tui.panel("Overview", tui.click_tab(restored, "Overview"))
            tui.quit(b"q")
            require(COLOR_SGR.search(tui.output) is None, "--no-color emitted a color")

        with start(binary, home) as tui:
            tui.panel("Overview")
            tui.assert_entered_modes()
            tui.quit(b"\x03")
            require(COLOR_SGR.search(tui.output) is not None, "default dashboard was not colored")

        audit_root = Path(home) / ".local/state/abird/dotlink"
        audit_root.mkdir(parents=True)
        audit = audit_root / "audit-42.json"
        policy_dir = audit_root / "access-policy-v1"
        policy_dir.mkdir(mode=0o700)
        policy = policy_dir / "policy.json"
        policy.write_text('{"version":1,"paused":true,"windows":[]}')
        audit.write_text('[{"at":0,"known":true,"outcome":"Ok","text":"hostile-marker"}]')
        with start(binary, home, "--no-color", extra_env={
            "DOTRM_AUDIT_PID":"42", "DOTRM_ACCESS_POLICY":str(policy)
        }) as tui:
            tui.panel("Overview")
            tui.wait("redacted malformed audit", lambda rows: any("No local snapshot" in r for r in rows),
                     tui.send(b"4"))
            require(b"hostile-marker" not in tui.output, "untrusted audit fields were rendered")
            audit.write_text('[{"at":0,"known":true,"outcome":"Ok"}]')
            tui.wait("live audit refresh", lambda rows: any("00:00:00 UTC" in r for r in rows))
            tui.wait("paused log view", lambda rows: any("Paused" in r for r in rows), tui.send(b"p"))
            tui.wait("filtered log view", lambda rows: any("No matching events" in r for r in rows),
                     tui.send(b"f"))
            tui.wait("access settings", lambda rows: any("paused by owner" in r for r in rows),
                     tui.send(b"5"))
            tui.quit(b"q")



def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, nargs="?", default=Path("target/debug/dotrm"))
    args = parser.parse_args()
    try:
        run(args.binary.resolve())
    except (OSError, RuntimeError, subprocess.TimeoutExpired) as error:
        parser.exit(1, f"TUI PTY smoke failed: {error}\n")
    print("TUI PTY smoke passed: keyboard, mouse, resize, wheel, and terminal restore")


if __name__ == "__main__":
    main()
