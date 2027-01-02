"""A place is kept by its letter, never by a number (W2, W6): whatever waits goes to where the cursor was when it was asked for, whatever
another window writes, and wherever he is by then. If that is no more, the text is offered back."""
import os, random

import pytest

from test_blockrefs import A, REFERENCE, SOURCE, choose, refers
from test_files import drop, middle_of, over
from tinekit import *

FIRST, _, LAST = os.environ.get("SEEDS", "0:3").partition(":")
SEEDS = range(int(FIRST), int(LAST or int(FIRST) + 1))
pytestmark = pytest.mark.needs("window")
FERRY = "pages/Ferry.md"
FILE = ("item.zip", b"PK item")
LINK = "[item.zip](../assets/item.zip)"


def paste_waits(app, words):
    """the paper has come, but the page does not hear of it before `paste_comes`"""
    app.copy(words)
    app.main.js("""(addEventListener("asked", (e) => {
        e.stopImmediatePropagation(); window.goesOn = () => dispatchEvent(new Event("asked"));
    }, { once: true, capture: true }), 0)""")
    app.press("ctrl+shift+v")
    app.wait(lambda: app.main.js("!!window.goesOn"), "the paste is under way")


def paste_comes(app):
    app.main.js("(window.goesOn(), 0)")


def chosen(window):
    return window.js("getSelection().toString()")


def blocks(window):
    return window.js("Array.from(document.querySelectorAll('.cm-line.selected'), (line) => line.innerText.trim())")


def test_a_paste_goes_to_the_page_it_was_for(apps):
    app = start(apps, {JOURNAL: "- alpha\n- [[Ferry]]\n- last\n", FERRY: "- omega\n"})
    a = app.main
    a.click(".mark.PageLink", text="Ferry", button=2)
    a.click("[role=tab]", text="Ferry")
    app.wait(lambda: "omega" in rows(a), "the other page")
    end_of(a, "omega")
    a.click("[role=tab]", text="Journals")
    app.wait(lambda: "alpha" in rows(a), "the page before")
    end_of(a, "alpha")
    paste_waits(app, "PAYLOAD")
    a.type("zzz")
    a.click("[role=tab]", text="Ferry")
    app.wait(lambda: "omega" in rows(a), "the other page")
    a.type("!")
    paste_comes(app)
    has(app, ["alphaPAYLOADzzz", "[[Ferry]]", "last"])
    a.type("?")
    has(app, ["omega!?"], FERRY)


def test_a_paste_goes_to_the_column_it_was_for(apps):
    app = start(apps, {JOURNAL: "- alpha\n- [[Ferry]]\n", FERRY: "- omega\n"})
    a = app.main
    a.click(".mark.PageLink", text="Ferry", mods=("shift",))
    app.wait(lambda: "omega" in (a.js("document.querySelector('.side.right .cm-content')?.innerText") or ""), "it stands in the side bar")
    end_of(a, "alpha")
    paste_waits(app, "PAYLOAD")
    a.type("zzz")
    a.click(".side.right .cm-line.row", text="omega", at=(1, 0.5))
    a.press("End")
    a.type("!")
    paste_comes(app)
    has(app, ["alphaPAYLOADzzz", "[[Ferry]]"])
    a.type("?")
    has(app, ["omega!?"], FERRY)


def test_a_click_that_waits(apps):
    app = start(apps, "- abcdef\n- here\n")
    a, b = app.main, second_window(app)
    a.activate()
    end_of(a, "here")
    paste_waits(app, "payload")
    in_text(a, "abcdef", at=(1, 0.5))
    a.type("TAIL")
    end_of(b, "abcdef", ["BackSpace"])
    app.wait(lambda: "abcde" in rows(a), "its last letter is gone")
    paste_comes(app)
    has(app, ["abcdeTAIL", "herepayload"])


def test_files_that_wait(apps):
    app = start(apps, "- abcdef\n- here\n")
    a, b = app.main, second_window(app)
    a.activate()
    end_of(a, "here")
    paste_waits(app, "payload")
    where = middle_of(app, "abcdef")
    assert over(app, *where)[0] == "line"
    drop(app, *where, FILE)
    a.type("TAIL")
    end_of(b, "abcdef", ["Left", "Left", "Left", "Return"])
    app.wait(lambda: rows(a)[:2] == ["abc", "def"], "it is split")
    a.activate()
    paste_comes(app)
    app.wait(lambda: "item.zip" in app.read(JOURNAL) and "TAIL" in app.read(JOURNAL), "all has come")
    assert "herepayload" in still(app) and "".join(outline(app.read(JOURNAL))[:2]).replace(" ", "").replace("TAIL", "").replace(LINK, "") == "abcdef"


