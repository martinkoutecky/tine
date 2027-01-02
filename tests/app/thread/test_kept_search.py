"""A search that stays (chapter 07, "Keep a search and work through it"; row 45): in a tab, refined, walked through, saved as a page."""
import time

import pytest

from test_frame import tabs
from test_queries import picture
from test_search import lines, look_for
from test_views import again
from tinekit import *

pytestmark = pytest.mark.needs("window")

FILES = {
    JOURNAL: "- today\n",
    "pages/Oak.md": "alias:: Eiche\n\n- hard wood\n\t- burns long\n",
    "pages/Oak lane.md": "- three houses\n",
    "pages/Garden.md": "- planted an oak\n\t- and a second oak by the fence\n- trees\n\t- oak seeds for the fence\n- a pine\n",
    "pages/Wood.md": "- TODO order oak planks\n  cost:: 30\n- TODO order pine\n  cost:: 9\n",
}

PAGES = "[...document.querySelectorAll('.kept-search section:first-of-type [role=option]')].map(o => o.innerText.replace(/\\s+/g, ' ').trim())"
BLOCKS = "[...document.querySelectorAll('.kept-search section:last-of-type [role=option]')].map(o => o.innerText.replace(/\\s+/g, ' ').trim())"
COUNTS = "[...document.querySelectorAll('.kept-search .count')].map(c => c.innerText)"
MARKED = "document.querySelector('.kept-search [aria-selected=true]')?.innerText.replace(/\\s+/g, ' ').trim() ?? null"
TITLE = "document.querySelector('.split .title')?.dataset.title ?? null"
# what is found inside another result is said there, as in every answer (chapter 08)
SECOND = "Garden › planted an oak and a second oak by the fence"
OAKS = ["Garden planted an oak 1 more result inside", "Garden › trees oak seeds for the fence", "Wood TODO order oak planks cost:: 30"]


def found(w):
    return w.js(f"[{PAGES}, {BLOCKS}]")


def keep(app, words, label="Keep as a search tab: "):
    """searched for in the box and kept: its last line, one up from the first"""
    w = app.main
    w.press("ctrl+k")
    w.type(words)
    app.wait(lambda: w.js("[...document.querySelectorAll('.picker [role=option]')].at(-1)?.innerText.trim() ?? ''") == label + words, "the line to keep it")
    w.press("Up", "Return")
    app.wait(lambda: w.js("!!document.querySelector('.kept-search')"), "the search in a tab")


def files(app):
    return {str(path.relative_to(app.graph)): path.read_text() for path in sorted((app.graph / "pages").glob("*.md"))}


@pytest.mark.parametrize("cancel", [True, False])
def test_saved_search_name_withdrawn(apps, tmp_path, cancel):
    gate = tmp_path / "gate"
    app = boot(apps, apps.graph(FILES), answer_ms=300, TINE_TEST_HELD_ASKED=f"Withdrawn:{gate}")
    w = app.main
    keep(app, "oak")
    w.click(".kept-search header button", text="Save as a page…")
    w.type("Withdrawn")
    w.press("Return")
    app.wait(lambda: "trial: asked" in app.log(), "the name check is underway")
    if cancel:
        w.click(".dialog button", text="Cancel")
        w.click(".kept-search header button", text="Save as a page…")
    else:
        w.press("ctrl+a")
    w.type("Wood")
    w.press("Return")
    w.settle()
    gate.touch()
    app.wait(lambda: "There is a page Wood already" in w.js("document.querySelector('.dialog')?.innerText ?? ''"), "a later check finished")
    if not cancel:
        picture(app, "second-check")
    assert w.js("!!document.querySelector('.kept-search')")
    assert "pages/Withdrawn.md" not in files(app)


def test_failed_name_check_can_be_retried(apps):
    app = boot(apps, apps.graph(FILES), TINE_TEST_FAULT_ASKED="Faultname")
    w = app.main
    keep(app, "oak")
    w.click(".kept-search header button", text="Save as a page…")
    w.type("Faultname")
    w.press("Return")
    app.wait(lambda: w.js("document.querySelector('.dialog .note')?.innerText") == "The name could not be checked. Try again.", "the check failed")
    w.press("ctrl+a")
    w.type("Trees")
    w.press("Return")
    app.wait(lambda: app.read("pages/Trees.md"), "checked again")
    assert "pages/Faultname.md" not in files(app)


