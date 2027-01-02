"""Q27: our Tine stands beside an installed one and shares nothing with it. The real program runs under strace, which names
every file that any process of it asks for, whether it is there or not. Outside the graph these may only be folders with
OURS in their name, and what the system's libraries want for themselves: listed below by name. Before a new name is added
there, find out who asks for it."""
import collections, fnmatch, functools, os, re, shutil, subprocess, tempfile, time

import pytest
import reaper

from tinekit import *
from tinekit import TINE_BIN
from app import _name as app_name

OURS = "net.tine.next"
pytestmark = pytest.mark.needs("window", "command line", "serve")

# What the libraries ask for, by who asks. A folder's name stands for all that is in it; * as in fnmatch, over / as well.
# None of it is Tine's: every program with a window made of GTK and WebKit asks for the same.
READ = """
loader, C library: /etc/ld.so.cache /etc/ld.so.preload /etc/nsswitch.conf /etc/resolv.conf /etc/services */etc/localtime /etc/selinux /selinux
    /usr/lib/locale /usr/share/locale /usr/share/zoneinfo /usr/share/zoneinfo-icu /var/run/nscd/socket /sys/fs/selinux
    *.so *.so.* */tls */x86_64 */glibc-hwcaps /lib /lib/lib /usr /usr/lib */usr/lib/x86_64-linux-gnu
    /usr/lib/x86_64-linux-gnu/charset.alias /usr/lib/x86_64-linux-gnu/gconv
time zones, libabsl: /etc/zoneinfo /system/usr/share/zoneinfo /data/misc/zoneinfo /config/data/tzdata
the system: /proc /dev/null /dev/urandom /dev/disk/by-uuid /sys/devices/system/cpu /sys/fs/cgroup /sys/class/dmi/id/chassis_type /etc/machine-info
D-Bus: {run}/bus /var/run/dbus/system_bus_socket /run/dbus/system_bus_socket
fonts: /etc/fonts /usr/share/fontconfig /usr/share/fonts /usr/local/share/fonts /usr/share/texmf/fonts /var/cache/fontconfig {config}/fontconfig
    {cache}/fontconfig {data}/fonts {home}/.fonts {home}/.fonts.conf {home}/.fonts.conf.d {home}/.fontconfig
GTK: /etc/gtk-3.0 /etc/xdg/gtk-3.0 /usr/share/gtk-3.0 /usr/lib/x86_64-linux-gnu/gtk-3.0 /usr/lib/x86_64-linux-gnu/gdk-pixbuf-2.0 {config}/gtk-3.0
    /usr/share/icons /usr/share/pixmaps/default {home}/.icons {home}/.XCompose {home}/.Xauthority {home}/.Xdefaults {home}/.Xdefaults-*
    */papers-previewer
GLib: /usr/share/glib-2.0/schemas /usr/local/share/glib-2.0/schemas {data}/glib-2.0/schemas /usr/lib/x86_64-linux-gnu/gio /.flatpak-info {run}/flatpak-info
dconf: /etc/dconf /usr/share/dconf /usr/local/share/dconf /run/dconf {config}/dconf {run}/dconf
Mesa: /dev/dri /etc/drirc /usr/share/drirc.d {home}/.drirc /etc/glvnd /usr/share/glvnd {cache}/mesa_shader_cache {cache}/mesa_shader_cache_db
WebKit: /usr/lib/x86_64-linux-gnu/webkit2gtk-4.1 /usr/lib/x86_64-linux-gnu/libproxy /etc/gcrypt /usr/bin/ntlm_auth
    /etc/gnutls/config /etc/sysconfig/proxy
GLib's and WebKit's log, whether the system keeps one: /run/systemd/journal/socket
"""
WRITTEN = """
dconf, a mark in memory that settings have changed: {run}/dconf
Mesa, its programs for the graphics card: {cache}/mesa_shader_cache {cache}/mesa_shader_cache_db /dev/udmabuf
the system: /dev/null
"""
ALONE = {"/etc", "/mnt", "/mnt/etc"}  # GLib watches where drives are mounted; here the name stands for the folder itself only

