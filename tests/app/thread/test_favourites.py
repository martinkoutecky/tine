"""Favourites and the home page (chapter 07): they stand in the graph's settings file, as Logseq has them."""
import pytest
from tinekit import *
from test_frame import FERRY, begin, tabs

TEXT = "- one [[Ferry]]\n"
CONFIG = "logseq/config.edn"
MINE = '{:meta/version 1\n ;; mine\n :favorites ["Ferry" "Ada" "Tea"]\n :default-home {:sidebar ["Contents"]}}\n'
FEW = {"pages/Ada.md": "- ada\n", "pages/Tea.md": "- green\n"}

names = lambda w: w.js("[...document.querySelectorAll('.favourites .place')].map(e => e.innerText.trim())")


def test_a_page_becomes_a_favourite_and_the_home_page_and_no_more(apps):
    app = begin(apps, TEXT, **{CONFIG: MINE.replace('"Ferry" ', "")}, **FEW)
    w = app.main
    expect(app, lambda: names(w), ["Ada", "Tea"], "those of the settings")
    w.click(".mark.PageLink")
    shows(app, w, ["ferry times", "bus"])
    w.press("ctrl+shift+f")
    expect(app, lambda: names(w), ["Ada", "Tea", "Ferry"], "by key")
    app.wait(lambda: app.read(CONFIG) == MINE.replace('"Ferry" "Ada" "Tea"', '"Ada" "Tea" "Ferry"'), "all else in the file is as it was")
    w.press("ctrl+shift+f")
    expect(app, lambda: names(w), ["Ada", "Tea"], "by key no more")
    w.click(".favourites", text="Tea", button=3)
    w.click("[role=menu]", text="Use as home page")
    app.wait(lambda: ':page "Tea"' in app.read(CONFIG) and '"Contents"' in app.read(CONFIG), "the home page")
    w.press("Escape")
    w.press("g")
    w.press("h")
    shows(app, w, ["green"])


def test_the_title_offers_what_a_row_does(apps):
    app = begin(apps, TEXT, **{CONFIG: MINE.replace('"Ferry" ', "")}, **FEW)
    w = app.main
    w.click(".mark.PageLink")
    shows(app, w, ["ferry times", "bus"])
    w.click(".split .title", button=3)
    w.click("[role=menu]", text="Add to favorites")
    expect(app, lambda: names(w), ["Ada", "Tea", "Ferry"], "from its title")


def test_a_favourite_is_dragged_to_its_place(apps):
    app = begin(apps, TEXT, **{CONFIG: MINE}, **FEW)
    w = app.main
    expect(app, lambda: names(w), ["Ferry", "Ada", "Tea"], "as they stand there")
    w.drag(".favourites > div:nth-child(1)", {"selector": ".favourites > div:nth-child(3)", "at": (0.5, 0.9)})
    expect(app, lambda: names(w), ["Ada", "Tea", "Ferry"], "the first is the last")
    app.wait(lambda: '["Ada" "Tea" "Ferry"]' in app.read(CONFIG), "in the file too")
    w.drag(".favourites > div:nth-child(3)", {"selector": ".favourites > div:nth-child(1)", "at": (0.5, 0.1)})
    expect(app, lambda: names(w), ["Ferry", "Ada", "Tea"], "and the first again")
    assert tabs(w) == ["*Journals"], "a drag opens nothing"


def test_a_list_that_changes_while_one_is_dragged(apps):
    """what the hand took is put down, not what stands at its number by then"""
    app = begin(apps, TEXT, **{CONFIG: MINE}, **FEW)
    w = app.main
    expect(app, lambda: names(w), ["Ferry", "Ada", "Tea"], "as they stand there")
    at = lambda nth, down: w.locate(f".favourites > div:nth-child({nth})", at=(0.5, down))
    w.activate()
    w.screen.move(*at(1, 0.5))
    w.screen.button(True)
    try:
        w.screen.move(*at(2, 0.8))
        write(app.graph, CONFIG, MINE.replace('"Ferry" "Ada"', '"Contents" "Ferry" "Ada"'))
        expect(app, lambda: names(w), ["Contents", "Ferry", "Ada", "Tea"], "another program put one before them")
        w.screen.move(*at(4, 0.9))
    finally:
        w.screen.button(False)
    expect(app, lambda: names(w), ["Contents", "Ada", "Tea", "Ferry"], "the one he took")


