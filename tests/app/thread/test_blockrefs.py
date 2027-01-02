"""References to a block (chapter 04, row 26): they show its words of now, a task is ticked there, a block says how many refer to it
and from where; what is done with one; and no reference breaks without a word about it."""
import os, pathlib, re, time

import pytest

from test_dates import command
from test_menu import offers
from test_menus import choose, menu
from tinekit import *

pytestmark = pytest.mark.needs("window")

A, B, NONE = (f"{n}0f5e0c1-1111-4222-8333-444455556666" for n in "6ab")
REFERENCE = ".slot.reference"
SHOWN = f"[...document.querySelectorAll('.cm-content .cm-line {REFERENCE}')].map(e => e.innerText.replace(/[\\n\\u200b\\ufeff]/g, ''))"
COUNTS = "[...document.querySelectorAll('.cm-content .count')].map(e => e.textContent)"
PLACES = "[...document.querySelectorAll('.places .place')].map(e => [...e.querySelectorAll('span')].map(s => s.textContent))"
SOURCE = "pages/Source.md"


def refers(app, w, *wanted):
    expect(app, lambda: w.js(SHOWN), list(wanted), "the references")


def told(app, w, words):
    app.wait(lambda: any(words in line for line in notices(w)), f"told: {words}")


def test_it_shows_the_words_of_now(apps):
    app = start(apps, {JOURNAL: f"- see (({A})) there\n- and [mine]((({A})))\n", SOURCE: f"- **buy** milk [[Tea]]\n  id:: {A}\n  price:: 5\n"})
    w = app.main
    refers(app, w, "buy milk Tea")
    assert rows(w) == ["see buy milk Tea there", "and mine"]
    assert w.js(f"document.querySelector('{REFERENCE} .Bold').textContent") == "buy", "as it looks there"
    write(app.graph, SOURCE, f"- buy bread\n  id:: {A}\n  price:: 5\n- new\n")
    refers(app, w, "buy bread")
    second = second_window(app)
    second.press("ctrl+k")
    second.type("Source")
    second.press("Return")
    app.wait(lambda: "new" in rows(second), "the page of the block")
    end_of(second, "buy bread")
    second.type(" and tea")
    refers(app, w, "buy bread and tea")
    assert app.read(JOURNAL).startswith(f"- see (({A})) there\n"), "nothing of it is written here"


WATCH = """(() => { const seen = window.__seen = { tops: [], waits: 0 }, all = document.querySelector('.cm-content');
  const step = () => { if (window.__seen !== seen) return; requestAnimationFrame(step);
    const last = [...all.querySelectorAll('.cm-line')].find(l => l.textContent === 'the end'); if (!last) return;
    const top = Math.round(last.getBoundingClientRect().top); if (seen.tops.at(-1) !== top) seen.tops.push(top);
    seen.under = document.querySelector('.cm-scroller').getBoundingClientRect().bottom - top;
    const colour = (name) => getComputedStyle(all.querySelector(`.PageLink[data-to=${name}]`)).color;
    if ([...all.querySelectorAll('.slot.reference')].some(s => s.textContent === '…')) seen.waits++;
    seen.isWeak = colour('Nowhere') !== colour('Source'); if (!seen.isWeak) seen.waits++; };
  step(); return true; })()"""


def test_what_comes_later_moves_nothing_and_comes_once(apps):
    """the words of a reference, just above what one sees, break their line anew; who comes back finds them, and the colour of a link to no page, at once"""
    long = "words that fill their line and go on behind it " * 2
    row = f"- {long}(({A})) {long}\n"
    app = start(apps, {JOURNAL: "- to [[Long]]\n", "pages/Long.md": "- the top\n" + "- a row\n" * 300 + row * 4 + "- a row\n" * 24 + "- [[Nowhere]] and [[Source]]\n- the end\n", SOURCE: f"- {long * 2}\n  id:: {A}\n", "pages/Under.md": "- under [[Long]]\n" * 30})
    w = app.main
    w.click(".mark.PageLink", text="Long")
    app.wait(lambda: rows(w)[:1] == ["the top"], "the page")
    w.click(".cm-line", text="the top")
    for comes_back in (False, True):
        w.js(WATCH)
        w.press("ctrl+End")
        app.wait(lambda: len(w.js(SHOWN)) == 4 and all("fill their line" in one for one in w.js(SHOWN)), "the references at the end")
        app.wait(lambda: w.js("window.__seen.isWeak"), "the link that leads nowhere")
        app.settle()
        seen = w.js("window.__seen")
        assert len(seen["tops"]) == 1 and seen["under"] < 80, seen
        assert not (comes_back and seen["waits"]), seen
        w.press("ctrl+Home")
        app.wait(lambda: rows(w)[:1] == ["the top"], "the top again")


