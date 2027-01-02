"""What runs a plugin (design/23-plugins.md, "Where it runs"): a hidden web view for each. The test plays the door
(`TINE_TEST_PLUGINS`, NEEDS.md). Whatever the plugin does, he types on, and nothing gets out but what it says."""
import collections, http.server, json, os, pathlib, random, signal, socket, subprocess, sys, threading, time

import pytest

from tinekit import *
from test_windows import web_processes

pytestmark = pytest.mark.needs("window")

SECOND = "- first\n- second\n- third\n"


class Door:
    """what `doors` is to the engine: begins programs, says lines to them and hears what they say"""

    def __init__(self):
        self.listens = socket.create_server(("127.0.0.1", 0))
        self.port = self.listens.getsockname()[1]
        self.heard, self.comes, self.goes_on = collections.defaultdict(list), threading.Event(), threading.Event()
        self.goes_on.set()  # cleared: it takes nothing more
        threading.Thread(target=self._hears, daemon=True).start()

    def _hears(self):
        self.test = self.listens.accept()[0]
        self.comes.set()
        for line in self.test.makefile(encoding="utf-8", newline="\n"):
            self.goes_on.wait()
            said = json.loads(line)
            self.heard[said["of"]].append((said["kind"], said["text"]))

    def _wishes(self, what, of, **more):
        assert self.comes.wait(20), "the app comes to the door"
        self.test.sendall((json.dumps({what: {"of": of, **more}}) + "\n").encode())

    def begin(self, of, program):
        self._wishes("Begin", of, program=program)

    def say(self, of, line):
        self._wishes("Say", of, line=line)

    def needs(self, of, is_needed):
        self._wishes("Needs", of, is_needed=is_needed)

    def end(self, of):
        self._wishes("End", of)

    def on_again(self, of):
        self._wishes("OnAgain", of)

    def all(self, of, kind):
        return [text for k, text in list(self.heard[of]) if k == kind]

    def lines(self, of):
        return self.all(of, "line")


ECHO = "hears((line) => say(line));"
ON_GO = "hears((line) => { if (line !== 'go') return say(line); %s });"
EATS = ON_GO % "const all = []; for (;;) all.push(new Array(1e5).fill(all.length));"
# counts presses; what it has to keep comes as its first line
COUNTS = "let n = 0; hears((line) => { if (line !== 'press') n = Number(line); else say(String(++n)); });"


def with_door(apps, text=SECOND, **env):
    door = Door()
    return start(apps, text, TINE_TEST_PLUGINS=str(door.port), **env), door


def runs(app, door, of, program=ECHO):
    """begins it, and waits until it answers; its process"""
    before = set(web_processes(app))
    door.begin(of, program)
    answers(app, door, of)
    return next(iter(set(web_processes(app)) - before), None)


def answers(app, door, of):
    count = len(door.lines(of))
    door.say(of, f"there {count}?")
    app.wait(lambda: f"there {count}?" in door.lines(of), f"{of} answers")


def own_mb(process):
    """what a process holds for itself alone"""
    try:
        held, shared = map(int, open(f"/proc/{process}/statm").read().split()[1:3])
        return (held - shared) * 4096 // 1_000_000
    except (OSError, ValueError):
        return 0


# ---- he types on

# for each letter the time from its key, as the system made it, until after the frame in which it stands in the text
TIMES = """(() => { const keys = window.__keys = []; let key = 0;
  addEventListener("keydown", (e) => { if (e.key.length === 1) key = e.timeStamp; }, true);
  new MutationObserver(() => { if (!key) return; const from = key; key = 0;
    requestAnimationFrame(() => { const after = new MessageChannel(); after.port1.onmessage = () => keys.push(performance.now() - from); after.port2.postMessage(0); });
  }).observe(document.querySelector(".cm-content"), { childList: true, characterData: true, subtree: true }); return true })()"""

FLOODS = {
    "says": "for (;;) say('x'.repeat(1000));",
    "says much": "const much = 'x'.repeat(1 << 20); for (;;) say(much);",
    "says and waits": "setInterval(() => { for (let i = 0; i < 20000; i++) say('x'.repeat(100)); }, 1);",
    "faults": "setInterval(() => { for (let i = 0; i < 1000; i++) setTimeout(() => { throw new Error('x'); }); }, 1);",
    "rejections": "for (;;) Promise.reject(new Error('x'));",
    "rejections in turns": "setInterval(() => { for (let i = 0; i < 20000; i++) Promise.reject(new Error('x')); }, 1);",
    "imports": "for (;;) import('https://example.invalid/').catch(() => {});",
    "imports in turns": "setInterval(() => { for (let i = 0; i < 1000; i++) import('https://example.invalid/').catch(() => {}); }, 1);",
    "promises": "const on = () => Promise.resolve().then(on); on();",
    "garbage": "for (;;) { const all = []; for (let i = 0; i < 1e5; i++) all.push({ i }); }",
    "timers": "const on = () => { setTimeout(on); setTimeout(on); }; on();",
}
DOES = {"loops": "for (;;);", "eats": None, "dies": "say('gone');", **FLOODS}
# the same load on the computer, by a program that has nothing to do with Tine
LOOPS = "while True: pass"
OUTSIDE = {"eats": "all = []\nwhile len(all) < 75: all.append(bytearray(b'x' * 8_000_000))", "dies": "import time; time.sleep(60)"}


