"""How the answer of a query looks (chapter 08): chosen from its menu, kept as properties of its block, and one step to undo each."""
import time

import pytest

from test_queries import answers, begin, heads, picture
from tinekit import *

pytestmark = pytest.mark.needs("window")

QUERY = "{{query (task TODO)}}"
WORK = {
    JOURNAL: f"- {QUERY}\n- after\n",
    "pages/Shed.md": "- TODO [#A] mend #wood\n  cost:: 10\n\t- the blue one\n- TODO nail #wood #iron\n  cost:: about 5\n",
    "pages/Soil.md": "- TODO [#B] dig\n  cost:: 2.5\n",
}


def work(apps, *lines, **files):
    """a graph whose query says this of its look; answers with the app when the results are there"""
    said = "".join(f"  {line}\n" for line in lines)
    app = boot(apps, apps.graph({**WORK, JOURNAL: f"- {QUERY}\n{said}- after\n", **files}))
    app.wait(lambda: any("3 results" in h for h in heads(app.main)), "the results")
    return app


def choose(app, words, which=".query"):
    """an entry of the menu in the query's head"""
    app.main.click(f"{which} .picture")
    app.wait(lambda: app.main.js("document.querySelector('.menu') !== null"), "the menu")
    app.main.click(".menu button", text=words)


def file(app, *lines):
    """the query's block says just this of its look"""
    wanted = f"- {QUERY}\n" + "".join(f"  {line}\n" for line in lines) + "- after\n"
    expect(app, lambda: app.read(JOURNAL), wanted, "the file")


def cells(window):
    """what the table says, without the boxes of tasks"""
    return window.js("[...document.querySelectorAll('.answer-table tr')].map(r => [...r.children].map(c => c.innerText.trim().replace(/^[☐☑]/, '').replace(/\\s+/g, ' ')))")


def tasks(window):
    """the results as they stand in a list, one after the other"""
    return [row for row in rows(window) if row.startswith(("TODO", "DONE", "DOING"))]


def groups(window):
    return window.js("[...document.querySelectorAll('.of-answer')].map(g => [...g.children].slice(1).map(c => c.innerText.trim()).filter(t => t).join(' '))")


HEAD = ["Text", "State", "Priority", "Tags", "Page", "cost"]
ROWS = [["mend #wood", "TODO", "A", "wood", "Shed", "10"], ["nail #wood #iron", "TODO", "", "wood, iron", "Shed", "about 5"], ["dig", "TODO", "B", "", "Soil", "2.5"]]


def test_a_table_and_back(apps):
    app = work(apps)
    in_text(app.main, "after")
    choose(app, "As a table")
    expect(app, lambda: cells(app.main), [HEAD, *ROWS], "the table")
    file(app, "tine.view:: table")
    picture(app, "table")
    choose(app, "As a list")
    expect(app, lambda: tasks(app.main), ["TODO [#A] mend #wood", "TODO nail #wood #iron", "TODO [#B] dig"], "the list")
    file(app)
    app.press("ctrl+z")
    expect(app, lambda: len(cells(app.main)), 4, "a table again")
    app.press("ctrl+z")
    file(app)


def test_who_only_looks_at_a_table_changes_nothing(apps):
    """a heading sorts it while one looks; a result and a page are gone to; the files stay as they are"""
    app = work(apps, "tine.view:: table")
    before = {name: app.read(name) for name in ("pages/Shed.md", "pages/Soil.md", JOURNAL)}
    by = lambda: [row[5] for row in cells(app.main)[1:]]
    stands = "(() => { const all = [...document.querySelectorAll('.answer-table th button')]; const b = all.find(b => b.innerText.trim() === 'cost'); window.__cost ??= b; return [b === window.__cost, b.getBoundingClientRect().top]; })()"
    app.main._drawn_at(".answer-table th button", text="cost")  # where it rests: what is first drawn gets its height a frame later
    where = app.main.js(stands)
    app.main.click(".answer-table th button", text="cost")
    expect(app, by, ["2.5", "10", "about 5"], "sorted by cost")
    app.wait(lambda: app.main.js("!!document.querySelector('.query .here')"), "it is said")
    assert app.main.js(stands) == where, "the same heading, at its place, for who presses it again"
    picture(app, "sorted-here")
    app.main.click(".answer-table th button", text="cost")
    app.wait(lambda: by()[0] != "2.5", "the other way round")
    app.main.click(".query .here button")
    expect(app, by, ["10", "about 5", "2.5"], "as before")
    app.main.click(".answer-table tbody tr:nth-child(3) .goes")
    expect(app, lambda: tasks(app.main), ["TODO [#B] dig"], "its page")
    assert {name: app.read(name) for name in before} == before


