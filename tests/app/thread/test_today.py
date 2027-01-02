"""What shows with today, under its blocks (chapter 06; situation S172)."""
import datetime, pathlib, re, time

import pytest

from test_crash import restart
from test_dates import command
from test_frame import tabs
from test_journal import midnight, title
from test_queries import picture
from test_settings import show
from tinekit import *

pytestmark = pytest.mark.needs("window")

NOTEBOOK = pathlib.Path(__file__).parents[3] / "fixtures/graphs/notebook"


def day(n):
    return TODAY + datetime.timedelta(days=n)


def on(n, what="SCHEDULED"):
    return f"\n  {what}: <{day(n):%Y-%m-%d %a}>"


WORK = f"- TODO dig{on(0)}\n- notes\n\t- TODO tax{on(3, 'DEADLINE')}\n- TODO late by two{on(-2)}\n- TODO far{on(30)}\n- DONE done{on(0)}\n- TODO moss{on(-90)}\n- TODO fern{on(-200, 'DEADLINE')}\n"
FILES = {JOURNAL: "- here\n", "pages/Work.md": WORK}


def foot(window):
    """heads and numbers of what shows with today"""
    return window.js("[...document.querySelectorAll('.query .query-name, .query .count, .query .problem, .upcoming > .none')].map(e => e.innerText.trim()).filter(t => t)")


def below(window):
    """the first lines of the blocks under it"""
    return window.js("""[...document.querySelectorAll('.cm-content .cm-line')].filter(l => { const head = document.querySelector('.edge, .today-line'); return head && head.compareDocumentPosition(l) & 4 && !l.closest('.title'); })
        .map(l => l.innerText.replace(/[\\n\\u200b\\ufeff]/g, '').trim()).filter(t => t && !/^(SCHEDULED|DEADLINE)/.test(t))""")


def due(window):
    """the tasks among them, without their dates"""
    return [re.split(r"\d{4}-", b)[0] for b in below(window) if b.startswith("TODO")]


def has_foot(app, wanted):
    expect(app, lambda: foot(app.main), wanted, "what shows with today")


def files_of(app):
    return {str(p.relative_to(app.graph)): p.read_text() for p in sorted(pathlib.Path(app.graph).rglob("*.md"))}


STANDARD = ["Scheduled & Deadline", "3 results", "Long overdue", "2 results"]


def test_what_is_due_and_in_one_line_what_is_long_overdue(apps):
    app = start(apps, FILES)
    has_foot(app, STANDARD)
    expect(app, lambda: due(app.main), ["TODO late by two", "TODO dig", "TODO tax"], "by their dates; those of long ago are only counted")
    picture(app, "today")
    app.main.click(".query:has(.query-name) .fold[aria-expanded=false]")
    app.wait(lambda: sum("TODO" in b for b in below(app.main)) == 5, "the late ones are open")
    time.sleep(1)  # the arrangement is written at the next pause
    app.close()
    assert files_of(app) == FILES, "looking writes nothing"
    app = restart(apps, app)
    app.wait(lambda: sum("TODO" in b for b in below(app.main)) == 5, "and still are after a restart")


HEAD = """(title => { const head = [...document.querySelectorAll('.query .query-name')].find(h => h.innerText === title)?.closest('.query');
    return head && { top: Math.round(head.getBoundingClientRect().top), scrolled: Math.round(document.querySelector('.column .cm-scroller').scrollTop) }; })"""


def unfold(app, title):
    app.wait(lambda: title in foot(app.main), "its head stands there")  # right after another page has taken over, the answers come anew
    app.main.click(".query:has(.query-name) .fold", nth=[h for h in foot(app.main) if h in ("Scheduled & Deadline", "Long overdue")].index(title))