def test_the_home_page_opens_with_nothing_to_restore(apps):
    app = boot(apps, apps.graph({JOURNAL: TEXT, CONFIG: '{:default-home {:page "Ada"}}', **FEW}))
    shows(app, app.main, ["ada"])


def test_what_another_program_writes_there_is_seen(apps):
    app = begin(apps, TEXT, **{CONFIG: MINE}, **FEW)
    w = app.main
    expect(app, lambda: names(w), ["Ferry", "Ada", "Tea"], "as they stand there")
    write(app.graph, CONFIG, MINE.replace('"Ada" ', ""))
    expect(app, lambda: names(w), ["Ferry", "Tea"], "at once")
    write(app.graph, CONFIG, '{:favorites ["Ferry" ')  # S184: broken
    still(app)
    w.click(".mark.PageLink")
    w.press("ctrl+shift+f")
    app.wait(lambda: any("config.edn" in n for n in notices(w)), "he is told that nothing was changed")
    assert app.read(CONFIG) == '{:favorites ["Ferry" '


def by_command(app, w, words, name=None):
    w.press("ctrl+shift+p")
    w.type(words)
    app.wait(lambda: (w.js("[...document.querySelectorAll('.picker [role=option]')].map(o => o.textContent)") or [""])[0].startswith(name or "") and (name or w.js("document.querySelectorAll('.picker [role=option]').length") == 1), "such a command")
    w.press("Return")


def test_a_block_becomes_a_favourite_and_leads_there(apps):  # chapter 07
    app = begin(apps, TEXT + "- two of them\n", **{CONFIG: MINE}, **FEW)
    w = app.main
    in_text(w, "two of", at=(0, 0.5))
    by_command(app, w, "block favor")
    expect(app, lambda: names(w), ["Ferry", "Ada", "Tea", "two of them"], "by its words, in the row of the others")
    app.wait(lambda: "  id:: " in app.read(JOURNAL), "it has an identity now")
    own = app.read(JOURNAL).split("  id:: ")[1].strip()
    app.wait(lambda: f'"Tea" "{own}"]' in app.read(CONFIG), "in the settings, as Logseq has it")
    w.click(".favourites", text="Ada")
    shows(app, w, ["ada"])
    w.click(".favourites", text="two of them")
    app.wait(lambda: "two of them" in rows(w), "it leads there")
    w.click(".favourites", text="two of them", button=3)
    w.click("[role=menu]", text="Remove from favorites")
    expect(app, lambda: names(w), ["Ferry", "Ada", "Tea"], "no more")
    app.wait(lambda: app.read(CONFIG) == MINE, "the settings are as they were")


def levels(w):
    """each row with the level it stands on"""
    return w.js("[...document.querySelectorAll('.favourites > div')].map(d => d.style.getPropertyValue('--level') + ' ' + d.innerText.trim())")


def in_menu(w, words):
    w.js("document.querySelector('.over-part .picture').click()")
    w.click("[role=menu]", text=words)


ARRANGED = '{:favorites ["Ada"]\n :tine/favorites-page "Kept"}\n'
KEPT = "tine.favorites:: true\n\n- [[Ferry]]\n- Work\n\t- [[Ada]]\n\t- [[Tea]]\n- [[Nobody]]\n"


