"""What the tests of the thread share. Written from spec/ and design/, not from the code.

What the tests assume of the app beyond NEEDS.md, all of it a person could see or do (change it here if the app's way differs):
- `tine <folder>` shows today's journal; `ctrl+n` opens a second window on the same page; a click on a `[[link]]` opens that page;
- the shown blocks are the `.cm-line` elements of the `.cm-content` elements (CodeMirror's own classes), one for each line;
- Shift+Enter adds a line inside a block, Ctrl+Enter turns the task state, Escape then Delete deletes a block, Alt+Shift+Down moves it down.
"""
import collections, datetime, json, os, pathlib, random, re, subprocess, time

import pytest

from app import App

# All of the thread's tests together are to take five minutes on two slots: a wait for something that is not coming
# ends soon. LIMIT holds for every wait of an app started here; a test that needs longer says so.
LIMIT = float(os.environ.get("TEST_LIMIT", 8))
SLOWLY = 20  # s; a file with less than before is believed only after five seconds, at the latest after fifteen (D9)
FULL = bool(os.environ.get("FULL"))  # every variant and seed, for runs that may take long

TINE_BIN = os.environ.get("TINE_BIN", "")
# the program under test is one that people get (bin/release): it has none of the switches of NEEDS.md
RELEASE = bool(os.environ.get("TINE_RELEASE"))
TODAY = datetime.date.today()
JOURNAL = f"journals/{TODAY:%Y_%m_%d}.md"
YESTERDAY = f"journals/{TODAY - datetime.timedelta(days=1):%Y_%m_%d}.md"

# the words of each line; the time spent on a task and the number of its references stand beside them and are none of them
ROWS = """Array.from(document.querySelectorAll('.cm-content .cm-line'), l => [...l.querySelectorAll('.worked, .slot.referred')].reduce((words, time) => words.replace(time.innerText, ''), l.innerText).replace(/[\\n\\u200b\\ufeff]/g, ''))"""
# everything said outside the text: notices are looked for as lines that were not there before
CHROME = """(() => { const skip = [...document.querySelectorAll('.cm-content')].map(e => e.innerText).join('\\n').split('\\n');
  return document.body.innerText.split('\\n').map(s => s.trim()).filter(s => s && !skip.map(t => t.trim()).includes(s)); })()"""


def conf(**env):
    """env: answer_ms="300,50", save_ms=2000, fault="%": a wish with this word in it breaks the core down"""
    names = {"answer_ms": "TINE_TEST_ANSWER_MS", "save_ms": "TINE_TEST_SAVE_MS", "fault": "TINE_TEST_FAULT", "young_ms": "TINE_TEST_YOUNG_MS", "held": "TINE_TEST_HELD"}
    if any(str(v) != "0" for v in env.values()):
        debug_only()
    return {"cmd": [TINE_BIN, "{graph}"], "ready": "document.querySelector('.cm-content')",
            # the screens of the tests have no graphics card, and Mesa's driver without one kills a page now and then (libLLVM, some
            # fifty times in two days): WebKit draws by itself there
            "env": {"TINE_NEXT_INSPECT": "1", "WEBKIT_SKIA_ENABLE_CPU_RENDERING": "1", **{names.get(k, k): str(v) for k, v in env.items()}}}


def debug_only():
    """call before a switch of NEEDS.md is set in another way than through conf"""
    if RELEASE:
        pytest.skip("needs a switch of a debug build")


# ---- the app
def rows(window, but_held=False):
    """the shown lines, without trailing blanks and without empty lines at the end. `but_held`: also without a line that is
    struck out, as its block is gone, and stays only because the cursor is in it (design/16, W5); one without it is a fault"""
    held = "l.classList.contains('Removed') && l.contains(getSelection().anchorNode)" if but_held else "false"
    out = [r.rstrip() for r in window.js(f"(() => {{ const held = l => {held}; return {ROWS.replace(', l =>', ', l => held(l) ? null :')}; }})()") if r is not None]
    while out and not out[-1]:
        out.pop()
    return out