@pytest.mark.parametrize("cursor", ["in a row of the day", "nowhere"])
def test_what_is_unfolded_opens_below_its_head(apps, cursor):
    """at the top of the page and a little further down, where more stands below than fits"""
    tasks = "".join(f"- TODO dig {n}{on(0)}\n- TODO moss {n}{on(-90)}\n" for n in range(40))
    app = start(apps, {JOURNAL: "- here\n" * 8, YESTERDAY: "- before\n" * 60, "pages/Work.md": tasks})
    app.wait(lambda: "40 results" in foot(app.main), "what is due")
    if cursor != "nowhere":
        end_of(app.main, "here")
    unfold(app, "Scheduled & Deadline")
    for scrolled in (0, 60):
        app.main.js(f"document.querySelector('.column .cm-scroller').scrollTop = {scrolled}")
        for title in ("Scheduled & Deadline", "Long overdue"):
            app.main.settle()
            shown = sum("TODO" in b for b in below(app.main))
            before = app.main.js(f"{HEAD}('{title}')")
            assert before["scrolled"] == scrolled
            unfold(app, title)
            app.wait(lambda: sum("TODO" in b for b in below(app.main)) > shown + 5, f"{title} is open")
            time.sleep(0.5)  # heights are told later than the rows come
            assert app.main.js(f"{HEAD}('{title}')") == before, f"{title}, from {scrolled}"
            unfold(app, title)
            app.wait(lambda: sum("TODO" in b for b in below(app.main)) <= shown, f"{title} is folded")


def test_each_page_stands_there_once(apps):
    """the days first, then the pages by name, each over all that is due of it"""
    of = lambda *n: "".join(f"- TODO dig {i}{on(i)}\n" for i in n)
    app = start(apps, {JOURNAL: "- here\n" + of(3), "pages/Work.md": of(0, 2), "pages/Attic.md": of(1)})
    has_foot(app, ["Scheduled & Deadline", "4 results"])
    names = "[...document.querySelectorAll('.under-page .group .page')].map(e => e.innerText.trim())"
    expect(app, lambda: app.main.js(names), [title(0), "Attic", "Work"], "the names")
    expect(app, lambda: due(app.main), ["TODO dig 3", "TODO dig 1", "TODO dig 0", "TODO dig 2"], "each once")


def test_nothing_due_takes_no_room(apps):
    app = start(apps, {JOURNAL: "- here\n", "pages/Work.md": "- TODO dig\n- DONE done" + on(0) + "\n"})
    app.main.settle()
    time.sleep(1)
    assert foot(app.main) == []
    write(app.graph, "pages/Work.md", "- TODO dig" + on(1) + "\n")
    has_foot(app, ["Scheduled & Deadline", "1 result"])


def test_done_there_it_is_done_at_its_place(apps):
    app = start(apps, FILES)
    has_foot(app, STANDARD)
    app.main.settle()
    end_of(app.main, "late by two")
    command(app, app.main, "Task: DONE")
    app.wait(lambda: "- DONE late by two" in app.read("pages/Work.md"), "done where it stands")
    has_foot(app, ["Scheduled & Deadline", "2 results", *STANDARD[2:]])
    assert any("late by two" in b for b in below(app.main)), "it stays while the cursor is in it"
    end_of(app.main, "here")
    app.wait(lambda: not any("late by two" in b for b in below(app.main)), "and goes with it")
    app.press("ctrl+z")
    app.wait(lambda: "- TODO late by two" in app.read("pages/Work.md"), "Undo, also from today's own block")
    has_foot(app, STANDARD)


def test_a_repeating_one_goes_on(apps):
    app = start(apps, {JOURNAL: "- here\n", "pages/Work.md": f"- TODO water\n  SCHEDULED: <{day(0):%Y-%m-%d %a} .+30d>\n"})
    has_foot(app, ["Scheduled & Deadline", "1 result"])
    app.main.settle()
    end_of(app.main, "water")
    command(app, app.main, "Task: DONE")
    app.wait(lambda: f"{day(30):%Y-%m-%d}" in app.read("pages/Work.md"), "its next time")
    end_of(app.main, "here")
    has_foot(app, [])


def order(window):
    """the names of the tasks, which are the only words in small letters"""
    return [m[0] for b in below(window) if re.match("TODO|LATER|DONE", b) and (m := re.search(r"[a-z]+", b))]


