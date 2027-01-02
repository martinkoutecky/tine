"""A window that has lived shows the same as one just opened, and an act changes only what it has to do with.

Somebody's day by chance, by seed: he writes, folds, moves, renames, deletes; tabs, a split, the side bars, lists, menus, settings;
another window and another program write meanwhile. Every few acts a second window is loaded anew with the arrangement of the
first, and what both show is compared line by line (lived.py says what a window may have for itself); so are the menus one gets
in both by the same press. Between them come things that don't concern the window (`ASIDE`): after these nothing in it
may be another, or stand elsewhere, and nothing may have scrolled meanwhile.

    SEEDS=0:50 STEPS=60 tests/app/thread/run tests/app/thread/test_lived.py        a red one names its seed and its acts
    SEEDS=17 ONLY=3,9,12 ...                                                       of that day only these acts
    SHORTEN=1 ...                                                                  it looks for a shorter day that is red, too
"""
import contextlib, json, os, random, time

import pytest

from app import Gone, Session
from lived import *

pytestmark = pytest.mark.needs("window")

FIRST, _, LAST = os.environ.get("SEEDS", "6").partition(":")  # on day 6 each of three faults that were put in was found
SEEDS = range(int(FIRST), int(LAST or int(FIRST) + 1))
STEPS = int(os.environ.get("STEPS", 5))
SIZE = 1260, 860  # of the windows; beside them there is room for the mouse
EVERY = 5  # so many acts between two comparisons, about
ONLY = os.environ.get("ONLY")

ID = "6a1f3c2e-1111-4222-8333-444455558888"
OLD = f"journals/{TODAY - datetime.timedelta(days=3):%Y_%m_%d}.md"
FAR = "pages/Far.md"  # nothing leads there, and nothing asks for it
FILES = {
    "logseq/config.edn": '{:file/name-format :triple-lowbar :favorites ["Garden" "Shed/Tools"]}\n',
    JOURNAL: "- morning [[Garden]]\n\t- TODO water #Soil\n\t- see [[Nowhere]]\n- {{query (task TODO)}}\n- noon ((" + ID + "))\n",
    YESTERDAY: "- TODO mend the net [[Ferry]]\n- quiet\n",
    OLD: "- long ago in [[Garden]]\n",
    "pages/Garden.md": "icon:: 🌱\n\n- beds [[Soil]]\n\t- north\n\t\t- shade\n\t- south -> sun\n- **paths** and `code`\n",
    "pages/Soil.md": "- dry year\n\t- the [[Garden]] suffers\n\t\t- below it\n- #Garden again\n",
    "pages/Ferry.md": f"- ferry times\n  id:: {ID}\n\t- eight\n\t- ten\n- DOING wait for it\n",
    "pages/Shed___Tools.md": "tags:: Garden\n\n- spade\n- rake\n",
    "pages/Shed.md": "- {{embed [[Ferry]]}}\n- | a | b |\n  | 1 | 2 |\n",
    "pages/Long.md": "".join(f"- line {n} of a longer page\n" for n in range(45)),  # it scrolls, and is short enough to be drawn whole
    FAR: "- far 0\n",
}
NAMES = ["Garden", "Soil", "Ferry", "Shed/Tools", "Shed/Tools", "Shed", "Long", "Long"]


def layers(w):
    return w.js("document.querySelectorAll('.layer, .completing, .find-bar').length")


class Skip(Exception):
    """there is nothing here to do that with"""