def test_new_group_is_made_once_and_keeps_what_is_typed_meanwhile(apps, tmp_path):
    gate = tmp_path / "answer"
    app = start(apps, {JOURNAL: "- here\n", CONFIG: MINE, **FERRY, **FEW}, TINE_TEST_HELD_ASKED=f"Favorites 50:{gate}")
    w = app.main
    expect(app, lambda: names(w), ["Ferry", "Ada", "Tea"], "the list")
    end_of(w, "here")
    in_menu(w, "New group")
    w.type("Work")
    w.press("Return")
    try:
        app.wait(lambda: "trial: asked" in app.log(), "looking for the first free page")
        w.js("document.querySelector('.new-heading').click()")
        app.wait(lambda: "already in progress" in w.js("document.body.innerText"), "the command is still going")
        w.type("!")
    finally:
        gate.touch()
    app.wait(lambda: "- here!" in app.read(JOURNAL), "what he typed meanwhile")
    app.wait(lambda: (app.graph / "pages/Favorites.md").exists(), "the page was made")
    assert app.read("pages/Favorites.md").count("- Work") == 1


def test_a_first_heading_makes_the_page_that_arranges_them(apps):  # chapter 07
    app = begin(apps, TEXT, **{CONFIG: MINE}, **FEW)
    w = app.main
    expect(app, lambda: names(w), ["Ferry", "Ada", "Tea"], "the list")
    in_menu(w, "New group")
    w.type("Work")
    w.press("Return")
    expect(app, lambda: levels(w), ["0 Ferry", "0 Ada", "0 Tea", "0 Work"], "all are kept, and the heading")
    app.wait(lambda: any("no longer follows" in n for n in notices(w)), "he is told what it means for Logseq")
    app.wait(lambda: app.read("pages/Favorites.md") == "tine.favorites:: true\n\n- [[Ferry]]\n- [[Ada]]\n- [[Tea]]\n- Work\n", "an ordinary page")
    app.wait(lambda: ':tine/favorites-page "Favorites"' in app.read(CONFIG) and '["Ferry" "Ada" "Tea"]' in app.read(CONFIG), "named in the settings; Logseq's list is as it was")
    w.drag(".favourites > div:nth-child(2)", {"selector": ".favourites > div:nth-child(4)", "at": (0.5, 0.8)})
    expect(app, lambda: levels(w), ["0 Ferry", "0 Tea", "0 Work", "1 Ada"], "under the heading")
    w.drag(".favourites > div:nth-child(3)", {"selector": ".favourites > div:nth-child(1)", "at": (0.5, 0.1)})
    expect(app, lambda: levels(w), ["0 Work", "1 Ada", "0 Ferry", "0 Tea"], "a heading goes with what is under it")
    app.wait(lambda: app.read("pages/Favorites.md") == "tine.favorites:: true\n\n- Work\n\t- [[Ada]]\n- [[Ferry]]\n- [[Tea]]\n", "in the file")


def test_what_is_written_on_that_page_shows_and_the_other_way_round(apps):
    app = begin(apps, TEXT, **{CONFIG: ARRANGED, "pages/Kept.md": KEPT}, **FEW)
    w = app.main
    expect(app, lambda: levels(w), ["0 Ferry", "0 Work", "1 Ada", "1 Tea", "0 Nobody"], "the page alone decides")
    w.click(".mark.PageLink")
    shows(app, w, ["ferry times", "bus"])
    w.press("ctrl+shift+f")
    expect(app, lambda: levels(w), ["0 Work", "1 Ada", "1 Tea", "0 Nobody"], "it was one, and is none now")
    w.press("ctrl+shift+f")
    expect(app, lambda: levels(w), ["0 Work", "1 Ada", "1 Tea", "0 Nobody", "0 Ferry"], "again")
    w.click(".favourites .favourites-head")
    expect(app, lambda: levels(w), ["0 Work", "0 Nobody", "0 Ferry"], "folded")
    app.wait(lambda: "- Work\n  collapsed:: true\n" in app.read("pages/Kept.md"), "there too")
    write(app.graph, "pages/Kept.md", app.read("pages/Kept.md").replace("Work", "Work and play"))
    expect(app, lambda: levels(w), ["0 Work and play", "0 Nobody", "0 Ferry"], "another program wrote")
    w.click(".favourites .favourites-head")
    expect(app, lambda: levels(w), ["0 Work and play", "1 Ada", "1 Tea", "0 Nobody", "0 Ferry"], "unfolded")
    w.click(".favourites .favourites-head", button=3)
    w.click("[role=menu]", text="Remove the group")
    expect(app, lambda: levels(w), ["0 Ada", "0 Tea", "0 Nobody", "0 Ferry"], "what was under it stays")
    app.wait(lambda: app.read("pages/Kept.md") == "tine.favorites:: true\n\n- [[Ada]]\n- [[Tea]]\n- [[Nobody]]\n- [[Ferry]]\n", "in the file")
    assert app.read(CONFIG) == ARRANGED, "Logseq's list is written only when he says so"
    in_menu(w, "Give Logseq the list")
    w.click("[role=dialog] .yes")
    app.wait(lambda: app.read(CONFIG) == ARRANGED.replace('"Ada"', '"Ada" "Tea" "Nobody" "Ferry"'), "now it has them")


