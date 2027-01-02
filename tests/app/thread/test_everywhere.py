"""Every command in every kind of place one can be in (chapter 10; H5): it acts where the cursor or the selected block is,
and changes nothing elsewhere.

The table of the commands is words/en/commands.txt: every command has its sentence there (the types see to it), so a new
command is run here without anybody thinking of it. Each place holds the same four blocks and `bravo` is the one the user
is at; where he can be elsewhere too, the block he left selected there links to a page `Wrong`. After each command:
- no file but that of the place has changed (the favourites' file for the two commands that are about favourites);
- the page `Wrong` is nowhere to be seen;
- a command that changes the text where one is in today's journal changes the text in this place too, and the other way
  round (`OTHERWISE` says where a place is rightly different).
Whatever is amiss is tried once more, with only the others that were, waiting longer, before it is told.
One app serves many commands: it is started anew only when a command has left the window or the files otherwise and Undo
does not give them back.

Slow (some ten minutes for each place; the places run side by side, EVERYWHERE_LANES of them): it runs beside the work
(bin/beside), not in the train. EVERYWHERE=name,name runs only these commands.
"""
import concurrent.futures, json, os, pathlib, re, time

import pytest

from app import Session
from tinekit import *

pytestmark = pytest.mark.needs("window")

WORDS = pathlib.Path(__file__).resolve().parents[3] / "words/en/commands.txt"
COMMANDS = dict(re.findall(r"^command\.(\S+/\S+) = (.+?)\s*$", WORDS.read_text(), re.M))

NOT_RUN = {
    "window/quit": "ends the program",
    "window/new": "a second window: test_windows.py",
    "ui/quick-capture": "a second window: test_capture.py",
    "help/guide": "a second window: test_guide.py",
    "help/features": "a second window: test_guide.py",
}
# the list of all commands leaves these out: they are pressed
FIXED = {"editor/new-block": "Return", "editor/new-line": "shift+Return", "editor/backspace": "BackSpace", "editor/delete": "Delete", "split/choose": "Escape"}
# what only the menu of a thing offers, given that thing, and no list has: test_menus_of_things.py
OF_THINGS = {name for source in (WORDS.parents[2] / "ui/src/shell/commands/things").glob("*.ts") for name in re.findall(r'name: "([^"]+/[^"]+)"', source.read_text())}
# what its own definition leaves out of the list: keys only, and what a menu says about the page or tab it was opened on
UNLISTED = {name for source in (WORDS.parents[2] / "ui/src/shell/commands").glob("*.ts")
            for name in re.findall(r'name: "([^"]+)"[^{}]*?\b(?:unlisted|keyOnly): true', source.read_text())} - set(FIXED) | OF_THINGS
# offered only where it can do something (`now`): not with one tab or one split
SOMETIMES = {name for source in (WORDS.parents[2] / "ui/src/shell/commands").glob("*.ts")
             for name, rest in re.findall(r'^\s*(?:\{ )?name: "([^"]+)"(.*?)(?=^\s*(?:\{ )?name: |\Z)', source.read_text(), re.M | re.S)
             if re.search(r"\bnow: ", rest)}
ALSO_WRITES = {"command/toggle-favorite": "logseq/config.edn", "editor/toggle-favorite-block": "logseq/config.edn",
               "editor/insert-drawing": "assets/drawing.drawio.svg",
               "editor/move-to-page": "pages/Target.md",  # out of the references, to the page they are of
               "go/arrange-today": "pages/With today.md"}  # made the first time (chapter 06)

# the system's own window comes, over ours and maybe late: it is waited for and closed, or the next command finds ours behind it
OPENS_A_WINDOW = {"editor/insert-file"}

# folding the whole page is for the page one sees, also with the cursor in what it embeds
OF_THE_PAGE_SEEN = {name for name in COMMANDS if re.match(r"page/(fold|unfold|show)-", name)}

GROUP = "- alpha\n- bravo word [[Aim]]\n\t- charlie\n- delta\n"
ID = "6a1f3c2e-1111-4222-8333-444455558888"
DECOY = "- decoy [[Wrong]]\n"
HERE_MD = "pages/Here.md"


def decoy_selected(w, column):
    w.click(f"{column} .cm-line", text="decoy", at=(1, 0.5))
    w.press("End", "Escape")


def beside(mods, column):
    def go(app, w):
        w.click(".mark.PageLink", text="Here", mods=mods)
        app.wait(lambda: "alpha" in own_rows(w, column), "the other column has the page")
        decoy_selected(w, ".split:first-of-type")
    return go