class Day:
    def __init__(self, apps, seed):
        self.seed, self.words, self.fars, self.late = seed, 0, 0, 0
        self.app = start(apps, FILES)
        self.w = self.app.main
        self.fresh = second_window(self.app)
        for w in (self.fresh, self.w):
            self.app.screen.place(w.xid, 0, 0, *SIZE)
        self.w.activate()
        self.w.click(".side.left .place", text="Shed/Tools")  # so that a name of parts is among the recent ones
        self.app.wait(lambda: any("spade" in r for r in rows(self.w)), "the page is there")
        open_anew(self.app, self.w, by_chance(random.Random(seed), sorted(set(NAMES)), "Long"))
        self.w.activate()
        self.did = []

    # --- what the hands need
    def there(self, selector, w=None):
        """of the elements that fit, those that a click in the middle would reach, by their numbers"""
        return (w or self.w).js("""((s) => [...document.querySelectorAll(s)].map((e, n) => { const b = e.getBoundingClientRect();
            const x = b.left + 0.5 * (b.width - 1), y = b.top + 0.5 * (b.height - 1), t = b.width && y < innerHeight - 3 && document.elementFromPoint(x, y); return t && e.contains(t) ? n : -1; }).filter((n) => n >= 0))(%s)""" % json.dumps(selector))

    def click(self, c, selector, **how):
        found = self.there(selector)
        if not found:
            raise Skip
        n = c.choice(found)
        self.w.click(selector, nth=n, **how)
        return n

    def word(self):
        self.words += 1
        return word("q", self.words)

    def clear(self, text=True):
        """whatever has opened goes, as one leaves it; `text`: the cursor, too"""
        for _ in range(5):
            self.w.settle()
            if not layers(self.w) and not (text and self.w.js(IN_TEXT)):
                return
            if layers(self.w) or self.w.js("document.activeElement.closest('.focus-cursor, .focus-blocks') !== null"):
                self.w.press("Escape")
            else:
                self.w.js(LEAVES)
        raise AssertionError(f"Escape five times leaves a small window or the text: {self.w.focus()}")

    def into_a_row(self, c):
        """answers whether it is a row of the page itself"""
        self.click(c, ".cm-line.row")
        self.w.press("End")
        # asked now: references that come just before the click move the numbers of the rows
        at = self.w.js("[...document.querySelectorAll('.cm-line.row')].findIndex((l) => l.contains(getSelection().anchorNode))")
        return at in self.w.js(OF_PAGES)

    # --- comparing
    def rest(self):
        """the mouse points at nothing, and the last arrangement is kept: 0.8 s after the last change (`PAUSE` in frame.ts and in arrangement.rs)"""
        self.app.screen.move(SIZE[0] + 5, SIZE[1] + 20)
        self.w.settle()
        time.sleep(0.9)

    def same(self, limit=6):
        self.clear()
        if self.w.js(IS_GONE):
            raise Skip
        end = max(time.monotonic() + limit, self.late)
        while True:
            self.rest()
            open_anew(self.app, self.fresh, arrangement(self.app))
            again = time.monotonic() + 2.5
            while differs := unlike(*both_seen(self.w, self.fresh)):
                if self.fresh.js(IN_TEXT):
                    self.fresh.js(LEAVES)
                if time.monotonic() > again:
                    break
                time.sleep(0.05)
            differs = differs or self.elsewhere()
            if not differs or time.monotonic() > end:
                break
        assert not differs, "a window that has lived shows something else than one just opened:\n" + "\n".join(differs)

    def elsewhere(self):
        """a page that is opened again stands where it stood (H5)"""
        a, b = self.w.js(TOPS), self.fresh.js(TOPS)
        far = [f"{x[0]}: scrolled to {x[1]}, just opened to {y[1]}" for x, y in zip(a, b) if x[0] != "Journals" and abs(x[1] - y[1]) > 3]
        return far and [*far, f"all: {a}, just opened: {b}, kept: " + json.dumps([s["tabs"][s["front"]]["visits"][-1] for s in arrangement(self.app)["splits"]])]

    def menus(self, c):
        """the same press opens the same menu in both"""
        self.same_menu(c, c.choice([".side.left .place", ".split .tab", ".parked > header", ".cm-line.row", ".title .words", ".group .page"]))

    def menu_of_its_own(self, c):
        """what the menu of a column offers is about that column: it is the same when all others show another page"""
        all_of_it = arrangement(self.app)
        parked = [n for n, _ in enumerate(all_of_it["parked"]) if self.there(f".parked:nth-of-type({n + 1}) > header")]
        mine = c.choice([("splits", n) for n in range(len(all_of_it["splits"]))] + 3 * [("parked", n) for n in parked])
        for n, split in enumerate(all_of_it["splits"]):
            if mine != ("splits", n):
                tab = split["tabs"][split["front"]]
                tab["visits"][tab["at"]] = visit({"Page": c.choice(["Garden", "Far"])})
        for n, one in enumerate(all_of_it["parked"]):
            if mine != ("parked", n):
                one["folded"] = True
        open_anew(self.app, self.fresh, all_of_it)
        kind, n = mine
        self.same_menu(c, f".parked:nth-of-type({n + 1}) > header" if kind == "parked" else f".split:nth-of-type({n + 1}) .tab.front")

    def same_menu(self, c, selector):
        both = sorted(set(self.there(selector)) & set(self.there(selector, self.fresh)))  # notices may cover some in one
        if not both:
            return
        n, opened = c.choice(both), []
        entries = """[...document.querySelectorAll('.layer.menu [role^=menuitem]')].map((e) => e.innerText.replace(/\\s+/g, ' ') + (e.ariaChecked ?? ''))"""
        for w in (self.w, self.fresh):
            w.click(selector, nth=n, button=3)
            w.settle()
            if opened and opened[0] != w.js(entries):
                time.sleep(1)  # it may only be late
            opened.append(w.js(entries))
            assert opened[0] == opened[-1], f"the menu of {selector}, the {n}th, lived and just opened:\n{opened[0]}\n{opened[1]}"
            w.press("Escape")
            w.settle()
        self.w.activate()

    def aside(self, c):
        """something that has nothing to do with what this window shows: all in it stays as and where it was"""
        if any(r.startswith("far ") for r in rows(self.w)) or time.monotonic() < self.late:
            raise Skip
        if self.w.js("document.querySelector('.all-pages') !== null"):  # also one whose middle is scrolled out of sight
            raise Skip  # it says when each page was changed, the newest first: what is written anywhere concerns it
        self.clear(text=False)  # with the cursor above what one sees, a view that is drawn anew may go back to it
        if self.there(".split:first-of-type .column"):
            self.w.wheel(2, ".split .column")
        self.rest()
        open_anew(self.app, self.fresh, AT_FAR)
        self.app.wait(lambda: any(r.startswith("far") for r in rows(self.fresh)), "the other window is far away")
        self.w.settle()
        self.w.js(SCROLLS)
        before, picture, passing = self.still_seen(), self.picture(), self.w.js(PASSING)
        for what in ASIDE:
            what(self, c)
        self.fars += 1
        write(self.app.graph, FAR, f"- far {self.fars}\n")
        self.app.wait(lambda: rows(self.fresh)[:1] == [f"far {self.fars}"], "the other window has heard of it")
        self.w.settle()
        now = self.still_seen()
        said = f"after {', '.join(what.__name__ for what in ASIDE)}, none of which concerns it, the window "
        assert not (d := unlike(before, now, ("before", "after"))), said + "shows something else:\n" + "\n".join(d)
        moved = [(l, a, b) for (l, a), (_, b) in zip(before, now) if a != b]
        assert not moved, said + "has it elsewhere (left, top, width, height):\n" + "\n".join(f"{l.strip()}: {a} -> {b}" for l, a, b in moved[:8])
        assert not (s := self.w.js("window.__scrolled")), said + f"has scrolled: {s}"
        assert not (at := painted_anew(picture, self.picture(), SIZE[0], passing + self.w.js(PASSING))), said + f"looks otherwise, though its elements are the same: in it from {at[:2]} to {at[2:]}, at {self.at(at)}"

    def still_seen(self):
        last = None
        while last != (last := seen(self.w)):
            time.sleep(0.1)
        return last

    def at(self, box):
        return self.w.js("((e) => `${e?.tagName}.${e?.className}: ${e?.innerText?.slice(0, 60)}`)(document.elementFromPoint(%s, %s))" % ((box[0] + box[2]) / 2, (box[1] + box[3]) / 2))

    def picture(self):
        self.w.activate()
        self.w.settle()
        x, y, _, _ = self.app.screen.geometry(self.w.xid)
        return self.app.screen.bytes(x, y, *SIZE)

    # --- the day
    def live(self, steps):
        for n in steps:
            c = random.Random(f"{self.seed}/{n}")
            begun = time.monotonic()
            try:
                if n % EVERY == EVERY - 1:
                    self.did.append(f"{n} compared")
                    self.same()
                    c.choice([self.menus, self.menu_of_its_own])(c)
                elif n % EVERY == EVERY - 3:
                    self.did.append(f"{n} aside")
                    self.aside(c)
                else:
                    act = c.choices(list(ACTS), list(ACTS.values()))[0]
                    self.did.append(f"{n} {act.__name__}")
                    act(self, c)
                    self.w.settle()
            except Skip:
                self.did[-1] += " (nothing there)"
            if os.environ.get("TIMES"):
                print(f"{time.monotonic() - begun:.1f} s: {self.did[-1]}", flush=True)
        if n % EVERY != EVERY - 1:
            self.did.append("compared")
            with contextlib.suppress(Skip):
                self.same()


