"""What links to a page, under it (chapter 04; design/15 and 17)."""
import time

import pytest

from test_crash import restart
from test_queries import picture
from tinekit import *

pytestmark = pytest.mark.needs("window")

GARDEN = "- beds\n"
SOIL = "- dry year\n\t- the [[Garden]] suffers\n\t\t- below it\n- #Garden again\n- nothing\n"
DAY = "journals/2020_01_02.md"
FILES = {"pages/Garden.md": GARDEN, "pages/Soil.md": SOIL, DAY: "- TODO dig in [[Garden]]\n"}


def foot(window):
    """what stands between the rows, from top to bottom: heads, pages, ways"""
    return window.js("[...document.querySelectorAll('.references:not(.unlinked) .list-name, .group .page, .way')].map(e => (e.matches('.list-name') ? e.title : e.innerText).trim().replace(/\\n+/g, ' > '))")


def begin(apps, **files):
    all_files = {JOURNAL: "- see [[Garden]]\n", **FILES, **files}
    app = start(apps, {name: text for name, text in all_files.items() if text is not None})
    app.main.click(".mark.PageLink", text="Garden")
    return app


def test_days_first_then_pages_and_the_way_down(apps):
    app = begin(apps)
    today = f"{TODAY:%b} "
    expect(app, lambda: [f if i != 1 else f[:4] for i, f in enumerate(foot(app.main))], ["4 linked references", today, "Jan 2nd, 2020", "Soil", "dry year"], "the list under the page")
    shows(app, app.main, ["beds"])
    wanted = ["beds", "see Garden", "TODO dig in Garden", "the Garden suffers", "below it", "#Garden again"]
    expect(app, lambda: rows(app.main), wanted, "the page and what refers to it")
    app.main.settle()
    assert app.main.js("document.querySelector('.column .cm-scroller').scrollTop") == 0, "the page stands at its top"


def test_written_where_it_is_shown(apps):
    app = begin(apps)
    end_of(app.main, " again")
    app.type(" and again")
    app.wait(lambda: "- #Garden again and again\n" in app.read("pages/Soil.md"), "the words are in the page they stand on")


def test_a_link_taken_away_elsewhere_leaves_the_list(apps):
    app = begin(apps)
    expect(app, lambda: foot(app.main)[:1], ["4 linked references"], "all of them")
    write(app.graph, "pages/Soil.md", SOIL.replace("#Garden again", "weeds again"))
    expect(app, lambda: foot(app.main)[:1], ["3 linked references"], "one less")
    assert "weeds again" not in rows(app.main)


def test_what_was_folded_is_folded_after_a_restart(apps):
    app = begin(apps)
    app.wait(lambda: "Soil" in foot(app.main), "the list")
    app.main.click(".group:has(.page) .fold[aria-label$='Soil']")
    app.wait(lambda: "Garden again" not in rows(app.main), "what is on Soil is folded")
    time.sleep(1)  # the arrangement is written at the next pause
    app.close()
    app = restart(apps, app)
    app.wait(lambda: "Soil" in foot(app.main), "the list")
    assert "Garden again" not in rows(app.main)


def test_folded_in_one_column_it_is_folded_in_the_other(apps):
    """how the list of a page is left is kept once for a window: the head and the rows say the same wherever the page stands"""
    app = begin(apps)
    w = app.main
    app.wait(lambda: "Soil" in foot(w), "the list")
    w.click(".mark.PageLink", text="Garden", mods=("shift",))  # in the side bar
    app.wait(lambda: rows(w).count("#Garden again") == 2, "the page stands twice")
    w.click(".group:has(.page) .fold[aria-label$='Soil']")
    app.wait(lambda: "#Garden again" not in rows(w), "what is on Soil is folded in both")
    w.click(".references:not(.unlinked) .list-name")
    app.wait(lambda: foot(w) == ["4 linked references"] * 2, "the whole list is folded in both")


def test_folded_it_still_counts(apps):
    app = begin(apps)
    expect(app, lambda: foot(app.main)[:1], ["4 linked references"], "all of them")
    app.main.click(".references:not(.unlinked) .list-name")
    app.wait(lambda: "Garden again" not in "".join(rows(app.main)), "folded")
    write(app.graph, "pages/Soil.md", SOIL.replace("#Garden again", "weeds again"))
    expect(app, lambda: foot(app.main), ["3 linked references"], "nothing but the number, and that is right")
    app.main.click(".references:not(.unlinked) .list-name")
    app.wait(lambda: "dry year" in foot(app.main) and "TODO dig in Garden" in rows(app.main), "the list")
    assert "Garden again" not in "".join(rows(app.main)), "as it is now"


