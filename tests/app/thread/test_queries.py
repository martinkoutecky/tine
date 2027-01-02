"""A query shows its answer where it stands, as blocks to write in (chapter 08; situations S071, S072, S130)."""
import os, pathlib, time

import pytest

from tinekit import *

pytestmark = pytest.mark.needs("window")

DASH = "- {{query (task TODO)}}\n\t- a note under it\n- after\n"
SOIL = "- year\n\t- TODO mend net\n- TODO dig\n\t- deep\n"
OLD = "journals/2020_01_02.md"
FILES = {JOURNAL: DASH, "pages/Soil.md": SOIL, OLD: "- TODO call Ada\n"}


def heads(window):
    """what stands round the results: heads, names of pages, ways down, reasons"""
    return window.js("[...document.querySelectorAll('.query .query-name, .query .count, .query .problem, .group .page, .way, .pages .page')].map(e => e.innerText.trim().replace(/\\n+/g, ' > ')).filter(t => t)")


def picture(app, name):
    if folder := os.environ.get("PICTURES"):
        time.sleep(1)  # the document has it before the screen
        app.picture(pathlib.Path(folder, f"{name}.png"))


def begin(apps, **files):
    return boot(apps, apps.graph({**FILES, **files}))


def answers(app, wanted):
    expect(app, lambda: heads(app.main), wanted, "the head and what stands round the results")


ALL = ["Query", "3 results", "Jan 2nd, 2020", "Soil", "year"]


@pytest.mark.parametrize("text, action", [
    ("(task)", "Open tasks"),
    ("(task)", "Any task"),
    ("(priority)", "A, B or C"),
    ("(and (task TODO) (between deadline today tomorrow))", "Convert to Tine query"),
])
def test_query_alternatives(apps, text, action):
    original = "- {{query " + text + "}}\n"
    app = begin(apps, **{JOURNAL: original})
    w = app.main
    app.wait(lambda: w.js("!!document.querySelector('.ways-out')"), "what it offers instead")
    if action == "Open tasks":
        picture(app, "open-tasks")
    assert w.js("document.querySelector('.ways-out').getBoundingClientRect().top >= document.querySelector('.query .problem').getBoundingClientRect().bottom"), "under the reason"
    w.click(".query button", text=action)
    app.wait(lambda: w.js("!!document.querySelector('.kept-search textarea')"), "a query to keep")
    app.wait(lambda: not w.js("document.querySelector('.kept-search .problem') !== null"), "the alternative runs")
    assert app.read(JOURNAL) == original


def test_run_without_transform_keeps_the_query_block(apps):
    source = "- {{query {:query [:find (pull ?b [*]) :in $ ?p :where [?b :block/parent ?p]] :inputs [:current-block] :result-transform (fn [r] (take 1 r))}}}\n\t- a child\n"
    app = begin(apps, **{JOURNAL: source})
    w = app.main
    w.click(".query button", text="Run without its sort")
    app.wait(lambda: "1 result" in heads(w), "the child of this query")
    w.click(".query button", text="As it is written")
    app.wait(lambda: any("take 1" in line for line in heads(w)), "the refusal again")
    assert app.read(JOURNAL) == source


def test_wrong_kind_count(apps):
    app = begin(apps, **{JOURNAL: "- {{tine-query @block and prop('cost') > 100}}\n- a\n  cost:: about 200\n"})
    app.wait(lambda: "1 value is of another kind and did not fit" in " ".join(heads(app.main)), "even when no rows match")


def test_the_answer_stands_in_the_place_of_the_words(apps):
    app = begin(apps)
    answers(app, ALL)
    expect(app, lambda: [r for r in rows(app.main) if r], ["TODO call Ada", "TODO mend net", "TODO dig", "deep", "a note under it", "after", "TODO call Ada"], "at last the older day itself")
    assert not app.main.js("document.querySelector('.row.embed') !== null"), "results are not marked as embedded text is"
    assert app.read(JOURNAL) == DASH


