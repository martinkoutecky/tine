"""Where the threads of processes stand and wait, read from /proc: the evidence for an app that shows nothing."""
import os, pathlib


def _read(path):
    try:
        return pathlib.Path(path).read_text().strip()
    except OSError as e:
        return f"({e.strerror})"


def _waits_in(process, call):
    """the number of the system call, and what file it is about, if it is a flush (fsync, fdatasync, syncfs on x86-64)"""
    words = call.split()
    if words[0] not in ("74", "75", "306"):
        return " ".join(words[:4])
    try:
        return f"flushes {os.readlink(process / 'fd' / str(int(words[1], 16)))}"
    except OSError:
        return "flushes"


def whereabouts(pids):
    lines = [f"load {_read('/proc/loadavg')}; {_read('/proc/pressure/io')}"]
    of_sockets = {}
    for kind in ("tcp", "unix"):
        for line in _read(f"/proc/net/{kind}").splitlines()[1:]:
            words = line.split()
            if kind == "tcp" and len(words) > 9:
                of_sockets[words[9]] = f"tcp {words[1]} {words[2]} state {words[3]}"
            elif kind == "unix" and len(words) > 6:
                of_sockets[words[6]] = f"unix state {words[5]} {' '.join(words[7:])}"
    for pid in pids:
        process = pathlib.Path(f"/proc/{pid}")
        lines.append(f"process {pid} ({_read(process / 'cmdline').replace(chr(0), ' ')[:200]})")
        try:
            for task in sorted((process / "task").iterdir(), key=lambda t: int(t.name)):
                state = _read(task / "stat").rpartition(")")[2].split()[:1]
                call = _waits_in(process, _read(task / "syscall") or "?")
                lines.append(f"  {task.name} {_read(task / 'comm')}: {''.join(state)}, {_read(task / 'wchan')}, call {call}")
            for fd in (process / "fd").iterdir():
                if (to := os.readlink(fd)).startswith("socket:["):
                    lines.append(f"  {fd.name}: {of_sockets.get(to[8:-1], to)}")
        except OSError as e:  # it ended meanwhile
            lines.append(f"  ({e.strerror})")
    return "\n".join(lines)