def test_narrowed_as_the_page_says(apps):
    app = begin(apps, **{"pages/Garden.md": 'filters:: {"todo" true}\n\n- beds\n'})
    expect(app, lambda: foot(app.main), ["1 linked reference", "Jan 2nd, 2020"], "only the task")


def test_a_parent_opened_in_place(apps):
    app = begin(apps)
    app.wait(lambda: "dry year" in foot(app.main), "the way down")
    app.main.click(".way button", text="dry year")
    app.wait(lambda: "dry year" in rows(app.main), "the parent stands there")
    assert app.read("pages/Soil.md") == SOIL


def narrow(app, words, line):
    """one choice in the box of filters, which stays for the next"""
    app.type(words)
    app.wait(lambda: (app.main.js("document.querySelector('.picker [aria-selected=true], [role=option][aria-selected=true]')?.innerText") or "").startswith(line), f"{line} is offered")
    app.press("Return")


def test_narrowed_by_the_box_and_kept_on_the_page(apps):
    app = begin(apps)
    expect(app, lambda: foot(app.main)[:1], ["4 linked references"], "all of them")
    app.main.click(".references .narrow")
    narrow(app, "TODO", "TODO")
    app.press("Escape")
    expect(app, lambda: foot(app.main), ["1 linked reference", "Jan 2nd, 2020"], "only the task")
    app.wait(lambda: "filters:: " in app.read("pages/Garden.md"), "the page says by what")
    assert app.read("pages/Garden.md").endswith(GARDEN)
    app.main.click(".references .narrow")
    narrow(app, "TODO", "with TODO")
    app.press("Escape")
    expect(app, lambda: foot(app.main)[:1], ["3 linked references"], "all but the task")
    app.wait(lambda: 'filters:: {"todo" false}' in app.read("pages/Garden.md"), "the page says that too")
    app.main.click(".references .narrow")
    narrow(app, "TODO", "without TODO")
    app.press("Escape")
    expect(app, lambda: foot(app.main)[:1], ["4 linked references"], "all again")
    app.wait(lambda: app.read("pages/Garden.md") == GARDEN, "and nothing is left on the page")


def test_a_page_with_nothing_on_it_gets_no_file_by_narrowing(apps):
    app = begin(apps, **{"pages/Garden.md": None})
    expect(app, lambda: foot(app.main)[:1], ["4 linked references"], "all of them")
    app.main.click(".references .narrow")
    narrow(app, "TODO", "TODO")
    app.press("Escape")
    expect(app, lambda: foot(app.main)[:1], ["1 linked reference"], "only the task")
    time.sleep(1)
    assert not (app.graph / "pages/Garden.md").exists()


def test_a_choice_holds_however_fast_the_box_is_closed(apps):
    many = "".join(f"- [[Garden]] and [[Name {i}]]\n" for i in range(20_000))  # the core needs a moment for what is named there
    config = "{:ref/linked-references-collapsed-threshold 100000}\n"
    app = begin(apps, **{"pages/Many.md": many, "logseq/config.edn": config})
    expect(app, lambda: foot(app.main)[:1], ["20,004 linked references"], "all of them")
    app.main.click(".references .narrow")
    app.type("TODO")
    app.press("Return", "Escape")
    expect(app, lambda: foot(app.main)[:1], ["1 linked reference"], "chosen, though the box is closed")
    app.wait(lambda: 'filters:: {"todo" true}' in app.read("pages/Garden.md"), "and on the page")


def test_a_long_way_down_makes_no_page_wider_than_its_split(apps):
    long = "a parent with so many words that no narrow split has room for all of them in one line"
    app = begin(apps, **{"pages/Long.md": f"- {long}\n\t- under it [[Garden]]\n"})
    w = app.main
    w.press("F6")
    app.wait(lambda: w.js("document.querySelectorAll('.split').length") == 2, "two splits")
    w.js("document.querySelector('.split').style.cssText = 'flex: 0 0 290px'")
    app.wait(lambda: any(long[:20] in f for f in foot(w)), "the way down")
    w.settle()
    wide = w.js("(s => [s.scrollWidth, s.clientWidth])(document.querySelector('.split .cm-scroller'))")
    assert wide[0] <= wide[1], wide