def test_among_other_words_its_answer_stands_for_it(apps):
    """until one writes there; what stands before and behind it stays, and a second one, which has no answer"""
    text = 'mine **now** {{query (task TODO) {:title "Work"}}} behind {{query (task DONE)}}'
    app = begin(apps, **{JOURNAL: f"- before\n- {text}\n- after\n"})
    w = app.main
    answers(app, ["Work", *ALL[1:]])
    reads = lambda what: expect(app, lambda: rows(w)[1], what, "its row")
    shown = "mine now  behind {{query (task DONE)}}"
    reads(shown)
    in_text(w, "behind", at=(0, 0.5))  # right where it is
    reads(text)
    app.press("Up")
    reads(shown)
    app.press("End", "Right")
    reads(text)
    app.press("Home", *["Right"] * len("mine **now** {{query"))
    app.type("X")
    reads(text.replace("{{query", "{{queryX", 1))
    app.press("BackSpace")
    in_text(w, "after")
    reads(shown)
    answers(app, ["Work", *ALL[1:]])
    assert app.read(JOURNAL) == f"- before\n- {text}\n- after\n"
    w.drag({"selector": ".cm-content", "text": "mine", "at": (0, 0.5)}, {"selector": ".cm-content", "text": "behind", "at": (1, 0.5)})
    w.press("ctrl+c")
    expect(app, lambda: app.clipboard(), text[: text.index(" {{query (task DONE")], "what is taken over it has it too")


def test_on_a_line_of_its_own_among_others(apps):
    text = "first\n  {{query (task TODO)}}\n  last"
    app = begin(apps, **{JOURNAL: f"- {text}\n- after\n"})
    w = app.main
    answers(app, ALL)
    high = lambda: w.js("[...document.querySelectorAll('.cm-content .row')].slice(0, 3).map((r) => r.offsetHeight > 0)")
    expect(app, high, [True, False, True], "its line is no empty one")
    in_text(w, "last")
    expect(app, high, [True, True, True], "but there for who writes there")


@pytest.mark.parametrize("before", ["", "words "])
def test_one_that_is_not_run_shows_how_it_is_written(apps, before):
    text = before + "{{query (and (task TODO) (nonsense a))}}"
    app = begin(apps, **{JOURNAL: f"- {text}\n"})
    app.wait(lambda: any("nonsense" in line for line in heads(app.main)), "why it is not run")
    expect(app, lambda: rows(app.main)[0], text, "what is to be put right")


def test_written_where_it_is_shown_and_gone_when_left(apps):
    """S071: the result does not vanish under the cursor"""
    app = begin(apps)
    answers(app, ALL)
    end_of(app.main, "call Ada")
    app.press("Home", *["Delete"] * 4)
    app.type("DON")
    app.type("E")
    app.main.settle()
    assert "DONE call Ada" in rows(app.main), "it stays while the cursor is in it"
    expect(app, lambda: heads(app.main)[1], "2 results", "but it is no longer counted")
    in_text(app.main, "after")
    expect(app, lambda: heads(app.main), ["Query", "2 results", "Soil", "year"], "left, it goes")
    has(app, ["DONE call Ada"], OLD)
    assert app.read(JOURNAL) == DASH


def test_typing_under_a_result_changes_nothing_around(apps):
    app = begin(apps)
    answers(app, ALL)
    end_of(app.main, "dig")
    app.press("Return")
    app.type("first")
    has(app, ["year", "  TODO mend net", "TODO dig", "  first", "  deep"], "pages/Soil.md")
    answers(app, ALL)
    picture(app, "query")


def test_a_change_elsewhere_is_followed(apps):
    app = begin(apps)
    answers(app, ALL)
    write(app.graph, "pages/Soil.md", SOIL.replace("TODO dig", "DONE dig"))
    answers(app, [ALL[0], "2 results", *ALL[2:]])
    write(app.graph, "pages/New.md", "- TODO new\n")
    answers(app, ["Query", "3 results", "Jan 2nd, 2020", "New", "Soil", "year"])


def test_a_state_clicked_in_the_result(apps):
    """S130: the task that was pointed at, and it leaves the list, as nobody writes in it"""
    app = begin(apps)
    answers(app, ALL)
    app.main.click(".mark.State", text="TODO")
    app.wait(lambda: "- DOING call Ada" in app.read(OLD), "the first one is changed")
    assert app.read("pages/Soil.md") == SOIL
    answers(app, ["Query", "2 results", "Soil", "year"])