@pytest.mark.parametrize("keys", [["Home", "shift+End"], ["shift+Home"]], ids=["forward", "backward"])
def test_files_beside_a_selection(apps, keys):
    app = start(apps, "- keepme\n- here\n")
    end_of(app.main, "keepme", keys)
    expect(app, lambda: chosen(app.main), "keepme", "selected")
    x, y = middle_of(app, "keepme")
    assert over(app, x + 80, y)[0] == "line"
    drop(app, x + 80, y, FILE)
    has(app, [f"keepme {LINK}", "here"])


def test_a_file_behind_another(apps):
    app = start(apps, "- top\n- see [one](https://one.example)\n")
    drop(app, *middle_of(app, "see one"), FILE)
    has(app, ["top", f"see [one](https://one.example) {LINK}"])


@pytest.mark.parametrize("keys", [["shift+Home"], ["Home", "shift+End"]], ids=["backward", "forward"])
def test_typing_over_letters_that_another_window_has_written_into(apps, keys):
    app = start(apps, "- abcdef\n- end\n")
    a, b = app.main, second_window(app)
    a.activate()
    end_of(a, "abcdef", keys)
    expect(app, lambda: chosen(a), "abcdef", "selected")
    end_of(b, "abcdef", ["Home", "Right", "Right"])
    b.type("NEW")
    shows(app, a, ["abNEWcdef", "end"])
    a.activate()
    a.type("z")
    has(app, ["zNEW", "end"])
    shows(app, a, ["zNEW", "end"])


def test_a_cut_takes_the_letters_that_were_selected(apps):
    app = start(apps, "- catdog\n- end\n")
    a, b = app.main, second_window(app)
    a.activate()
    end_of(a, "catdog", ["Home", "shift+Right", "shift+Right", "shift+Right"])
    expect(app, lambda: chosen(a), "cat", "selected")
    a.js("""(() => { const plain = setTimeout; addEventListener("copy", () => {
        window.setTimeout = (does, ms, ...rest) => {
          if (ms !== undefined) return plain(does, ms, ...rest);
          window.setTimeout = plain; window.goesOn = () => plain(does); return 0;
        }; }, { once: true, capture: true }); return 0 })()""")
    a.press("ctrl+x")
    app.wait(lambda: a.js("!!window.goesOn"), "it asks whether the clipboard has it")
    end_of(b, "catdog", ["Home"])
    b.type("catX")
    shows(app, a, ["catXcatdog", "end"])
    paste_comes(app)
    has(app, ["catXdog", "end"])
    assert app.clipboard() == "cat"


def test_a_block_between_those_that_are_selected(apps):
    app = start(apps, "- top\n- bee\n- cow\n- dog\n- end\n")
    a, b = app.main, second_window(app)
    a.activate()
    end_of(a, "bee", ["Escape", "shift+Down"])
    expect(app, lambda: blocks(a), ["bee", "cow"], "selected")
    end_of(b, "bee", ["Return"])
    b.type("middle")
    app.wait(lambda: "middle" in rows(a), "it is there")
    a.activate()
    a.press("Delete")
    has(app, ["top", "middle", "dog", "end"])
    a.press("ctrl+z")
    expect(app, lambda: blocks(a), ["bee", "cow"], "selected again")
    a.press("shift+Down")
    expect(app, lambda: blocks(a), ["bee", "cow", "dog"], "one more")
    a.press("shift+Up", "shift+Up")
    expect(app, lambda: blocks(a), ["bee"], "two less")
    a.press("shift+Down", "Delete")
    has(app, ["top", "middle", "dog", "end"])


def test_the_words_of_a_reference_are_typed_over(apps):
    app = start(apps, {JOURNAL: f"- see (({A})) now\n- other\n", SOURCE: f"- bread\n  id:: {A}\n"}, answer_ms=1200)
    refers(app, app.main, "bread")
    end_of(app.main, "other")
    choose(app, app.main, REFERENCE, "Set its words…")
    app.type("fast")
    app.wait(lambda: "fast" in app.read(JOURNAL), "the first keys")
    app.type("end")
    has(app, [f"see [fastend]((({A}))) now", "other"], limit=20)


def no_longer(app):
    app._keys_pending = False  # the barrier before a click is a key, and that waits too
    app.main.click(".notices button", text="Wait no longer")


def test_whoever_waits_for_an_undo_no_longer_keeps_his_cursor(apps):
    app = start(apps, "- one\n- two\n", answer_ms=2500)
    end_of(app.main, "one")
    app.type("ab")
    has(app, ["oneab", "two"])
    end_of(app.main, "two")
    time.sleep(3)
    app.press("ctrl+z", "Left")
    app.wait(lambda: any("Wait no longer" in n for n in notices(app.main)), "it says that keys wait")
    no_longer(app)
    app.press("Home")
    shows(app, app.main, ["one", "two"])
    app.type("NEXT")
    has(app, ["one", "NEXTtwo"])