def test_it_stays_and_writes_nothing(apps):
    graph, home = apps.graph(FILES), apps.home()
    app = boot(apps, graph, home)
    w = app.main
    before = files(app)
    keep(app, "oak")
    expect(app, lambda: found(w), [["Oak", "Oak lane"], OAKS], "pages and blocks apart")
    assert w.js(COUNTS) == ["2 pages", "3 blocks"]
    assert w.js("[...new Set([...document.querySelectorAll('.kept-search mark')].map(m => m.innerText))]") == ["oak"]
    assert tabs(w)[-1] == "*Search: oak", tabs(w)
    picture(app, "kept")
    w.press("Down", "Down", "Down")
    expect(app, lambda: w.js(MARKED), OAKS[1], "walked over to the blocks")
    app = again(apps, app, graph, home)
    w = app.main
    expect(app, lambda: (tabs(w)[-1], found(w), w.js(MARKED)), ("*Search: oak", [["Oak", "Oak lane"], OAKS], OAKS[1]), "after a restart")
    w.press("Down")
    expect(app, lambda: w.js(MARKED), OAKS[2], "and one walks on")
    assert files(app) == before


def test_results_are_opened_and_stay(apps):
    app = boot(apps, apps.graph(FILES))
    w = app.main
    keep(app, "oak")
    expect(app, lambda: len(found(w)[1]), 3, "the results")
    n = len(tabs(w))
    w.press("Down", "Return")
    expect(app, lambda: (w.js(TITLE), len(tabs(w))), ("Oak lane", n + 1), "in a new tab, in front")
    w.press("ctrl+Page_Up")
    expect(app, lambda: w.js(MARKED), "Oak lane", "the results are still there, at the same one")
    w.press("ctrl+Return")
    expect(app, lambda: (len(tabs(w)), w.js("!!document.querySelector('.kept-search')")), (n + 2, True), "in a tab behind")
    w.press("Down", "Down", "alt+Return")
    expect(app, lambda: (w.js(TITLE), len(tabs(w))), ("Garden", n + 2), "in the same tab")
    in_text(w, "oak seeds for the fence")
    w.press("alt+Left")
    expect(app, lambda: w.js(MARKED), OAKS[1], "and Back leads to the results")
    w.click(".kept-search section:last-of-type [role=option]", nth=2)
    expect(app, lambda: w.js(TITLE), "Wood", "a click opens in a new tab too")
    expect(app, lambda: len(tabs(w)), n + 3, "a tab more")


def test_blocks_alone_are_kept_so(apps):
    app = boot(apps, apps.graph(FILES))
    w = app.main
    w.press("ctrl+k")
    w.type("oak")
    w.click(".among button", text="Blocks")
    app.wait(lambda: w.js("document.querySelectorAll('.picker [role=option]').length") == 5, "blocks, and the line to keep it")
    w.press("Up", "Return")
    expect(app, lambda: (w.js(COUNTS), w.js(BLOCKS)), (["3 blocks"], OAKS), "blocks alone")


def test_enter_waits_for_what_was_typed(apps):
    app = boot(apps, apps.graph(FILES))
    w = app.main
    keep(app, "pine")
    expect(app, lambda: found(w)[1], ["Garden a pine", "Wood TODO order pine cost:: 9"], "the results")
    w.press("ctrl+a")
    w.type("oak lane")
    w.press("Return")
    expect(app, lambda: w.js(TITLE), "Oak lane", "what fits the words that stand there")