def test_the_words_come_back_to_be_changed(apps):
    app = begin(apps)
    answers(app, ALL)
    app.main.click(".query .edit")
    app.wait(lambda: rows(app.main)[0] == "{{query (task TODO)}}", "the words of the query")
    app.press("End", "Left", "Left", "Left")
    app.type(" DONE")
    write(app.graph, "pages/New.md", "- DONE new\n")
    in_text(app.main, "after")
    has(app, ["{{query (task TODO DONE)}}", "  a note under it", "after"])
    answers(app, ["Query", "4 results", "Jan 2nd, 2020", "New", "Soil", "year"])


def test_the_first_page_has_less_room_over_it_also_when_another_becomes_it(apps):
    app = begin(apps)
    first = lambda: app.main.js("[...document.querySelectorAll('.group')].map((g) => [g.querySelector('[data-page]').dataset.page, g.matches('.first')])")
    expect(app, first, [["Jan 2nd, 2020", True], ["Soil", False]], "two pages")
    write(app.graph, "journals/2021_01_02.md", "- TODO newer\n")
    expect(app, first, [["Jan 2nd, 2021", True], ["Jan 2nd, 2020", False], ["Soil", False]], "another before them")
    write(app.graph, "journals/2021_01_02.md", "- newer\n")
    expect(app, first, [["Jan 2nd, 2020", True], ["Soil", False]], "it has gone again")


def test_folded_in_the_file(apps):
    app = begin(apps)
    answers(app, ALL)
    app.main.click(".query .fold")
    answers(app, ALL[:2])
    app.wait(lambda: "collapsed:: true" in app.read(JOURNAL), "the file says so")
    assert [r for r in rows(app.main) if r] == ["after", "TODO call Ada"], "the older day itself"
    app.main.click(".query .fold")
    answers(app, ALL)


def test_folded_by_a_key_from_its_text(apps):
    app = begin(apps, **{JOURNAL: "- before\n" + DASH})
    answers(app, ALL)
    end_of(app.main, "before")
    app.press("Right", "ctrl+Up")
    answers(app, ALL[:2])
    app.wait(lambda: "collapsed:: true" in app.read(JOURNAL), "the file says so")
    app.press("ctrl+z")
    answers(app, ALL)


@pytest.mark.parametrize("text, title", [("{{query }}", "Query"), ('{{query {:title "Work"}}}', "Work")])
def test_without_a_condition_it_asks_for_one(apps, text, title):
    app = begin(apps, **{JOURNAL: f"- {text}\n- after\n"})
    answers(app, [title, "Add a condition with “Build query” or write one with “Edit”."])


def test_scrolled_deep_into_the_answer_its_title_stays(apps):
    app = begin(apps, **{"pages/Many.md": "".join(f"- TODO task {n}\n" for n in range(60)), JOURNAL: '- {{query (task TODO) {:title "Work"}}}\n'})
    expect(app, lambda: heads(app.main)[:2], ["Work", "63 results"], "the head")
    # the pages come behind the number of results: before that there is nothing to scroll
    app.wait(lambda: app.main.js("(() => { const b = document.querySelector('.cm-scroller'); b.scrollTop = 700; return b.scrollTop; })()") == 700, "the results are there")
    expect(app, lambda: app.main.js("[...document.querySelectorAll('.pinned button')].map(b => b.innerText)"), ["Work"], "it is called as its head is")


