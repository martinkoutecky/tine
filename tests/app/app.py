"""Drives a Tauri app on Linux as a person uses it. Knows nothing of the app inside; see README.md."""
import contextlib, functools, json, os, pathlib, shutil, signal, socket, subprocess, sys, tempfile, time

import reaper, wayland
from inspector import Gone, Inspector
from whereabouts import whereabouts
from x11 import DOUBLE_CLICK, Screen

ON_WAYLAND = os.environ.get("APP_SCREEN") == "wayland"  # on Plasma's compositor instead of an X screen: README.md, "On Wayland"

LONGER = 60.0  # seconds more that an app without a window is watched, only to say in its evidence whether one came
WEBKIT = pathlib.Path(__file__).resolve().parent / "webkit"  # which one the app runs with; it alone says so
LIMIT = 20.0  # seconds: the default time limit of every wait; generous, because the machine is shared


def drop_old(base):
    """What failed more than a day ago goes, thirty folders at a time, so that no test waits long for it."""
    old = [d.path for d in os.scandir(base) if d.is_dir(follow_symlinks=False) and d.stat(follow_symlinks=False).st_mtime < time.time() - 86400]
    for path in sorted(old)[:30]:
        shutil.rmtree(path, ignore_errors=True)


def real_root():
    """the project's folder; under bin/build these files run in a copy, and evidence belongs to the real one"""
    here = pathlib.Path(__file__).resolve().parent
    common = subprocess.run(["git", "-C", here, "rev-parse", "--path-format=absolute", "--git-common-dir"], capture_output=True, text=True, check=True)
    return pathlib.Path(common.stdout.strip()).parent


def wait(condition, what="the condition", limit=LIMIT):
    """calls `condition` until it answers something true, and answers that"""
    end, pause = time.monotonic() + limit, 0.002
    while True:
        value = condition()
        if value:
            return value
        if time.monotonic() > end:
            raise TimeoutError(f"{what}: not within {limit} s (last answer: {value!r})")
        time.sleep(pause)
        pause = min(pause * 1.5, 0.05)


@functools.cache
def webkit():
    """(its version in words, what stands before a program so that it runs with it); fetches it if need be"""
    which = subprocess.run([WEBKIT, "which"], stdout=subprocess.PIPE, text=True, check=True).stdout.strip()
    return which, [] if os.environ.get("APP_WEBKIT") == "system" else [str(WEBKIT), "in"]


def _free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def _listens(pid, port):
    """is it this process that listens on the port? (and not another that took it in the same moment)"""
    try:
        with open("/proc/net/tcp") as f:
            inodes = {l.split()[9] for l in f.readlines()[1:] if l.split()[3] == "0A" and int(l.split()[1].split(":")[1], 16) == port}
        return any(os.readlink(f"/proc/{pid}/fd/{fd}") in {f"socket:[{i}]" for i in inodes} for fd in os.listdir(f"/proc/{pid}/fd"))
    except OSError:
        return False


# Looks up an element by CSS selector, or by visible text (`text=...`); answers where its middle (or a given point) is, if a click there reaches it.
_LOCATE = """(function (selector, text, fx, fy, nth) {
  let box, owner;
  if (text === null) {
    owner = document.querySelectorAll(selector)[nth]; if (!owner) return null; box = owner.getBoundingClientRect();
  } else {
    for (const within of document.querySelectorAll(selector || 'body')) {
      const walk = document.createTreeWalker(within, NodeFilter.SHOW_TEXT);
      for (let n; !box && (n = walk.nextNode());) {
        const at = n.data.indexOf(text); if (at < 0) continue;
        const range = document.createRange(); range.setStart(n, at); range.setEnd(n, at + text.length);
        const r = range.getBoundingClientRect(); if (r.width) { box = r; owner = n.parentElement; }
      }
    }
    if (!box) return null;
  }
  if (!box.width || !box.height) return null;
  const x = box.left + fx * (box.width - 1), y = box.top + fy * (box.height - 1);
  const top = document.elementFromPoint(x, y);
  if (!top || !(owner.contains(top) || top.contains(owner) && text !== null)) return null;
  return [x, y, innerWidth, innerHeight];
})"""