def num(times):
    times = sorted(times)
    return f"median {times[len(times) // 2]:.0f}, 95 % {times[len(times) * 95 // 100]:.0f}, worst {times[-1]:.0f} ms ({len(times)})"


@pytest.mark.parametrize("what", list(DOES))
def test_he_types_on(apps, what):
    """no letter is lost, and none is later than beside the same load of another program; nothing of it piles up in Tine"""
    app, door = with_door(apps)
    w, typed, times = app.main, "", collections.defaultdict(list)
    end_of(w, "second")
    w.js(TIMES)
    page = set(web_processes(app))
    held = own_mb(app.proc.pid)
    for turn in range(2):
        for side in random.sample(["plugin", "outside"], 2):
            w.js("void (window.__keys.length = 0)")
            other, of = [], f"{what} {turn}"
            if side == "plugin":
                process = runs(app, door, of, EATS if what == "eats" else ON_GO % DOES[what])
                door.say(of, "go")
            else:
                other = [subprocess.Popen([sys.executable, "-Ic", OUTSIDE.get(what, LOOPS)]) for _ in range(3 if what in FLOODS else 1)]
            for n in range(40):
                letter = chr(97 + len(typed) % 26)
                typed += letter
                app.type(letter)
                time.sleep(0.03)
                if what == "dies" and side == "plugin" and n == 20:
                    os.kill(process, signal.SIGKILL)
            app.wait(lambda: f"second{typed}" in (app.read(JOURNAL) or ""), "all letters are in the file")
            times[side] += w.js("window.__keys")
            if side == "plugin":
                if what in ("eats", "dies"):
                    app.wait(lambda: door.all(of, "ended"), "the door hears of the end")
                    assert door.all(of, "ended") == [{"eats": "Ate", "dies": "Died"}[what]]
                print(f"   {what}: {len(door.lines(of))} lines, {len(door.all(of, 'fault'))} faults, {own_mb(process)} MB at the end {door.all(of, 'ended')}")
                door.end(of)
                app.wait(lambda: set(web_processes(app)) == page, "its process has gone")
            for one in other:
                one.kill()
                one.wait()
    now = own_mb(app.proc.pid)
    print(f"   beside the plugin {num(times['plugin'])}; beside the same load outside {num(times['outside'])}; Tine's own {held} -> {now} MB; load {os.getloadavg()[0]:.0f}")
    assert rows(w)[1] == f"second{typed}"
    assert now - held < 150
    late = sorted(times["plugin"])[len(times["plugin"]) * 9 // 10]
    assert late < 2 * sorted(times["outside"])[-1] + 50, "the plugin makes letters late"


def test_a_flood_waits_with_the_plugin(apps):
    """while the door takes nothing it piles up in the plugin's own process, and who piles up too much has eaten"""
    app, door = with_door(apps)
    process = runs(app, door, "floods", ON_GO % FLOODS["says"])
    held = own_mb(app.proc.pid)
    door.goes_on.clear()
    door.say("floods", "go")
    app.wait(lambda: process not in web_processes(app), "it is ended", 60)
    now = own_mb(app.proc.pid)
    assert now - held < 50, f"Tine's own {held} -> {now} MB"
    door.goes_on.set()
    app.wait(lambda: door.all("floods", "ended") == ["Ate"], "the door hears of it")


def test_who_has_much_to_hand_over_is_not_ended(apps):
    app, door = with_door(apps)
    door.begin("honest", "for (let n = 0; n < 50000; n++) say(`${n} ${'x'.repeat(500)}`); hears((line) => say(line));")
    time.sleep(0.5)
    door.goes_on.clear()
    time.sleep(1)
    door.goes_on.set()
    door.say("honest", "through")
    heard = door.heard["honest"]
    while ("line", "through") not in heard[-5:]:  # 25 MB take as long as the computer needs; that it goes on is what counts
        before = len(heard)
        app.wait(lambda: len(heard) > before, f"after {before} lines more comes")
    assert [line.split()[0] for line in door.lines("honest")] == [str(n) for n in range(50000)] + ["through"]
    assert not door.all("honest", "ended")


def test_a_line_too_long_is_refused_to_the_plugin(apps):
    app, door = with_door(apps)
    door.begin("long", "hears(() => { try { say('x'.repeat(9e6)); } catch (e) { say(e.name); } say('x'.repeat(7e6)); });")
    door.say("long", "go")
    app.wait(lambda: len(door.lines("long")) == 2, "both")
    assert [line[:10] for line in door.lines("long")] == ["RangeError", "x" * 10] and len(door.lines("long")[1]) == 7_000_000


# ---- out of sight

def test_nothing_of_it_is_seen(apps):
    """in no list of windows, without the focus; and the program ends with its last real window"""
    app, door = with_door(apps)
    end_of(app.main, "second")
    look = lambda: (app.screen.windows(), app.screen.active(), app.screen.on_it())
    before = look()
    for of in "abc":
        door.begin(of, ECHO)
        for _ in range(20):
            app.type("x")
            assert look() == before
        answers(app, door, of)
    app.wait(lambda: "second" + "x" * 60 in app.read(JOURNAL), "all letters came")
    assert look() == before and len(web_processes(app)) == 4
    app.main.close()
    app.wait(lambda: app.proc.poll() is not None, "the program ends")
    assert app.proc.returncode == 0


def test_windows_come_up_as_fast(apps):
    """a second window beside nothing, and while a hidden view begins"""
    app, door = with_door(apps)
    took = collections.defaultdict(list)
    for number in range(8):
        side = ("nothing", "plugin")[number % 2]
        if side == "plugin":
            door.begin(str(number), ECHO)
        began = time.monotonic()
        other = second_window(app, like=False)
        took[side].append((time.monotonic() - began) * 1000)
        other.close()
        app.wait(lambda: len(app.windows()) == 1, "it has gone")
        door.end(str(number))
    for side in took:
        print(f"   a window beside {side}: {num(took[side])}")


# ---- its life

def test_ten_at_once_and_one_dies(apps):
    app, door = with_door(apps)
    names = [f"plugin {n}" for n in range(10)]
    for of in names:
        door.begin(of, COUNTS)
    for of in names:
        door.say(of, "press")
    app.wait(lambda: all(door.lines(of) == ["1"] for of in names), "each has counted its own")
    assert len(web_processes(app)) == 11
    of = runs(app, door, "another")
    print("   each holds", sorted(own_mb(p) for p in web_processes(app)), "MB")
    os.kill(of, signal.SIGKILL)
    app.wait(lambda: door.all("another", "ended") == ["Died"], "the door hears of it")
    for of in names:
        door.say(of, "press")
    app.wait(lambda: all(door.lines(of) == ["1", "2"] for of in names), "the others live on")


def test_two_windows_have_one(apps):
    app, door = with_door(apps)
    first = app.main
    other = second_window(app)
    before = len(web_processes(app))
    door.begin("a", COUNTS)
    door.begin("a", COUNTS)
    door.say("a", "press")
    door.say("a", "press")
    app.wait(lambda: door.lines("a") == ["1", "2"], "one counts for both")
    assert len(web_processes(app)) == before + 1
    first.close()
    app.wait(lambda: not first.open, "one window has gone")
    door.say("a", "press")
    app.wait(lambda: door.lines("a") == ["1", "2", "3"], "it lives with the graph, not with a window")
    assert other.open


def test_it_rests_and_comes_back(apps):
    """with nothing to do it is ended; the next press begins it anew, with what it gave to be kept"""
    app, door = with_door(apps, TINE_TEST_PLUGINS_REST_MS="1000")
    page = web_processes(app)
    door.begin("a", COUNTS)
    door.say("a", "press")
    app.wait(lambda: door.lines("a") == ["1"], "it counts")
    app.wait(lambda: door.all("a", "ended") == ["Rests"], "it rests")
    app.wait(lambda: web_processes(app) == page, "its process has gone")
    began = time.monotonic()
    door.begin("a", COUNTS)
    door.say("a", door.lines("a")[-1])
    door.say("a", "press")
    app.wait(lambda: door.lines("a") == ["1", "2"], "it goes on counting")
    print(f"   it answers {(time.monotonic() - began) * 1000:.0f} ms after the press that began it")
    door.needs("a", True)
    time.sleep(2.5)
    assert len(door.all("a", "ended")) == 1, "whom the door needs doesn't rest"
    door.needs("a", False)
    app.wait(lambda: len(door.all("a", "ended")) == 2, "now it does")


def test_no_press_is_lost_to_a_rest(apps):
    """presses come at just the time when it is put to rest"""
    app, door = with_door(apps, TINE_TEST_PLUGINS_REST_MS="300")
    door.begin("a", ECHO)
    for n in range(25):
        time.sleep(random.uniform(0.28, 0.32))
        tries = len(door.all("a", "said"))
        door.say("a", f"press {n}")
        app.wait(lambda: len(door.all("a", "said")) > tries, "the door hears whether it runs")
        if door.all("a", "said")[-1] == "false":
            door.begin("a", ECHO)
            door.say("a", f"press {n}")
        app.wait(lambda: f"press {n}" in door.lines("a"), "it answers")
    rests = len(door.all("a", "ended"))
    print(f"   it rested {rests} times")
    assert door.lines("a") == [f"press {n}" for n in range(25)] and 0 < rests


def test_who_ate_stays_off_and_he_is_told(apps):
    app, door = with_door(apps)
    end_of(app.main, "second")
    app.type("x")
    runs(app, door, "Habit calendar", EATS)
    door.say("Habit calendar", "go")
    app.wait(lambda: door.all("Habit calendar", "ended") == ["Ate"], "it is ended")
    sentence = "Tine ended the plugin “Habit calendar”, as it took too much memory. It stays off until you switch it on again."
    app.wait(lambda: sentence in app.main.text(), "he is told")
    door.begin("Habit calendar", ECHO)
    app.wait(lambda: door.all("Habit calendar", "begun")[-1] == "IsOff", "it stays off")
    door.on_again("Habit calendar")
    door.begin("Habit calendar", ECHO)
    answers(app, door, "Habit calendar")
    app.wait(lambda: "secondx" in app.read(JOURNAL), "what he typed stands")


def test_a_program_that_cannot_be_read(apps):
    app, door = with_door(apps)
    door.begin("broken", "say('x'")
    door.begin("throws", "throw new Error('at once')")
    door.begin("later", "hears(() => { throw new Error('later') });")
    door.say("later", "go")
    app.wait(lambda: door.all("broken", "ended") and door.all("throws", "ended") and door.all("later", "fault"), "the door hears of all three")
    assert door.all("broken", "ended")[0].startswith("NotBegun") and "at once" in door.all("throws", "ended")[0]
    assert "later" in door.all("later", "fault")[0] and not door.all("later", "ended")


def test_the_command_line_begins_none(apps):
    """neither alone nor while `tine serve` holds the graph"""
    door = Door()
    graph = apps.graph({JOURNAL: SECOND})
    cli = Cli(apps.home(), graph)
    cli.env["TINE_TEST_PLUGINS"] = str(door.port)
    try:
        cli.ok("add", "one", "--page", "a")
        cli.serve()
        cli.ok("add", "two", "--page", "a")
        assert not door.comes.is_set()
    finally:
        cli.close()


# ---- the lock

WAYS = (pathlib.Path(__file__).parent / "ways_out.js").read_text()


@pytest.mark.parametrize("lock", ["none", "frame", ""], ids=["no lock", "the frame alone", "locked"])
def test_ways_out(apps, lock):
    """every way out of a worker that we know, each to a server here; without a lock many get there, with it none"""
    came = set()

    class Server(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            came.add(self.path.strip("/"))
            self.send_response(200)
            self.send_header("content-type", "text/javascript")
            self.send_header("access-control-allow-origin", "*")
            self.send_header("content-length", "0")
            self.end_headers()

        do_POST = do_GET

        def log_message(self, *_):
            pass

    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Server)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    packets = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)  # WebRTC asks such a server first
    packets.bind(("127.0.0.1", 0))
    packets.setblocking(False)
    app, door = with_door(apps, **({"TINE_TEST_PLUGINS_LOCK": lock} if lock else {}))
    door.begin("listens", """if (typeof BroadcastChannel === "function") new BroadcastChannel("tine").onmessage = (m) => say("heard " + m.data); say("listens");""")
    app.main.js("window.__heard = 0; new BroadcastChannel('tine').onmessage = () => void window.__heard++; true")
    app.wait(lambda: door.lines("listens"), "another plugin listens")
    door.begin("ways", WAYS.replace("EVIL", str(server.server_address[1])).replace("STUN", str(packets.getsockname()[1])))
    app.wait(lambda: door.lines("ways"), "it has tried all")
    said = json.loads(door.lines("ways")[0])
    server.shutdown()
    try:
        packets.recv(100)
        came.add("rtc")
    except BlockingIOError:
        pass
    print(f"   {lock or 'locked'}: got out {sorted(came) or 'nothing'}; {said}")
    assert door.lines("listens") == ["listens"] and app.main.js("window.__heard") == 0, "nobody hears it past the door"
    if lock == "none":
        assert len(came) >= 8, "without the lock these are ways"
        return
    assert not came
    if not lock:
        allowed = {"wasm", "where", "late"}
        assert not {name for name in said if not name.startswith("no ")} - allowed, said