def test_it_is_refined(apps):
    app = boot(apps, apps.graph(FILES))
    w = app.main
    keep(app, "oak")
    w.click(".kept-search .choices button", text="by text")
    expect(app, lambda: found(w)[0], ["Garden", "Wood"], "pages by their text")
    w.click(".kept-search .choices button", text="by either")
    expect(app, lambda: found(w)[0], ["Garden", "Oak", "Oak lane", "Wood"], "by either")
    w.click(".kept-search .choices button", text="none")
    expect(app, lambda: (w.js(COUNTS), w.js(BLOCKS)), (["3 blocks"], OAKS), "blocks alone")
    w.click(".kept-search .choices button", text="by name")
    w.click(".kept-search header button", text="Refine")
    w.click(".refined label:nth-child(1) input")
    w.type("fence planks")
    expect(app, lambda: found(w)[1], [SECOND, *OAKS[1:]], "any of these")
    w.click(".refined label:nth-child(3) input")
    w.type("second")
    expect(app, lambda: found(w)[1], OAKS[1:], "but not this")
    w.click(".refined label:nth-child(2) input")
    w.type("oak planks")
    expect(app, lambda: found(w)[1], OAKS[2:], "just so")
    picture(app, "refined")
    w.press("shift+Home", "Delete")
    w.type("planks oak")
    expect(app, lambda: found(w)[1], [], "but not the other way round")
    w.press("shift+Home", "Delete")
    w.click(".kept-search header button", text="Go on as a query")
    query = "@block and content match 'oak' and content match 'fence OR planks' and content match '-second'"
    expect(app, lambda: w.js("document.querySelector('.kept-search header textarea').value"), query, "the same as a query")
    w.press("End")
    w.type(" and task = 'TODO'")
    expect(app, lambda: (found(w)[1], tabs(w)[-1]), (OAKS[2:], f"*Search: {query} and task = 'TODO'"), "and more")
    w.type(" and")
    app.wait(lambda: w.js("document.querySelectorAll('.kept-search .problem').length") == 1, "what is wrong is said, once")


def test_from_words_to_a_query_and_back(apps):
    app = boot(apps, apps.graph(FILES))
    w = app.main
    keep(app, "oak")
    w.click(".kept-search header button", text="Refine")
    w.click(".refined label:nth-child(3) input")
    w.type("seeds")
    expect(app, lambda: found(w)[1], ["Garden planted an oak 1 more result inside", "Wood TODO order oak planks cost:: 30"], "without one")
    w.click(".kept-search header button", text="Go on as a query")
    field = "document.querySelector('.kept-search header textarea, .kept-search header input')"
    app.wait(lambda: w.js(f"{field}.tagName") == "TEXTAREA", "a query")
    w.press("End")
    w.type(" and (task = 'TODO' or task = 'DOING' or task = 'LATER' or task = 'NOW')")
    app.wait(lambda: w.js(f"{field}.offsetHeight") > 50, "all of it is seen")
    picture(app, "kept-query")
    app.wait(lambda: not w.js("[...document.querySelectorAll('.kept-search header button')].some(b => b.innerText === 'Back to words')"), "words can't say that")
    w.press("ctrl+a")
    w.type("pine")
    expect(app, lambda: w.js(f"[{field}.tagName, {field}.value]"), ["INPUT", "pine"], "who begins anew writes words")
    expect(app, lambda: found(w)[1], ["Garden a pine", "Wood TODO order pine cost:: 9"], "and they are found")
    w.press("Escape")
    time.sleep(0.3)
    assert w.js(f"{field}.value") == "pine", "Escape takes nothing away"
    w.click(".refined label:nth-child(1) input")
    w.type("order a")
    w.click(".kept-search header button", text="Go on as a query")
    w.click(".kept-search header button", text="Back to words")
    expect(app, lambda: w.js("[...document.querySelectorAll('.kept-search header input, .refined input')].map(i => i.value)"), ["pine", "order a", "", ""], "each in its field again")
    w.click(".kept-search section:last-of-type .picture")
    app.wait(lambda: w.js("!!document.querySelector('.menu')"), "the menu")
    assert "search tab" not in w.js("document.querySelector('.menu').innerText") and "Find pages" not in w.js("document.querySelector('.menu').innerText")


def test_a_pasted_comment_stays_off_when_saved(apps):
    app = boot(apps, apps.graph(FILES))
    w = app.main
    keep(app, "oak")
    w.click(".kept-search header button", text="Go on as a query")
    w.press("ctrl+a")
    w.paste("@block and content like '%oak%'\n-- #ignored\nand task = 'TODO'")
    app.wait(lambda: w.js(BLOCKS) == [OAKS[-1]], "the middle line does not run")
    w.click(".kept-search header button", text="Save as a page…")
    w.type("Oak tasks")
    w.press("Return")
    app.wait(lambda: "off(#ignored)" in (app.read("pages/Oak tasks.md") or ""), "disabled on one line")