# ---- the trace
Asked = collections.namedtuple("Asked", "path writes line")
# a path as strace prints it, after the folder it starts from if the call has one
PATH = re.compile(r'(?:(?:AT_FDCWD|\d+)<((?:[^>\\]|\\.)*)>, )?"((?:[^"\\]|\\.)*)"')
CHANGES = ("mk", "rmdir", "unlink", "rename", "link", "symlink", "chmod", "fchmod", "chown", "lchown", "fchown", "truncate",
           "utime", "setxattr", "lsetxattr", "removexattr", "bind")
TO_WRITE = re.compile(r"O_WRONLY|O_RDWR|O_CREAT|O_TRUNC|O_TMPFILE")


@functools.cache
def strace():
    """a copy, as in tests/app/webkit another system stands at /usr. Where there is none this is red: nobody else watches the promise"""
    found = shutil.which("strace")  # perf/composition/input-methods.sh brings it
    assert found, "no strace: start this by tests/app/thread/run"
    return shutil.copy(found, tempfile.mkdtemp(prefix="strace-"))


def traced(trace, *command):
    """-D: the program is still the process that was started, and strace a child of its"""
    return [strace(), "-D", "-f", "-q", "-y", "--seccomp-bpf", "-e", "trace=%file,connect,bind", "-o", str(trace), *command]


def unquoted(text):
    byte = lambda m: bytes([int(m[1], 8)]) if m[1].isdigit() else m[1]
    return re.sub(rb"\\([0-7]{1,3}|.)", byte, text.encode()).decode(errors="replace")


def asked_for(trace, cwd):
    """every path in the calls, made whole; cwd: where the program was started"""
    out = []
    for line in trace.read_text(errors="replace").splitlines():
        call = re.match(r"\d+ +(\w+)\((.*)", line)
        if not call:
            continue  # the rest of a call that was interrupted, a signal, an exit
        name, rest = call.groups()
        assert name not in ("chdir", "fchdir"), f"asked_for() does not follow this: {line}"
        if name in ("connect", "bind"):
            rest = "".join(re.findall(r'sun_path=(".*?")', rest))
        paths = PATH.findall(rest)
        # of a symbolic link the first is only what it says
        paths = paths[1:2] if name.startswith("symlink") else paths[:2 if name.startswith(("rename", "link")) else 1]
        writes = name.startswith(CHANGES) or name.startswith("open") and bool(TO_WRITE.search(rest))
        out += [Asked(os.path.normpath(os.path.join(unquoted(folder) or cwd, unquoted(path))), writes, line) for folder, path in paths if path]
    return out


def known(names):
    return [n for line in names.strip().splitlines() for n in line.split(": ")[-1].split()]


def strangers(asked, home, graph):
    """what was asked for and is neither ours nor known: {path, named as above: a call}"""
    places = {str(graph): "{graph}"}
    for name in ("data", "config", "cache", "state"):
        places[home.env[f"XDG_{name.upper()}_HOME"]] = "{%s}" % name
    places.update({home.env["XDG_RUNTIME_DIR"]: "{run}", str(home.folder): "{home}"})
    on_the_way = {str(up) for place in (*places, TINE_BIN) for up in (pathlib.Path(place), *pathlib.Path(place).parents)}

    def fine(path, name, writes):
        if name.startswith("{graph}"):  # there the beginnings of names tell whose they are
            own = ("{graph}/logseq/.tine-tmp", "{graph}/logseq/.tine-next-")
            return not name.startswith("{graph}/logseq/.tine-") or name.startswith(own[1]) or name == own[0] or name.startswith(own[0] + "/")
        if any(OURS in part for part in name.split("/")) or path in on_the_way | ALONE and not writes:
            return True
        return any(fnmatch.fnmatchcase(name, k) or fnmatch.fnmatchcase(name, k + "/*") for k in known(WRITTEN if writes else READ))

    out = {}
    for path, writes, line in asked:
        place = next((p for p in places if path == p or path.startswith(p + "/")), None)
        name = places[place] + path[len(place):] if place else path
        if not fine(path, name, writes):
            out.setdefault(("written: " if writes else "") + name, line)
    return out