# Where the focus is, and where the caret is in it. Offsets are UTF-16 units, as the DOM counts.
_FOCUS = """(function () {
  const e = document.activeElement, s = getSelection();
  const out = {window: document.hasFocus(), tag: e ? e.tagName.toLowerCase() : null, id: e ? e.id : '', classes: e ? [...e.classList] : []};
  if (e && typeof e.selectionStart === 'number') {
    Object.assign(out, {value: e.value, start: e.selectionStart, end: e.selectionEnd, backward: e.selectionDirection === 'backward',
                        selected: e.value.slice(e.selectionStart, e.selectionEnd)});
  } else if (e && e !== document.body && s.anchorNode && e.contains(s.anchorNode) && e.contains(s.focusNode)) {
    const at = (node, offset) => { const r = document.createRange(); r.selectNodeContents(e); r.setEnd(node, offset); return r.toString().length; };
    const a = at(s.anchorNode, s.anchorOffset), f = at(s.focusNode, s.focusOffset);
    Object.assign(out, {value: e.textContent, start: Math.min(a, f), end: Math.max(a, f), backward: f < a, selected: s.toString()});
  }
  return out;
})()"""

# Counters of what the page has been given. The driver needs them because WebKit queues mouse and keys apart, so that
# keys sent after a click can reach the page before it, and a click can overtake keys (seen here, 2.50.6).
_COUNTERS = """(function () {
  if (window.__apptest) return;
  const n = window.__apptest = {mouse: 0, down: 0, keys: 0, frames: 0, rests: 0};
  addEventListener('mousedown', e => { if (e.isTrusted) n.down++; }, {capture: true, passive: true});
  for (const type of ['mousedown', 'mouseup', 'dragend', 'wheel'])
    addEventListener(type, e => { if (e.isTrusted && (type !== 'mousedown' || e.button === 2)) n.mouse++; }, {capture: true, passive: true});
  addEventListener('keyup', e => { if (e.key === 'Pause') requestAnimationFrame(() => setTimeout(() => n.keys++)); }, true);
})()"""


# An error boundary can recover before the next assertion. Remember it even if the
# broken pane was closed. Check the DOM too, in case drawing failed before we attached.
_DRAWING = """
if (!window.__watchDraw) {
  window.__watchDraw = true;
  document.addEventListener("drawing-failed", () => {
    if (!window.__expectDraw) window.__brokenDraw = true;
  });
}
if (window.__brokenDraw || (!window.__expectDraw && document.querySelector(".drawing-failed")))
  throw new Error("Unexpected Draw again");
"""