def test_a_query_in_the_list_is_named_and_leads_to_its_answer(apps):
    """nothing is asked in a list of links; its signs would look like broken text"""
    query = '{{query (task TODO) {:title "Open work"}}}'
    app = begin(apps, **{"pages/Plan.md": f"- {query}\n- {{{{query (task DONE)}}}}\n", DAY: "- of [[Garden]] {{embed [[Plan]]}}\n", "pages/Soil.md": f"- TODO dig\n- [[Garden]] {query}\n", JOURNAL: "- [[Garden]]\n"})
    w = app.main
    named = lambda: w.js("[...document.querySelectorAll('.query')].map(q => q.innerText.trim().replace(/\\s+/g, ' '))")
    hint = "isn't answered in a list"
    expect(app, named, [f"Open work {hint}", f"Query {hint}", f"Open work {hint}"], "each by its title")
    picture(app, "named")
    texts = rows(w)
    assert query not in texts and "{{query (task DONE)}}" not in texts, texts
    w.click(".query .query-name", text="Query")
    app.wait(lambda: w.js("document.querySelector('.split .title')?.dataset.title") == "Plan", "its page")
    expect(app, lambda: w.js("[...document.querySelectorAll('.query .count')].map(c => c.innerText)"), ["1 result", "0 results"], "answered there")
    picture(app, "plan")
    assert w.js("[...document.querySelectorAll('.selected')].map(r => r.innerText.trim().split('\\n')[0])") == ["Query"], "and it is the one that is selected"
    w.press("Return")
    app.wait(lambda: "{{query (task DONE)}}" in rows(w), "Enter leads into its words")


# ---- a block is moved from the list onto the page
A = "6a3f0c1e-0051-4c2b-9d5a-7e10b2c40051"
LINKED = f"- dry year\n\t- the [[Garden]] suffers\n\t  id:: {A}\n\t\t- below it\n- #Garden again\n- nothing\n"
MOVE = "Move to the end of Garden"
FURTHER = "Move or sort…"
MENU = "[...document.querySelectorAll('[role=menuitem] span:first-child')].map(e => e.textContent)"


def pull(app, w, text, where=""):
    """by the menu of its bullet; `text`: its first word"""
    app.wait(lambda: any(text in r for r in rows(w)), f"{text} is shown")
    w.click(f"{where} .cm-line", text=text, at=(-0.5, 0.5), button=3)
    w.click("[role=menuitem]", text=FURTHER)
    app.wait(lambda: MOVE in w.js(MENU), "the menu offers it")
    w.click("[role=menuitem]", text=MOVE)


def test_a_block_moves_onto_the_page_and_one_undo_puts_it_back(apps):
    app = begin(apps, **{"pages/Soil.md": LINKED, "pages/Tea.md": f"- see (({A}))\n"})
    w = app.main
    expect(app, lambda: foot(w)[:1], ["4 linked references"], "all of them")
    pull(app, w, "the ")
    has(app, ["beds", "the [[Garden]] suffers", "  below it"], "pages/Garden.md")
    has(app, ["dry year", "#Garden again", "nothing"], "pages/Soil.md")
    assert f"id:: {A}" in app.read("pages/Garden.md"), "the same block, to which links lead"
    shows(app, w, ["beds", "the Garden suffers", "below it"])
    expect(app, lambda: foot(w)[:1], ["3 linked references"], "it has left the list")
    assert sum("suffers" in r for r in rows(w)) == 1
    w.press("ctrl+z")
    app.wait(lambda: app.read("pages/Soil.md") == LINKED, "one Undo puts it back, to the byte")
    app.wait(lambda: app.read("pages/Garden.md") == GARDEN, "and takes it off the page")
    expect(app, lambda: foot(w)[:1], ["4 linked references"], "it is in the list again")
    shows(app, w, ["beds"])


