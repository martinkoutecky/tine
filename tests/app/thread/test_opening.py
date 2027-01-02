"""One opens Tine, or goes to the journals, and writes: the letters stand in today, whatever today holds (06, 10). And where no
block has the cursor, what is typed isn't lost without a word."""
import pathlib

import pytest

from tinekit import *

pytestmark = pytest.mark.needs("window")
FERRY = {"pages/Ferry.md": "- ferry times\n- bus\n"}
LONG = "".join(f"- line {n:03}\n" for n in range(300))
SAID = "No block has the cursor"


def at_once(apps, files, **env):
    """as soon as there is a window, and before anything has been waited for"""
    return boot(apps, apps.graph(files), **env)


def to_journals(app):
    app.main.click(".side.left .rows > :first-child")


def there(app, row):
    app.wait(lambda: any(row in r for r in rows(app.main)), f"{row} is shown")


@pytest.mark.parametrize("today, wanted", [
    ("- one\n- two\n", ["one", "two", "abc def"]),
    ("- one\n\t- two\n", ["one", "  two", "abc def"]),
    ("- one\n- \n", ["one", "abc def"]),
    ("- one\n\t- \n", ["one", "  abc def"]),
    ("no bullet at all\n", None),
    (None, ["abc def"]),
], ids=["full", "deep", "empty bullet", "empty child", "only a head", "no file"])
def test_who_opens_tine_writes_in_today(apps, today, wanted):
    app = at_once(apps, {YESTERDAY: "- of yesterday\n", **FERRY, **({JOURNAL: today} if today else {})})
    app.type("abc def")
    if wanted:
        has(app, wanted)
    else:
        app.wait(lambda: "abc def" in (app.read(JOURNAL) or ""), "it is in today")
        assert app.read(JOURNAL).startswith("no bullet at all\n")
    assert app.read(YESTERDAY) == "- of yesterday\n"


def test_while_a_large_graph_is_read(apps):
    page = "".join(f"- line {i} with [[p{i}]] and #tag{i % 7}\n" for i in range(150))
    files = {f"pages/p{n}.md": page for n in range(3000)}
    app = at_once(apps, {JOURNAL: "- one\n- two\n", YESTERDAY: "- of yesterday\n", **files})
    app.type("abc")
    app.press("Return")
    app.type("def")
    has(app, ["one", "two", "abc", "def"], limit=30)
    assert app.read(YESTERDAY) == "- of yesterday\n"


def test_who_only_looks_changes_no_file(apps):
    app = at_once(apps, {JOURNAL: "- one\n- two", YESTERDAY: "- of yesterday\n", **FERRY})  # no line end at the end
    there(app, "two")
    path = pathlib.Path(app.graph, JOURNAL)
    before = path.stat().st_mtime_ns
    to_journals(app)
    app.press("Up", "Down", "Left", "Right")
    in_text(app.main, "of yesterday")
    to_journals(app)
    app.press("Escape")
    still(app)
    assert app.close() == 0
    assert (path.read_text(), path.stat().st_mtime_ns) == ("- one\n- two", before)


def test_nor_makes_one(apps):
    app = at_once(apps, {YESTERDAY: "- of yesterday\n"})
    there(app, "of yesterday")
    to_journals(app)
    app.press("Return")
    app.press("BackSpace")
    still(app)
    assert not (app.read(JOURNAL) or "").replace("-", "").strip()


WAYS = {
    "a click": lambda app: to_journals(app),
    "by key": lambda app: app.press("Escape", "Escape", "g", "j"),
    "a new tab": lambda app: app.press("ctrl+t"),
}


@pytest.mark.parametrize("way", WAYS)
@pytest.mark.parametrize("before", ["another page", "yesterday", "in the middle of today"])
def test_every_way_to_the_journals_leads_to_the_end_of_today(apps, way, before):
    app = start(apps, {JOURNAL: "- one [[Ferry]]\n- two\n", YESTERDAY: "- of yesterday\n", **FERRY})
    if before == "another page":
        app.main.click(".mark.PageLink", text="Ferry")
        there(app, "ferry times")
        end_of(app.main, "bus")
    else:
        end_of(app.main, "of yesterday" if before == "yesterday" else "two")
    WAYS[way](app)
    app.type("abc")
    has(app, ["one [[Ferry]]", "two", "abc"])
    assert (app.read(YESTERDAY), app.read("pages/Ferry.md")) == ("- of yesterday\n", FERRY["pages/Ferry.md"])


