#!/usr/bin/env python3
"""Smoke-test squirminal-tui in a real pty: start, press D, check dashboard renders."""
import os, pty, select, subprocess, time, re, sys, fcntl, struct, termios

buf = bytearray()
pid, fd = pty.fork()
if pid == 0:
    os.environ["TERM"] = "xterm-256color"
    os.environ["LINES"] = "30"
    os.environ["COLUMNS"] = "120"
    os.execv("./target/debug/squirminal-tui", ["squirminal-tui"])
# pty.fork leaves winsize 0x0 — ratatui would render nothing without this.
fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 30, 120, 0, 0))

def drain(seconds):
    end = time.time() + seconds
    while time.time() < end:
        r, _, _ = select.select([fd], [], [], 0.2)
        if r:
            try:
                data = os.read(fd, 65536)
            except OSError:
                break
            if not data:
                break
            buf.extend(data)

drain(1.0)
terminal_view = bytes(buf).decode("utf-8", "replace")
buf.clear()
os.write(fd, b"D")          # open dashboard
drain(1.0)
dashboard_view = bytes(buf).decode("utf-8", "replace")
buf.clear()
os.write(fd, b"n")          # new session from dashboard
drain(0.8)
new_session_view = bytes(buf).decode("utf-8", "replace")
buf.clear()
os.write(fd, b"\x1b[C")     # right arrow
drain(0.8)
after_nav = bytes(buf).decode("utf-8", "replace")
os.write(fd, b"\x03")       # Ctrl+C quit
drain(0.7)
try:
    os.waitpid(pid, 0)
except Exception:
    pass

def clean(s):
    s = re.sub(r"\x1b\[[0-9;?]*[a-zA-Z]", "", s)
    s = re.sub(r"\x1b\][^\x07]*\x07", "", s)
    return re.sub(r"\x1b[()][0-9A-B]", "", s)

t, d = clean(terminal_view), clean(dashboard_view)
n = clean(new_session_view) + clean(after_nav)
checks = {
    "terminal banner": "Warp Squirminal" in t,
    "terminal hint has D": "D dashboard" in t,
    "dashboard token bar": "tokens" in d,
    "dashboard agent card": "agent 1" in d,
    "dashboard feed": "actions required" in d or "all quiet" in d,
    "dashboard hint keys": "approve" in d,
    "ctx gauge": "ctx" in d,
    "new session card": "agent 2" in n,
    "no panic": "panicked" not in (t + d + n),
}
for k, v in checks.items():
    print(f"{'PASS' if v else 'FAIL'}  {k}")
sys.exit(0 if all(checks.values()) else 1)
