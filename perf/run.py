#!/usr/bin/env python3
"""Times the real app against the table of spec/20: from a real key or click to the pixels it changes.

  perf/run.py --app perf/apps/tine.json [--graph large|small|both] [--rows key,link,...] [--n 20] [--note TEXT] [--dry]

Run it alone on the machine: bin/build timing -- perf/run.py ... (it needs a built app; see perf/README.md).
One line per row goes to perf/results.jsonl (--dry: only to the screen; an app described outside perf/apps: to scratch/perf/). Status:
  ok         95th of the tries within the budget made tighter for the old laptop
  tight      within the budget of chapter 20 on this machine, but not with the laptop's share taken off
  over       beyond the budget
  not there  the expected result never came: the feature does not exist yet (or is broken: see "why")
  gone       not there now, though an earlier line for the same app and graph has a time
Ends with 1 if a row is over or gone, else 0. Pictures of rows that did not come: scratch/perf/shots/.
"""
import argparse, json, math, os, pathlib, re, shutil, signal, socket, subprocess, sys, tempfile, time, traceback

sys.dont_write_bytecode = True
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
sys.path.append(str(pathlib.Path(__file__).resolve().parent.parent / "tests/app"))
import graph as graphs
import leaves
from inspector import Gone, Inspector
from screen import Screen, now

TREE = pathlib.Path(__file__).resolve().parent.parent
# under bin/build this file runs in a copy; graphs and results belong to the real folder
ROOT = pathlib.Path(subprocess.run(["git", "-C", TREE, "rev-parse", "--path-format=absolute", "--git-common-dir"], capture_output=True, text=True, check=True).stdout.strip()).parent
WORK = ROOT / "scratch/perf"
RESULTS = ROOT / "perf/results.jsonl"
CPU = 2.5  # how much slower the old laptop's single core is than this machine's (README)
FRAME = 17  # ms: waiting for the next picture, which no processor shortens

#      row          budget in chapter 20, ms; ms of it that don't grow on a slower processor; what it is
ROWS = {
    "key": (1000 / 60, 0, "a letter on a long page: the app's own work"),
    "key-seen": (None, 0, "a letter on a long page: from the key to the pixels, waiting for the frame included (no budget)"),
    "hold": (100, 34 + FRAME, "a letter, then Backspace, held 10 s each: longest pause; also what runs on after letting go"),
    "click": (100, FRAME, "click into a block: cursor drawn and a letter arrives there"),
    "enter": (100, FRAME, "Enter at the end of a block on a long page (chapter 20 has no row; as for Tab)"),
    "indent": (100, FRAME, "Tab and Shift+Tab on a long page"),
    "move": (100, FRAME, "Alt+Shift+Down and Up on a long page"),
    "fold": (100, FRAME, "Ctrl+Up and Ctrl+Down on a long page"),
    "undo": (100, FRAME, "Ctrl+Z of an indent on a long page"),
    "task": (100, FRAME, "Ctrl+Enter on a long page"),
    "start": (1500, FRAME, "start: today readable"),
    "start-write": (1500, FRAME, "start: today readable, clicked, and the first letter seen"),
    "early": (500, FRAME, "letters typed from the moment today is readable, for 5 s, while the graph is read: the slowest of each start"),
    "early-hold": (500, FRAME, "the same with one letter held down for 3 s: the longest pause of each start"),
    "start-complete": (10000, FRAME, "start: the app says that search, references and queries are complete"),
    "link": (200, FRAME, "click a link to an ordinary page"),
    "long": (1000, FRAME, "open a page of 2,000 blocks"),
    "beside": (1000, FRAME, "open a page of 2,000 blocks with a small thing beside each, the time spent"),
    "scroll": (None, 0, "the same page scrolls steadily, a tenth of a screen each frame: the main thread per frame, the mean of 14 (no budget)"),
    "end": (200, FRAME, "Ctrl+End on a page of 2,000 blocks"),
    "names": (100, FRAME, "a letter after [[ : matching names"),
    "names-search": (100, FRAME, "a letter of a page name in the search box"),
    "search": (1000, FRAME, "last letter of a word in the search box: the first blocks that hold it"),
    "refs-page": (200, FRAME, "click a link to a much-used page: the page itself"),
    "refs": (500, FRAME, "the same: its first references"),
    "find": (500, FRAME, "Ctrl+F on a page of 4,000 blocks, a word: the matches"),
    "rename": (1000, 400, "rename a page that 200 places link to: new title seen and all files changed"),
    "save": (1000, 600, "from the last letter to the text in the file"),
    "memory": (2048, 2048, "MB of all processes of the app after these rows, as a task manager counts them (each one's own)"),
}
SMALL = {"start": 1000, "start-write": 1000, "memory": 1024}