@pytest.mark.parametrize("delay", ["0", "300"])
def test_who_writes_in_the_entry_goes_along(apps, delay):
    """by the list of commands; the letters right behind it go into the block where it stands now"""
    app = start(apps, {JOURNAL: "- see [[Garden]]\n", **FILES}, answer_ms=delay)
    w = app.main
    w.click(".mark.PageLink", text="Garden")
    end_of(w, "below it")
    w.press("shift+Tab", "ctrl+z")  # the section's edge: nothing happens
    end_of(w, "suffers")
    w.press("ctrl+shift+p")
    w.type("onto the page")
    w.press("Return")
    w.type("xy")
    has(app, ["beds", "the [[Garden]] suffersxy", "  below it"], "pages/Garden.md")
    shows(app, w, ["beds", "the [[Garden]] suffersxy", "below it"])
    assert sum("suffers" in r for r in rows(w)) == 1, rows(w)
    w.press("ctrl+z", "ctrl+z")
    app.wait(lambda: app.read("pages/Soil.md") == SOIL and app.read("pages/Garden.md") == GARDEN, "both steps are taken back")


def test_a_chosen_entry_goes_along_chosen(apps):
    app = begin(apps)
    w = app.main
    end_of(w, "again")
    w.press("Escape", "ctrl+shift+p")
    w.type("onto the page")
    w.press("Return")
    has(app, ["beds", "#Garden again"], "pages/Garden.md")
    shows(app, w, ["beds", "#Garden again"])
    app.wait(lambda: sum("again" in r for r in rows(w)) == 1, "it stands in the list no more")
    w.press("Tab")
    has(app, ["beds", "  #Garden again"], "pages/Garden.md")


def test_in_the_side_bar_it_goes_onto_the_page_there(apps):
    app = start(apps, {JOURNAL: "- see [[Garden]]\n- and [[Tea]]\n", "pages/Tea.md": "- green\n", **FILES})
    w = app.main
    w.click(".mark.PageLink", text="Garden", mods=("shift",))
    app.wait(lambda: "beds" in own_rows(w, ".parked"), "Garden in the side bar")
    w.click(".split .mark.PageLink", text="Tea")
    app.wait(lambda: own_rows(w, ".split") == ["green"], "another page in the split")
    pull(app, w, "the ", ".parked")
    has(app, ["beds", "the [[Garden]] suffers", "  below it"], "pages/Garden.md")
    expect(app, lambda: own_rows(w, ".parked"), ["beds", "the Garden suffers", "below it"], "the side bar")
    assert app.read("pages/Tea.md") == "- green\n"
    w.press("ctrl+z")
    app.wait(lambda: app.read("pages/Soil.md") == SOIL and app.read("pages/Garden.md") == GARDEN, "put back")


def test_the_same_page_in_split_and_side_bar(apps):
    """the cursor goes on in the column in which it was"""
    app = start(apps, {JOURNAL: "- see [[Garden]]\n", **FILES})
    w = app.main
    w.click(".mark.PageLink", text="Garden", mods=("shift",))
    app.wait(lambda: "beds" in own_rows(w, ".parked"), "Garden in the side bar")
    w.click(".split .mark.PageLink", text="Garden")
    app.wait(lambda: own_rows(w, ".split") == ["beds"], "and in the split")
    app.wait(lambda: sum("again" in r for r in rows(w)) == 2, "both lists")
    w.wheel(5, ".parked")  # the box ends above the entry
    w.settle()  # no row moves away under the mouse
    w.click(".parked .cm-line", text="again", at=(1, 0.5))
    w.press("End", "ctrl+shift+p")
    w.type("onto the page")
    w.press("Return")
    w.type("!")
    has(app, ["beds", "#Garden again!"], "pages/Garden.md", SLOWLY)
    assert w.js("document.activeElement.closest('.parked') !== null"), "one is still in the side bar"
    expect(app, lambda: own_rows(w, ".split"), ["beds", "#Garden again!"], "the split")