class Window:
    """one window of an app: its page to read, and hands that first bring the window to the front"""

    def __init__(self, app, xid):
        self.app, self.xid = app, xid
        self._page = None

    @property
    def screen(self):
        return self.app.screen

    @property
    def title(self):
        return self.screen.title(self.xid)

    @property
    def open(self):
        return self.xid in self.screen.windows()

    def activate(self):
        """brings the window to the front, as a click on its title bar would; does nothing if it is there already"""
        if self.screen.active() != self.xid:
            self.app._sync_keys()
            self.screen.activate(self.xid)
            self.app.wait(lambda: self.screen.active() == self.xid, "the window becomes active")
        if self._page:
            self.app.wait(lambda: self.js("document.hasFocus()"), "the page gets the focus")

    @property
    def page(self):
        """The window's web view. Which one belongs to this window is learned once, by giving the window the focus
        and seeing which page says it has it; the focus is then given back."""
        if not self._page:
            before = self.screen.active()
            self.activate()

            def has_focus(key):
                try:
                    page = self.app.inspector.page(key)
                    return page.evaluate("document.hasFocus()") and page
                except Gone:
                    return None  # another window's, which is just closing

            def focused():
                there = self.screen.windows()  # one that was hidden comes back on Wayland as another window, with the same page
                taken = [w._page.key for w in self.app._windows.values() if w._page and w.xid in there]
                with_focus = [p for k in self.app.inspector.web_pages() if k not in taken and (p := has_focus(k))]
                return with_focus[0] if len(with_focus) == 1 else None

            self._page = self.app.wait(focused, "the window's page says it has the focus")
            if before and before != self.xid and before in self.screen.windows():
                self.screen.activate(before)
                self.app.wait(lambda: self.screen.active() == before, "the focus is given back")
        return self._page

    # ---- eyes: none of these changes anything the app can see
    def js(self, expression):
        try:
            return self.page.evaluate(_DRAWING + expression)
        except TimeoutError as e:
            if ended := [line for line in self.app.log().splitlines() if "the process of a page has ended" in line]:
                raise TimeoutError(f"{ended[-1]}; it was loaded again, and whom the test knew is gone ({e})") from None
            raise

    @contextlib.contextmanager
    def expect_drawing_failure(self):
        """For the test that deliberately breaks a drawing, until it has recovered."""
        self.js("window.__expectDraw = true")
        try:
            yield
        finally:
            self.page.evaluate("window.__expectDraw = false")
        self.js("true")

    def text(self, selector="body"):
        """the text as shown (innerText); empty if there is no such element, or none yet"""
        return self.js(f"document.querySelector({json.dumps(selector)})?.innerText ?? ''")

    def value(self, selector):
        """of an input or textarea"""
        return self.js(f"document.querySelector({json.dumps(selector)})?.value ?? null")

    def focus(self):
        """{window, tag, id, classes} and, inside a field, {value, start, end, backward, selected}"""
        return self.js(_FOCUS)

    def locate(self, selector=None, *, text=None, at=(0.5, 0.5), nth=0):
        """the point on the screen, once it can be clicked: the element is there (without `text`: the nth such) and nothing covers it"""
        call = f"{_LOCATE}({json.dumps(selector)}, {json.dumps(text)}, {at[0]}, {at[1]}, {nth})"
        x, y, *_ = self.app.wait(lambda: self.js(call), f"{selector or ''} {text or ''} can be clicked")
        return self.on_screen(x, y)

    def _drawn_at(self, selector=None, **where):
        """the same as `locate`, as the hand sees it: before a frame is drawn an element may stand where nobody ever sees it"""

        def stays():
            at = self.locate(selector, **where)
            before = self._count("frames")
            self.js("requestAnimationFrame(() => setTimeout(() => window.__apptest.frames++))")
            self.app.wait(lambda: self._count("frames") > before, "a frame is drawn")
            return at if at == self.locate(selector, **where) else None

        return self.app.wait(stays, f"{selector or ''} {where.get('text') or ''} stands still")

    def _reaches(self, at):
        """the hand is there. The system's label for what lay under it may stand there now, and goes when the hand comes: nobody
        presses before that"""
        self.screen.move(*at)
        self.app.wait(lambda: self.screen.is_over(*at, self.xid), "the window itself lies under the hand")

    def on_screen(self, x, y):
        """the point on the screen of a point in the page"""
        inner_width, inner_height = self.js("[innerWidth, innerHeight]")
        wx, wy, width, height = self.screen.geometry(self.xid)
        scale = width / inner_width  # page zoom; a menu bar, if any, lies above the page
        return wx + x * scale, wy + height - (inner_height - y) * scale

    # ---- hands: real events through the X server
    def press(self, *combos):
        self.activate()
        for c in combos:
            self.app.press(c)

    def type(self, text):
        self.activate()
        self.app.type(text)

    def _count(self, which):
        self.js(_COUNTERS)
        return self.js(f"window.__apptest.{which}")

    def _given(self, which, count):
        """waits until the page has been given `count` mouse events of a kind, or is gone"""

        def given():
            try:
                return self.js(f"!window.__apptest || window.__apptest.{which} >= {count}")
            except Gone:
                return True

        self.app.wait(given, "the page is given the mouse")

    def click(self, selector=None, *, text=None, at=(0.5, 0.5), nth=0, button=1, count=1, mods=()):
        self.app._sync_keys()
        self.activate()
        x, y = self._drawn_at(selector, text=text, at=at, nth=nth)
        self._reaches((x, y))
        self.app._did("click", selector, text, nth, round(x), round(y), button, count, mods)
        before = self._count("mouse")
        self.screen.click(x, y, button, count, mods, each=lambda n: self._given("mouse", before + n))

    def drag(self, start, end, button=1, steps=12):
        """start, end: selectors, or dicts of locate()'s arguments"""
        self.app._sync_keys()
        self.activate()
        a, b = (self._drawn_at(**t) if isinstance(t, dict) else self._drawn_at(t) for t in (start, end))
        self._reaches(a)
        self.app._did("drag", start, end)
        before, down = self._count("mouse"), self._count("down")
        self.screen.drag(a, b, button, steps, pressed=lambda: self._given("down", down + 1))
        self._given("mouse", before + 1)

    def wheel(self, notches, selector="body"):
        self.app._sync_keys()
        self.activate()
        at = self._drawn_at(selector)
        self._reaches(at)
        before = self._count("mouse")
        self.screen.wheel(*at, notches)
        self._given("mouse", before + 1)
        self._rests()

    def _rests(self):
        """WebKit rolls on for some 0.2 s after the last notch; over when a few pictures in a row have brought no scrolling"""
        before = self._count("rests")
        self.js("""(() => {
          let quiet = 0;
          const moved = () => (quiet = 0);
          addEventListener("scroll", moved, {capture: true, passive: true});
          const look = () => {
            if (++quiet < 8) return requestAnimationFrame(look);
            removeEventListener("scroll", moved, {capture: true});
            window.__apptest.rests++;
          };
          requestAnimationFrame(look);
        })()""")
        self.app.wait(lambda: self._count("rests") > before, "the page has come to rest")

    def paste(self, text=None, html=None, keys="ctrl+v"):
        """another program copies, then the person pastes"""
        self.app.copy(text, html)
        self.press(keys)

    def settle(self):
        """waits until the app has been given all keys sent so far and has drawn once after them. For tests that say
        that something does NOT happen; otherwise wait for what does. Sends one press of the Pause key."""
        self.activate()
        self._barrier()

    def _barrier(self):
        before = self._count("keys")
        self.app._did("press", "Pause (barrier)")
        self.screen.press("Pause")

        def passed():
            try:
                # if the keys before it moved the focus elsewhere (a new window), F24 went there and they are done
                return self.screen.active() != self.xid or self.js(f"!window.__apptest || window.__apptest.keys > {before}")
            except Gone:
                return True

        self.app.wait(passed, "the app reaches the barrier")
        self.app._keys_pending = False

    def close(self):
        """as the close button does; does not wait"""
        self.app._did("close window", self.title)
        self.screen.close_window(self.xid)