def test_where_one_writes_the_id_stands(apps):
    app = start(apps, {JOURNAL: f"- see (({A}))\n- other\n", SOURCE: f"- milk\n  id:: {A}\n"})
    w = app.main
    refers(app, w, "milk")
    end_of(w, "other")
    w.press("Up", "End")
    app.wait(lambda: rows(w)[0] == f"see (({A}))", "its signs")
    w.type("!")
    refers(app, w, "milk")
    has(app, [f"see (({A}))!", "other"])


def test_a_task_is_ticked_there(apps):
    app = start(apps, {JOURNAL: f"- first\n- see (({A}))\n", SOURCE: f"- TODO milk\n  id:: {A}\n"})
    w = app.main
    refers(app, w, "☐TODO milk")
    end_of(w, "first")
    w.click(f"{REFERENCE} .tick")
    refers(app, w, "☑DONE milk")
    app.wait(lambda: app.read(SOURCE).startswith(f"- DONE milk\n  id:: {A}\n"), "in the file of the block")
    still(app)
    assert w.js("document.querySelector('.notices')?.innerText ?? ''").strip() == "", "he sees what he has done"
    w.press("ctrl+z")
    refers(app, w, "☐TODO milk")
    w.click(f"{REFERENCE} .State")
    refers(app, w, "☐DOING milk")
    w.type("!")
    has(app, ["first!", f"see (({A}))"])


def test_broken_nested_and_round(apps):
    text = f"- broken (({NONE}))\n- a ((not an id)) x\n- outer (({A}))\n- round (({B}))\n"
    app = start(apps, {JOURNAL: text, SOURCE: f"- in\n  id:: {A}\n- myself (({B}))\n  id:: {B}\n- over (({A}))\n"})
    w = app.main
    app.wait(lambda: rows(w) and rows(w)[0] == "broken this block is gone", "the broken one says so")
    expect(app, lambda: rows(w)[2:], ["outer in", "round myself …"], "one in the words of another")
    assert "not an id" in rows(w)[1]
    w.click(f"{REFERENCE}.gone")
    told(app, w, "No block has this identity any more")
    still(app)
    assert app.read(JOURNAL) == text


def test_a_click_goes_to_the_block_or_into_it(apps):
    files = {JOURNAL: f"- see (({A}))\n", SOURCE: f"- before\n- milk\n  id:: {A}\n\t- under\n"}
    app = start(apps, files)
    w = app.main
    refers(app, w, "milk")
    w.click(REFERENCE)
    app.wait(lambda: rows(w)[:3] == ["before", "milk", "under"], "its page")
    w.press("alt+Left")
    refers(app, w, "milk")
    w.press("ctrl+comma")
    app.wait(lambda: w.js("document.querySelector('.settings') !== null"), "the settings")
    w.type("click on a reference")
    w.js("[...document.querySelectorAll('.setting')].find(s => s.innerText.includes('A click on a reference')).querySelector('[role=switch]').click()")
    w.press("Escape")
    app.wait(lambda: w.js("document.querySelector('.settings') === null"), "closed")
    w.click(REFERENCE)
    app.wait(lambda: rows(w)[:2] == ["milk", "under"], "the block alone")


def test_retry_replaces_the_failed_request(apps, tmp_path):
    gate = tmp_path / "gate"
    gate.touch()
    app = start(apps, {JOURNAL: f"- milk\n  id:: {A}\n- plain\n", SOURCE: f"- get (({A}))\n"},
                TINE_TEST_FAULT_ASKED="RefersTo", TINE_TEST_HELD_ASKED=f"RefersTo:{gate}")
    w = app.main
    expect(app, lambda: w.js(COUNTS), ["1"], "one place")
    w.click(".count")
    w.click(".places button", text="Try again")
    app.wait(lambda: app.log().count("trial: asked") >= 2, "asked again")
    w.press("Escape")
    w.settle()
    before = app.log().count("trial: asked")
    write(app.graph, SOURCE, f"- get (({A}))\n- another (({A}))\n")
    expect(app, lambda: w.js(COUNTS), ["2"], "live answers came again")
    assert app.log().count("trial: asked") == before, "the closed list must no longer be asked"