def test_a_repeating_one_keeps_its_place_until_one_leaves(apps):
    work = "".join(f"- TODO {name}\n  SCHEDULED: <{day(n):%Y-%m-%d %a}{more}>\n" for name, n, more in [("water", 0, " .+4d"), ("dig", 1, ""), ("mow", 2, ""), ("rake", 3, "")])
    app = start(apps, {JOURNAL: "- here\n", "pages/Work.md": work})
    expect(app, lambda: order(app.main), ["water", "dig", "mow", "rake"], "by their dates")
    app.main.settle()
    end_of(app.main, "water")
    command(app, app.main, "Task: DONE")
    app.wait(lambda: f"{day(4):%Y-%m-%d}" in app.read("pages/Work.md"), "its next time, still within the days to come")
    app.main.settle()
    time.sleep(1)
    assert order(app.main) == ["water", "dig", "mow", "rake"], "he is still in it"
    end_of(app.main, "mow")
    expect(app, lambda: order(app.main), ["dig", "mow", "rake", "water"], "where it belongs now")


def test_only_today_has_it(apps):
    app = start(apps, {**FILES, YESTERDAY: "- before\n"})
    has_foot(app, STANDARD)
    assert app.main.js("document.querySelectorAll('.today-foot').length") == 1
    midnight(app, app.main)
    under = """(() => { const head = document.querySelector('.today-foot'); if (!head) return null;
        return [...document.querySelectorAll('.column .title')].filter(t => t.compareDocumentPosition(head) & 4).at(-1)?.dataset.title; })()"""
    expect(app, lambda: app.main.js(under), title(1), "it stands under the new day alone")
    assert app.main.js("document.querySelectorAll('.today-foot').length") == 1


CONFIG = """{:default-queries {:journals [{:title "Doing" :query (task DOING)}
  {:title "Nothing" :query (task WAITING)}
  {:title "Wrong" :query (tsk DOING)}]}}"""


def test_the_queries_of_the_settings(apps):
    app = start(apps, {JOURNAL: "- here\n", "pages/Work.md": "- DOING dig\n", "logseq/config.edn": CONFIG})
    app.wait(lambda: len(foot(app.main)) >= 4, "both that say something")
    seen = foot(app.main)
    assert seen[:3] == ["Doing", "1 result", "Wrong"], "an empty one takes no room"
    assert "The query is not run" in seen[3] and "tsk" in seen[3], "named with its reason"
    assert app.read("logseq/config.edn") == CONFIG


def test_those_that_logseq_sets_up_itself(apps):
    app = start(apps, {JOURNAL: "- NOW write\n- LATER rest\n", YESTERDAY: "- DOING dig\n", "logseq/config.edn": (NOTEBOOK / "logseq/config.edn").read_text().replace(':default-home {:page "Projects"}', "")})
    has_foot(app, ["NOW", "2 results"])


def test_the_settings_say_how_far_and_whether(apps):
    app = start(apps, {**FILES, "logseq/config.edn": "{:scheduled/future-days 1}"})
    has_foot(app, ["Scheduled & Deadline", "2 results", "Long overdue", "2 results"])
    write(app.graph, "logseq/config.edn", "{:feature/disable-scheduled-and-deadline-query? true}")
    has_foot(app, [])


ARRANGED = "tine.journal-sections:: true\n\n- # Work\n\t- {{query (task DOING)}}\n\t- {{query (task WAITING)}}\n- # Home\n\t- {{query (task CANCELED)}}\n- a word of mine\n- {{upcoming}}\n"