def test_columns_are_chosen(apps):
    app = work(apps, "tine.view:: table")
    w = app.main
    choose(app, "Columns…")
    for _ in ("State", "Priority", "Tags"):
        w.click(".chosen-rows li:nth-child(2) .picture[aria-label='Take away']")
    w.click(".chosen-rows li:nth-child(3) .picture[aria-label='Up']")
    picture(app, "columns")
    w.click(".dialog .yes")
    expect(app, lambda: cells(w)[0], ["Text", "cost", "Page"], "the columns")
    file(app, "tine.view:: table", "tine.columns:: title; cost; page")
    choose(app, "Columns…")
    w.click(".dialog .quiet", text="Add…")
    w.type("effort")
    app.wait(lambda: w.js("[...document.querySelectorAll('.picker [role=option]')].map(o => o.innerText).join()") == "effort", "a name that nobody has yet")
    w.press("Return")
    w.click(".dialog .yes")
    expect(app, lambda: cells(w)[0], ["Text", "cost", "Page", "effort"], "it stays, though no result has it")
    choose(app, "Columns…")
    w.click(".dialog .quiet", text="Remove all")
    expect(app, lambda: w.js("document.querySelector('.chosen-rows').innerText.trim()"), "None is chosen: only what a result is called is shown.", "none at once")
    w.click(".dialog .yes")
    expect(app, lambda: cells(w)[0], ["Text"], "only what it is called")
    choose(app, "Columns…")
    w.click(".dialog .quiet", text="All that the results have")
    expect(app, lambda: cells(w)[0], HEAD, "all")
    file(app, "tine.view:: table")


def test_a_table_of_logseqs_keeps_its_own_line(apps):
    app = work(apps, "query-table:: true", "query-properties:: [:block :cost]")
    w = app.main
    expect(app, lambda: cells(w)[:2], [["Text", "cost"], ["mend #wood", "10"]], "the table")
    choose(app, "Columns…")
    w.click(".chosen-rows li:first-child .picture[aria-label='Take away']")
    w.click(".dialog .yes")
    expect(app, lambda: cells(w)[0], ["cost"], "one column")
    file(app, "query-table:: true", "query-properties:: [:cost]")


