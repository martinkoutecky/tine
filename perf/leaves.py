"""Whatever a run starts ends with it. What is started goes when the one who started it goes, in whatever way (also by kill -9, when no `finally`
is reached); and by a sign in the environment, which children inherit, one can ask whether anything of a run is left."""
import ctypes, os, pathlib, signal, time, uuid

SIGN = "TINE_PERF_RUN"
_libc = ctypes.CDLL(None)


def with_parent():
    """for Popen(preexec_fn=...): ends when the parent ends"""
    _libc.prctl(1, signal.SIGKILL)  # PR_SET_PDEATHSIG


def sign():
    """a new sign, in this process's environment, for all that it starts from now on"""
    os.environ[SIGN] = uuid.uuid4().hex
    return os.environ[SIGN]


def left(its):
    """the processes that bear this sign, but for this one"""
    found, mark = {}, f"{SIGN}={its}".encode()
    for p in pathlib.Path("/proc").iterdir():
        if not p.name.isdigit() or int(p.name) == os.getpid():
            continue
        try:
            if mark in (p / "environ").read_bytes().split(b"\0"):
                found[int(p.name)] = (p / "comm").read_text().strip()
        except OSError:
            pass
    return found


def ended(its, within=5):
    """waits until nothing with this sign is left; ends by force what stays, and answers with what that was"""
    end = time.monotonic() + within
    while (found := left(its)) and time.monotonic() < end:
        time.sleep(0.05)
    stayed = dict(found)
    while found:
        for pid in found:
            try:
                os.kill(pid, signal.SIGKILL)
            except OSError:
                pass
        time.sleep(0.05)
        found = left(its)
    return stayed