def test_how_many_refer_to_it_and_from_where(apps):
    app = start(apps, {JOURNAL: f"- milk\n  id:: {A}\n- plain\n  id:: {B}\n", "pages/Shop.md": f"- list\n\t- today\n\t\t- get (({A}))\n- (({A}))\n"})
    w = app.main
    expect(app, lambda: w.js(COUNTS), ["2"], "the number, and none where nobody refers to it")
    heights = w.js("[...document.querySelectorAll('.cm-line')].slice(0, 2).map(l => l.getBoundingClientRect().height)")
    assert abs(heights[0] - heights[1]) < 1, "no row is higher for it"
    end_of(w, "plain")
    w.type("!")
    w.click(".count")
    expect(app, lambda: w.js(PLACES), [["list › today", "get milk"], ["milk"]], "each with what it stands under")
    focused = "[...document.querySelectorAll('.places .place')].indexOf(document.activeElement)"
    for key, at in [("End", 1), ("Up", 0), ("Down", 1), ("Home", 0)]:
        w.press(key)
        expect(app, lambda: w.js(focused), at, f"{key} goes through the list")
    w.press("Return")
    app.wait(lambda: "today" in rows(w) and not w.js(PLACES), "there")
    write(app.graph, "pages/Shop.md", f"- (({A}))\n")
    w.press("alt+Left")
    expect(app, lambda: w.js(COUNTS), ["1"], "one is gone")
    has(app, ["milk", "plain!"])


MENU = ["Go to block", "Open block in new tab", "Open block in other split", "Open block in sidebar", "-",
        "Copy reference", "Set its words…", "-", "Replace with block's text", "Show whole block (embed)", "Remove reference"]


@pytest.mark.parametrize("line, after, copied", [
    ("Replace with block's text", "see **buy** milk now", None),
    ("Show whole block (embed)", f"see {{{{embed (({A}))}}}} now", None),
    ("Remove reference", "see now", None),
    ("Copy reference", None, f"(({A}))"),
])
def test_what_is_done_with_one(apps, line, after, copied):
    source, before = f"- TODO **buy** milk\n  id:: {A}\n  price:: 5\n", f"- see (({A})) now\n- other\n"
    app = start(apps, {JOURNAL: before, SOURCE: source})
    w = app.main
    refers(app, w, "☐TODO buy milk")
    end_of(w, "other")
    assert menu(app, w, REFERENCE) == MENU
    choose(app, w, REFERENCE, line)
    if copied:
        app.wait(lambda: app.clipboard() == copied, "copied")
        return
    has(app, [after, "other"])
    w.type("!")
    has(app, [after, "other!"])
    w.press("ctrl+z", "ctrl+z")
    app.wait(lambda: app.read(JOURNAL) == before, "taken back")
    refers(app, w, "☐TODO buy milk")
    assert app.read(SOURCE) == source, "the block itself stays"


def test_one_that_leads_nowhere_offers_what_can_be_done(apps):
    app = start(apps, {JOURNAL: f"- see (({NONE})) now\n- [so]((({NONE})))\n- other\n"})
    w = app.main
    refers(app, w, "this block is gone")
    assert menu(app, w, REFERENCE) == ["Copy reference", "Remove reference"]
    w.press("Escape")
    assert menu(app, w, ".mark.BlockLink:not(:has(.slot))") == ["Copy reference", "Remove reference"]
    w.press("Escape")
    choose(app, w, REFERENCE, "Remove reference")
    has(app, ["see now", f"[so]((({NONE})))", "other"])


def test_a_table_and_an_embed_in_the_list_behind_the_number(apps):
    app = start(apps, {JOURNAL: f"- milk\n  id:: {A}\n", "pages/Shop.md": f"- | what | who |\n  |---|---|\n  | (({A})) | me |\n- {{{{embed (({A}))}}}}\n"})
    w = app.main
    expect(app, lambda: w.js(COUNTS), ["2"], "the number")
    w.click(".count")
    expect(app, lambda: w.js(PLACES), [["what · who\nmilk · me"], ["milk"]], "words, and no signs")