def test_another_title(apps):
    """a click on it, Enter or a click elsewhere; Escape drops it; all else of the query stays, and Undo takes it back"""
    app = begin(apps)
    w = app.main
    answers(app, ALL)
    in_text(w, "after")
    title = lambda words, file: (answers(app, [words, *ALL[1:]]), has(app, [file, "  a note under it", "after"]))
    renaming = lambda: (w.click(".query .query-name"), app.wait(lambda: w.js("document.activeElement.tagName") == "INPUT", "a line to write in"))
    renaming()
    w.type("Open work")
    w.press("Return")
    title("Open work", '{{query (task TODO) {:title "Open work"}}}')
    renaming()
    w.type("not this")
    w.press("Escape")
    title("Open work", '{{query (task TODO) {:title "Open work"}}}')
    renaming()
    w.press("End")
    w.type(" today")
    picture(app, "title")
    in_text(w, "after")
    title("Open work today", '{{query (task TODO) {:title "Open work today"}}}')
    w.press("ctrl+z")
    title("Open work", '{{query (task TODO) {:title "Open work"}}}')
    w.press("ctrl+z")
    title("Query", "{{query (task TODO)}}")


def test_begin_query(apps):
    """the lines of `#+BEGIN_QUERY`; it may ask to be folded at first, which is written nowhere until one folds it"""
    text = '#+BEGIN_QUERY\n  {:title [:b "Work"]\n   :query (task TODO)\n   :collapsed? true}\n  #+END_QUERY'
    app = begin(apps, **{JOURNAL: f"- {text}\n- after\n"})
    answers(app, ["Work", "3 results"])
    app.main.click(".query .fold")
    answers(app, ["Work", *ALL[1:]])
    assert app.read(JOURNAL) == f"- {text}\n- after\n"


def test_without_the_ways_down(apps):
    app = begin(apps, **{JOURNAL: "- {{query (task TODO) {:breadcrumb-show? false}}}\n"})
    answers(app, ALL[:-1])


def test_the_page_in_view(apps):
    """`<% current page %>` is the page one looks at; a query on the page never finds its own block"""
    app = begin(apps, **{"pages/Dash.md": "- {{query [[<% current page %>]]}}\n", "pages/Other.md": "- see [[Dash]]\n"})
    app.main.press("ctrl+k")
    app.main.type("Dash")
    app.main.press("Return")
    answers(app, ["Query", "1 result", "Other", "Other"])  # the last one is over the references under the page


def test_why_it_is_not_run(apps):
    app = begin(apps, **{JOURNAL: "- {{query (and (task TODO) (nonsense a))}}\n- {{query (task DONE)}}\n"})
    app.wait(lambda: any("nonsense" in line for line in heads(app.main)), "the part that is not known is named")
    expect(app, lambda: heads(app.main)[-2:], ["Query", "0 results"], "the other one")
    picture(app, "why")
    assert sum(row.startswith("TODO") for row in rows(app.main)) == 1, "no half answer: only the older day itself"


def test_pages_are_found_too(apps):
    app = begin(apps, **{JOURNAL: "- {{query (page-property kind plot)}}\n", "pages/Beds.md": "kind:: plot\n\n- a\n"})
    answers(app, ["Query", "1 result", "Beds"])
    app.main.click(".pages .page", text="Beds")
    shows(app, app.main, ["kind: plot", "a"])


def test_the_result_beside_its_page(apps):
    """S072: both show one text, and Undo takes the newest back first, wherever it was typed"""
    app = begin(apps)
    answers(app, ALL)
    w = app.main
    left, right = (f".split:{which}-of-type .cm-content" for which in ("first", "last"))
    line = lambda where: w.js(f"[...document.querySelectorAll('{where} .cm-line')].map(l => l.innerText.trim()).find(t => t.includes('mend')) ?? null")
    both = lambda text: expect(app, lambda: [line(left), line(right)], [text, text], "both columns")
    w.click(".group .page", text="Soil", mods=("ctrl", "shift"))
    both("TODO mend net")
    w.click(left, text="mend net", at=(1, 0.5))
    w.press("End")
    w.type(" left")
    both("TODO mend net left")
    w.click(right, text="mend net", at=(1, 0.5))
    w.press("End")
    w.type(" right")
    both("TODO mend net left right")
    w.click(left, text="mend net", at=(1, 0.5))
    w.press("ctrl+z")
    both("TODO mend net left")
    w.press("ctrl+z")
    both("TODO mend net")
    has(app, ["year", "  TODO mend net", "TODO dig", "  deep"], "pages/Soil.md")


