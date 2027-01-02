"""`python3 -I reaper.py FOLDER`: waits until the test run that started it is gone, however it went (its end of
our input closes), then kills every process of that run and removes the run's folder, which it made itself."""
import os, shutil, signal, sys, time

MARK = "APPTEST_SESSION"


def marked(key, value):
    """processes that were started with this variable in their environment, whoever their parent is by now"""
    want, found = f"{key}={value}".encode(), []
    for name in os.listdir("/proc"):
        if name.isdigit() and int(name) != os.getpid():
            try:
                with open(f"/proc/{name}/environ", "rb") as f:
                    if want in f.read().split(b"\0"):
                        found.append(int(name))
            except OSError:
                pass
    return found


def kill_all(find, limit=20.0):
    """SIGKILL what `find` returns until it returns nothing; answers what survived"""
    end = time.monotonic() + limit
    while (pids := find()) and time.monotonic() < end:
        for pid in pids:
            try:
                os.kill(pid, signal.SIGKILL)
            except OSError:
                pass
        time.sleep(0.01)
    return pids


if __name__ == "__main__":
    folder = sys.argv[1]
    signal.signal(signal.SIGINT, signal.SIG_IGN)
    sys.stdin.buffer.read()
    kill_all(lambda: marked(MARK, folder))
    if os.path.basename(folder).startswith("run-"):
        shutil.rmtree(folder, ignore_errors=True)
