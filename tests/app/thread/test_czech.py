"""Czech, as a Czech types: the real layouts, each key by its place, letters of their own keys and letters behind a dead key, as fast as
the computer takes them. On X and on Wayland (APP_SCREEN), where GTK gets the keys by another way."""
import random

import pytest

from test_cells import begin as table, column, select
from test_composition import EVENTS
from test_order import NOTES, leaves_clicks_alone
from test_pdf import make_pdf, wait_pdf, wait_pdf_text
from test_rename import DIALOG, command
from tinekit import *

pytestmark = pytest.mark.needs("window")

SHIFT, ACUTE = 42, 13
ROW = {c: 2 + i for i, c in enumerate("+ěščřžýáíé")} | {c: 30 + i for i, c in enumerate("asdfghjklů")} | {
    "q": 16, "w": 17, "e": 18, "r": 19, "t": 20, "z": 21, "u": 22, "i": 23, "o": 24, "p": 25, "ú": 26, "y": 44, "x": 45, "c": 46, "v": 47, "b": 48,
    "n": 49, "m": 50, ",": 51, ".": 52, "-": 53, " ": 57}
DEAD = {"ó": (ACUTE, "o"), "ď": (ACUTE, "d", SHIFT), "ť": (ACUTE, "t", SHIFT), "ň": (ACUTE, "n", SHIFT)}
SAID = "Příliš žluťoučký kůň úpěl ďábelské ódy, ŘEKL ĎÁBEL. Ťuk Óda ŇUF"
# acute, grave, circumflex, tilde, two dots: by the keys ' ` 6 ` ' of an English keyboard
INTL = [("café", [46, 30, 33, 40, 18]), (" à", [57, 41, 30]), (" ê", [57, (7, SHIFT), 18]), (" ñ", [57, (41, SHIFT), 49]), (" ü", [57, (40, SHIFT), 22]), (" '", [57, 40, 57])]


def strokes(text, swapped=False):
    """the keys for it on `cz`; `swapped`: with y and z where an English keyboard has them"""
    for c in text:
        low = c.lower()
        if low in DEAD:
            accent, base, *held = DEAD[low]
            yield accent, held
            low, c = base, base.upper() if c.isupper() else base
        elif c.isupper() and low in "ěščřžýáíéúů":  # these have no capital of their own key: caron or acute first
            accent, base = {"ě": ("caron", "e"), "š": ("caron", "s"), "č": ("caron", "c"), "ř": ("caron", "r"), "ž": ("caron", "z"), "ý": ("", "y"), "á": ("", "a"),
                            "í": ("", "i"), "é": ("", "e"), "ú": ("", "u")}[low]
            yield ACUTE, [SHIFT] if accent else []
            low = base
        if swapped:
            low = {"y": "z", "z": "y"}.get(low, low)
        yield ROW[low], [SHIFT] if c.isupper() else []


def says(app, text, swapped=False):
    app._did("keys", text)
    for key, held in strokes(text, swapped):
        app.screen.key(key, *held)
    app._keys_pending = True


@pytest.mark.parametrize("variant", ["", "qwerty"])
def test_in_a_row(apps, variant):
    app = start(apps, {JOURNAL: "- one\n- two\n"})
    end_of(app.main, "one")
    app.screen.layout("cz", variant)
    want = "one"
    for _ in range(4):
        says(app, " " + SAID, bool(variant))
        want += " " + SAID
    expect(app, lambda: rows(app.main), [want, "two"], "the rows", 60)
    has(app, [want, "two"])


def test_dead_keys_of_an_international_keyboard(apps):
    app = start(apps, {JOURNAL: "- one\n- two\n"})
    end_of(app.main, "one")
    app.screen.layout("us", "intl")
    want = "one"
    for _ in range(4):
        for word, keys in INTL:
            for key in keys:
                app.screen.key(*(key if isinstance(key, tuple) else (key,)))
            want += word
    expect(app, lambda: rows(app.main), [want, "two"], "the rows", 60)
    has(app, [want, "two"])


def test_in_a_title(apps):
    app = start(apps, {JOURNAL: "- [[Oak]]\n", "pages/Oak.md": "- a tree\n"})
    w = app.main
    in_text(w, "Oak")
    app.wait(lambda: rows(w) == ["a tree"], "the page")
    command(w, "rename page")
    app.wait(lambda: "Rename Oak" in w.js(DIALOG), "it asks, with the old name marked")
    app.screen.layout("cz")
    says(app, "Žluťoučký kůň Ďas")
    w.press("Return")
    app.wait(lambda: app.read("pages/Žluťoučký kůň Ďas.md") == "- a tree\n", "the page has its name")
    has(app, ["[[Žluťoučký kůň Ďas]]"])


def test_in_a_cell(apps):
    app, w = table(apps)
    select(app, w, 1, column(w, "owner"))
    app.screen.layout("cz")
    says(app, "žluťoučký kůň Ďas")  # the first key opens the cell
    app.screen.layout("")
    w.press("Return")
    app.wait(lambda: "owner:: žluťoučký kůň Ďas\n" in app.read(JOURNAL), "the value")
    select(app, w, 2, column(w, "owner"))
    app.screen.layout("cz")
    says(app, "ďas a ó")  # and here it is a dead one
    app.screen.layout("")
    w.press("Return")
    app.wait(lambda: "owner:: ďas a ó\n" in app.read(JOURNAL), "a value that begins with a dead key")