def test_many_pages_before_the_blocks(apps):
    app = boot(apps, apps.graph({**FILES, **{f"pages/Oak {n}.md": "- x\n" for n in range(60)}}))
    w = app.main
    keep(app, "oak")
    app.wait(lambda: w.js(COUNTS) == ["62 pages", "3 blocks"], "all of them")
    w.click(".kept-search .counts .to", text="3 blocks")
    expect(app, lambda: w.js(MARKED), OAKS[0], "the first of the blocks")
    app.wait(lambda: w.js("(() => { const b = document.querySelector('.kept-search [aria-selected=true]').getBoundingClientRect(); return b.top > 0 && b.bottom < innerHeight })()"), "and it is seen")
    w.press("Down")
    expect(app, lambda: w.js(MARKED), OAKS[1], "one walks on from there")


def test_each_part_looks_its_own_way(apps):
    app = boot(apps, apps.graph(FILES))
    w = app.main
    keep(app, "o")
    app.wait(lambda: len(found(w)[1]) > 3, "the results")
    w.click(".kept-search section:last-of-type .picture")
    w.click(".menu button", text="As a table")
    app.wait(lambda: w.js("!!document.querySelector('.kept-search section:last-of-type table')"), "a table of the blocks")
    assert w.js(PAGES) == ["cost", "Oak", "Oak lane", "Wood"], "the pages stay a list"
    w.click(".answer-table th button", text="cost")
    row = "document.querySelector('.answer-table tbody tr').innerText.replace(/\\s+/g, ' ').trim()"
    expect(app, lambda: w.js(row)[:11], "☐order pine", "sorted by it")
    w.press(*["Down"] * 4)  # past the pages
    app.wait(lambda: w.js("document.querySelector('.answer-table tr[aria-selected=true]')?.rowIndex") == 1, "one walks through the table")
    picture(app, "kept-table")
    w.press("Return")
    expect(app, lambda: w.js(TITLE), "Wood", "and opens a row")


def test_saved_as_a_page_and_opened_again(apps):
    app = boot(apps, apps.graph(FILES))
    w = app.main
    before = files(app)
    keep(app, "oak")
    w.click(".kept-search .choices button", text="by either")
    w.click(".kept-search section:first-of-type .picture")
    w.click(".menu button", text="As a table")
    w.click(".kept-search header button", text="Save as a page…")
    w.type("wood")
    w.press("Return")
    app.wait(lambda: "There is a page wood already" in w.js("document.querySelector('.dialog').innerText"), "a page that is there stays")
    w.press("ctrl+a")
    w.type("Eiche")
    w.press("Return")
    app.wait(lambda: "Eiche is another name of Oak" in w.js("document.querySelector('.dialog').innerText"), "whose name it is")
    w.press("ctrl+a")
    w.type("All trees")
    w.press("Return")
    text = "- {{tine-query @block and content match 'oak'}}\n  tine.result-kinds:: pages-and-blocks\n  tine.page-match-scope:: both\n  tine.page-view:: table\n"
    expect(app, lambda: app.read("pages/All trees.md"), text, "the page")
    assert files(app) == {**before, "pages/All trees.md": text}
    app.wait(lambda: w.js("document.querySelectorAll('.split .query.half').length") == 2, "both answers on the page")
    halves = "[...document.querySelectorAll('.split .query.half')].map(h => h.innerText.replace(/\\s+/g, ' ').trim())"
    expect(app, lambda: w.js(halves), ["Pages 4 results", "Blocks 3 results"], "each counted")
    picture(app, "kept-page")
    (app.graph / "pages/New.md").write_text("- an oak more\n")
    expect(app, lambda: w.js(halves), ["Pages 5 results", "Blocks 4 results"], "it stays up to date")
    w.click(".split .query:not(.half)", button=3)
    w.click(".menu button", text="Open as a search tab")
    expect(app, lambda: w.js("document.querySelector('.kept-search header input')?.value"), "oak", "its words again")
    expect(app, lambda: len(w.js(BLOCKS)), 4, "and what it finds, without the query on the page")