FIND = """const [text, nth, inside] = arguments, out = [], w = document.createTreeWalker((inside && document.querySelector(inside)) || document.body, NodeFilter.SHOW_TEXT);
for (let n; n = w.nextNode();) { const at = n.data.indexOf(text); if (at < 0) continue;
  const r = document.createRange(); r.setStart(n, at); r.setEnd(n, at + text.length); const b = r.getBoundingClientRect();
  const x = b.x + b.width / 2, y = b.y + b.height / 2; if (!b.width || x < 0 || y < 0 || x >= innerWidth || y >= innerHeight) continue;
  const top = document.elementFromPoint(x, y); if (top && (top.contains(n) || n.parentElement.contains(top))) out.push([b.x, b.y, b.width, b.height]); }
return out[nth] || null"""
METER = """if (window.__keys) return; const R = window.__keys = []; let cur = null;
const channel = new MessageChannel, due = []; channel.port1.onmessage = () => due.shift()(); const post = f => { due.push(f); channel.port2.postMessage(0) };
const eye = new MutationObserver(() => { if (cur) cur.changed = true }); let on = true; window.__keysOff = () => { on = false; eye.disconnect() }; eye.observe(document.documentElement, {subtree: true, childList: true, characterData: true});
addEventListener('input', () => { const r = cur; let k = 4; const f = () => { if (--k) queueMicrotask(f); else if (r && !r.input) r.input = performance.now() }; queueMicrotask(f) }, true);
addEventListener('keydown', () => { if (!on) return; const r = cur = {start: performance.now(), frames: 0};
  const frame = () => { const f = performance.now(); r.frames++; post(() => { const end = performance.now();
    if (r.changed) { r.total = end - r.start; r.own = r.frames === 1 && r.input ? Math.min(r.total, r.input - r.start + end - f) : r.total; R.push(r) } else if (r.frames < 120) requestAnimationFrame(frame) }) };
  requestAnimationFrame(frame) }, true)"""


class NotThere(Exception):
    pass


def tree(pid):
    kids = {}
    for p in pathlib.Path("/proc").iterdir():
        if p.name.isdigit():
            try:
                kids.setdefault(int((p / "stat").read_text().rsplit(")", 1)[1].split()[1]), []).append(int(p.name))
            except OSError:
                pass
    out, todo = [], [pid]
    while todo:
        q = todo.pop()
        out.append(q)
        todo += kids.get(q, [])
    return out


def stop(proc):
    """ends a program and all it started"""
    pids = tree(proc.pid)
    proc.terminate()
    try:
        proc.wait(5)
    except subprocess.TimeoutExpired:
        pass
    for p in pids:
        try:
            os.kill(p, signal.SIGKILL)
        except OSError:
            pass
    proc.wait()