def test_sorted_grouped_and_counted(apps):
    app = work(apps)
    w = app.main
    in_text(w, "after")
    choose(app, "Sort…")
    w.click(".dialog .quiet", text="Add…")
    w.type("cost")
    app.wait(lambda: w.js("document.querySelector('.picker [role=option]')?.innerText") == "cost", "the property is offered")
    w.press("Return")
    w.click(".chosen-rows .how")
    picture(app, "sort")
    w.click(".dialog .yes")
    file(app, "tine.sort:: cost desc")
    expect(app, lambda: tasks(w), ["TODO [#A] mend #wood", "TODO [#B] dig", "TODO nail #wood #iron"], "the most first, and words behind the numbers")
    choose(app, "Group…")
    w.type("tag")
    w.press("Return")
    expect(app, lambda: groups(w), ["iron 1", "wood 2", "Without: Tags 1"], "the groups")
    file(app, "tine.sort:: cost desc", "tine.group-field:: tags")
    choose(app, "Largest groups first")
    expect(app, lambda: groups(w), ["wood 2", "iron 1", "Without: Tags 1"], "by how many they hold")
    file(app, "tine.sort:: cost desc", "tine.group-field:: tags", "tine.group-order:: count")
    choose(app, "Largest groups first")
    expect(app, lambda: groups(w), ["iron 1", "wood 2", "Without: Tags 1"], "and in their own order")
    file(app, "tine.sort:: cost desc", "tine.group-field:: tags")
    assert len(tasks(w)) == 4, "one stands in both of its groups"
    assert heads(w)[1] == "3 results", "and is counted once"
    choose(app, "Totals…")
    w.click(".dialog .quiet", text="Add…")
    w.type("cost")
    app.wait(lambda: w.js("document.querySelector('.picker [role=option]')?.innerText") == "cost", "the property is offered")
    w.press("Return")
    w.click(".dialog .yes")
    expect(app, lambda: groups(w)[1:], ["wood 2 Sum of cost: 10 (1 value not counted)", "Without: Tags 1 Sum of cost: 2.5"], "the sums")
    expect(app, lambda: w.js("document.querySelector('.query .totals').innerText"), "Sum of cost: 12.5 (1 value not counted)", "of all")
    picture(app, "groups")
    w.click(".of-answer .fold[aria-label='Collapse wood']")
    app.wait(lambda: len(tasks(w)) == 2, "its results are folded")
    for _ in range(5):
        w.press("ctrl+z")
    file(app)


def test_the_head_that_was_pressed_stays_where_it_is(apps):
    """the answer grows under it, and the cursor's row, further down, gives way"""
    app = work(apps, "tine.sort:: cost desc")
    w = app.main
    in_text(w, "after")
    top = lambda: round(w.js("document.querySelector('.query')?.getBoundingClientRect().top ?? -1"))
    before = top()
    choose(app, "Group…")
    w.type("tag")
    w.press("Return")
    expect(app, lambda: len(groups(w)), 3, "the groups")
    expect(app, top, before, "the head")
    w.settle()
    assert top() == before


def test_excerpts_stay_live(apps):
    """each with its place, what is under it folded; one writes in it, and Undo takes that back"""
    app = work(apps)
    w = app.main
    choose(app, "As excerpts")
    file(app, "tine.view:: search")
    expect(app, lambda: w.js("[...document.querySelectorAll('.excerpt')].map(e => e.innerText.trim())"), ["Shed", "Shed", "Soil"], "where each stands")
    assert not any("the blue one" in row for row in rows(w))
    picture(app, "excerpts")
    end_of(w, "dig")
    w.type(" deep")
    app.wait(lambda: "dig deep\n" in app.read("pages/Soil.md"), "written on its page")
    w.press("ctrl+z")
    app.wait(lambda: "dig\n" in app.read("pages/Soil.md"), "and taken back")
    choose(app, "Expand all results")
    app.wait(lambda: any("the blue one" in row for row in rows(w)), "what is under it")
    choose(app, "Collapse all results")
    app.wait(lambda: not any("the blue one" in row for row in rows(w)), "folded")
    file(app, "tine.view:: search")
    choose(app, "Show where each result stands")
    file(app, "tine.view:: search", "tine.breadcrumbs:: false")
    app.wait(lambda: w.js("document.querySelector('.excerpt') === null"), "no places")


def test_a_handful(apps):
    app = work(apps)
    w = app.main
    choose(app, "Only a handful by chance…")
    w.type("2")
    w.click(".dialog .yes")
    expect(app, lambda: heads(w)[1], "2 of 3 results, by chance", "the head says it")
    file(app, "tine.sample:: 2")
    before = tasks(w)
    write(app.graph, "pages/Else.md", "- nothing to do\n")
    app.wait(lambda: tasks(w) == before, "it stays while one looks")
    for _ in range(40):
        choose(app, "Another handful")
        w.settle()
        if tasks(w) != before:
            break
    assert tasks(w) != before and len(tasks(w)) == 2