def test_the_empty_row_goes_when_one_leaves_it(apps):
    app = start(apps, {JOURNAL: "- one\n- two\n", YESTERDAY: "- of yesterday\n"})
    count = lambda: app.main.js("document.querySelectorAll('.cm-line').length")
    app.wait(lambda: count() == 4, "two blocks, an empty row, and yesterday")
    end_of(app.main, "one")
    app.wait(lambda: count() == 3, "it is gone")
    to_journals(app)
    app.wait(lambda: count() == 4, "it is there again")
    app.press("BackSpace")
    app.type("!")
    has(app, ["one", "two!"])


def test_a_long_day_shows_where_one_writes(apps):
    app = at_once(apps, {JOURNAL: LONG, YESTERDAY: "- of yesterday\n"})
    app.wait(lambda: "line 299" in rows(app.main), "its end is seen")
    app.type("abc")
    app.wait(lambda: app.read(JOURNAL) == LONG + "- abc\n", "it stands there")


def test_the_answer_of_a_query_leaves_the_beginning_of_today_in_sight(apps):
    """until something is pressed; from then on the row with the cursor stands still (W5)"""
    tasks = "".join(f"- TODO task {n}\n" for n in range(40))
    app = start(apps, {JOURNAL: "- first\n- {{query (task TODO)}}\n", "pages/Tasks.md": tasks})
    w = app.main
    top = lambda: w.js("document.querySelector('.cm-scroller').scrollTop")
    app.wait(lambda: sum("task" in r for r in rows(w)) > 10, "the answer")
    app.wait(lambda: top() == 0 and rows(w)[0] == "first", "the beginning is seen")
    app.type("last")
    has(app, ["first", "{{query (task TODO)}}", "last"])
    app.wait(lambda: top() > 0, "and now where one writes")


def test_what_the_user_does_meanwhile_wins(apps):
    """the journals are asked for, and at once something else: they take nothing over when they come"""
    app = start(apps, {JOURNAL: "- one [[Ferry]]\n- two\n", **FERRY})
    app.main.click(".mark.PageLink", text="Ferry")
    there(app, "ferry times")
    to_journals(app)
    app.press("ctrl+k")
    app.type("Ferry")
    app.wait(lambda: app.main.js("document.querySelector('.picker input')?.value") == "Ferry", "the letters are in the box")
    app.press("Return")
    there(app, "ferry times")
    in_text(app.main, "bus", at=(1, 0.5))
    app.press("End")
    app.type("!")
    has(app, ["ferry times", "bus!"], "pages/Ferry.md")
    assert outline(app.read(JOURNAL)) == ["one [[Ferry]]", "two"]


def test_going_back_leads_to_where_one_was(apps):
    app = start(apps, {JOURNAL: "- one [[Ferry]]\n- two\n", YESTERDAY: "- of yesterday\n", **FERRY})
    end_of(app.main, "of yesterday")
    app.main.click(".mark.PageLink", text="Ferry")
    there(app, "ferry times")
    app.press("alt+Left")
    there(app, "of yesterday")
    app.type("!")
    has(app, ["of yesterday!"], YESTERDAY)


def test_letters_that_go_nowhere_are_no_commands_and_that_is_said(apps):
    app = start(apps, {JOURNAL: "- one [[Ferry]]\n", **FERRY})
    left = lambda: app.main.js("!!document.querySelector('.side.left .rows')?.checkVisibility()")
    app.main.click(".mark.PageLink", text="Ferry")
    there(app, "ferry times")
    assert left()
    app.type("the little one goes right")
    app.wait(lambda: any(SAID in n for n in notices(app.main)), "it is said that nothing was written")
    still(app)
    assert left(), "T L in the middle of a word"
    assert (app.read(JOURNAL), app.read("pages/Ferry.md")) == ("- one [[Ferry]]\n", FERRY["pages/Ferry.md"])
    time.sleep(1.2)
    app.press("t", "l")
    still(app)
    assert left(), "however late the letters come, he is still writing"
    app.press("Shift_L", "t", "l")
    still(app)
    assert left(), "nothing else has happened"
    app.press("Escape", "t")
    time.sleep(2.2)
    app.press("l")
    app.wait(lambda: not left(), "as a command of its own it works, and nobody has to hurry")
    app.press("t", "Down", "l")
    app.press("Escape")
    still(app)
    assert not left(), "another key between them ends the wait"