def taken_away(window):
    """of the shown lines those whose block is gone from the page: at most the one with the cursor, which holds it there (W5)"""
    return [r.rstrip() for r in window.js(ROWS.replace(".cm-line'", ".cm-line.Removed'"))]


def expect(app, read, wanted, what, limit=LIMIT):
    """waits until read() == wanted; a failure says what was there at the end"""
    try:
        app.wait(lambda: read() == wanted, what, limit)
    except TimeoutError:
        raise AssertionError(f"{what}: wanted {wanted}, after {limit} s it is {read()}") from None


def own_rows(window, where=""):
    """the rows of the pages themselves, without the references under them. `where`: of one column (`.parked`)"""
    foot = """l => { const over = [...l.closest('.cm-content').querySelectorAll('.title, .references')].filter(e => e.compareDocumentPosition(l) & 4);
        return over.length > 0 && over.at(-1).matches('.references'); }"""
    lines = ROWS.replace("'.cm-content", f"'{where} .cm-content").replace(", l =>", ", l => foot(l) ? null :")
    out = [r.rstrip() for r in window.js(f"(() => {{ const foot = {foot}; return {lines}; }})()") if r is not None]
    while out and not out[-1]:
        out.pop()
    return out


def shows(app, window, wanted, limit=LIMIT):
    expect(app, lambda: own_rows(window), wanted, "the window", limit)


def boot(apps, graph, home=None, ready=True, **env):
    """apps.start, with this module's limit for every wait once the app stands"""
    app = apps.start(conf(**env), graph, home=home, ready=ready)
    app.wait = lambda condition, what="the condition", limit=LIMIT: App.wait(app, condition, what, limit)
    return app


def start(apps, files, **env):
    """an app on a graph whose today's journal is files[JOURNAL] (or `files`, if it is a text), ready and showing it"""
    if isinstance(files, str):
        files = {JOURNAL: files}
    app = boot(apps, apps.graph(files), **env)
    first = outline(files.get(JOURNAL, ""))
    if first:
        # a row without the cursor shows a link without its brackets, a property with one colon, and for a reference the words of its block
        seen = first[0].strip().split("((")[0].replace("[[", "").replace("]]", "").replace(":: ", ": ")
        # the cursor goes to the end of today, so a long one is seen from there: up, as with the wheel
        up = "document.querySelector('.cm-scroller').scrollTop = 0"
        app.wait(lambda: rows(app.main) and (seen in rows(app.main)[0] or app.main.js(up)), "today is shown")
    return app


def second_window(app, like=True):
    w = app.new_window(lambda: app.main.press("ctrl+n"))
    if like:
        app.wait(lambda: rows(w) == rows(app.main), "the second window shows the same page")
    else:
        app.wait(lambda: rows(w), "the second window shows its page")
    return w


def in_text(window, text, **how):
    """clicks at these words where they stand on a page, not in the side bar: there "te" stands in "listed" """
    window.click(".cm-content", text=text, **how)


def end_of(window, text, keys=()):
    """puts the caret at the end of the line of a page that holds `text` (the first such), then presses `keys`"""
    in_text(window, text, at=(1, 0.5))
    window.press("End", *keys)


def notices(window):
    return window.js(CHROME)


# ---- files
def outline(text, hidden=False):
    """the blocks of a Markdown page as lines "  " * depth + words; further lines of a block follow after "\\n".
    Without the lines a user doesn't see (ids, folding, who wrote it, time records) unless `hidden`."""
    out, drawer = [], False
    for line in (text or "").replace("\r\n", "\n").split("\n"):
        stripped = line.lstrip("\t ")
        tabs = len(line) - len(line.lstrip("\t"))
        if not hidden:
            if stripped == ":LOGBOOK:":
                drawer = True
                continue
            if drawer:
                drawer = stripped != ":END:"
                continue
            if re.match(r"(id|collapsed|tine\.author)::|CLOCK:", stripped):
                continue
        if stripped == "-" or stripped.startswith("- "):
            out.append("  " * tabs + stripped[2:].rstrip())
        elif stripped and out:
            out[-1] += "\n" + stripped.rstrip()
        elif stripped:
            out.append(stripped.rstrip())
    while out and not out[-1].strip():
        out.pop()
    return out