def followed(link, row):
    def go(app, w):
        w.click(".mark.PageLink", text=link)
        app.wait(lambda: any(row in r for r in rows(w)), "there")
    return go


def seen(app, w):
    app.wait(lambda: any("alpha" in r for r in rows(w)), "it is shown")


# name: (files, the file of the blocks, the column they stand in, what leads there)
PLACES = {
    "main": ({JOURNAL: GROUP}, JOURNAL, "", seen),
    "split": ({JOURNAL: DECOY + "- to [[Here]]\n", HERE_MD: GROUP}, HERE_MD, ".split:last-of-type", beside(("ctrl", "shift"), ".split:last-of-type")),
    "side bar": ({JOURNAL: DECOY + "- to [[Here]]\n", HERE_MD: GROUP}, HERE_MD, ".parked", beside(("shift",), ".parked")),
    "embed of a block": ({JOURNAL: DECOY + f"- {{{{embed (({ID}))}}}}\n", "pages/Source.md": f"- holder\n  id:: {ID}\n" + "".join("\t" + l for l in GROUP.splitlines(True))},
                         "pages/Source.md", "", seen),
    "embed of a page": ({JOURNAL: DECOY + "- {{embed [[Here]]}}\n", HERE_MD: GROUP}, HERE_MD, "", seen),
    "reference": ({JOURNAL: "- to [[Target]]\n", "pages/Target.md": DECOY, HERE_MD: GROUP.replace("bravo ", "bravo [[Target]] ")},
                  HERE_MD, "", followed("Target", "bravo")),
    "day in the journal": ({JOURNAL: DECOY, YESTERDAY: GROUP}, YESTERDAY, "", seen),
    "Org page": ({JOURNAL: DECOY + "- to [[Here]]\n", "pages/Here.org": "* alpha\n* bravo word [[Aim]]\n** charlie\n* delta\n"},
                 "pages/Here.org", "", followed("Here", "alpha")),
}

# (place, command): why this place is rightly unlike the journal
OTHERWISE = {(place, "editor/link-this-day"): "the block's page is no day of the journal, and Tine says so"
             for place in ("split", "side bar", "embed of a block", "embed of a page", "reference", "Org page")} | {
    ("reference", f"editor/{what}"): "bravo is the root of what a reference shows: not moved, indented, folded or doubled there (design 12, C15)"
    for what in ("indent", "move-block-up", "move-block-down", "collapse-block-children", "duplicate", "duplicate-above")} | {
    ("reference", name): "folding an entry is for looking, no file changes (chapter 04); and the page one sees has nothing to fold"
    for name in ("editor/fold-all-under", "editor/fold-level", *OF_THE_PAGE_SEEN)} | {
    ("reference", "editor/move-to-page"): "it is there for what a reference shows, and nowhere else"}

PATIENCE = 1.8  # seconds: a command is in its file about 0.9 s after its key; under load it can be longer (see `saved`)
VIEW = """JSON.stringify([
  [...document.querySelectorAll('.split')].map(s => [...s.querySelectorAll('[role=tab]')].map(t => t.textContent.trim() + t.ariaSelected)),
  [...document.querySelectorAll('.title')].map(e => e.innerText),
  document.querySelectorAll('.parked').length,
  ['left', 'right'].map(s => !!document.querySelector('.side.' + s)?.checkVisibility()),
  [...document.querySelectorAll('[role=dialog], [role=menu], .picker, .calendar, .settings')].filter(e => e.checkVisibility()).length,
  [...document.querySelectorAll('.cm-content .cm-line')].map(l => l.innerText)])"""
WRONG = """[...document.querySelectorAll('[role=tab], .title')].some(e => e.textContent.trim() === 'Wrong') ||
  [...document.querySelectorAll('.cm-content .cm-line')].some(l => l.innerText.includes('wrong page'))"""