class App:
    """One process of the app and what it started, on its own screen. Methods of its first window work on the app too."""

    def __init__(self, session, conf, graph, home, screen, number):
        self.session, self.conf, self.graph, self.home, self.screen = session, conf, pathlib.Path(graph), home, screen
        self.id = f"{session.folder}#{number}"
        self.log_path = session.folder / f"app{number}.log"
        self.actions = []  # what the driver did, for the evidence of a failure
        self.inspector = None
        self.whereabouts = ""  # of its processes, if no window came
        self._windows = {}
        self._keys_pending = False
        port = _free_port()
        self.env = dict(home.env, **screen.env, APPTEST_APP=self.id, WEBKIT_INSPECTOR_SERVER=f"127.0.0.1:{port}", **conf.get("env", {}))
        self.port = port
        command = [str(c).replace("{graph}", str(self.graph)) for c in (*conf.get("before", ()), *webkit()[1], *conf["cmd"])]
        with open(self.log_path, "ab") as log:
            self.proc = subprocess.Popen(command, env=self.env, cwd=home.folder, stdin=subprocess.DEVNULL, stdout=log, stderr=log)

    @property
    def pid(self):
        return self.proc.pid

    def log(self):
        return self.log_path.read_text(errors="replace")

    def wait(self, condition, what="the condition", limit=LIMIT):
        """as wait(), but gives up at once when the app has ended"""

        def alive():
            ended = self.proc.poll() is not None
            try:
                value = condition()
            except (Gone, TimeoutError):
                if not ended and self.proc.poll() is None:
                    raise
                value = None
            if not value and ended:
                raise Gone(f"the app ended (exit {self.proc.returncode}) while waiting for: {what}\n{self.log()[-2000:]}")
            return value

        return wait(alive, what, limit)

    def ready(self):
        """waits for the first windows: shown, one of them focused, its page loaded (and the app's own `ready` expression true)"""
        self._first(lambda: _listens(self.pid, self.port), "the app's inspector listens")
        self.inspector = Inspector(self.port)
        self._first(self.inspector.web_pages, "the app has a web view")
        window = self._first(lambda: self.windows(), "the app has a window")[0]
        window.page  # learns which web view it is
        # (the app's expression may meet a page that is not there yet, so what it throws means "not yet")
        expression = f"(() => {{ try {{ return document.readyState === 'complete' && document.hasFocus() && !!({self.conf.get('ready', 'true')}) }} catch {{ return false }} }})()"
        self.wait(lambda: any(w.js(expression) for w in self.windows()), "the page is ready")
        return self

    def _first(self, condition, what):
        """as wait(); but if it doesn't come, keeps where everything stands then, and whether it comes later"""
        try:
            return self.wait(condition, what, LIMIT)
        except TimeoutError as e:
            begun, self.whereabouts = time.monotonic(), whereabouts(self.processes())
            try:
                self.wait(condition, what, LONGER)
                late = f"it came {time.monotonic() - begun:.1f} s after the limit"
            except (TimeoutError, Gone) as gone:
                late = f"nor within {LONGER} s more: {gone}"
                self.whereabouts += f"\n\n{LONGER} s later:\n{whereabouts(self.processes())}"
            self.whereabouts = f"{what}: {late}\n{self.whereabouts}\n"
            raise TimeoutError(f"{e}; {late}") from None

    # ---- windows
    def windows(self):
        """in the order in which they appeared; the same object for the same window each time"""
        ids = self.screen.windows(self.pid)
        for xid in ids:
            self._windows.setdefault(xid, Window(self, xid))
        return [self._windows[x] for x in ids]

    @property
    def main(self):
        return self.windows()[0]

    def new_window(self, act):
        """does `act` (which makes the app open one window) and answers that window, ready to use"""
        before = {w.xid for w in self.windows()}
        act()
        window = self.wait(lambda: next((w for w in self.windows() if w.xid not in before), None), "a new window appears")
        window.page
        self.wait(lambda: window.js("document.readyState === 'complete'"), "the new page is loaded")
        return window

    def __getattr__(self, name):
        if name in ("js", "text", "value", "focus", "locate", "click", "drag", "wheel", "paste", "settle"):
            return getattr(self.main, name)
        raise AttributeError(name)

    # ---- hands without a window: they go wherever the focus of this screen is
    def _did(self, *what):
        self.actions.append(f"{time.monotonic():.3f} {what}")

    def press(self, *combos):
        for c in combos:
            self._did("press", c)
            self.screen.press(c)
            self._keys_pending = True

    def type(self, text):
        self._did("type", text)
        for c in text:
            if not self.screen.has_key(c):
                self._sync_keys()
                self.screen.frees_keys()
            self.screen.type(c)
            self._keys_pending = True

    def _sync_keys(self):
        """before anything that must not overtake keys already sent: the mouse, another window, a new clipboard"""
        if self._keys_pending:
            active = self.screen.active()
            window = next((w for w in self._windows.values() if w.xid == active and w._page), None)
            if window:
                try:
                    window._barrier()
                except Gone:
                    pass  # the last key has closed it

    def copy(self, text=None, html=None, selection="CLIPBOARD"):
        self._sync_keys()
        self._did("copy", text, html, selection)
        contents = {k: v for k, v in (("text/plain", text), ("text/html", html)) if v is not None}
        self.screen.set_clipboard(contents, selection)

    def clipboard(self, kind="text/plain", selection="CLIPBOARD"):
        return self.screen.get_clipboard(kind, selection)

    def picture(self, path):
        self.screen.picture(path)

    # ---- the graph's files
    def read(self, name):
        """the file's text now, None if there is none"""
        try:
            return (self.graph / name).read_bytes().decode()
        except FileNotFoundError:
            return None

    def files(self):
        """{relative path: bytes} of everything in the graph now. For one moment of all files, do it inside frozen()."""
        out = {}
        for folder, _, names in os.walk(self.graph):
            for n in names:
                p = pathlib.Path(folder, n)
                try:
                    out[str(p.relative_to(self.graph))] = p.read_bytes()
                except FileNotFoundError:
                    pass
        return out

    # ---- life and death
    def processes(self):
        return reaper.marked("APPTEST_APP", self.id)

    def signal(self, sig):
        for pid in self.processes():
            try:
                os.kill(pid, sig)
            except OSError:
                pass

    def frozen(self):
        """`with app.frozen():` stops every process of the app, as a suspended computer would"""
        app = self

        class Frozen:
            def __enter__(self):
                app._did("freeze")
                app.signal(signal.SIGSTOP)
                for pid in app.processes():
                    wait(lambda: _state(pid) in ("T", "Z", None), f"process {pid} stops")

            def __exit__(self, *_):
                app._did("thaw")
                app.signal(signal.SIGCONT)

        return Frozen()

    def kill(self, everything=True):
        """SIGKILL, no warning; when this returns, the processes are gone. everything=False leaves alive what the app
        started apart from the web view's processes (a background service, if it has one)."""
        self._did("kill", everything)

        def victims():
            return [p for p in self.processes() if everything or p == self.pid or _name(p).startswith("WebKit")]

        self.proc.kill()
        self.proc.wait()
        if left := reaper.kill_all(victims):
            raise RuntimeError(f"processes survive SIGKILL: {left}")

    def exit(self, limit=LIMIT):
        """waits for the app to end by itself, answers its exit code"""
        try:
            return self.proc.wait(limit)
        except subprocess.TimeoutExpired:
            raise TimeoutError(f"the app did not end within {limit} s") from None

    def close(self, limit=LIMIT):
        """closes politely: every window as by its close button; answers the exit code"""
        for w in self.windows():
            w.close()
        return self.exit(limit)

    def check_drawings(self):
        if self.inspector and self.proc.poll() is None:
            try:
                for key in self.inspector.web_pages():
                    self.inspector.page(key).evaluate(_DRAWING + "true")
            except (Gone, TimeoutError):
                pass  # closed meanwhile, or made to hang by the test

    # ---- evidence
    def evidence(self, folder):
        folder.mkdir(parents=True, exist_ok=True)
        notes = []

        def attempt(what, do):
            try:
                do()
            except Exception as e:  # evidence is gathered from a broken app: take what there is
                notes.append(f"{what}: {type(e).__name__}: {e}")

        attempt("picture", lambda: self.picture(folder / "screen.png"))
        attempt("log", lambda: shutil.copy(self.log_path, folder / "app.log"))
        attempt("window manager", lambda: shutil.copy(self.screen.wm_log, folder / "wm.log"))  # why a window got the keys or not
        (folder / "actions.txt").write_text("\n".join(self.actions))
        if self.whereabouts:
            (folder / "whereabouts.txt").write_text(self.whereabouts)
        attempt("graph", lambda: shutil.copytree(self.graph, folder / "graph", dirs_exist_ok=True))
        windows = []
        attempt("windows", lambda: windows.extend(self.windows()))
        notes.append(f"exit code: {self.proc.poll()}, active window: {self.screen.active()}")
        for pid in self.processes():  # first of all: who works, who waits and for what
            attempt("process", lambda: notes.append(f"{_name(pid)} {pid}: {_doing(pid)}"))
        # a page that has died is loaded again, and what was clicked and typed meanwhile is gone
        attempt("app.log", lambda: notes.extend(line for line in (folder / "app.log").read_text().splitlines() if "the process of a page" in line))
        pages = []
        if self.inspector:
            self.inspector.limit = 3
            attempt("pages", lambda: pages.extend(self.inspector.page(k) for k in self.inspector.web_pages()))
        notes += [f"window {w.xid}: {w.title!r} at {self.screen.geometry(w.xid)}" for w in windows]
        for n, page in enumerate(pages):
            attempt("page text", lambda: (folder / f"page{n}.txt").write_text(str(page.evaluate("document.body.innerText"))))
            attempt("page html", lambda: (folder / f"page{n}.html").write_text(str(page.evaluate("document.documentElement.outerHTML"))))
            attempt("focus", lambda: notes.append(f"page{n}: {page.evaluate(_FOCUS)}"))
            (folder / f"console{n}.txt").write_text("\n".join(f"{a}: {b}" for a, b in page.console))
        (folder / "notes.txt").write_text("\n".join(notes) + "\n")