@pytest.mark.parametrize("where, was, first, last", [(".grid-cell", "milk", "End", None), (".answer-table td", "Ada", "F2", "Return")], ids=["a grid", "a table"])
@pytest.mark.parametrize("before", ["a click", "the cursor behind it", "a selection behind it"])
def test_in_what_stands_within_a_page(apps, before, where, was, first, last):
    """a field or an editor of its own there: the page's hears its words too, and they are none of its letters"""
    work = "- plan\n  tine.view:: grid\n\t-\n\t\t- bread\n\t\t- milk\n- jobs\n  tine.view:: table\n\t- mend\n\t  owner:: Ada\n- after\n"
    app, w = table(apps, work)
    words = " ďas óda ŘEKL"

    def says_it(behind):
        nonlocal work
        app.screen.layout("cz")
        says(app, words)
        app.screen.layout("")
        if last and behind == was:
            w.press(last)
        work = work.replace(behind, behind + words)
        expect(app, lambda: app.read(JOURNAL), work, f"the file, when it is written behind {behind}")

    if before != "a click":
        w.click(".cm-line", text="after")
        if before.startswith("a selection"):
            w.press("shift+Home")
        w.settle()
    w.click(where, text=was)
    w.press(first)
    says_it(was)
    w.click(".cm-line", text="after")
    w.press("End")
    says_it("after")


def test_in_the_search_box(apps):
    app = start(apps, {JOURNAL: "- one\n", "pages/Žluťoučký kůň.md": "- neighs\n"})
    w = app.main
    w.press("ctrl+k")
    app.screen.layout("cz")
    says(app, "žluťoučký ďas")
    app.wait(lambda: w.focus().get("value") == "žluťoučký ďas", "what was typed")


@pytest.mark.parametrize("between", ["a click", "an arrow", "a click into the PDF and back"])
@pytest.mark.parametrize("pause", [0, 0.1])
def test_in_the_middle_of_a_dead_key(apps, between, pause):
    """The accent may be lost or come with the next letter; every letter stands where the cursor was, once, and nothing else has changed"""
    app = leaves_clicks_alone(start(apps, {JOURNAL: "- one\n- two\n- three\n- four\n- [the paper](../assets/paper.pdf)\n"}))
    w = app.main
    if "PDF" in between:
        (app.graph / "assets").mkdir(exist_ok=True)
        (app.graph / "assets/paper.pdf").write_bytes(make_pdf(["Words of the paper", "More of them"]))
        in_text(w, "the paper")
        wait_pdf_text(app, wait_pdf(app)[0], "Words of the paper")
        paper = w.locate(".pdf-stage-host", at=(0.5, 0.6))
    places = [w.locate(".cm-content", text=t, at=(1, 0.5)) for t in NOTES]
    end_of(w, "one")
    app.screen.layout("cz")
    at, letters, chance = 0, [list("one"), list("two"), list("three"), list("four")], random.Random(5)
    for n in range(12):
        says(app, letter := chance.choice("abn"))
        letters[at].append(letter)
        app.screen.key(ACUTE, *([SHIFT] if n % 2 else []))
        time.sleep(pause)
        if between == "an arrow":
            app.screen.key(106 if n % 2 else 105)  # Right, Left: the one behind an accent is GTK's, which drops it, in every program
            app.screen.key(108 if at < 3 else 102)  # Down, or Home and End
            app.screen.key(107)  # End
            at = min(3, at + 1)
        else:
            if "PDF" in between:
                app.screen.click(*paper)
                time.sleep(pause)
            at = (at + 1 + n % 2) % 4
            app.screen.click(places[at][0] + 140 + n % 7, places[at][1])
        time.sleep(pause)
        says(app, "x")
        letters[at].append("x")
    want = ["".join(row) for row in letters]
    plain = lambda row: "".join(c for c in row if c not in "´ˇ'")
    expect(app, lambda: [plain(r) for r in rows(w)[:4]], want, "the letters", 15)
    print("as they stand:", rows(w)[:4])
    has(app, [*rows(w)[:4], "[the paper](../assets/paper.pdf)"])


@pytest.mark.parametrize("gap", [float(g) / 1000 for g in os.environ.get("GAPS", "50,20").split(",")])
@pytest.mark.parametrize("busy", [0, 30, 200])
def test_letters_and_clicks_by_turns(apps, busy, gap):
    """each letter stands where the cursor was when it was typed, however late the page is (W6)"""
    app = leaves_clicks_alone(start(apps, {JOURNAL: "- one\n- two\n- three\n- four\n"}))
    w = app.main
    places = [w.locate(".cm-content", text=t, at=(1, 0.5)) for t in NOTES]
    end_of(w, "one")
    w.js(EVENTS)
    w.js("if (%d) setInterval(() => { const t = performance.now(); while (performance.now() - t < %d); }, %d); 0" % (busy, busy, busy + 20))
    app.screen.layout("cz")
    text, at = list(NOTES), 0
    chance = random.Random(f"{busy} {os.environ.get('SEED', '')}")
    for _ in range(8):
        did = []
        for _ in range(20):
            if chance.random() < 0.3:
                at = chance.choice([i for i in range(4) if i != at])
                app.screen.click(places[at][0] + 480 + at * 12, places[at][1])
                did.append(at)
            else:
                text[at] += (c := chance.choice("aěščďóťžň"))
                says(app, c)
                did.append(c)
            time.sleep(gap)
        try:
            expect(app, lambda: rows(w), text, f"{gap} s apart, {did}", 30)
        except AssertionError:
            print("\n".join(map(str, w.js("window.__events"))))
            raise
        w.js("window.__events.length = 0")
    has(app, text)