# --- what he does, and how often

def writes(d, c):
    d.into_a_row(c)
    d.w.type(" " + d.word())


def writes_a_block(d, c):
    own = d.into_a_row(c)
    d.w.press("Return")
    d.w.type(c.choice(["{}", "[[%s]] {}" % c.choice(NAMES), "#Garden {}", "**{}** -> x", "TODO {}", "`{}`", "[[Un{}]]", "{{{{embed [[Soil]]}}}}", "{{{{query [[Soil]]}}}}", "((%s)) {}" % ID]).format(d.word()))
    if c.random() < 0.3 and own:  # in references what comes deeper than they open is folded for who comes later
        d.w.press("Tab")


def keys(d, c):
    """a key for the block one is in"""
    deeper = ["ctrl+Up", "ctrl+Up", "ctrl+Down", "Tab"] if d.into_a_row(c) else []
    d.w.press(c.choice(["ctrl+Return", "ctrl+Return", "shift+Tab", "alt+shift+Down", "alt+shift+Up", "ctrl+d", "ctrl+period", "ctrl+shift+f", *deeper]))


def deletes_a_block(d, c):
    d.into_a_row(c)
    d.w.press("Escape", "Delete")


def takes_back(d, c):
    d.w.press(*["ctrl+z"] * c.choice([1, 1, 2]), *["ctrl+shift+z"] * c.choice([0, 1]))