def test_one_page_arranges_it(apps):
    later = f"journals/{day(5):%Y_%m_%d}.md"
    app = start(apps, {**FILES, "pages/Mine.md": ARRANGED, "pages/Other.md": "- DOING plan\n", later: "- trip\n"})
    has_foot(app, ["Query", "1 result", "1 day"])
    seen = below(app.main)
    assert [s for s in seen if s in ("Work", "# Work", "Home", "# Home", "a word of mine")] in (["Work", "a word of mine"], ["# Work", "a word of mine"]), "a heading over nothing takes no room"
    assert any("DOING plan" in s for s in seen)
    picture(app, "arranged")
    end_of(app.main, "a word of mine")
    app.type(" too")
    app.wait(lambda: "- a word of mine too\n" in app.read("pages/Mine.md"), "written where it stands")
    write(app.graph, "pages/Mine.md", app.read("pages/Mine.md").replace("(task DOING)", "(task TODO)"))
    app.wait(lambda: "6 results" in foot(app.main), "it follows the page")
    pathlib.Path(app.graph, "pages/Mine.md").unlink()
    app.main.press("Escape")
    app.wait(lambda: foot(app.main) == STANDARD, "without it, the standard sections", 25)


def test_the_settings_say_which_page_arranges_it(apps):
    """else one turns the switch, and nothing happens"""
    app = start(apps, {**FILES, "pages/Mine.md": ARRANGED})
    w = app.main
    show(app, w, "Tasks with a date")
    app.wait(lambda: "Mine" in (w.js("document.querySelector('.setting [role=status]')?.innerText") or ""), "the page is named")
    w.click(".setting [role=status] button")
    app.wait(lambda: "a word of mine" in rows(w), "and it leads there")
    assert not w.js("!!document.querySelector('.settings')")
def upcoming(window, where=""):
    """of each "Upcoming" under `where`, whether it is open, and the days in it"""
    return window.js(f"[...document.querySelectorAll('{where} .upcoming')].filter(e => e.checkVisibility()).map(e => [e.querySelector('.fold').ariaExpanded === 'true', e.querySelectorAll('.page').length])")


def turn(window, nth, where=""):
    window.click(f"{where} .upcoming > .fold", nth=nth)


OPEN, SHUT = [True, 1], [False, 0]
LATER = f"journals/{day(5):%Y_%m_%d}.md"


def test_each_upcoming_is_opened_by_itself(apps):
    """two blocks, and two in one block; each is as it was left when he comes back"""
    page = "tine.journal-sections:: true\n\n- {{upcoming}}\n- between\n- {{upcoming}} and {{upcoming}}\n"
    app = start(apps, {JOURNAL: "- here\n", "pages/Mine.md": page, LATER: "- trip\n"})
    w = app.main
    expect(app, lambda: upcoming(w), [SHUT] * 3, "all shut at first")
    turn(w, 0)
    expect(app, lambda: upcoming(w), [OPEN, SHUT, SHUT], "the first alone")
    picture(app, "upcoming")
    turn(w, 2)
    expect(app, lambda: upcoming(w), [OPEN, SHUT, OPEN], "the third too")
    turn(w, 0)
    expect(app, lambda: upcoming(w), [SHUT, SHUT, OPEN], "shut by itself")
    w.click(".today-foot button")
    app.wait(lambda: w.js("document.querySelector('.title')?.dataset.title") == "Mine", "the page that arranges it")
    expect(app, lambda: upcoming(w), [SHUT] * 3, "there they are others")
    turn(w, 1)
    expect(app, lambda: upcoming(w), [SHUT, OPEN, SHUT], "and opened by themselves")
    command(app, w, "Go to today, in the journals")
    expect(app, lambda: upcoming(w), [SHUT, SHUT, OPEN], "under today as he left them")
    end_of(w, "between")
    w.press("Down", "End")
    expect(app, lambda: upcoming(w), [SHUT, SHUT], "where he writes, its text stands")
    end_of(w, "here")
    expect(app, lambda: upcoming(w), [SHUT, SHUT, OPEN], "and then it is as before")
    midnight(app, w)
    expect(app, lambda: upcoming(w), [SHUT, SHUT, OPEN], "also under the next day")
    app.main.settle()
    assert app.read("pages/Mine.md") == page, "looking writes nothing"