def test_pages_show_their_properties(apps):
    app = begin(apps, **{JOURNAL: "- {{query (page-property kind plot)}}\n", "pages/Beds.md": "kind:: plot\n\n- a\n", "pages/Old.md": "kind:: plot\nsize:: 3\n\n- b\n"})
    w = app.main
    answers(app, ["Query", "2 results", "Beds", "Old"])
    app.wait(lambda: any("size: 3" in row for row in rows(w)), "the properties of a page that is found")
    picture(app, "pages")
    end_of(w, "size")
    w.type("0")
    app.wait(lambda: "size:: 30\n" in app.read("pages/Old.md"), "one writes them there", 20)  # the first save of a page, on a busy disk
    choose(app, "As a table")
    expect(app, lambda: cells(w), [["Page", "kind", "size"], ["Beds", "plot", ""], ["Old", "plot", "30"]], "the pages as a table")


def test_the_results_are_copied(apps):
    app = work(apps, "tine.sort:: page desc")
    choose(app, "Copy the results")
    wanted = "- [[Soil]]\n\t- TODO [#B] dig\n\t  cost:: 2.5\n- [[Shed]]\n\t- TODO [#A] mend #wood\n\t  cost:: 10\n\t\t- the blue one\n\t- TODO nail #wood #iron\n\t  cost:: about 5\n"
    app.wait(lambda: (app.clipboard() or "").strip() == wanted.strip(), "what is copied")


def test_by_the_list_of_commands_for_the_query_one_is_in(apps):
    app = work(apps)
    w = app.main
    end_of(w, "dig")
    w.press("ctrl+shift+p")
    w.type("as a table")
    w.press("Return")
    expect(app, lambda: len(cells(w)), 4, "the table")
    file(app, "tine.view:: table")


def test_what_isnt_shown_yet_is_said(apps):
    app = work(apps, "tine.view:: board")
    assert any("board" in line for line in heads(app.main))
    assert len(tasks(app.main)) == 3, "it is a list meanwhile"


def test_a_table_follows_what_is_written(apps):
    app = work(apps, "tine.view:: table", "tine.col-aggregates:: count; cost=sum")
    w = app.main
    expect(app, lambda: [cells(w)[3][5], cells(w)[-1][0], cells(w)[-1][5]], ["2.5", "Results: 3", "Sum: 12.5 (1 value not counted)"], "the table with its foot")
    write(app.graph, "pages/Soil.md", "- TODO [#B] dig\n  cost:: 4\n- TODO water\n  cost:: 1\n")
    expect(app, lambda: [cells(w)[3][5], cells(w)[4][0], cells(w)[-1][0], cells(w)[-1][5]], ["4", "water", "Results: 4", "Sum: 15 (1 value not counted)"], "the new one and the sums")
    picture(app, "foot")


def test_a_result_is_dragged_out(apps):
    """by its bullet, out of its page to the one with the query; Undo brings it back"""
    from test_dragging import drags

    app = boot(apps, apps.graph({JOURNAL: "- {{query (property cost)}}\n- after\n", "pages/Soil.md": "- dig\n  cost:: 2\n- rest\n"}))
    w = app.main
    app.wait(lambda: "dig" in " ".join(rows(w)), "the result")
    drags(w, "dig", "after", 0.9)
    app.wait(lambda: "- dig\n  cost:: 2" in app.read(JOURNAL), "it is moved here")
    app.wait(lambda: app.read("pages/Soil.md") == "- rest\n", "and gone there")
    w.press("ctrl+z")
    app.wait(lambda: app.read("pages/Soil.md") == "- dig\n  cost:: 2\n- rest\n" and "dig" not in app.read(JOURNAL), "and back")