def leaves_the_text(d, c):
    d.w.press("Escape")


def follows(d, c):
    d.click(c, c.choice([".mark.PageLink, .mark.Tag", ".side.left .place", ".group .page"]), mods=c.choice([(), (), ("shift",), ("ctrl",), ("ctrl", "shift")]))


def goes_by_name(d, c):
    d.clear(text=False)  # the settings may be open, and this key is not for them
    d.w.press("ctrl+k")
    d.w.type(c.choice(NAMES))
    d.app.wait(lambda: d.w.js("!!document.querySelector('.picker [aria-selected=true]')"), "the page is found")
    d.w.press("Return")


def goes(d, c):
    """letters mean this only where one does not write"""
    d.w.press("alt+" + c.choice(["Left", "Left", "Right"]))


def by_letters(d, c):
    d.w.press("Escape")
    d.w.type(c.choice(["ga", "gj", "gp", "tr", "tr", "tl", "td", "to"]))


def tabs_and_splits(d, c):
    d.w.press(c.choice(["ctrl+t", "ctrl+w", "ctrl+Next", "ctrl+shift+Next", "ctrl+shift+t", "F6", "F6"]))


def arranges(d, c):
    """splits: one more, one less, their sizes, one alone, by key from Escape on or with a tab in the hand; no more than can be pressed"""
    count = d.w.js("document.querySelectorAll('.split').length")
    more = [("ctrl+backslash",), ("ctrl+shift+backslash",), "drags", (*CHOOSES, "Down", "Return")] if count < 4 else []
    how = c.choice([*more, (*CHOOSES, "Delete"), (*CHOOSES, "space"), (*CHOOSES, "space"), (*CHOOSES, "Left", "shift+Return"), (*CHOOSES, "Up", "shift+Up", "Escape"),
                    (*CHOOSES, "Right", "shift+Left", "Escape"), ("shift+F6",), "narrows"])
    d.did[-1] += f": {how}"
    if how == "narrows":
        d.app.screen.place(d.w.xid, 0, 0, 520, SIZE[1])
        d.app.wait(lambda: d.w.js("innerWidth") < 600, "narrow")
        d.w.press(*c.choice([(), ("F6",)]))
        d.w.settle()
        d.app.screen.place(d.w.xid, 0, 0, *SIZE)
        d.app.wait(lambda: d.w.js("innerWidth") > 1000, "and wide again")
    elif how == "drags":
        tabs, splits = d.there(".tabs .tab"), d.there(".split")
        if not tabs or not splits:
            raise Skip
        d.w.drag({"selector": ".tabs .tab", "nth": c.choice(tabs)}, {"selector": ".split", "nth": c.choice(splits), "at": c.choice([(0.1, 0.5), (0.9, 0.5), (0.5, 0.9), (0.5, 0.5)])})
    else:
        if how[:3] == CHOOSES:
            d.clear()
            how = how[2:]  # there is no cursor: one Escape leads there
        d.w.press(*how)