class Place:
    """one app in one kind of place, started anew when asked"""

    def __init__(self, name, mode, patience=PATIENCE):
        self.name, self.mode, self.patience = name, mode, patience
        self.files, self.file, self.column, self.lead = PLACES[name]
        self.session, self.starts = None, 0

    def anew(self):
        try:
            self.begin()
        except (AssertionError, TimeoutError, OSError):  # an app that does not come up under load: once more
            self.begin()

    def begin(self):
        self.close()
        self.starts += 1
        self.session = Session()
        files = {"logseq/config.edn": "{}\n", "pages/Aim.md": "- aim page\n", "pages/Wrong.md": "- wrong page\n", **self.files}
        self.app = start(self.session, files)
        self.w = self.app.main
        self.lead(self.app, self.w)
        self.there()
        self.at_first = self.look()

    def there(self):
        """the cursor in the link at the end of `bravo`, or the block selected"""
        self.w.click(f"{self.column} .cm-line".strip(), text="bravo", at=(1, 0.5))
        self.w.press("End", "Left", "Left", "Left")
        if self.mode == "selected":
            self.w.press("Escape")

    def texts(self):
        return {name: text for name, text in self.app.files().items() if not name.startswith("logseq/") or name == "logseq/config.edn"}

    def look(self):
        return self.w.js(VIEW)

    def now(self):
        """the files, once the keys sent so far have been taken; for what is known to be saved already"""
        self.w.settle()
        return self.texts()

    def saved(self, before, seen, surely):
        """the files after a command: until they differ from `before` and are still, or `patience` has passed without that.
        Longer for a command that `surely` writes, or after which the rows of the same pages read otherwise than `seen`."""
        self.w.settle()
        start = since = time.monotonic()
        last = self.texts()

        def due():
            if surely:
                return True
            was, now = json.loads(seen), json.loads(self.look())
            return was[:3] == now[:3] and was[5] != now[5]

        while time.monotonic() - start < 8:
            if time.monotonic() - since >= 0.4 and (last != before or time.monotonic() - start >= self.patience and not due()):
                break
            time.sleep(0.05)
            if (new := self.texts()) != last:
                last, since = new, time.monotonic()
        return last

    def close(self):
        if self.session:
            self.session.close()
            self.session = None


def run(place, name):
    """does the command; answers what is wrong with how it could be asked for"""
    w, app = place.w, place.app
    if name in FIXED:
        w.press(FIXED[name])
        return None
    words = COMMANDS[name]
    w.press("ctrl+shift+p")
    w.type(words.removesuffix(" …"))
    w.settle()  # the list has been narrowed by every letter
    offered = "[...document.querySelectorAll('.picker [role=option]')].map(o => o.querySelector('span')?.textContent)"
    try:
        app.wait(lambda: words in w.js(offered), "the command is offered", 4)
    except TimeoutError:
        w.press("Escape")
        if name in SOMETIMES:  # where it should be offered and isn't, it does nothing: `unlike` sees that
            return None
        return "it is not in the list of all commands, though its definition says neither `unlisted` nor `keyOnly` (a fixed key: FIXED)"
    w.press(*["Down"] * w.js(offered).index(words))
    app.wait(lambda: w.js("document.querySelector('.picker [aria-selected=true] span')?.textContent") == words, "it is chosen")
    w.press("Return")
    return None


def closes_the_other(place):
    app, ours = place.app, place.w.xid
    others = lambda: [x for x in app.screen.windows() if x != ours]
    app.wait(others, "the window of the system comes")
    for window in others():
        app.screen.close_window(window)
    app.wait(lambda: not others(), "and goes")


def back(place, before):
    """what the command left is put away; False: only a new start will do"""
    w = place.w
    for _ in range(2):
        if place.look() == place.at_first:
            break
        w.press("Escape")
    for _ in range(3):
        if place.texts() == before:
            break
        w.press("ctrl+z")
        try:
            place.app.wait(lambda: place.texts() == before, "Undo has given the files back", 3)
        except TimeoutError:
            pass
    return place.texts() == before and place.look() == place.at_first