class App:
    """the app on its own screen. driven=True: its page is read through WebKit's remote inspector (where is a text), which never acts"""

    def __init__(self, conf, folder, state, driven=True):
        self.folder, self.driven = folder, driven
        self.cmd = [c.replace("{graph}", str(folder)).replace("{root}", str(ROOT)).replace("{target}", os.environ.get("CARGO_TARGET_DIR", str(ROOT / "target"))) for c in conf["cmd"]]
        state.mkdir(parents=True, exist_ok=True)
        # the app puts sockets there, whose whole path may have 107 bytes: a short folder, not one under `state`
        self.sockets = tempfile.mkdtemp(prefix="tine-perf-")
        self.env = dict(os.environ, HOME=str(state), XDG_DATA_HOME=f"{state}/data", XDG_CONFIG_HOME=f"{state}/config", XDG_CACHE_HOME=f"{state}/cache",
                        XDG_RUNTIME_DIR=self.sockets, LANG="C.UTF-8", LC_ALL="C.UTF-8", NO_AT_BRIDGE="1", **conf.get("env", {}))
        self.log = open(state / "app.log", "ab")
        self.proc = self.inspector = None

    def start(self, screen):
        self.s, self.env["DISPLAY"] = screen, screen.name
        if not self.driven:
            t = now()
            self.proc = subprocess.Popen(self.cmd, env=self.env, stdout=self.log, stderr=self.log, preexec_fn=leaves.with_parent)
            return t
        # now and then the app's inspector never listens (seen on 30 December, about one start in five): start it again
        for attempt in range(4):
            with socket.socket() as free:
                free.bind(("127.0.0.1", 0))
                port = free.getsockname()[1]
            self.proc = subprocess.Popen(self.cmd, env=dict(self.env, TINE_NEXT_INSPECT="1", WEBKIT_INSPECTOR_SERVER=f"127.0.0.1:{port}"), stdout=self.log, stderr=self.log, preexec_fn=leaves.with_parent)
            end, why = now() + 15, "no page"
            while now() < end and self.proc.poll() is None:
                try:
                    self.inspector = self.inspector or Inspector(port, limit=20)
                    if pages := self.inspector.web_pages():
                        self.page = self.inspector.page(pages[0])
                        self.wait_page()
                        break
                except (OSError, Gone, TimeoutError, RuntimeError) as e:  # begin again with a new connection
                    why = repr(e)
                    if self.inspector:
                        self.inspector.close()
                        self.inspector = None
                time.sleep(0.1)
            else:
                print(f"start {attempt + 1}: the app's page cannot be read ({why}, exit {self.proc.poll()})", file=sys.stderr, flush=True)
                stop(self.proc)
                continue
            break
        else:
            raise RuntimeError(f"the app's page cannot be read: see {self.log.name}")
        time.sleep(1)
        # where the page lies on the screen: ask the page where it saw the mouse
        self.js("addEventListener('mousemove', e => window.__mouse = [e.clientX, e.clientY], true)")
        for i in range(50):
            screen.move(600 + i % 2, 450)
            time.sleep(0.1)
            if at := self.js("return window.__mouse"):
                break
        else:
            raise RuntimeError("the page never saw the mouse")
        self.dx, self.dy = 600 + i % 2 - at[0], 450 - at[1]
        return None

    def wait_page(self):
        """until the document is the app's and has loaded"""
        while self.page.evaluate("document.readyState !== 'complete' || location.href === 'about:blank'"):
            time.sleep(0.05)

    def js(self, code, *args):
        return self.page.evaluate(f"(function () {{ {code} }}).apply(null, {json.dumps(args)})")

    def find(self, text, nth=0, inside=None):
        r = self.js(FIND, text, nth, inside)
        return r and (r[0] + self.dx, r[1] + self.dy, r[2], r[3])

    def wait(self, text, limit=8, nth=0, inside=None):
        """where a text stands, once it can be seen"""
        end = now() + limit
        while now() < end:
            if r := self.find(text, nth, inside):
                return r
            time.sleep(0.05)
        raise NotThere(f"no visible text {text!r} within {limit} s")

    def calm(self, quiet=0.4, limit=10):
        """waits until nothing but a cursor has changed on the screen for a while"""
        end, last, since = now() + limit, self.s.grab(), now()
        while now() - since < quiet and now() < end:
            time.sleep(0.02)
            if (g := self.s.grab()) != last:
                if self.s.differs(last, g, (0, 0, self.s.w, self.s.h)):
                    since = now()
                last = g

    def click(self, text, end=False, nth=0):
        x, y, w, h = self.wait(text, nth=nth)
        return self.s.click(x + w - 1 if end else x + w / 2, y + h / 2)

    def today(self):
        """back to today, by Logseq's keys (g j) from outside any block; at the first use the app shows it anyway"""
        if not self.find("perf today first"):
            self.s.key("Escape"), self.s.key("Escape")
            self.s.type("gj")
            self.wait("perf today first")
        self.calm()

    def open(self, name, sign):
        self.today()
        self.click(name)
        r = self.wait(sign)
        self.calm()
        return r

    def file(self, rel):
        return (self.folder / rel).read_text(encoding="utf-8")

    def file_has(self, rel, pattern, limit=5):
        end = now() + limit
        while now() < end:
            if re.search(pattern, self.file(rel), re.M):
                return
            time.sleep(0.02)
        raise NotThere(f"{rel} never held {pattern!r}")

    def stop(self):
        if self.inspector:
            self.inspector.close()
            self.inspector = None
        if self.proc:
            stop(self.proc)
        self.log.close()
        shutil.rmtree(self.sockets, ignore_errors=True)


def timed(app, act, rect, what, quiet=0.5):
    rec = app.s.record(act, quiet=quiet)
    t = app.s.settled(rec, rect() if callable(rect) else rect)
    if t is None:
        raise NotThere(f"nothing changed on the screen: {what}")
    return t * 1000


LONG = "pages/perf long.md"


def row_key(app, n, out):
    app.open("perf long", "perf long first")
    app.click("perf operand", end=True)
    app.calm()
    app.s.key("End")
    app.calm()
    app.js(METER)
    x, y, w, h = app.wait("perf operand")
    seen = []
    for c in ("seedwater" * 40)[:max(100, n * 10)]:
        t0, shots, top = rec = app.s.record(lambda c=c: app.s.key(c), (x, y - 4, 1000, 80), quiet=0.03, limit=1)
        t = app.s.settled(rec, (x, y - 4, 1000, 80))
        if t is not None:
            seen.append(t * 1000)
    keys = app.js("window.__keysOff(); return window.__keys.map(k => k.own)")  # don't measure the meter
    if len(keys) < 0.95 * max(100, n * 10) or not seen:
        raise NotThere(f"{len(keys)} letters drawn in the page, {len(seen)} seen on the screen")
    out("key", keys)
    out("key-seen", seen)


def row_hold(app, n, out):
    app.open("perf long", "perf long first")
    app.click("perf operand", end=True)
    app.calm()
    app.s.key("End")
    app.calm()
    x, y, w, h = app.wait("perf operand")
    rect, gaps, on = (x, y - 4, 1200, 330), [], 0
    where = (0, "")
    for key in ("m", "BackSpace"):
        last = app.s.grab(int(y - 4), 330)
        t0, at, end = app.s.hold(key, 1), [], None
        while end is None or now() - end < 1:
            g, t = app.s.grab(int(y - 4), 330), now()
            if g != last:
                if app.s.differs(last, g, rect, int(y - 4)):
                    at.append(t)
                last = g
            if end is None and t - t0 > 10:
                end = app.s.hold(key, 0)
            time.sleep(0.0005)
        held = [t0 + 0.45] + [t for t in at if t0 + 0.45 < t < end] + [end]
        if len(held) < 100:
            raise NotThere(f"holding {key}: only {len(held) - 2} changes seen in 10 s")
        gaps += [(b - a) * 1000 for a, b in zip(held, held[1:])]
        on = max([on] + [(t - end) * 1000 for t in at if t > end])
        where = max(where, *((b - a, f"{a - t0:.1f} s into {key}") for a, b in zip(held, held[1:])))
    out("hold", [max(max(gaps), on)], why=f"longest {where[1]}, median gap {sorted(gaps)[len(gaps) // 2]:.0f} ms, ran on {on:.0f} ms after letting go")