def until_all_is_written(home):
    """strace ends after the last process that it follows"""
    end = time.monotonic() + LIMIT
    while any(app_name(pid) == "strace" for pid in reaper.marked("HOME", home.env["HOME"])):
        assert time.monotonic() < end, "a traced process is left"
        time.sleep(0.05)


def test_nothing_outside_the_graph_but_our_own_folders(apps, tmp_path):
    installed = {"logseq/.tine-old/page.md": "- theirs\n", "logseq/.tine-state": "theirs", "logseq/tine-graph-id": "6a1f3c2e-1111-4222-8333-444455556666\n"}
    graph = apps.graph({JOURNAL: "- seeds for [[Garden]]\n", "pages/Garden.md": "- figs\n", "logseq/config.edn": "{}\n", **installed})
    home, seen = apps.home(), []

    def commands(name):
        for n, args in enumerate((["status"], ["add", f"by {name}", "--journal"], ["page", "show", "Garden"], ["--version"])):
            trace = tmp_path / f"{name}-{n}"
            # no pipes: strace would hold them open as long as `serve` runs
            subprocess.run(traced(trace, TINE_BIN, "-g", str(graph), *args), env=home.env, cwd=home.folder, stdin=subprocess.DEVNULL,
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=30, check=True)
            seen.append(trace)

    app = apps.start({**conf(), "cmd": traced(tmp_path / "app", TINE_BIN, "{graph}")}, graph, home=home)
    seen.append(tmp_path / "app")
    assert app.main.title.endswith("Tine Next")
    end_of(app.main, "seeds for")
    app.type(" and pots")
    write(graph, "logseq/.tine-later/page.md", "- theirs too\n")  # the installed one runs as well
    app.wait(lambda: "and pots" in app.read(JOURNAL), "the journal is saved")
    second = second_window(app, like=False)
    second.click(text="Garden")
    shows(app, second, ["figs"])
    second.close()
    commands("app")
    app.close()

    commands("serve")  # the first of them starts it
    subprocess.run([TINE_BIN, "serve", "--stop", str(graph)], env=home.env, check=True, timeout=30)
    until_all_is_written(home)
    for name, text in installed.items():
        assert (graph / name).read_text() == text
    asked = [a for trace in seen for a in asked_for(trace, str(home.folder))]
    assert len(asked) > 1000
    found = strangers(asked, home, graph)
    assert not found, "\n".join(f"{name}\n    {line}" for name, line in sorted(found.items()))


def test_the_judge_sees_a_stranger(apps, tmp_path):
    """a program that asks for a folder of another name, in each way there is"""
    graph, home = apps.graph({"logseq/.tine-old/page.md": "- theirs\n"}), apps.home()
    script = """import os; d = os.environ["XDG_DATA_HOME"]; os.makedirs(d + "/net.tine.next"); os.mkdir(d + "/tine")
open(d + "/net.tine.next/a", "w").close(); os.rename(d + "/net.tine.next/a", d + "/tine/a"); os.path.exists(d + "/tine-old/x")
os.symlink("/nowhere", d + "/tine/link"); os.listdir(os.environ["GRAPH"] + "/logseq/.tine-old"); open(d + "/dconf", "w").close()"""
    trace = tmp_path / "trace"
    subprocess.run([*traced(trace, "/usr/bin/python3", "-Ic", script)], env={**home.env, "GRAPH": str(graph)}, cwd=home.folder, check=True)
    until_all_is_written(home)
    found = {n for n in strangers(asked_for(trace, str(home.folder)), home, graph) if n.startswith(("written: ", "{"))}
    assert found >= {"written: {data}/tine", "written: {data}/tine/a", "written: {data}/tine/link", "written: {data}/dconf", "{data}/tine-old/x",
                     "{graph}/logseq/.tine-old"}
    assert not any(OURS in n for n in found)