def test_very_many_results(apps):
    """S172: today can be written in, the number is the true one, and all can be got at"""
    many = {f"pages/P{n}.md": "".join(f"- TODO task {n} {m}\n" for m in range(400)) for n in range(50)}
    app = begin(apps, **many)
    expect(app, lambda: heads(app.main)[:2], ["Query", "20,003 results"], "the head")
    # one sees the end of a long day at first; the wheel leads away from it, also while Tine is still about to bring it there
    top = lambda: app.main.js("document.querySelector('.cm-scroller').scrollTop")
    app.wait(lambda: top() == 0 or app.main.wheel(-20, ".split .column"), "its beginning is seen")
    end_of(app.main, "call Ada")
    app.type(" today")
    has(app, ["TODO call Ada today"], OLD)
    app.press("ctrl+End")
    app.type(" all")
    has(app, ["{{query (task TODO)}}", "  a note under it", "after all"])
    app.wait(lambda: app.main.js("[...document.querySelectorAll('.more')].map(e => e.innerText).join()"), "it says that there are more")


def test_back_to_where_one_read_in_an_answer(apps):
    from test_journal import brought_up, is_back, top_of

    tasks = "".join(f"- TODO task {n:02}\n" for n in range(40))
    app = start(apps, {JOURNAL: "- today\n", "pages/Work.md": "- {{query (task TODO)}}\n- after\n", "pages/Tasks.md": tasks})
    w = app.main
    w.press("ctrl+k")
    w.type("Work")
    w.press("Return")
    app.wait(lambda: any("task 05" in r for r in rows(w)), "the answer")
    before = brought_up(app, w, "TODO task 12")
    w.press("ctrl+t")
    app.wait(lambda: top_of(w, "today") is not None, "a new tab")
    w.press("ctrl+w")
    is_back(app, w, before)


FAR = {JOURNAL: "- {{query (task TODO)}}\n  tine.view:: table\n", OLD: "- seen\n",
       "pages/Long.md": "".join(f"- row {n:03}\n" for n in range(80)) + "- TODO sow beans\n" + "".join(f"- row {n:03}\n" for n in range(80, 160)) + "- TODO mend net\n"}


def in_sight(app, where, text):
    app.wait(lambda: app.main.js(f"""[...document.querySelectorAll('{where} .cm-line')].some(l => l.innerText.includes('{text}') && (b => b.top > 0 && b.bottom < innerHeight)(l.getBoundingClientRect()))"""), f"{text} is in sight in {where}")


def test_two_rows_of_one_page_opened_behind_each_lead_to_their_own(apps):
    app = begin(apps, **{"pages/Soil.md": "", "pages/Beds.md": "", **FAR})
    w = app.main
    app.wait(lambda: w.js("document.querySelectorAll('.answer-table .goes').length") == 2, "two rows")
    words = w.js("[...document.querySelectorAll('.answer-table tr')].filter(r => r.querySelector('.goes')).map(r => r.innerText.includes('sow') ? 'sow beans' : 'mend net')")
    for nth in range(2):
        w.click(".answer-table .goes", nth=nth, button=2)
    app.wait(lambda: w.js("document.querySelectorAll('.split [role=tab]').length") == 3, "three tabs")
    for nth, text in enumerate(words):
        w.click(".split [role=tab]", nth=nth + 1)
        in_sight(app, ".split", text)
        w.type("!")  # the cursor is there, too
        app.wait(lambda: any(text in row and "!" in row for row in own_rows(w)), f"the cursor is in {text}")


def test_a_second_row_of_a_page_that_stands_in_the_side_bar(apps):
    app = begin(apps, **{"pages/Soil.md": "", "pages/Beds.md": "", **FAR})
    w = app.main
    app.wait(lambda: w.js("document.querySelectorAll('.answer-table .goes').length") == 2, "two rows")
    words = w.js("[...document.querySelectorAll('.answer-table tr')].filter(r => r.querySelector('.goes')).map(r => r.innerText.includes('sow') ? 'sow beans' : 'mend net')")
    for nth in (0, 1, 0):
        w.click(".answer-table .goes", nth=nth, mods=("shift",))
        in_sight(app, ".parked", words[nth])