def row_enter(app, n, out):
    app.open("perf long", "perf long first")
    app.click("perf operand", end=True)
    app.calm()
    app.s.key("End")
    app.calm()
    x, y, w, h = app.wait("perf operand")
    area, v = (0, y - 4, app.s.w, 260), []
    for _ in range(n):
        v.append(timed(app, lambda: app.s.key("Enter"), area, "Enter", 0.2))
        app.s.key("BackSpace")
        app.calm(0.2)
    out("enter", v)


def row_click(app, n, out):
    app.open("perf ordinary", "perf ordinary first")
    app.today()
    v = []
    for i in range(n):
        app.click("perf today second")
        app.calm(0.2)
        r = app.wait("perf scribble")
        t0, shots, top = app.s.record(lambda: app.s.click(r[0] + r[2] - 1, r[1] + r[3] / 2), (r[0], r[1], r[2] + 20, r[3]), quiet=0.25, limit=0.6)
        ch = [t for t, g in shots[1:]]  # here the cursor itself is the result
        if not ch:
            raise NotThere("the click changed nothing")
        app.s.key("End")
        app.s.key("abcdefghij"[i % 10])
        app.wait("perf scribble" + "".join("abcdefghij"[j % 10] for j in range(i + 1)), 2)
        v.append((ch[0] - t0) * 1000)
    out("click", v)