def test_on_an_org_page(apps):
    app = boot(apps, apps.graph({JOURNAL: "- today\n", "pages/Dash.org": "* {{query (task TODO)}}\n* after\n", "pages/Soil.org": "* TODO dig\n:PROPERTIES:\n:cost: 2\n:END:\n"}))
    w = app.main
    w.press("ctrl+k")
    w.type("Dash")
    w.press("Return")
    app.wait(lambda: any("1 result" in h for h in heads(w)), "the result")
    choose(app, "As a table")
    expect(app, lambda: cells(w), [["Text", "State", "Page", "cost"], ["dig", "TODO", "Soil", "2"]], "the table")
    expect(app, lambda: app.read("pages/Dash.org"), "* {{query (task TODO)}}\n:PROPERTIES:\n:tine.view: table\n:END:\n* after\n", "the file")
    w.press("ctrl+z")
    expect(app, lambda: app.read("pages/Dash.org"), "* {{query (task TODO)}}\n* after\n", "and back")


def test_the_result_he_is_in_stands_there_once(apps):
    """however the look is changed meanwhile; and what he writes on goes to its place (look 4, part 17, 1)"""
    app = work(apps, "tine.group-field:: prop:cost")
    w = app.main
    end_of(w, "dig")
    once = lambda: [len(tasks(w)), sum("dig" in t for t in tasks(w))]
    changes = [("As excerpts", "tine.view:: search"), ("As a list", None)]
    for words, line in changes:
        choose(app, words)
        file(app, *(["tine.group-field:: prop:cost"] + ([line] if line else [])))
        expect(app, once, [3, 1], f"each once, {words}")
        w.settle()
        assert once() == [3, 1], words
    choose(app, "Group…")
    w.type("no gr")
    w.press("Return")
    file(app)
    expect(app, once, [3, 1], "each once, without groups")
    picture(app, "once")
    end_of(w, "dig")
    w.type(" deep")
    app.wait(lambda: "dig deep\n" in app.read("pages/Soil.md"), "it is written in its place", 20)
    assert once() == [3, 1]


def test_a_query_over_several_lines(apps):
    """what is said of its look stands beside it, and it is still read"""
    many = "{{query (and (task TODO)\n  (not (page Soil)))}}"
    app = boot(apps, apps.graph({**WORK, JOURNAL: f"- {many}\n- after\n"}))
    app.wait(lambda: any("2 results" in h for h in heads(app.main)), "the results")
    choose(app, "As a table")
    expect(app, lambda: len(cells(app.main)), 3, "the table")
    expect(app, lambda: app.read(JOURNAL), f"- tine.view:: table\n  {many}\n- after\n", "the file")
    choose(app, "As a list")
    expect(app, lambda: app.read(JOURNAL), f"- {many}\n- after\n", "and back")


def test_words_stay_whole_in_a_table(apps):
    """what is too wide is moved sideways"""
    more = "".join(f"  property-{n}:: {n}0{n}0 words\n" for n in range(9))
    app = work(apps, "tine.view:: table", **{"pages/Soil.md": f"- TODO [#B] dig\n  cost:: 2.5\n{more}  SCHEDULED: <2026-12-31 Thu>\n"})
    broken = """(() => { const all = []; for (const cell of document.querySelectorAll('.answer-table :is(td, th)')) {
        const walk = document.createTreeWalker(cell, NodeFilter.SHOW_TEXT); let node;
        while ((node = walk.nextNode())) for (const m of node.data.matchAll(/[\\w.]+/g)) {
          const range = document.createRange(); range.setStart(node, m.index); range.setEnd(node, m.index + m[0].length);
          if (new Set([...range.getClientRects()].filter(r => r.width > 0).map(r => Math.round(r.top))).size > 1) all.push(m[0]); } } return all; })()"""
    expect(app, lambda: len(cells(app.main)[0]), 16, "the columns")
    picture(app, "wide")
    assert app.main.js(broken) == []
    assert app.main.js("(() => { const t = document.querySelector('.answer-table'); return t.scrollWidth > t.clientWidth && document.documentElement.scrollWidth <= innerWidth })()"), "it is moved within itself"