CHOOSES = ("Escape", "Escape", "Escape")


def presses(d, c):
    """something that folds, sorts or opens; not the list of places that only say the name: a window just opened has it shut (`LeftOpen`)"""
    d.click(c, c.choice([".references:not(.unlinked) .list-name", ".group .fold:not(.answer *)", ".query .fold", ".side.left :is(.side-head, .favourites-head)", ".parked > header > *", ".all-pages .choices button",
                         ".all-pages header > button", ".all-pages .twist:not([disabled])", ".tab-column .tab > [role=tab]", ".tabs .tab > [role=tab]", ".way button"][:-1]))


def filters_all_pages(d, c):
    d.click(c, ".all-pages header input")
    d.w.press("ctrl+a")
    d.w.type(c.choice(["s", "far", "gar"]))


def from_a_menu(d, c):
    """what a menu offers, but for what leads out of the window, or asks"""
    d.click(c, c.choice([".side.left .place", ".split .tab", ".parked > header", ".title .words"]), button=3)
    d.w.settle()
    entries = d.w.js("[...document.querySelectorAll('.layer.menu [role^=menuitem]')].map((e) => e.innerText)")
    fine = [n for n, e in enumerate(entries) if "…" not in e and not e.startswith(("Copy", "Show in folder", "Open with default"))]
    if not fine:
        raise Skip
    n = c.choice(fine)
    d.did[-1] += f": {entries[n]!r}"
    d.w.click(".layer.menu [role^=menuitem]", nth=n)


def renames(d, c):
    titles = d.w.js("[...document.querySelectorAll('.title .words')].map((e) => e.dataset.words)")
    by_hand = [n for n in d.there(".title .words") if titles[n] in NAMES]
    if not by_hand:
        raise Skip
    d.w.click(".title .words", nth=c.choice(by_hand), at=(0.2, 0.5))
    d.app.wait(lambda: d.w.js("document.activeElement.matches('.written-line')"), "the title is written in")
    d.w.press("End")
    d.w.type(f" {d.word()}")
    d.w.press("Return")


def deletes_a_page(d, c):
    page = c.choice(["Soil", "Ferry", "Shed"])
    (d.app.graph / f"pages/{page}.md").unlink(missing_ok=True)
    d.late = time.monotonic() + SLOWLY  # until then it may be believed at any moment (D9)


def sets(d, c):
    """a setting of this device or of the graph, through the settings"""
    d.w.press("ctrl+comma")
    d.app.wait(lambda: d.there(".settings .choices button, .settings [role=switch]"), "the settings")
    d.w.settle()
    one = ".settings .choices button, .settings [role=switch]"
    n = d.click(c, one)
    d.did[-1] += f": {d.w.js(f'[...document.querySelectorAll({one!r})][{n}]?.innerText')!r}"


def scrolls(d, c):
    if not d.there(".split:first-of-type .column"):
        raise Skip
    d.w.wheel(c.choice([-3, 2, 5]), ".split .column")