def test_by_key_at_the_cursor(apps):
    before = f"- see (({A}))\n"
    app = start(apps, {JOURNAL: before, SOURCE: f"- milk\n  id:: {A}\n"})
    w = app.main
    refers(app, w, "milk")
    w.press("Up", "End", "ctrl+shift+r")
    has(app, ["see milk"])
    w.type("!")
    has(app, ["see milk!"])
    w.press("ctrl+z", "ctrl+z")
    app.wait(lambda: app.read(JOURNAL) == before, "taken back")
    w.type("?")
    has(app, [f"see (({A}))?"])
    w.press("Home")
    command(app, w, "Remove reference")
    told(app, w, "This needs the cursor at a reference")


def test_a_deletion_says_how_many_break(apps):
    before = f"- milk\n  id:: {A}\n- see (({A}))\n"
    app = start(apps, {JOURNAL: before, "pages/Shop.md": f"- get (({A}))\n- and (({A}))\n"})
    w = app.main
    refers(app, w, "milk")
    in_text(w, "milk")
    w.press("Escape", "Delete")
    told(app, w, "3 references to blocks lead nowhere now.")
    refers(app, w, "this block is gone")
    w.click(".notices button", text="Undo")
    app.wait(lambda: app.read(JOURNAL) == before, "all is back")
    refers(app, w, "milk")


def test_a_page_that_goes_says_how_many_break(apps):
    source, org = f"- milk\n  id:: {A}\n", f"* see [[id:{A}][so]] now\n"
    app = start(apps, {JOURNAL: f"- on [[Source]]\n- see (({A}))\n", SOURCE: source, "pages/Org.org": org})
    w = app.main
    refers(app, w, "milk")
    menu(app, w, ".mark.PageLink")
    choose(app, w, ".mark.PageLink", "Delete page…")
    app.wait(lambda: w.js("document.querySelector('[role=dialog] button') !== null"), "he is asked")
    w.click("[role=dialog] button", text="Delete")
    told(app, w, "2 references to blocks lead nowhere now.")
    refers(app, w, "this block is gone")
    w.press("ctrl+z")
    app.wait(lambda: app.read(SOURCE) == source, "all is back")
    refers(app, w, "milk")
    assert app.read("pages/Org.org") == org


def test_undo_after_a_reference_was_copied_takes_back_what_was_done_before_and_leaves_the_id(apps):
    app = start(apps, "- first\n- milk\n  price:: 5\n- other\n")
    w = app.main
    in_text(w, "milk", at=(1, 0.5))
    w.type("!")
    app.wait(lambda: "!" in app.read(JOURNAL), "it is written")
    w.press("ctrl+c")
    app.wait(lambda: (app.clipboard() or "").startswith("(("), "a reference")
    given = app.clipboard()[2:-2]
    app.wait(lambda: app.read(JOURNAL).replace(f"  id:: {given}\n", "").replace("!", "") == "- first\n- milk\n  price:: 5\n- other\n" and given in app.read(JOURNAL), "the other lines stay")
    write(app.graph, "pages/Shop.md", f"- get (({given}))\n")
    expect(app, lambda: w.js(COUNTS), ["1"], "it refers to it")
    w.press("ctrl+z")
    app.wait(lambda: "!" not in app.read(JOURNAL), "what was typed is taken back")
    assert f"id:: {given}\n" in app.read(JOURNAL), "the reference still leads there"
    expect(app, lambda: w.js(COUNTS), ["1"], "it still refers to it")


def test_the_first_reference_brings_the_id_and_undo_takes_both(apps):
    source = "- buy milk\n  price:: 5\n  :LOGBOOK:\n  CLOCK: [2026-07-07 Tue 14:30:05]\n  :END:\n  more\n"
    app = start(apps, {JOURNAL: "- see \n", SOURCE: source})
    w = app.main
    w.press("ctrl+End")
    w.type("((buy")
    offers(app, ["*buy milk\nprice:: 5\nmore"])
    assert app.read(SOURCE) == source, "nothing is written before he has chosen"
    w.press("Return")
    app.wait(lambda: "id:: " in app.read(SOURCE), "the id")
    app.wait(lambda: "((" in app.read(JOURNAL), "the reference")
    given = re.search(r"\(\((.*?)\)\)", app.read(JOURNAL)).group(1)
    assert [l for l in app.read(SOURCE).split("\n") if "id::" not in l] == source.split("\n"), "its other lines stay as they were"
    assert f"id:: {given}" in app.read(SOURCE)
    w.press("ctrl+z")
    app.wait(lambda: app.read(SOURCE) == source and "((" not in app.read(JOURNAL).replace("((buy", ""), "one step")