def has(app, wanted, name=JOURNAL, limit=LIMIT):
    expect(app, lambda: outline(app.read(name)), wanted, name, limit)


def write(graph, name, text):
    """another program saves a file, as most do: a new file renamed over the old"""
    path = pathlib.Path(graph, name)
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_name(f".{path.name}.other-{random.randrange(10**9)}")
    tmp.write_bytes(text.encode())
    os.replace(tmp, path)


def still(app, name=JOURNAL, seconds=1.8, limit=30):
    """for "nothing more happens": the file has not changed for `seconds` (longer than the pause before a save), and Tine says itself that
    nothing waits for the disk: a word that is not in the file then is lost, however busy the computer is"""
    last, since = app.read(name), time.monotonic()

    def quiet():
        nonlocal last, since
        now = app.read(name)
        if now != last or saving(app.graph):
            last, since = now, time.monotonic()
        return time.monotonic() - since >= seconds and unsaved(app) == 0 and app.read(name) == last

    app.wait(quiet, f"{name} is still", limit)
    return last


# how many calls with something for the core the page has under way; asked for the first time it sends an empty one, behind those of before
CALLS = """(() => { const t = window.__TAURI_INTERNALS__;
  if (!window.__calls) { const real = t.invoke, calls = window.__calls = { open: 0 };
    t.invoke = (what, ...more) => { const p = real(what, ...more); if (what === 'said') { calls.open++; const end = () => calls.open--; p.then(end, end); } return p; };
    t.invoke('said', { messages: [] }); }
  return window.__calls.open; })()"""


def saved(app, name=JOURNAL, limit=30):
    """for "no letter of these went into the file": the page has been given all keys, the core has all that the page said, and nothing of it
    waits for the disk. Answers the file. Without a word about what comes later by itself: for that, `still`"""
    app.main.settle()
    app.wait(lambda: app.main.js(CALLS) == 0, "the core has all that the page said", limit)
    app.wait(lambda: unsaved(app) == 0 and not saving(app.graph), "nothing waits for the disk", limit)
    return app.read(name)


def unsaved(app):
    """so many pages have something that is not in their files yet, as Tine says"""
    return json.loads(Cli(app.home, app.graph).ok("--json", "status"))["unsaved"]


def saving(graph):
    """is a save under way? (a temporary file lies ready)"""
    folder = pathlib.Path(graph, "logseq/.tine-tmp")
    return folder.is_dir() and any(p.is_file() and p.stat().st_size for p in folder.iterdir())


def kept(home):
    """the kept texts of this user: the files in any folder `kept` under the home (design/14, M7)"""
    return [p.read_text(errors="replace") for d in pathlib.Path(home.folder).rglob("kept") if d.is_dir() for p in d.rglob("*") if p.is_file()]


def trash(graph):
    return [p.read_text(errors="replace") for p in pathlib.Path(graph, "logseq/.recycle").glob("*") if p.is_file()]


def pages(graph):
    """{name: text} of the notes"""
    return {str(p.relative_to(graph)): p.read_text(errors="replace")
            for sub in ("pages", "journals") for p in pathlib.Path(graph, sub).glob("*.md") if not p.name.startswith(".")}