def _stat(pid):
    try:
        with open(f"/proc/{pid}/stat") as f:
            return f.read()
    except OSError:
        return None


def _state(pid):
    s = _stat(pid)
    return s and s.rsplit(")", 1)[1].split()[0]


def _doing(pid):
    """its state, the seconds of processor it has had, what it waits for in the kernel; and whether it has crashed and its
    memory is being written out, which looks from outside like a page that stands still"""
    of = _stat(pid).rsplit(")", 1)[1].split()
    doing = f"{of[0]}, {(int(of[11]) + int(of[12])) / os.sysconf('SC_CLK_TCK'):.1f} s, {pathlib.Path(f'/proc/{pid}/wchan').read_text()}"
    if "CoreDumping:\t1" in pathlib.Path(f"/proc/{pid}/status").read_text():
        doing += f", CRASHED: dumping core to {pathlib.Path('/proc/sys/kernel/core_pattern').read_text().strip()!r}"
    return doing


def _name(pid):
    s = _stat(pid)
    return s[s.index("(") + 1:s.rindex(")")] if s else ""


class Home:
    """One user's computer: home folder, XDG folders, runtime folder, session bus. Apps started in the same home
    see each other the way two processes of one person do; apps in different homes do not."""

    told = {}  # to all apps of a folder's tests, in the environment: its conftest.py says so

    def __init__(self, session, number):
        self.folder = session.folder / f"h{number}"
        sub = {k: self.folder / v for k, v in (("XDG_DATA_HOME", "data"), ("XDG_CONFIG_HOME", "config"), ("XDG_CACHE_HOME", "cache"),
                                               ("XDG_STATE_HOME", "state"), ("XDG_RUNTIME_DIR", "run"))}
        for p in (self.folder, *sub.values()):
            p.mkdir(mode=0o700, exist_ok=True)
        (self.folder / "config/gtk-3.0").mkdir(exist_ok=True)
        (self.folder / "config/gtk-3.0/settings.ini").write_text(  # no blinking: two pictures of a resting app are equal
            f"[Settings]\ngtk-cursor-blink=false\ngtk-double-click-time={int(DOUBLE_CLICK * 1000)}\n")
        keep = ("PATH", "LD_LIBRARY_PATH", "FONTCONFIG_FILE")  # the last: fonts for pictures that this computer lacks
        self.env = {k: os.environ[k] for k in keep if k in os.environ}
        self.env.update({k: str(v) for k, v in sub.items()}, HOME=str(self.folder), LANG="C.UTF-8", LC_ALL="C.UTF-8", TMPDIR=str(sub["XDG_RUNTIME_DIR"]),
                        APPTEST_SESSION=str(session.folder), GIT_CEILING_DIRECTORIES=str(session.folder),  # the tests lie in a repository
                        NO_AT_BRIDGE="1", LP_NUM_THREADS="1", GTK_USE_PORTAL="0", **self.told,
                        DBUS_SESSION_BUS_ADDRESS=f"unix:path={self.folder}/run/bus")
        # A bus that starts nothing by itself: with the system's services, a portal would be launched on the first call,
        # wait 25 s for a desktop that is not there, and stay behind.
        (self.folder / "bus.conf").write_text(
            f'<busconfig><type>session</type><listen>unix:path={self.folder}/run/bus</listen><auth>EXTERNAL</auth>'
            '<policy context="default"><allow send_destination="*" eavesdrop="true"/><allow eavesdrop="true"/><allow own="*"/></policy></busconfig>')
        self.bus = subprocess.Popen(["/usr/bin/dbus-daemon", "--nofork", "--print-address=1", f"--config-file={self.folder}/bus.conf"],
                                    env=self.env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        if not self.bus.stdout.readline():
            raise RuntimeError("no session bus")

    def close(self):
        self.bus.kill()
        self.bus.wait()
        self.bus.stdout.close()


MOST = 4  # apps of one run that are open at the same time, in whatever tests and fixtures
_open = []


class Session:
    """What one test uses: any number of apps. close() leaves no process, screen or folder behind, and so does the
    death of the test run itself (a second process watches)."""

    def __init__(self):
        runs = real_root() / "scratch/app-runs"
        runs.mkdir(parents=True, exist_ok=True)
        self.folder = pathlib.Path(tempfile.mkdtemp(prefix="run-", dir=runs))
        # without the mark by which bin/build ends a run, or it would end the watcher and leave what it watches
        env = {k: v for k, v in os.environ.items() if k != "BUILD_RUN_ID"}
        self.reaper = subprocess.Popen([sys.executable, "-I", reaper.__file__, str(self.folder)], env=env, stdin=subprocess.PIPE, start_new_session=True)
        self.apps, self.homes, self.screens = [], [], []

    def graph(self, files=None):
        """a new graph folder with these files: {relative path: text}"""
        folder = pathlib.Path(tempfile.mkdtemp(prefix="graph-", dir=self.folder))
        for name, text in (files or {}).items():
            p = folder / name
            p.parent.mkdir(parents=True, exist_ok=True)
            p.write_bytes(text.encode())
        return folder

    def home(self):
        self.homes.append(Home(self, len(self.homes)))
        return self.homes[-1]

    def start(self, conf, graph=None, home=None, ready=True):
        """conf: {'cmd': [program, ..., '{graph}'], 'ready': JavaScript expression, 'env': {}, 'before': [what
        is started first, and then becomes the program], 'screen': what its screen is made with}. Each app has its own
        screen; give `home` to share one (two processes of one user). ready=False: do not wait for a window."""
        _open[:] = [a for a in _open if a.proc.poll() is None]
        if len(_open) >= MOST:
            raise RuntimeError(f"{len(_open)} apps of this run are open, and it may have {MOST}: each takes some 110 threads of those that all runs share. Close one that is no longer needed: app.close() or app.kill()")
        home = home or self.home()
        number = len(self.apps)
        (folder := self.folder / f"screen{number}").mkdir()
        screen = (wayland.Screen if ON_WAYLAND else Screen)(str(folder), dict(home.env), **conf.get("screen", {}))
        self.screens.append(screen)
        app = App(self, conf, graph or self.graph(), home, screen, number)
        self.apps.append(app)
        _open.append(app)
        return app.ready() if ready else app

    def evidence(self, name):
        """saves what can be seen of every app; answers the folder"""
        base = real_root() / "scratch/app-failures"
        base.mkdir(parents=True, exist_ok=True)
        drop_old(base)
        folder = pathlib.Path(tempfile.mkdtemp(prefix=f"{name}-{time.strftime('%m%d-%H%M%S')}-", dir=base))
        for n, app in enumerate(self.apps):
            app.evidence(folder / f"app{n}")
        return folder

    def close(self):
        errors = []
        inspectors = [a.inspector for a in self.apps if a.inspector]
        for close in [a.check_drawings for a in self.apps] + [i.close for i in inspectors] + [a.kill for a in self.apps] + [t.close for t in self.screens + self.homes]:
            try:
                close()
            except Exception as e:  # go on: the rest must be closed too
                errors.append(e)
        self.reaper.stdin.close()  # the watcher kills what is left and removes the folder
        self.reaper.wait(60)
        if errors:
            raise errors[0]