def test_the_highest_priority_comes_first(apps):
    app = work(apps, "tine.view:: table")
    by = lambda: [row[2] for row in cells(app.main)[1:]]
    app.main.click(".answer-table th button", text="Priority")
    expect(app, by, ["A", "B", ""], "A on top")
    said = lambda: app.main.js("document.querySelector('.query .here')?.innerText ?? ''")
    assert "highest first" in said()
    app.main.click(".answer-table th button", text="Priority")
    expect(app, by, ["B", "A", ""], "the other way round, and what has none last")
    assert "lowest first" in said()


def test_a_result_that_is_folded_on_its_page(apps):
    """is so in the list; opened there, its file stays as it is"""
    shed = WORK["pages/Shed.md"].replace("  cost:: 10\n", "  cost:: 10\n  collapsed:: true\n")
    app = work(apps, **{"pages/Shed.md": shed})
    w = app.main
    w.settle()
    assert not any("the blue one" in r for r in rows(w))
    choose(app, "Expand all results")
    app.wait(lambda: any("the blue one" in r for r in rows(w)), "what is under it")
    w.settle()
    assert app.read("pages/Shed.md") == shed


@pytest.mark.parametrize("query, line", [("{{query (task TODO) {:table-view? true}}}", ""), ("{{query (task TODO) table}}", ""), (QUERY, "query-table:: true")])
def test_back_to_a_list_where_the_text_asks_for_a_table(apps, query, line):
    """the usual is what would be read without our line, so there the list is written"""
    said = f"  {line}\n" if line else ""
    app = boot(apps, apps.graph({**WORK, JOURNAL: f"- {query}\n{said}- after\n"}))
    expect(app, lambda: len(cells(app.main)), 4, "the table")
    choose(app, "As a list")
    expect(app, lambda: len(tasks(app.main)), 3, "the list")
    expect(app, lambda: app.read(JOURNAL), f"- {query}\n{said}  tine.view:: list\n- after\n", "it says so")
    choose(app, "As a table")
    expect(app, lambda: len(cells(app.main)), 4, "the table again")
    expect(app, lambda: app.read(JOURNAL), f"- {query}\n{said}- after\n", "as it was")


def test_a_task_is_ticked_in_a_table(apps):
    app = work(apps, "tine.view:: table", "tine.columns:: title; state", **{JOURNAL: "- {{query (and (task TODO DONE) (not [[nail]]))}}\n  tine.view:: table\n  tine.columns:: title; state\n- after\n"})
    w = app.main
    boxes = lambda: w.js("[...document.querySelectorAll('.answer-table .tick')].map(b => b.ariaChecked)")
    expect(app, boxes, ["false"] * 3, "a box for each")
    def is_there():
        end_of(w, "after")  # the table may still grow, and push it away from under the click
        focus = w.focus()
        return focus["value"][:focus["start"]].endswith("after")

    app.wait(is_there, "the cursor behind it")
    w.click(".answer-table .tick", nth=2)
    expect(app, lambda: (boxes(), [row[1] for row in cells(w)[1:]]), (["false", "false", "true"], ["TODO", "TODO", "DONE"]), "the one")
    expect(app, lambda: app.read("pages/Soil.md").splitlines()[0], "- DONE [#B] dig", "its file")
    assert app.read("pages/Shed.md") == WORK["pages/Shed.md"]
    picture(app, "ticked")
    w.type("!")
    expect(app, lambda: rows(w)[-1], "after!", "the cursor stayed where it was")
    w.press("ctrl+z", "ctrl+z")
    expect(app, lambda: app.read("pages/Soil.md"), WORK["pages/Soil.md"], "and back")
    expect(app, boxes, ["false"] * 3, "the box too")


def chosen(window):
    return window.js("[...document.querySelectorAll('.cm-line.row.selected')].map(r => r.innerText.trim())")