# ---- the command line
class Cli:
    """`tine` for one user (the home of an app, or a fresh one) on one graph"""

    def __init__(self, home, graph, **env):
        self.graph, self.env = pathlib.Path(graph), dict(home.env, **{k: str(v) for k, v in env.items()})
        self.served = []

    def start(self, *args):
        return subprocess.Popen([TINE_BIN, "-g", str(self.graph), *args], env=self.env, cwd=self.graph,
                                stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)

    def __call__(self, *args, limit=15):
        """(exit code, standard output, standard error); a command that hangs fails the test"""
        p = self.start(*args)
        try:
            out, err = p.communicate(timeout=limit)
        except subprocess.TimeoutExpired:
            p.kill()
            p.communicate()
            raise AssertionError(f"tine {args} did not answer within {limit} s")
        return p.returncode, out, err

    def ok(self, *args):
        code, out, err = self(*args)
        assert code == 0, f"tine {args}: exit {code}, {err!r}"
        return out

    def serve(self, limit=LIMIT):
        p = subprocess.Popen([TINE_BIN, "serve", str(self.graph)], env=self.env, stdin=subprocess.DEVNULL,
                             stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        self.served.append(p)
        end = time.monotonic() + limit
        while self("status", limit=limit)[1].find("serve") < 0:
            assert time.monotonic() < end and p.poll() is None, "`tine serve` does not come to hold the graph"
            time.sleep(0.05)
        return p

    def close(self):
        for p in self.served:
            p.kill()
            p.wait()


# ---- judging what is left after many hands (used by the random runs and the kills)
def account(typed, others, taken_back, texts, spare=(), perhaps=()):
    """typed: words the user typed; others: words other programs wrote; taken_back: of `others`, those a program removed
    itself; perhaps: words that may stand or not; texts: (the pages' texts, the kept texts and trash). Answers what is wrong:
    lost: nowhere; doubled: twice on the pages, but not as two wordings of one block; mixed: on a page or in a kept text,
    a word nobody wrote (glued, torn or mixed of two)."""
    on_pages, beside = texts
    known = set(typed) | set(others) | set(spare) | set(perhaps)
    blocks = [words_of(b) for t in on_pages for b in outline(t)]
    words = [w for b in blocks for w in b]
    anywhere = set(words) | {w for t in beside for w in words_of(t)}
    lost = sorted(w for w in set(typed) | (set(others) - set(taken_back)) if w not in anywhere)
    twice = sorted(w for w in known - set(spare) if words.count(w) > 1)

    def wordings(w):
        holding = [i for i, b in enumerate(blocks) if w in b]
        return len(holding) == 2 and words.count(w) == 2 and holding[1] - holding[0] == 1 and blocks[holding[0]] != blocks[holding[1]]

    return {"lost": lost, "doubled": [w for w in twice if not wordings(w)],
            "mixed": sorted({w for w in words if w not in known and re.search(r"[qz\d]|[^\x00-\x7f]", w)})}


def letters_lost(typed, others, taken_back, texts):
    """of the same words, what is lost if words may be torn: the letters that stand less often than they were written"""
    written = collections.Counter("".join(typed) + "".join(set(others) - set(taken_back)))
    there = collections.Counter("".join(texts[0]) + "".join(texts[1]))
    return sorted((written - there).elements())


# Same order as sim_signs. Keep wide spaces inside the sample.
_SAMPLES = (pathlib.Path(__file__).resolve().parents[3] / "sim/signs/words.txt").read_text(encoding="utf-8").splitlines()


def words_of(text):
    return re.findall(r"\S+", text, re.ASCII)


def word(prefix, n):
    """The n-th word of a writer, who is q or z: the number tells it from all others, also where two stand side by side.
    Typed by keys each sign comes by a key of its own, also where a person takes the whole from a list of emoji or an input
    method: harder than in life, as others can come between its parts."""
    return f"{prefix}{n}{_SAMPLES[n % len(_SAMPLES)]}"


_OF_ONE_UNIT = [s for s in _SAMPLES if all(ord(c) <= 0xffff for c in s)]
LETTERS = "".join(_OF_ONE_UNIT)  # for who types letters and no words


def word_of_one_step(prefix, n):
    """One Undo takes it whole: 字 is a step by itself, and what stands behind a wide blank another word (T10)."""
    samples = [s for s in _SAMPLES if s not in ("字", "a\u3000b")]
    return f"{prefix}{n}{samples[n % len(samples)]}"