def each(place, names):
    """runs the commands; answers {name: what it did to the file of the place, "" for nothing} and {name: what was wrong}"""
    changed, wrong = {}, {}
    start, fresh = time.monotonic(), True
    place.anew()
    for name in names:
        try:
            if not fresh:
                place.there()
            place.app.copy("clipped words")
            before, seen = place.now(), place.look()  # nothing waits: `back` saw to that
            if why := run(place, name):
                wrong[name] = why
                print(f"{place.name}, {place.mode}: {name}: {why}", flush=True)
                continue
            if name in OPENS_A_WINDOW:
                closes_the_other(place)
            after = place.saved(before, seen, name in ALSO_WRITES)
            file = JOURNAL if place.name.startswith("embed") and name in OF_THE_PAGE_SEEN else place.file
            others = sorted(f for f in before.keys() | after.keys() if before.get(f) != after.get(f) and f not in (file, ALSO_WRITES.get(name)))
            if others:
                wrong[name] = f"it changed {', '.join(others)}, not only {file}: {after.get(others[0], b'')[:300]!r}"
            elif place.w.js(WRONG):
                wrong[name] = "it went to what was selected elsewhere: the page Wrong is shown"
            elif place.app.proc.poll() is not None:
                wrong[name] = "the program is gone"
            changed[name] = "" if before.get(file) == after.get(file) else after.get(file, "the file is gone")
            fresh = False
            if name in wrong:
                print(f"{place.name}, {place.mode}: {name}: {wrong[name]}", flush=True)  # -s: seen while it runs
            if name in wrong or not back(place, before):
                place.anew()
                fresh = True
        except (AssertionError, TimeoutError, OSError) as e:
            folder = place.session.evidence(re.sub(r"\W+", "-", f"everywhere-{name}"))
            wrong[name] = f"{type(e).__name__}: {str(e)[:200]} (picture: {folder})"
            print(f"{place.name}, {place.mode}: {name}: {wrong[name]}", flush=True)
            place.anew()
            fresh = True
    print(f"{place.name}, {place.mode}: {len(names)} commands, {sum(map(bool, changed.values()))} changed the text, {len(wrong)} wrong, "
          f"{place.starts} starts of the app, {time.monotonic() - start:.0f} s", flush=True)
    return changed, wrong


chosen_names = [n for n in os.environ.get("EVERYWHERE", "").split(",") if n]
LANES = int(os.environ.get("EVERYWHERE_LANES", "6"))
PART, PARTS = map(int, os.environ.get("EVERYWHERE_PART", "1/1").split("/"))  # "2/2": the second half of the commands
MODES = [(p, "cursor") for p in PLACES] + [(p, "selected") for p in ("main", "split", "side bar")]


def names():
    return [n for n in COMMANDS if n not in NOT_RUN and n not in UNLISTED and (not chosen_names or n in chosen_names)][PART - 1 :: PARTS]


def sweep(name, mode, which, patience=PATIENCE):
    place = Place(name, mode, patience)
    try:
        return each(place, which)
    finally:
        place.close()


@pytest.fixture(scope="module")
def sweeps(request):
    """{(place, mode): the future of its sweep}, for the places this run asks for and the journal they are held against"""
    asked = [(i.callspec.params["name"], i.callspec.params["mode"]) for i in request.session.items if i.module is request.module]
    with concurrent.futures.ThreadPoolExecutor(LANES) as pool:
        yield {key: pool.submit(sweep, *key, names()) for key in dict.fromkeys([("main", mode) for _, mode in asked] + asked)}


def unlike(base, here, place):
    """{command: how it is unlike the journal}, of those that could be run in both"""
    said = {}
    for command, did in here.items():
        if command in base and bool(did) != bool(base[command]) and (place, command) not in OTHERWISE:
            said[command] = f"here it changes the text, in the journal it does not: {did!r}" if did else f"here it changes nothing, in the journal: {base[command]!r}"
    return said


@pytest.mark.parametrize("name, mode", MODES, ids=[f"{p}-{m}".replace(" ", "_") for p, m in MODES])
def test_every_command_acts_where_one_is(sweeps, name, mode):
    assert not (set(NOT_RUN) | set(FIXED) | set(chosen_names)) - set(COMMANDS), "a command that is named here is none"
    base, wrong = sweeps["main", mode].result()
    if not chosen_names:  # a run in which the commands do not come through would be green everywhere
        did = sum(map(bool, base.values()))
        # some 80 of 213, but not as many in each half; with a block selected most commands say that they need the cursor
        assert did > (len(base) // 4 if mode == "cursor" else 15 // PARTS), f"only {did} of {len(base)} commands did anything in the journal"
    changed, wrong = sweeps[name, mode].result() if name != "main" else (base, wrong)
    suspects = list(dict.fromkeys([*wrong, *unlike(base, changed, name)]))
    if suspects:  # once more, each in a row of fewer and waiting longer: a slow save is no fault
        again, wrong = sweep(name, mode, suspects, 5)
        if name != "main":
            wrong = {**wrong, **unlike(sweep("main", mode, suspects, 5)[0], again, name)}
    assert not wrong, f"{len(wrong)} of {len(names())} commands, {name}, {mode}:\n" + "\n".join(f"  {c}: {w}" for c, w in wrong.items())