def test_a_heading_half_retyped_and_a_drag_under_it_both_hold(apps):  # S076
    app = begin(apps, TEXT, **{CONFIG: ARRANGED, "pages/Kept.md": KEPT + "- my own note\n"}, **FEW)
    w = app.main
    w.press("ctrl+k")
    w.type("Kept")
    w.press("Return")
    app.wait(lambda: "Work" in rows(w), "the page")
    in_text(w, "Work", at=(1, 0.5))
    w.press("End")
    w.type(" and pl")
    w.drag(".favourites > div:nth-child(1)", {"selector": ".favourites > div:nth-child(2)", "at": (0.5, 0.8)})
    app.wait(lambda: "1 Ferry" in levels(w), "it is under it")
    in_text(w, "Work and pl", at=(1, 0.5))
    w.press("End")
    w.type("ay")
    app.wait(lambda: outline(app.read("pages/Kept.md"))[-6:] == ["Work and play", "  [[Ada]]", "  [[Tea]]", "  [[Ferry]]", "[[Nobody]]", "my own note"], "both, and his note")


def test_favorites_page_exports_beyond_1000_rows(apps):
    """07: 'While it exists, it alone decides the favorites, and `:favorites` is written only by the hand-over command: page links, flattened, in order, and the block ids that were already there.'"""
    notes = "".join(f"\t- note {n}\n" for n in range(1, 1000))
    big = f"tine.favorites:: true\n\n- [[Ferry]]\n- Archive\n  collapsed:: true\n{notes}- [[Ada]]\n"
    app = begin(apps, TEXT, **{CONFIG: ARRANGED, "pages/Kept.md": big}, **FEW)
    w = app.main
    expect(app, lambda: levels(w)[:2], ["0 Ferry", "0 Archive"], "the favorites page loaded")
    in_menu(w, "Give Logseq the list")
    w.click("[role=dialog] .yes")
    app.wait(lambda: '"Ferry"' in app.read(CONFIG), "hand-over wrote config.edn")
    assert '"Ada"' in app.read(CONFIG), f"row 1002 ([[Ada]]) was truncated on export:\n{app.read(CONFIG)}"
    assert "0 Ada" in levels(w), f"row 1002 ([[Ada]]) was dropped from the sidebar:\n{levels(w)}"


def test_the_favourite_of_a_deleted_page_goes_and_comes_back_with_it(apps):
    """07: "A page is deleted. ... A favorite stays only if its name still lives on, for instance in links." """
    app = begin(apps, TEXT, **{CONFIG: MINE}, **FEW)
    w = app.main
    w.click(".favourites", text="Ada")
    shows(app, w, ["ada"])
    by_command(app, w, "delete page", "Delete page")
    w.click("[role=dialog] .yes")
    expect(app, lambda: names(w), ["Ferry", "Tea"], "nothing is called Ada any more")
    w.press("ctrl+z")
    expect(app, lambda: names(w), ["Ferry", "Ada", "Tea"], "the page is back, and it is a favourite")
    w.click(".favourites", text="Ferry")
    shows(app, w, ["ferry times", "bus"])
    by_command(app, w, "delete page", "Delete page")
    w.click("[role=dialog] .yes")
    app.wait(lambda: not (app.graph / "pages/Ferry.md").exists(), "deleted")
    still(app)
    assert names(w) == ["Ferry", "Ada", "Tea"], "a link still says its name"
    assert app.read(CONFIG) == MINE