def test_two_copies_of_a_block_have_one_id(apps):
    app = start(apps, {JOURNAL: f"- see (({A}))\n", "pages/One.md": f"- first\n  id:: {A}\n", "pages/Two.md": f"- second\n  id:: {A}\n"})
    w = app.main
    app.wait(lambda: w.js(SHOWN) in (["first"], ["second"]), "one of them")
    shown = w.js(SHOWN)[0]
    w.click(REFERENCE)
    app.wait(lambda: rows(w)[:1] == [shown], "and it leads to the same")


def test_in_a_cell_and_in_the_dark(apps):
    app = start(apps, {JOURNAL: f"- top\n- | what | who |\n  | (({A})) | me |\n- long (({B})) end\n- TODO milk $x^2$\n  id:: {A}\n- {'words that go on ' * 20}\n  id:: {B}\n- gone (({NONE}))\n- [named]((({A})))\n",
                      "pages/Shop.md": f"- (({A}))\n"})
    w = app.main
    app.wait(lambda: "TODO milk" in w.js("document.querySelector('.cm-content table')?.innerText ?? ''"), "in a cell")
    assert w.js(f"(() => {{ const e = [...document.querySelectorAll('.cm-line {REFERENCE}')][0]; return e.getClientRects().length }})()") > 1, "it wraps like other words"
    if folder := os.environ.get("PICTURES"):
        time.sleep(1)  # the document has it before the screen
        app.picture(pathlib.Path(folder, "light.png"))
        w.js("document.documentElement.dataset.look = 'Dark'")
        time.sleep(1)
        app.picture(pathlib.Path(folder, "dark.png"))
    assert menu(app, w, f"table {REFERENCE}") == MENU
    choose(app, w, f"table {REFERENCE}", "Remove reference")
    app.wait(lambda: "| | me |" in app.read(JOURNAL), "out of its cell")


def lost(w):
    return [line for line in w.js("document.querySelector('.notices')?.innerText ?? ''").split("\n") if "nowhere now" in line]


def test_its_own_words_are_written_at_once(apps):
    before = f"- see (({A})) now\n- other\n"
    app = start(apps, {JOURNAL: before, SOURCE: f"- TODO **buy** milk\n  id:: {A}\n"})
    w = app.main
    refers(app, w, "☐TODO buy milk")
    end_of(w, "other")
    choose(app, w, REFERENCE, "Set its words…")
    app.wait(lambda: w.js("getSelection().toString()") == "buy milk", "the words are selected")
    w.type("the shop")
    has(app, [f"see [the shop]((({A}))) now", "other"])
    w.press("ctrl+z", "ctrl+z", "ctrl+z")  # two words, two steps
    app.wait(lambda: app.read(JOURNAL) == before, "taken back")


def test_a_cancelled_task_is_ticked(apps):
    app = start(apps, {JOURNAL: f"- see (({A}))\n- other\n", SOURCE: f"- CANCELLED milk\n  id:: {A}\n"})
    refers(app, app.main, "☑CANCELLED milk")


def test_a_word_of_links_goes_when_it_is_not_true_any_more(apps):
    files = {JOURNAL: f"- up\n- low\n  id:: {A}\n- see (({A}))\n- to [[Shop]]\n", "pages/Shop.md": "- list\n"}
    app = start(apps, files)
    w = app.main
    refers(app, w, "low")
    in_text(w, "low")
    w.press("Home", "BackSpace")
    app.wait(lambda: rows(w)[0] == "uplow", "joined")
    w.press("ctrl+z")
    app.wait(lambda: app.read(JOURNAL) == files[JOURNAL], "taken back")
    still(app)
    assert lost(w) == [], "the block is back"
    # cut, pasted on another page, and all taken back: between the two Undos the word is true
    in_text(w, "low")
    w.press("Escape", "ctrl+x")
    refers(app, w, "this block is gone")
    w.click(".mark.PageLink")
    app.wait(lambda: rows(w)[:1] == ["list"], "the other page")
    end_of(w, "list")
    w.press("Return", "ctrl+v")
    app.wait(lambda: A in app.read("pages/Shop.md"), "pasted")
    for _ in range(6):
        if app.read(JOURNAL) == files[JOURNAL]:
            break
        w.press("ctrl+z")
        still(app)
    app.wait(lambda: app.read(JOURNAL) == files[JOURNAL], "all is back")
    app.wait(lambda: lost(w) == [], "and nothing is said that isn't so")