def program(d, c):
    """another program writes a page that may be shown"""
    name = c.choice([JOURNAL, YESTERDAY, "pages/Garden.md", "pages/Soil.md", "pages/Ferry.md", "pages/New.md"])
    text = d.app.read(name) or ""
    lines = text.splitlines(True)
    if c.random() < 0.3 and len(lines) > 3:
        lines.pop()
        d.late = time.monotonic() + SLOWLY  # as below
    lines.append(c.choice(["- {}\n", "- TODO {} [[Garden]]\n", "- [[Soil]] {}\n"]).format(word("z", c.randrange(1000))))
    write(d.app.graph, name, "".join(lines))


def other_window(d, c):
    found = d.there(".cm-line.row", d.fresh)
    if not found or any(r.startswith("far ") for r in rows(d.fresh)):
        raise Skip
    d.fresh.click(".cm-line.row", nth=c.choice(found))
    d.fresh.press("End")
    d.fresh.type(" " + d.word())
    d.fresh.press("Escape")
    d.fresh.settle()
    d.w.activate()


ACTS = {writes: 4, writes_a_block: 5, keys: 6, deletes_a_block: 2, takes_back: 2, leaves_the_text: 2, follows: 6, goes_by_name: 3, goes: 3, by_letters: 5, tabs_and_splits: 4, arranges: 5,
        presses: 7, filters_all_pages: 2, from_a_menu: 4, renames: 2, deletes_a_page: 1, sets: 4, scrolls: 2, program: 5, other_window: 3}


# --- what does not concern the window

def tells(d, message):
    d.fresh.js("window.__TAURI_INTERNALS__.invoke('said', { messages: [%s] }).then(() => 0) && 0" % json.dumps(message))


def settings_nobody_sees(d, c):
    """each is another than before"""
    odd = d.fars % 2 == 1
    for one in ({"Backups": 5 if odd else 30}, {"ClosesPairs": odd}, {"OwnWordsFirst": not odd}, {"BlankBehindLink": not odd}, {"CarriesHeading": not odd}, {"Habits": odd}):
        tells(d, {"SetDevice": one})


def an_entry_of_the_graph_s_settings_that_is_not_ours(d, c):
    text = d.app.read("logseq/config.edn")
    write(d.app.graph, "logseq/config.edn", text.rstrip()[:-1] + f"\n :own-{d.fars} true}}\n")


def the_same_text_again(d, c):
    for name in (JOURNAL, "pages/Garden.md", "pages/Ferry.md"):
        if (text := d.app.read(name)) is not None:
            write(d.app.graph, name, text)


ASIDE = [settings_nobody_sees, an_entry_of_the_graph_s_settings_that_is_not_ours, the_same_text_again]  # and what is written on the page Far


RED = AssertionError, TimeoutError
TRIES = 16  # at a shorter day


def run(apps, seed, steps):
    """answers what is wrong, and how many of the acts were done"""
    day = Day(apps, seed)
    try:
        day.live(steps)
        return None
    except RED as e:
        return f"{e}\n\nthe day: {'; '.join(day.did)}", steps[:len(day.did)]


def shorter(seed, wrong, steps):
    """leaves out what it is red without: first halves, then smaller parts, at last single acts"""
    part, tries = max(1, len(steps) // 2), 0
    at = 0
    while tries < TRIES and len(steps) > 1:
        fewer = steps[:at] + steps[at + part:]
        session, tries = Session(), tries + 1
        try:
            found = run(session, seed, fewer)
        except (Gone, OSError):
            found = None
        finally:
            session.close()
        if found:
            wrong, steps = found
        else:
            at += part
        if at >= len(steps):
            if part == 1 and not found:
                break
            part, at = max(1, part // 2), 0
    return wrong, steps


@pytest.mark.parametrize("seed", SEEDS)
def test_a_window_that_has_lived(apps, seed):
    found = run(apps, seed, [int(n) for n in ONLY.split(",")] if ONLY else list(range(STEPS)))
    if found and os.environ.get("SHORTEN"):
        found = shorter(seed, *found)
    if found:
        print(f"red: SEEDS={seed}: {found[0][:3000]}", flush=True)  # at once, as the days that follow take minutes
    assert not found, f"{found[0]}\n\nagain: SEEDS={seed} ONLY={','.join(map(str, found[1]))}"
