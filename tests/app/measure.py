#!/usr/bin/env python3
"""How long the driver takes against probe/: `bin/build timing -- python3 tests/app/measure.py PROBE`."""
import os, statistics, sys, time

sys.dont_write_bytecode = True
os.environ["APP_WEBKIT"] = "system"  # as all measurements of time
from app import Session

conf = {"cmd": [sys.argv[1], "{graph}"], "ready": "document.getElementById('status').textContent === 'ready'"}
times = {}


def timed(name, act):
    t = time.perf_counter()
    act()
    times.setdefault(name, []).append((time.perf_counter() - t) * 1000)


for _ in range(10):
    session = Session()
    try:
        timed("start to ready", lambda: session.start(conf, session.graph({"note.md": "abc"})))
        app = session.apps[0]
        timed("click", lambda: app.click("#ta", at=(0.9, 0.9)))
        for i in range(10):
            text = app.value("#ta") + "x"
            timed("press() returns", lambda: app.press("x"))
            timed("then until the page shows it", lambda: app.wait(lambda: app.value("#ta") == text))
        for i in range(10):
            text = app.value("#ta") + "y"
            timed("one key, press to seen", lambda: (app.press("y"), app.wait(lambda: app.value("#ta") == text)))
            timed("one reading of the page", lambda: app.value("#ta"))
            timed("settle()", app.settle)
    finally:
        timed("close everything", session.close)

for name, t in times.items():
    print(f"{name:32} median {statistics.median(t):8.1f} ms   max {max(t):8.1f} ms   n={len(t)}")