def test_what_is_cut_waits_until_something_else_is_copied(apps):
    before = f"- up\n- low\n  id:: {A}\n- see (({A}))\n- end\n"
    app = start(apps, {JOURNAL: before})
    w = app.main
    refers(app, w, "low")
    in_text(w, "low")
    w.press("Escape", "ctrl+x")
    told(app, w, "1 reference waits for you to paste what you cut.")
    in_text(w, "up")
    w.press("Home", "ctrl+v")
    app.wait(lambda: A in app.read(JOURNAL), "pasted")
    in_text(w, "end")
    w.press("End", "shift+Left", "ctrl+c")
    still(app)
    assert lost(w) == [], "it was pasted before"
    in_text(w, "low")
    w.press("Escape", "ctrl+x")
    refers(app, w, "this block is gone")
    in_text(w, "end")
    w.press("End", "shift+Left", "ctrl+c")
    told(app, w, "1 reference to a block leads nowhere now.")
    if folder := os.environ.get("PICTURES"):
        time.sleep(1)
        app.picture(pathlib.Path(folder, "cut.png"))
    w.click(".notices button", text="Undo")
    refers(app, w, "low")
    app.wait(lambda: lost(w) == [], "and the word goes")


def test_in_the_value_of_a_property(apps):
    text = f"- book\n  author:: see (({A})) and more\n- other\n"
    app = start(apps, {JOURNAL: f"by:: (({A}))\n\n{text}", SOURCE: f"- **Karel** Čapek\n  id:: {A}\n"})
    w = app.main
    refers(app, w, "Karel Čapek", "Karel Čapek")
    if folder := os.environ.get("PICTURES"):
        time.sleep(1)
        app.picture(pathlib.Path(folder, "value.png"))
    write(app.graph, SOURCE, f"- **Karel** and Josef\n  id:: {A}\n")
    refers(app, w, "Karel and Josef", "Karel and Josef")
    end_of(w, "other")
    w.js(f"[...document.querySelectorAll('.cm-content {REFERENCE}')].at(-1).id = 'low'")
    choose(app, w, "#low", "Replace with block's text")
    app.wait(lambda: "  author:: see **Karel** and Josef and more\n" in app.read(JOURNAL), "the words stand there")
    w.press("ctrl+z")
    app.wait(lambda: app.read(JOURNAL).endswith(text), "taken back")
    w.click(f"{REFERENCE}")
    app.wait(lambda: rows(w)[:1] == ["**Karel** and Josef"], "it leads there, and the cursor with it")


def test_the_places_are_written_in_under_the_block_alone(apps):
    shop = f"- list\n\t- today\n\t\t- get (({A}))\n\t\t\t- soon\n- (({A}))\n"
    app = start(apps, {JOURNAL: f"- milk\n  id:: {A}\n\t- fresh\n- plain\n", "pages/Shop.md": shop})
    w = app.main
    expect(app, lambda: w.js(COUNTS), ["2"], "the number")
    w.click(".count")
    app.wait(lambda: w.js(PLACES), "the places")
    w.click(".places h2 button")
    app.wait(lambda: "soon" in rows(w), "each open under it")
    assert not w.js(PLACES) and "plain" not in rows(w)
    assert rows(w)[:2] == ["milk", "fresh"] and "2 places refer to this block" in w.js("document.querySelector('header.references').innerText")
    if folder := os.environ.get("PICTURES"):
        time.sleep(1)
        app.picture(pathlib.Path(folder, "alone.png"))
    end_of(w, "soon")
    w.type(" enough")
    app.wait(lambda: "- soon enough\n" in app.read("pages/Shop.md"), "written where it stands")
    w.press("ctrl+z")
    app.wait(lambda: app.read("pages/Shop.md") == shop, "taken back")
    w.click(".way button", text="today")
    app.wait(lambda: "today" in rows(w), "its parent is opened in place")
    write(app.graph, "pages/Shop.md", f"- (({A}))\n")
    app.wait(lambda: "1 place refers to this block" in w.js("document.querySelector('header.references').innerText"), "one is gone")
    end_of(w, "fresh")
    w.click("header.references .list-name")
    app.wait(lambda: rows(w) == ["milk", "fresh"], "folded")
    write(app.graph, "pages/Shop.md", "- none\n")
    app.wait(lambda: w.js("document.querySelector('header.references') === null"), "nobody refers to it any more")