def operation(row, there, back, after, before):
    def run(app, n, out):
        app.open("perf long", "perf long first")
        app.click("perf operand", end=True)
        app.calm()
        x, y, w, h = app.wait("perf above")
        area, v = (0, y - 4, app.s.w, 260), []
        for i in range(max(1, n // 2)):
            v.append(timed(app, lambda: app.s.key(there), area, there, 0.2))
            if i == 0:
                app.file_has(LONG, after)
            if row == "undo":
                app.calm(0.2)
                v[-1] = timed(app, lambda: app.s.key(back), area, back, 0.2)
            else:
                v.append(timed(app, lambda: app.s.key(back), area, back, 0.2))
            if i == 0:
                app.file_has(LONG, before)
        out(row, v)
    return run


ORIGINAL = r"^- perf above\n- perf operand[a-z]*\n(  .*\n)*\t- perf child one"


def row_link(app, n, out, row="link", name="perf ordinary", sign="perf ordinary first", quiet=0.5):
    v = []
    for _ in range(n):
        app.today()
        r = app.wait(name, inside=".column")
        v.append(timed(app, lambda: app.s.click(r[0] + r[2] / 2, r[1] + r[3] / 2), lambda: app.wait(sign), "the click on " + name, quiet))
    out(row, v)


def row_long(app, n, out):
    row_link(app, n, out, "long", "perf long", "perf long first")


def row_beside(app, n, out):
    row_link(app, n, out, "beside", "perf beside", "perf beside first", 1.5)  # nothing is seen for long while it is read


SCROLL = """const box = document.querySelector('.column .cm-scroller'), took = [], step = box.clientHeight / 10; window.__took = null;
const channel = new MessageChannel; let start; channel.port1.onmessage = () => { took.push(performance.now() - start); if (took.length < 150) requestAnimationFrame(frame); else window.__took = took };
const frame = () => { start = performance.now(); box.scrollTop += step; channel.port2.postMessage(0) }; requestAnimationFrame(frame)"""


def row_scroll(app, n, out):
    """from the beginning of a frame's work to the first task behind its picture; each run scrolls 15 screens"""
    v = []
    for _ in range(min(n, 3)):
        app.open("perf beside", "perf beside first")
        app.js(SCROLL)
        end = now() + 30
        while not (took := app.js("return window.__took")):
            if now() > end:
                raise NotThere("it never ended scrolling")
            time.sleep(0.2)
        v += [sum(took[i:i + 14]) / 14 for i in range(10, 150, 14)]  # one frame in some draws all the rows that come; the first ones begin it
        app.today()
    out("scroll", v)


def row_end(app, n, out):
    v = []
    for _ in range(min(n, 20)):
        app.open("perf long", "perf long first")
        app.click("perf operand", end=True)
        app.calm(0.2)
        v.append(timed(app, lambda: app.s.key("ctrl+End"), lambda: app.wait("perf long last", 3), "Ctrl+End"))
        app.today()
    out("end", v)


def row_refs(app, n, out):
    page, refs = [], []
    for _ in range(n):
        app.today()
        r = app.wait("perf popular", inside=".column")
        rec = app.s.record(lambda: app.s.click(r[0] + r[2] / 2, r[1] + r[3] / 2), quiet=1.0)
        page.append(app.s.settled(rec, app.wait("perf popular first")) * 1000)
        try:
            if app.find("perf popular hit"):
                refs.append(app.s.settled(rec, app.wait("perf popular hit")) * 1000)
            else:
                end = now() + 3
                while not (head := app.find("Linked References", inside=".column") or app.find("linked reference", inside=".column")):
                    if now() > end:
                        raise NotThere("no visible text 'Linked References' within 3 s")
                    time.sleep(0.05)
                unfold = app.s.record(lambda: app.s.click(head[0] + head[2] / 2, head[1] + head[3] / 2), quiet=1.0)
                refs.append(app.s.settled(unfold, app.wait("perf popular hit", 3)) * 1000)
        except NotThere as e:
            if not refs:
                out("refs", [], why=str(e))
                refs = None
                break
    out("refs-page", page)
    if refs:
        out("refs", refs)


def row_names(app, n, out):
    v = []
    app.today()
    app.click("perf today second", end=True)
    app.calm()
    app.s.key("End")
    for i in range(n):
        app.s.key("End")  # past brackets that the app may have closed by itself
        app.s.type(" [[Quok")
        app.wait("Quokbar", 3)
        app.calm(0.2)
        v.append(timed(app, lambda: app.s.key("k"), lambda: app.wait("Quokka ledger", 2), "a letter after [[", 0.3))
        app.s.key("Escape")
        for _ in range(8):
            app.s.key("BackSpace")
            time.sleep(0.03)
        app.calm(0.2)
    out("names", v)


def in_search_box(row, before, last, sign):
    def run(app, n, out):
        v = []
        app.today()
        for _ in range(n):
            app.s.key("ctrl+k")
            app.calm(0.2)
            if row == "search":  # the whole word at once: the time runs from its last letter, whichever letter brought the result
                v.append(timed(app, lambda: app.s.type(before + last, 0.02), lambda: app.wait(sign, 6), "no result", 1.2))
            else:
                app.s.type(before)
                app.calm(0.3)
                v.append(timed(app, lambda: app.s.key(last), lambda: app.wait(sign, 6), f"{last!r} in the search box", 0.4))
            app.s.key("Escape")
            app.calm(0.2)
        out(row, v)
    return run


def row_find(app, n, out):
    app.open("perf find", "perf find first")
    v, r = [], app.wait("perf quixotic")
    x = app.js("const r = document.createRange(), w = document.createTreeWalker(document.body, 4); let n; while (n = w.nextNode()) { const i = n.data.indexOf('quixotic');"
               "if (i >= 0) { r.setStart(n, i); r.setEnd(n, i + 8); const b = r.getBoundingClientRect(); return [b.x, b.y, b.width, b.height] } }")
    word = (x[0] + app.dx, x[1] + app.dy, x[2], x[3])
    for _ in range(n):
        app.s.key("ctrl+f")
        app.s.key("ctrl+a")
        app.s.key("BackSpace")  # what was sought last stands there, and is marked
        app.calm(0.2)
        v.append(timed(app, lambda: app.s.type("quixotic", 0.02), word, "the match is not marked", 0.8))
        app.s.key("Escape")
        app.calm(0.2)
    out("find", v)


def row_rename(app, n, out):
    app.open("perf renamed", "perf renamed first")
    old, v = "perf renamed", []
    users = [p for p in (app.folder / "pages").iterdir() if "[[perf renamed]]" in p.read_text(encoding="utf-8")]

    def title(words):  # the style sheet draws it, so it is no text that could be found
        end = now() + 8
        while now() < end:
            if r := app.js("const w = [...document.querySelectorAll('.title .words')].find(e => e.dataset.words === arguments[0]); if (!w) return null; const b = w.getBoundingClientRect(); return [b.x, b.y, b.width, b.height]", words):
                return r[0] + app.dx, r[1] + app.dy, r[2], r[3]
            time.sleep(0.05)
        raise NotThere(f"no title {words!r} within 8 s")

    for i in range(min(n, 6)):
        new = f"perf renamed {i}"
        x, y, w, h = title(old)
        app.s.click(x + w / 2, y + h / 2)
        app.calm(0.2)
        app.s.key("ctrl+a")
        app.s.type(new)
        app.calm(0.2)
        rec = app.s.record(lambda: app.s.key("Enter"), quiet=1.0, limit=8)
        t, end = None, rec[0] + 8
        while now() < end and any(f"[[{new}]]" not in p.read_text(encoding="utf-8") for p in users):
            time.sleep(0.05)
        if any(f"[[{new}]]" not in p.read_text(encoding="utf-8") for p in users):
            raise NotThere(f"not all {len(users)} files name the new page after 8 s")
        last = max(p.stat().st_mtime for p in users) - (time.time() - now())
        v.append(max(app.s.settled(rec, title(new)) or 0, last - rec[0]) * 1000)
        old = new
    out("rename", v)


def row_save(app, n, out):
    app.today()
    app.click("perf today first", end=True)
    app.calm()
    app.s.key("End")
    v, text = [], "perf today first"
    for i in range(n):
        time.sleep(0.7)
        add = f" s{i}"
        t = app.s.type(add)
        text += add
        while text not in app.file(graphs.today_file()):
            if now() - t > 5:
                raise NotThere("the text was not in the file after 5 s")
            time.sleep(0.002)
        v.append((now() - t) * 1000)
    out("save", v)


def row_memory(app, n, out):
    own = shared = 0
    names = []
    for pid in tree(app.proc.pid):
        try:
            if (name := pathlib.Path(f"/proc/{pid}/comm").read_text().strip()).startswith("WebKitWebDriv"):
                continue
            s = dict(re.findall(r"^(\w+):\s+(\d+) kB", pathlib.Path(f"/proc/{pid}/smaps_rollup").read_text(), re.M))
        except OSError:
            continue
        mine = int(s["Private_Clean"]) + int(s["Private_Dirty"])
        own, shared = own + mine / 1024, shared + int(s["Pss"]) / 1024
        names.append(f"{name} {mine // 1024}")
    out("memory", [own], why=f"proportional share {shared:.0f} MB; " + ", ".join(names))


DRIVEN = {
    "key": row_key, "enter": row_enter, "hold": row_hold, "click": row_click,
    "indent": operation("indent", "Tab", "shift+Tab", r"^- perf above\n\t- perf operand", ORIGINAL),
    "move": operation("move", "alt+shift+Down", "alt+shift+Up", r"^- perf below\n- perf operand", ORIGINAL),
    "fold": operation("fold", "ctrl+Up", "ctrl+Down", r"^- perf operand.*\n  collapsed:: true", ORIGINAL),
    "undo": operation("undo", "Tab", "ctrl+z", r"^- perf above\n\t- perf operand", ORIGINAL),
    "task": operation("task", "ctrl+Enter", "ctrl+z", r"^- (TODO|LATER) perf operand", ORIGINAL),
    "link": row_link, "long": row_long, "beside": row_beside, "scroll": row_scroll, "end": row_end, "refs-page": row_refs, "names": row_names,
    "names-search": in_search_box("names-search", "Quok", "k", "Quokka ledger"), "search": in_search_box("search", "zanzibarqu", "e", "hit 00"),
    "find": row_find, "save": row_save, "rename": row_rename, "memory": row_memory,
}
TOGETHER = {"key-seen": "key", "refs": "refs-page"}


INK = bytes(v <= 160 for v in range(256))


def inked(screen, a, b, rect, top):
    """do two grabs that begin at row `top` show the same ink in rect? (WebKit draws the same page with shades that differ by 2 of 255)"""
    x, y, w, h = (int(v) for v in rect)
    other = 0
    for r in range(y - top, y - top + h):
        s = r * screen.stride + x * 4
        p, q = a[s:s + w * 4], b[s:s + w * 4]
        if p != q:
            other += (int.from_bytes(p.translate(INK), "little") ^ int.from_bytes(q.translate(INK), "little")).bit_count()
    return other <= 60


def starts(conf, folder, state, screen, n, rects, out):
    """cold app, warm disk: until today looks as it will look, then a click and a letter.

    The letter is taken away again by the app itself. (A file rewritten from here is another program's change: the app
    then tells of a kept text, and no later start looks like the first.)"""
    read, write = [], []
    first, second, scribble = rects
    area = (first[0], first[1], first[2], scribble[1] + scribble[3] - first[1])
    top, h = int(area[1]), int(area[3]) + 2
    spot = (scribble[0] + scribble[2] + 2, scribble[1], 60, scribble[3])

    def click_and_type():
        base = screen.grab(top, h)
        screen.click(scribble[0] + scribble[2] - 1, scribble[1] + scribble[3] / 2)
        time.sleep(0.005)  # WebKitGTK hands a key to the page before a click made less than about 2 ms earlier
        screen.key("m")
        return base

    def settle(app):
        screen.record(lambda: app.start(screen), quiet=3, limit=30)

    final = None
    # before the tries: one that leaves the cursor where every later start finds it, and one to learn how that looks
    for turn in ("leave", "learn", *range(n)):
        app = App(conf, folder, state, driven=False)
        try:
            if turn == "leave":
                settle(app)
                click_and_type()
                time.sleep(0.3)
                screen.key("BackSpace")
                time.sleep(1.5)
                continue
            if turn == "learn":
                settle(app)
                final = screen.grab(top, h)
                continue
            blank = screen.grab(top, h)
            t0 = app.start(screen)
            while (g := screen.grab(top, h)) == blank or not inked(screen, g, final, area, top):
                if now() - t0 > 20:
                    raise NotThere("today never looked as at the start before")
                time.sleep(0.0005)
            read.append((now() - t0) * 1000)
            base = click_and_type()
            while not screen.differs(screen.grab(top, h), base, spot, top):
                if now() - t0 > 20:
                    raise NotThere("a letter typed as soon as today was readable never appeared")
                time.sleep(0.0005)
            write.append((now() - t0) * 1000)
            screen.key("BackSpace")
            time.sleep(1.5)  # saved
        finally:
            app.stop()
            time.sleep(0.2)
    out("start", read)
    out("start-write", write)


def early(conf, folder, state, screen, n, rects, want, out):
    """cold app, warm disk, and a hand that does not wait until the graph is read: every letter from the first, each timed by
    itself; then, in a start of its own, one letter held down. What was typed is taken away by the app itself, as in `starts`"""
    first, _, scribble = rects
    area = (first[0], first[1], first[2], scribble[1] + scribble[3] - first[1])
    line = (scribble[0], scribble[1], 1000, scribble[3])
    (top, h), (row, high) = (int(area[1]), int(area[3]) + 2), (int(line[1]), int(line[3]) + 2)
    final, worst = None, {"early": [], "early-hold": []}
    notes = {"early": [], "early-hold": []}
    for turn in ("leave", "learn", *[r for _ in range(n) for r in ("early", "early-hold") if r in want]):
        app = App(conf, folder, state, driven=False)
        typed = 0
        try:
            if turn in ("leave", "learn"):
                t0 = app.start(screen)
                # a window that is still empty stands as still as a finished one: first the line has to be written in it
                while len(set(memoryview(screen.grab(row, high)).cast("I"))) < 9:
                    if now() - t0 > 60:
                        raise NotThere("today never appeared")
                    time.sleep(0.1)
                screen.record(lambda: now(), quiet=2, limit=30)
                if turn == "learn":
                    final = screen.grab(top, h)
                else:
                    screen.click(scribble[0] + scribble[2] - 1, scribble[1] + scribble[3] / 2)
                    time.sleep(1)
                continue
            blank = screen.grab(top, h)
            t0 = app.start(screen)
            while (g := screen.grab(top, h)) == blank or not inked(screen, g, final, area, top):
                if now() - t0 > 20:
                    raise NotThere("today never looked as at the start before")
                time.sleep(0.0005)
            ready = now()
            screen.click(scribble[0] + scribble[2] - 1, scribble[1] + scribble[3] / 2)
            time.sleep(0.005)
            waits = []  # (how long, when after the start)
            if turn == "early":
                while now() - ready < 5:
                    before = screen.grab(row, high)
                    at = screen.key("r")
                    typed += 1
                    while not screen.differs(screen.grab(row, high), before, line, row):
                        if now() - at > 10:
                            screen.png(WORK / f"early-never-{os.getpid()}.png")
                            raise NotThere("an early letter never appeared")
                        time.sleep(0.0005)
                    waits.append(((now() - at) * 1000, at - t0))
                    time.sleep(max(0, at + 0.07 - now()))
            else:
                last, seen = screen.grab(row, high), screen.hold("r", 1)
                end = seen + 3
                repeats = seen + 0.45  # the keyboard's own first pause
                while now() < end:
                    g, t = screen.grab(row, high), now()
                    if g != last and screen.differs(last, g, line, row):
                        waits.append(((t - seen) * 1000, seen - t0))
                        last, seen = g, max(t, repeats) if typed == 0 else t
                        typed += 1
                    time.sleep(0.0005)
                screen.hold("r", 0)
                waits.append(((now() - seen) * 1000, seen - t0))
            worst[turn].append(max(waits)[0])
            notes[turn].append(f"{max(waits)[0]:.0f} at {max(waits)[1]:.1f} s")
            print(turn, " ".join(f"{w:.0f}@{t:.2f}" for w, t in waits if w > 60 or t < 1.2), file=sys.stderr, flush=True)
            time.sleep(0.5)
            for _ in range(200):
                if inked(screen, screen.grab(row, high), final[(row - top) * screen.stride:][:high * screen.stride], line, row):
                    break
                before, at = screen.grab(row, high), screen.key("BackSpace")
                while not screen.differs(screen.grab(row, high), before, line, row) and now() - at < 2:
                    time.sleep(0.002)  # one after the other, or they take away more than was typed
            else:
                raise NotThere("what was typed could not be taken away again")
            time.sleep(1.5)  # saved
        finally:
            app.stop()
            time.sleep(0.2)
    for turn, v in worst.items():
        if v:
            out(turn, v, "worst of each start: " + ", ".join(notes[turn][:12]))


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--app", required=True, type=pathlib.Path)
    ap.add_argument("--graph", default="both", choices=["large", "small", "both"])
    ap.add_argument("--rows", default="")
    ap.add_argument("--n", type=int, default=20)
    ap.add_argument("--note", default="")
    ap.add_argument("--dry", action="store_true")
    ap.add_argument("--keep", action="store_true", help="leave the graph and the app's own folder of this run in scratch/perf/")
    a = ap.parse_args()
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))  # so that the `finally`s below are reached
    its = os.environ.get(leaves.SIGN) or leaves.sign()
    conf = json.loads((a.app if a.app.exists() else ROOT / a.app).read_text())
    want = a.rows.split(",") if a.rows else list(ROWS)
    if bad := [r for r in want if r not in ROWS]:
        ap.error(f"no such row: {bad}")
    git = lambda *c: subprocess.run(["git", "-C", str(ROOT), *c], capture_output=True, text=True).stdout.strip()
    results = RESULTS if (ROOT / "perf/apps" / a.app.name).exists() else WORK / f"results-{a.app.stem}.jsonl"
    old = [json.loads(l) for l in results.read_text().splitlines()] if results.exists() else []
    rev, dirty = git("rev-parse", "--short=10", "HEAD"), bool(git("status", "--porcelain"))
    if run := os.environ.get("BUILD_RUN_ID"):  # the build service knows whose copy this is
        note = json.loads((ROOT / "scratch/build/runs" / run.rsplit(":", 1)[1] / "meta.json").read_text())
        rev, dirty = note["rev"][:10], note["dirty"]
    common = {"when": time.strftime("%Y-%m-%dT%H:%M:%S"), "rev": rev, "dirty": dirty, "app": a.app.stem, "note": a.note}
    bad = False
    for size in ["small", "large"] if a.graph == "both" else [a.graph]:
        seen = set()

        def out(row, values, why=""):
            nonlocal bad
            if row not in want or row in seen:
                return
            seen.add(row)
            budget, fixed, _ = ROWS[row]
            budget = SMALL.get(row, budget) if size == "small" else budget
            line = dict(common, graph=size, row=row, n=len(values), load=round(os.getloadavg()[0], 1))
            if values:
                v = sorted(values)
                line |= {"p50": round(v[len(v) // 2], 1), "p95": round(v[math.ceil(0.95 * len(v)) - 1], 1), "max": round(v[-1], 1)}
                if budget is None:
                    line["status"] = "ok"
                else:
                    here = budget if row == "memory" else fixed + (budget - fixed) / CPU
                    line |= {"budget": round(budget, 1), "here": round(here, 1), "status": "ok" if line["p95"] <= here else "tight" if line["p95"] <= budget else "over"}
            else:
                was = [o for o in old if (o["row"], o["graph"], o["app"]) == (row, size, a.app.stem) and "p95" in o]
                line["status"] = "gone" if was else "not there"
            if why:
                line["why"] = why
            bad |= line["status"] in ("over", "gone")
            print(f"{size:5} {row:15} {line['status']:9} " + (f"p50 {line['p50']:>8} p95 {line['p95']:>8} max {line['max']:>8} budget {line.get('budget', '-')} (here {line.get('here', '-')}) n={line['n']}" if values else "") + (f"  {why}" if why else ""), flush=True)
            if not a.dry:
                with open(results, "a") as f:
                    f.write(json.dumps(line, ensure_ascii=False) + "\n")

        original = graphs.make(WORK / f"graph-{size}", 10000 if size == "large" else 500)
        mine = pathlib.Path(tempfile.mkdtemp(prefix=f"run-{size}-", dir=WORK))  # several runs at a time must not meet
        folder, state, screen = mine / "graph", mine / "state", Screen()
        graphs.fresh_copy(original, folder)
        app = App(conf, folder, state)

        def guarded(row, run):
            try:
                run()
            except (NotThere, Gone, TimeoutError, TypeError, RuntimeError) as e:
                shots = WORK / "shots"
                shots.mkdir(exist_ok=True)
                screen.png(shots / f"{a.app.stem}-{size}-{row}.png")
                if not isinstance(e, NotThere):
                    traceback.print_exc()
                for r in [row] + [k for k, v in TOGETHER.items() if v == row]:
                    out(r, [], str(e) or type(e).__name__)

        try:
            t0 = now()
            app.start(screen)
            app.wait("perf today first", 60)

            def complete():  # after the very first opening, which has no budget
                while app.js("return document.documentElement.dataset.ready") != "complete":
                    if now() - t0 > (300 if "start-complete" in want else 10):  # an app without search never says so
                        raise NotThere("<html data-ready> never became complete")
                    time.sleep(0.2)
            guarded("start-complete", complete)
            rects = [app.wait(t) for t in ("perf today first", "perf today second", "perf scribble")]
            if "start-complete" in want and "start-complete" not in seen:
                v = []
                for _ in range(3):
                    app.stop()
                    app = App(conf, folder, state)
                    t0 = now()
                    app.start(screen)
                    complete()
                    v.append((now() - t0) * 1000)
                out("start-complete", v, "up to 2 s too long: read through the inspector every 200 ms")
            if {"start", "start-write"} & set(want):
                app.stop()
                guarded("start", lambda: starts(conf, folder, state, screen, a.n, rects, out))
                app = App(conf, folder, state)
                app.start(screen)
            if {"early", "early-hold"} & set(want):
                app.stop()
                guarded("early", lambda: early(conf, folder, state, screen, a.n, rects, want, out))
                app = App(conf, folder, state)
                app.start(screen)
            for row, run in DRIVEN.items():
                if row in want or any(TOGETHER.get(w) == row for w in want):
                    guarded(row, lambda: run(app, a.n, out))
                    screen.key("Escape")
        finally:
            app.stop()
            screen.close()
            if stayed := leaves.ended(its):
                print(f"still there after the run, ended by force: {stayed}", file=sys.stderr, flush=True)
            if not a.keep:
                shutil.rmtree(mine, ignore_errors=True)
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