def test_each_upcoming_in_a_split_and_in_the_side_bar(apps):
    app = start(apps, {JOURNAL: "- here\n- [[Mine]]\n", "pages/Mine.md": "tine.journal-sections:: true\n\n- {{upcoming}}\n", LATER: "- trip\n"})
    w, left, right, aside = app.main, ".split:nth-of-type(1)", ".split:nth-of-type(2)", ".side.right"
    expect(app, lambda: upcoming(w), [SHUT], "under today")
    w.click(".mark.PageLink", text="Mine", mods=("shift",))
    expect(app, lambda: upcoming(w, aside), [SHUT], "in the side bar")
    turn(w, 0, aside)
    expect(app, lambda: (upcoming(w), upcoming(w, aside)), ([SHUT, OPEN], [OPEN]), "that alone")
    w.click(".column .cm-line", text="here")
    w.press("ctrl+backslash")
    expect(app, lambda: upcoming(w), [SHUT, SHUT, OPEN], "two splits")
    turn(w, 1)
    expect(app, lambda: upcoming(w), [SHUT, OPEN, OPEN], "the second split alone")
    w.press("ctrl+shift+backslash")
    expect(app, lambda: upcoming(w), [SHUT, OPEN, OPEN, OPEN], "divided it shows what one saw")
    turn(w, 2)
    expect(app, lambda: upcoming(w), [SHUT, OPEN, SHUT, OPEN], "and goes its own way")


def test_each_upcoming_where_a_block_is_embedded_and_in_a_table(apps):
    me = "6a8a5b1e-1111-4222-8333-123456789abc"
    here = f"- here\n- {{{{embed (({me}))}}}}\n- {{{{embed (({me}))}}}}\n- | a | b |\n  |---|---|\n  | {{{{upcoming}}}} | {{{{upcoming}}}} |\n- last\n"
    app = start(apps, {"pages/Source.md": f"- {{{{upcoming}}}}\n  id:: {me}\n", JOURNAL: here, LATER: "- trip\n"})
    w = app.main
    expect(app, lambda: upcoming(w), [SHUT] * 4, "two embeds, two cells")
    wanted = [SHUT] * 4
    for n in (1, 2, 0, 3):
        turn(w, n)
        wanted = [*wanted[:n], OPEN, *wanted[n + 1:]]
        expect(app, lambda: upcoming(w), wanted, f"{n}")
    turn(w, 1)
    turn(w, 3)
    wanted = [OPEN, SHUT, OPEN, SHUT]
    expect(app, lambda: upcoming(w), wanted, "shut again")
    command(app, w, "Go to the list of all pages")
    app.wait(lambda: not upcoming(w), "elsewhere")
    w.press("alt+Left")
    expect(app, lambda: upcoming(w), wanted, "back again, as he left them")


def test_made_with_what_shows_now(apps):
    app = start(apps, {**FILES, "logseq/config.edn": CONFIG})
    app.wait(lambda: len(foot(app.main)) == 6, "all sections")
    before = foot(app.main)
    app.main.click(".today-foot button")
    app.wait(lambda: pathlib.Path(app.graph, "pages/With today.md").exists(), "the page is there")
    app.wait(lambda: "tine.journal-sections:: true" in app.read("pages/With today.md"), "and says what it is")
    assert ':title "Doing"' in app.read("pages/With today.md"), "also what says nothing now"
    command(app, app.main, "Go to today, in the journals")
    app.wait(lambda: foot(app.main) == before, "the same shows")
    assert app.read("logseq/config.edn") == CONFIG