@pytest.mark.parametrize("chosen", [False, True])
def test_what_stands_under_an_entry_goes_alone(apps, chosen):
    """the page is in the split, too, and the cursor stays in the column in which it was"""
    app = start(apps, {JOURNAL: "- see [[Garden]]\n", **FILES})
    w = app.main
    w.click(".split .mark.PageLink", text="Garden")
    app.wait(lambda: own_rows(w, ".split") == ["beds"], "in the split")
    w.click(".tab.front", button=3)
    w.click("[role=menuitem]", text="Open in sidebar")
    app.wait(lambda: sum("below it" in r for r in rows(w)) == 2 and own_rows(w, ".parked") == ["beds"], "and in the side bar")
    w.settle()  # no row moves away under the mouse
    w.click(".parked .cm-line", text="below it", at=(1, 0.5))
    w.press("End", *(["Escape"] if chosen else []), "ctrl+shift+p")
    w.type("onto the page")
    w.press("Return")
    has(app, ["beds", "below it"], "pages/Garden.md")
    has(app, ["dry year", "  the [[Garden]] suffers", "#Garden again", "nothing"], "pages/Soil.md")
    expect(app, lambda: own_rows(w, ".parked"), ["beds", "below it"], "the side bar")
    assert w.js("document.activeElement.closest('.parked') !== null"), "one is still in the side bar"
    if chosen:
        w.press("Tab")
        has(app, ["beds", "  below it"], "pages/Garden.md")
    else:
        w.type("!")
        has(app, ["beds", "below it!"], "pages/Garden.md")


def test_onto_a_page_without_a_file_and_onto_a_day(apps):
    app = begin(apps, **{"pages/Garden.md": None, "pages/Plan.md": f"- on [[{TODAY:%b} {TODAY.day}{'th' if 10 < TODAY.day < 14 else {1: 'st', 2: 'nd', 3: 'rd'}.get(TODAY.day % 10, 'th')}, {TODAY.year}]]\n"})
    w = app.main
    pull(app, w, "the ")
    has(app, ["the [[Garden]] suffers", "  below it"], "pages/Garden.md")
    w.press("alt+Left")
    app.wait(lambda: "Plan" in foot(w), "today's own list")
    w.click(".cm-line", text="on ", at=(-0.5, 0.5), button=3)
    w.click("[role=menuitem]", text=FURTHER)
    w.click("[role=menuitem]", text="Move to the end of ")
    app.wait(lambda: outline(app.read(JOURNAL))[1:2] and outline(app.read(JOURNAL))[1].startswith("on [["), "at the end of today")


def test_only_in_the_list_is_it_offered(apps):
    app = begin(apps, **{"pages/Soil.md": "tags:: [[Garden]]\n\n- nothing\n"})
    w = app.main
    app.wait(lambda: "Soil" in foot(w), "the list")
    w.click(".cm-line", text="beds", at=(-0.2, 0.5), button=3)
    w.click("[role=menuitem]", text=FURTHER)
    app.wait(lambda: "Indent" in w.js(MENU), "the menu where it would be")
    assert not [e for e in w.js(MENU) if e.startswith("Move to the end")]
    w.press("Escape")
    end_of(w, "beds")
    w.press("ctrl+shift+p")
    w.type("onto the page")
    app.wait(lambda: "No command has this name" in w.js("document.body.innerText"), "nor in the list of commands")
    w.press("Return", "Escape")
    w.settle()
    assert app.read("pages/Garden.md") == GARDEN


@pytest.mark.parametrize("way", ["menu", "list"])
def test_the_view_stays_where_one_reads(apps, way):
    """whoever has the cursor in an entry far down moves it, and reads on there; the next letter brings the block to sight"""
    many = "".join(f"- entry {n:02} of [[Garden]]\n" for n in range(40))  # so many that the page goes on below: at its very end nothing can stand still
    app = begin(apps, **{"pages/Garden.md": GARDEN, "pages/Soil.md": many})
    w = app.main
    top = lambda n: w.js(f"[...document.querySelectorAll('.cm-line')].find(e => e.innerText.includes('entry {n}'))?.getBoundingClientRect().top ?? null")
    for _ in range(40):
        if (top(10) or 999) < 400:
            break
        w.wheel(3, ".split .column")
        w.settle()
    end_of(w, "entry 12")
    before = top(10)
    if way == "menu":
        pull(app, w, "entry 12")
    else:
        w.press("ctrl+shift+p")
        w.type("onto the page")
        w.press("Return")
    app.wait(lambda: "entry 12" in app.read("pages/Garden.md"), "it is on the page")
    app.wait(lambda: (top(12) or -1) < 0, "and has left the list, for the end of the page above")
    w.settle()
    assert abs(top(10) - before) < 2, "what stood above it stands still"
    w.type("!")
    app.wait(lambda: "entry 12 of [[Garden]]!" in app.read("pages/Garden.md"), "one writes in it where it stands now")
    app.wait(lambda: (top(12) or -1) > 0, "and sees it")