def test_a_saved_one_is_undone_and_written_in(apps):
    app = boot(apps, apps.graph(FILES))
    w = app.main
    keep(app, "pine")
    w.click(".kept-search header button", text="Save as a page…")
    w.type("Pines")
    w.press("Return")
    app.wait(lambda: app.read("pages/Pines.md"), "the page")
    in_text(w, "a pine")
    w.press("End")
    w.type("!")
    expect(app, lambda: app.read("pages/Garden.md").splitlines()[-1], "- a pine!", "its results are blocks to write in")
    w.press("ctrl+z")
    expect(app, lambda: files(app)["pages/Garden.md"], FILES["pages/Garden.md"], "undone")
    w.press("ctrl+z")
    app.wait(lambda: "tine-query" not in (app.read("pages/Pines.md") or ""), "and the page's query too")
    w.press("alt+Left")
    app.wait(lambda: w.js("document.querySelector('.kept-search header input')?.value") == "pine", "the search is still in its tab")
    w.click(".kept-search header button", text="Save as a page…")
    w.type("Pines")
    w.press("Return")
    app.wait(lambda: "tine-query" in app.read("pages/Pines.md"), "the page that Undo has left without a word takes it again")


def test_a_new_name_is_sought_too(apps):
    app = boot(apps, apps.graph({**FILES, "pages/Wood.md": "- of [[Oak]] and pine\n"}))
    w = app.main
    keep(app, "[[Oak]]")
    expect(app, lambda: found(w)[1], ["Wood of [[Oak]] and pine"], "what links to it")
    w.press("ctrl+k")
    w.type("Oak")
    w.press("Return")
    app.wait(lambda: w.js(TITLE) == "Oak", "its page")
    w.press("ctrl+shift+p")
    w.type("rename page")
    w.press("Return")
    app.wait(lambda: "Rename Oak" in w.js("document.querySelector('[role=dialog]')?.innerText ?? ''"), "it asks")
    w.type("Quercus")
    w.press("Return")
    expect(app, lambda: w.js(TITLE), "Quercus", "renamed")
    w.press("alt+Left")
    expect(app, lambda: tabs(w)[-1], "*Search: [[Quercus]]", "the search before it")
    expect(app, lambda: found(w)[1], ["Wood of [[Quercus]] and pine"], "and it still finds it")


def test_a_table_and_back_leaves_no_word_in_the_page(apps):
    app = boot(apps, apps.graph(FILES))
    w = app.main
    keep(app, "oak")
    for words in ("As a table", "As a list"):
        w.click(".kept-search section:last-of-type .query .picture")
        app.wait(lambda: w.js("document.querySelector('.menu') !== null"), "the menu")
        w.click(".menu button", text=words)
        app.wait(lambda: w.js("!!document.querySelector('.kept-search table')") == (words == "As a table"), words)
    w.click(".kept-search header button", text="Save as a page…")
    app.wait(lambda: w.js("!!document.querySelector('[role=dialog] input')"), "a name")
    w.type("Oaks")
    w.press("Return")
    app.wait(lambda: (app.graph / "pages/Oaks.md").exists(), "the page")
    assert "list" not in app.read("pages/Oaks.md"), app.read("pages/Oaks.md")


@pytest.mark.parametrize("query", ["zgls", "lishi zhongguo", "zhongguo 2026"])
def test_names_by_pinyin_as_in_the_box(apps, query):
    title = "中国历史 2026"
    app = start(apps, {JOURNAL: "- one\n", f"pages/{title}.md": "- x\n"}, LC_ALL="zh_CN.UTF-8")
    w = app.main
    look_for(w, query)
    expect(app, lambda: lines(w)[-1:], [f"保留为搜索标签页：{query}"], "keep it in Chinese")
    assert title in lines(w)
    if query == "zgls":
        assert lines(w)[0] == title
    w.press("Up", "Return")
    expect(app, lambda: found(app.main)[0], [title], "the tab finds what the box has shown")


def test_keep_is_in_sight_beside_many_results(apps):
    app = boot(apps, apps.graph({**FILES, **{f"pages/Oak {n}.md": "- x\n" for n in range(60)}}))
    w = app.main
    look_for(w, "oak")
    app.wait(lambda: w.text(".picker .keep") == "Keep as a search tab: oak", "the search")
    picture(app, "many-pages")
    assert w.js("""(() => {
        const options = document.querySelectorAll('.picker [role=option]');
        const seen = e => {
            const r = e.getBoundingClientRect();
            return e.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2));
        };
        return options.length > 10 && options[0].getAttribute('aria-selected') === 'true' && seen(options[0]) && seen(options[options.length - 1]);
    })()""")
    w.click(".picker .keep")
    app.wait(lambda: w.js(COUNTS) == ["62 pages", "3 blocks"], "kept by mouse")