def test_renamed_it_still_arranges(apps):
    app = start(apps, {**FILES, "pages/Mine.md": "tine.journal-sections:: true\n\n- {{query (task TODO)}}\n- a word of mine\n"})
    seen = ["Query", "6 results"]
    has_foot(app, seen)
    other = second_window(app)
    expect(app, lambda: foot(other), seen, "in the second window")
    app.main.click(".today-foot button")
    app.wait(lambda: app.main.js("document.querySelector('.title')?.dataset.title") == "Mine", "the page")
    app.main.click(".title")
    app.main.press("ctrl+a")
    app.type("Ours")
    app.main.press("Return")
    app.wait(lambda: pathlib.Path(app.graph, "pages/Ours.md").exists(), "from its title")
    names = ["Ours", "Theirs", "Mine"]
    for was, now in [(None, None), *zip(names, names[1:])]:
        if now:
            pathlib.Path(app.graph, f"pages/{was}.md").rename(pathlib.Path(app.graph, f"pages/{now}.md"))
            time.sleep(4)  # taken in
        write(app.graph, f"pages/{now or 'Ours'}.md", app.read(f"pages/{now or 'Ours'}.md").replace("of mine", "of mine too"))
        app.wait(lambda: any("of mine" + " too" * (names.index(now or "Ours") + 1) in b for b in below(other)), f"it is still asked: {now}", 25)
        expect(app, lambda: foot(other), seen, "the same as before")


def test_folded_there_it_stays_folded(apps):
    """a section that a page arranges, and the late ones on the page that "Arrange" makes"""
    app = start(apps, FILES)
    has_foot(app, STANDARD)
    app.main.click(".today-foot button")
    made = "pages/With today.md"
    app.wait(lambda: pathlib.Path(app.graph, made).exists() and "collapsed:: true" in app.read(made), "the late ones are folded on it, too")
    command(app, app.main, "Go to today, in the journals")
    has_foot(app, STANDARD)
    unfold(app, "Long overdue")
    app.wait(lambda: "collapsed:: true" not in app.read(made), "the page says so")
    unfold(app, "Scheduled & Deadline")
    app.wait(lambda: "collapsed:: true" in app.read(made).split("Long overdue")[0], "and of the other")
    late = lambda: order(app.main)
    expect(app, late, ["fern", "moss"], "only the late ones are open")
    app.close()
    app = restart(apps, app)
    expect(app, late, ["fern", "moss"], "also after a restart")


def test_what_finds_pages_too_is_asked_there(apps):
    app = start(apps, {JOURNAL: "- here\n", "pages/Zebra.md": "- stripes\n", "pages/Mine.md": "tine.journal-sections:: true\n\n- {{tine-query @block and content match 'zebra' {:title \"Animals\"}}}\n  tine.result-kinds:: pages-and-blocks\n- {{query (task WAITING)}}\n"})
    has_foot(app, ["Animals", "1 result", "0 results"])


def test_arrange_twice_while_looking_for_a_free_name(apps, tmp_path):
    gate = tmp_path / "answer"
    app = start(apps, FILES, TINE_TEST_HELD_ASKED=f"With today 50:{gate}")
    w = app.main
    app.wait(lambda: w.js("!!document.querySelector('.today-foot button')"), "Arrange")
    end_of(w, "here")
    w.js("(() => { const b = document.querySelector('.today-foot button'); b.click(); b.click() })()")
    try:
        app.wait(lambda: "trial: asked" in app.log(), "looking for a free name")
        assert "already in progress" in w.js("document.body.innerText")
        w.type("!")
    finally:
        gate.touch()
    app.wait(lambda: (app.graph / "pages/With today.md").exists(), "made once")
    app.wait(lambda: "- here!" in app.read(JOURNAL), "what he typed meanwhile is in the journal")
    # One live question may be evaluated more than once.
    assert len(set(re.findall(r"trial: asked (\d+)", app.log()))) == 1


def test_leaving_a_tab_cancels_the_search_for_a_free_name(apps, tmp_path):
    gate = tmp_path / "answer"
    app = start(apps, FILES, TINE_TEST_HELD_ASKED=f"With today 50:{gate}")
    w = app.main
    w.press("ctrl+t")
    app.wait(lambda: len(tabs(w)) == 2 and w.js("!!document.querySelector('.today-foot button')"), "Arrange")
    w.click(".today-foot button")
    try:
        app.wait(lambda: "trial: asked" in app.log(), "looking for a free name")
        w.click(".tab .close", nth=1)
        app.wait(lambda: len(tabs(w)) == 1, "closed the tab before releasing the held answer")
    finally:
        gate.touch()
    still(app)
    assert not (app.graph / "pages/With today.md").exists()
