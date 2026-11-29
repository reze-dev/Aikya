#!/usr/bin/env python3
"""Hold a headless tmux client on a pty for integration tests.

Usage: attach_client.py <socket> <session> [seconds]
Keeps the client attached for the given duration (default 30s), draining
the pty so tmux does not block. Prints the client pid on stdout.
"""
import os, pty, subprocess, sys, time, threading, signal

sock, sess = sys.argv[1], sys.argv[2]
dur = float(sys.argv[3]) if len(sys.argv) > 3 else 30.0

master, slave = pty.openpty()
proc = subprocess.Popen(
    ["tmux", "-L", sock, "attach", "-t", sess],
    stdin=slave, stdout=slave, stderr=slave,
    start_new_session=True, close_fds=True,
)
os.close(slave)

def drain():
    try:
        while True:
            if not os.read(master, 4096):
                break
    except OSError:
        pass

threading.Thread(target=drain, daemon=True).start()
print(proc.pid, flush=True)

end = time.time() + dur
while time.time() < end and proc.poll() is None:
    time.sleep(0.1)
try:
    proc.terminate()
except Exception:
    pass