def test_a_drag_stops_at_the_edge_of_a_result(apps):
    app = work(apps)
    w = app.main
    before = {name: app.read(name) for name in WORK}
    at = lambda words: {"selector": ".cm-content", "text": words}
    w.drag(at("the blue one"), at("dig"))
    expect(app, lambda: chosen(w), ["the blue one"], "down over the next results and another page")
    w.press("Escape")
    w.drag(at("dig"), at("after"))
    expect(app, lambda: chosen(w), ["TODO [#B] dig", "cost: 2.5"], "down out of the answer")
    picture(app, "drag")
    w.press("Escape")
    w.drag(at("after"), at("nail"))
    expect(app, lambda: chosen(w), ["after"], "up into it")
    assert {name: app.read(name) for name in before} == before


@pytest.mark.parametrize("returns", [False, True], ids=["stayed", "back"])
def test_what_one_chose_for_stays_in_sight(apps, returns):
    """the cursor is far below, also where one came back to it: the menu gives the keys back there, and the view stays until one writes"""
    plan = f"- {QUERY}\n" + "".join(f"- row {n}.\n" for n in range(60))
    app = boot(apps, apps.graph({**WORK, JOURNAL: "- see [[Plan]]\n", "pages/Plan.md": plan}))
    w, top = app.main, "document.querySelector('.column .cm-scroller').scrollTop"
    w.click(".mark.PageLink", text="Plan")
    app.wait(lambda: any("3 results" in h for h in heads(w)), "the results")
    w.wheel(60, ".column")
    end_of(w, "row 59.")
    w.type("!")
    app.wait(lambda: "row 59.!" in app.read("pages/Plan.md"), "written at its end")
    if returns:
        w.click(".side.left button", text="Journals")
        app.wait(lambda: "row 59.!" not in w.text(), "the journal")
        w.press("alt+Left")
        app.wait(lambda: w.js(top) > 0 and "row 59.!" in w.text(), "back where one was")
    app.wait(lambda: w.js(top) == 0 or w.wheel(-20, ".column"), "one has turned the wheel to the top")
    choose(app, "As a table")
    app.wait(lambda: w.js("!!document.querySelector('.answer-table')"), "the table")
    w.settle()
    time.sleep(0.5)
    assert w.js(top) == 0, "one sees what one has chosen"
    w.type("x")
    app.wait(lambda: "row 59.!x" in app.read("pages/Plan.md"), "one writes on where the cursor was")
    app.wait(lambda: w.js(top) > 0, "and sees it")


@pytest.mark.parametrize("look", [[], ["tine.view:: search"]], ids=["list", "excerpts"])
def test_the_name_over_the_results_follows_its_page(apps, look):
    """renamed beside them: who clicks on the name comes to that page, and not to a new one with the old name"""
    app = work(apps, *look)
    w = app.main
    names = lambda: w.js("[...document.querySelectorAll('.split:first-of-type .column button.page')].map((e) => e.dataset.page)")
    titles = lambda: w.js("[...document.querySelectorAll('.title .words')].map((e) => e.dataset.words)")
    app.wait(lambda: "Shed" in names(), "the page of two results")
    w.click("button.page", text="Shed", mods=("ctrl", "shift"))
    app.wait(lambda: "Shed" in titles(), "it is open beside them")
    w.click(".title .words", nth=w.js("[...document.querySelectorAll('.title .words')].findIndex((e) => e.dataset.words === 'Shed')"), at=(0.2, 0.5))
    app.wait(lambda: w.js("document.activeElement.matches('input.written-line')"), "its title is written in")
    w.press("ctrl+a")
    w.type("Barn")
    w.press("Return")
    app.wait(lambda: "Barn" in names() and "Shed" not in names(), "the results say so, too")
    w.click(".split:first-of-type button.page", text="Barn")
    app.wait(lambda: titles() == ["Barn", "Barn"], "and lead there")
    assert not (app.graph / "pages/Shed.md").exists()