def test_a_word_composed_before_hidden_lines(apps):
    """the two events alone: which keyboard makes them does not matter here"""
    uid = "6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001"
    app = start(apps, f"- x\n- id:: {uid}\n- y\n")
    w = app.main
    end_of(w, "x", ["Down", "Home"])
    tells = lambda what, word: w.js(f"(document.querySelector('.cm-content').dispatchEvent(new CompositionEvent('composition{what}', {{ data: '{word}', bubbles: true }})), 0)")
    tells("start", "")
    app.type("n")
    shows(app, w, ["x", "n", "y"])
    tells("end", "n")
    time.sleep(1.3)
    end_of(w, "y")
    assert f"- n\n  id:: {uid}\n" in still(app)


def test_a_line_end_is_pasted_over_a_word(apps):
    app = start(apps, "- top\n- left\n  right\n- keep\n")
    end_of(app.main, "right", ["Home", "shift+Left"])
    app.press("ctrl+x")
    app.wait(lambda: "leftright" in rows(app.main), "it is cut")
    end_of(app.main, "keep", ["shift+Home"])
    expect(app, lambda: chosen(app.main), "keep", "selected")
    app.press("ctrl+v")
    app.type("TAIL")
    app.wait(lambda: "TAIL" in app.read(JOURNAL), "it is saved")
    assert still(app).endswith("-\n  TAIL\n")


def test_a_title_that_is_being_written(apps):
    app = start(apps, '- top\n- {{query (task TODO) {:title "Work"}}}\n- after\n')
    a, b = app.main, second_window(app)
    field = ".query .written-line"
    for window, words in ((a, "WIP"), (b, "Remote")):
        window.activate()
        window.click(".query .query-name", text="Work")
        app.wait(lambda: window.value(field) == "Work", "the field is there")
        window.type(words)
        expect(app, lambda: window.value(field), words, "what he writes")
    b.press("Return")
    app.wait(lambda: "Remote" in app.read(JOURNAL), "the other's title is saved")
    a.activate()
    expect(app, lambda: a.value(field), "WIP", "his own stays")
    a.type("more")
    a.press("Return")
    app.wait(lambda: "WIPmore" in app.read(JOURNAL), "his is saved")


@pytest.mark.many()
@pytest.mark.parametrize("seed", SEEDS)
def test_random_what_waits(apps, seed):
    """something is pasted, late, over what is selected or beside it; meanwhile the other window writes into it or splits the row, and here
    he types, clicks into another row, drops a file or goes to another page and back: no word is lost, torn or in another row's place"""
    chance = random.Random(seed)
    app = start(apps, {JOURNAL: "- alphabet\n- bookcase\n- [[Ferry]]\n- beneath\n", FERRY: "- omegaomega\n"})
    a, b = app.main, second_window(app)
    a.activate()
    a.click(".mark.PageLink", text="Ferry", button=2)
    app.wait(lambda: a.js("document.querySelectorAll('[role=tab]').length") == 2, "the other tab")
    count = 0

    def new(prefix, words, *, typing=False):
        nonlocal count
        count += 1
        w = word(prefix, count)
        words.add(w)
        return w

    def words_only(window):
        """rows that can be found by their words, as a link is drawn without its signs; in a short one Shift+Right would select blocks"""
        return [r for r in rows(window)[:-2] if len(r.strip()) > 2 and ".zip" not in r]

    for _ in range(8):
        row = chance.choice(words_only(a) or ["beneath"])
        in_text(a, row, at=(1, 0.5))
        a.press(*chance.choice([["End"], ["Home"], ["shift+Home"], ["Home", "shift+End"], ["Home", "Right", "shift+Right", "shift+Right"]]))
        written, is_away = set(), False
        paste_waits(app, f" {new('q', written)} ")
        for what in chance.sample(["writes", "splits", "types", "clicks", "drops", "leaves"], 3):
            if what in ("writes", "splits") and (there := words_only(b)):
                b.activate()
                end_of(b, row if chance.random() < 0.7 and row in there else there[0], ["Home"] + ["Right"] * chance.randint(0, 3))
                b.press("Return") if what == "splits" else b.type(f" {new('z', written, typing=True)} ")
                a.activate()
            elif what == "leaves":
                a.click("[role=tab]", text="Ferry")
                app.wait(lambda: "omegaomega" in rows(a), "the other page")
                is_away = True
            elif is_away or what in ("writes", "splits"):
                continue
            elif what == "types":
                a.type(f" {new('q', written, typing=True)} ")
            elif what == "clicks":
                in_text(a, "beneath", at=(0, 0.5))  # above what is selected there is the bar
            elif what == "drops":
                drop(app, *middle_of(app, chance.choice([rows(a)[-1], next((r for r in rows(a) if r and r == row), "beneath")])), (f"{new('q', written)}.zip", b"PK"))
        paste_comes(app)
        a.click("[role=tab]", text="Journals")
        app.wait(lambda: rows(a) and "omegaomega" not in rows(a), "the page again")
        text = still(app)
        letters = "".join(words_of(text.replace("-", " ")))  # a word may have been split by the other window
        assert not [w for w in written if w not in letters], (seed, row, written, text)
        assert app.read(FERRY) == "- omegaomega\n", (seed, app.read(FERRY))
