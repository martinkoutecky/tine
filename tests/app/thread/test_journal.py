"""The journal: today and all days before it in one list (chapter 06, row 37)."""
import datetime, time

import pytest

from test_dates import command, day
from tinekit import *

pytestmark = pytest.mark.needs("window")

SCROLLER = "document.querySelector('.column .cm-scroller')"
TITLES = "[...document.querySelectorAll('.column .title')].map(t => t.dataset.title)"
# the window's clock goes on by a day
MIDNIGHT = """(() => { const D = Date; window.Date = class extends D { constructor(...a) { if (a.length) super(...a); else super(D.now() + 86400000 * %d); } }; })()"""


def path(n):
    return f"journals/{day(n):%Y_%m_%d}.md"


def title(n):
    d = day(n)
    th = "th" if d.day in (11, 12, 13) else {1: "st", 2: "nd", 3: "rd"}.get(d.day % 10, "th")
    return f"{d:%b} {d.day}{th}, {d.year}"


def top_of(w, text):
    """where the row that begins with `text` stands on the screen"""
    return w.js(f"[...document.querySelectorAll('.column .cm-line')].find(l => l.textContent.startsWith({text!r}))?.getBoundingClientRect().top ?? null")


def midnight(app, w, days=1):
    w.js(MIDNIGHT % days)
    app.wait(lambda: w.js("document.querySelector('.journal-says')?.textContent ?? ''").startswith("It is "), "it is said that a day has begun", 12)


def days_are_there(app, w, titles, what="the days"):
    expect(app, lambda: w.js(TITLES)[: len(titles)], titles, what)


def scrolled_to(app, w, text):
    """down the list until this row is on the screen; the row that one reads never leaps"""
    for _ in range(80):
        if w.js("innerHeight") > (top_of(w, text) or 1e9):  # below it a few rows are drawn as well
            return
        w.wheel(6, ".split .column")
        w.settle()
    raise AssertionError(f"{text} did not come; the last days: {w.js(TITLES)}")


@pytest.mark.parametrize("nth", range(3))
def test_it_opens_at_today(apps, nth):
    """nobody has scrolled: the days fill one after the other, and what stood there until then does not bring the view with it"""
    days = {path(-n): "".join(f"- {n} row {i}.\n" for i in range(9)) for n in range(1, 12)}
    app = boot(apps, apps.graph(days | {JOURNAL: "- of today\n"}))
    w = app.main
    app.wait(lambda: top_of(w, "of today") is not None and w.js(f"{SCROLLER}.scrollHeight > 3 * {SCROLLER}.clientHeight"), "the days, two windows of them under this one")
    time.sleep(1)
    w.settle()
    assert w.js(SCROLLER + ".scrollTop") == 0


def test_all_days_one_after_the_other(apps):
    files = {path(-3 * n): f"- day {n} begins\n" + "".join(f"- {n} row {i}\n" for i in range(9)) for n in range(1, 45)}
    app = start(apps, files | {JOURNAL: "- of today\n"})
    w = app.main
    scrolled_to(app, w, "day 44 begins")
    before = app.files()
    there, stood = w.js(SCROLLER + ".scrollTop"), top_of(w, "day 44 begins")
    w.press("ctrl+shift+p")
    app.wait(lambda: w.js("!document.activeElement.closest('.column')"), "the commands")
    w.press("Escape")
    app.wait(lambda: w.js("!!document.activeElement.closest('.column')"), "the keys go to the text again")
    w.settle()
    assert w.js(SCROLLER + ".scrollTop") == there, "a small window that closes leaves one where one was"
    command(app, w, "Go to today, in the journals")
    app.wait(lambda: w.js(TITLES)[:2] == [title(0), title(-3)] and w.js(SCROLLER + ".scrollTop") == 0, "today in one move")
    app.wait(lambda: len(w.js(TITLES)) < 30, "the old ones have gone, so that writing is not dearer for having read")
    w.press("alt+Left")
    app.wait(lambda: abs((top_of(w, "day 44 begins") or 1e9) - stood) < 1, "Back leads to where one was")
    assert app.files() == before, "looking makes no file"


def test_a_day_that_comes_behind_today_brings_nobody_to_the_cursor(apps):
    """the cursor is in the empty row that ends today: what comes right behind it leaves it there, and him where he reads"""
    app = boot(apps, apps.graph({JOURNAL: "- first\n" + "".join(f"- row {i}\n" for i in range(60))}))
    w = app.main
    app.wait(lambda: w.js(SCROLLER + ".scrollTop") > 0, "one sees the end of a long day, where one writes")
    w.js(SCROLLER + ".scrollTop = 0")
    app.wait(lambda: top_of(w, "first") is not None, "one has scrolled to its beginning")
    w.settle()
    stood, high = top_of(w, "first"), w.js(SCROLLER + ".scrollHeight")
    write(app.graph, path(-1), "- before\n")
    app.wait(lambda: w.js(SCROLLER + ".scrollHeight") > high, "yesterday stands below")
    w.settle()
    assert top_of(w, "first") == stood
    app.type("x")
    app.wait(lambda: app.read(JOURNAL).endswith("- row 59\n- x\n"), "the cursor has stayed in its row")


def test_a_day_that_is_only_mentioned_has_its_place(apps):
    files = {path(-2): "- two ago\n", path(-6): "- six ago\n", path(3): "- ahead\n", "pages/Plan.md": f"- met [[{title(-4)}]]\n- and [[{day(9)}]]\n"}
    app = start(apps, files | {JOURNAL: "- of today\n"})
    w = app.main
    days_are_there(app, w, [title(0), title(-2), title(-4), title(-6)])
    app.wait(lambda: "met " + title(-4) in rows(w), "what mentions it stands under it")
    write(app.graph, "pages/Plan.md", f"- met [[{title(-5)}]]\n")
    days_are_there(app, w, [title(0), title(-2), title(-5), title(-6)], "it follows the mention")
    assert sorted(f for f in app.files() if f.startswith("journals/")) == sorted([JOURNAL, path(-2), path(-6), path(3)])


def test_midnight_while_one_writes(apps):
    app = start(apps, {JOURNAL: "- first\n- begun\n", path(-1): "- before\n"})
    w = app.main
    end_of(w, "begun")
    w.type(" at")
    app.wait(lambda: top_of(w, "begun at") is not None, "the letters are drawn")
    stood = top_of(w, "begun at")
    midnight(app, w)
    w.type(" night")
    has(app, ["first", "begun at night"])
    assert abs(top_of(w, "begun at night") - stood) < 1, "the row one writes in has not moved"
    assert path(1) not in app.files(), "the new day has no file yet"
    w.click(".journal-says")
    days_are_there(app, w, [title(1), title(0), title(-1)], "the new day first")
    app.wait(lambda: w.js("!document.querySelector('.journal-says')"), "it is not said any more")
    w.type("morning")
    app.wait(lambda: app.read(path(1)) == "- morning\n", "the first letter begins the day")
    has(app, ["first", "begun at night"])


def test_s190_the_next_morning_the_cursor_is_where_it_was(apps):
    """Tine was left behind another window over three midnights with the cursor in a word: the new day is seen, and so is the cursor"""
    app = start(apps, {JOURNAL: "- first\n- begun\n", path(-1): "- before\n"})
    w = app.main
    end_of(w, "begun", ["Left"])
    w.js("document.hasFocus = () => false")
    midnight(app, w, 3)
    days_are_there(app, w, [title(3), title(0), title(-1)], "the new day first")
    app.wait(lambda: w.js(SCROLLER + ".scrollTop") == 0, "the new day is in sight")
    w.js("delete document.hasFocus")  # he comes back
    w.type("back")
    has(app, ["first", "begubackn"])
    assert path(3) not in app.files()
    w.click(".journal-says")
    w.type("morning")
    app.wait(lambda: app.read(path(3)) == "- morning\n", "one click, and one writes in the new day")


def test_midnight_at_the_very_top(apps):
    """also there the new day moves nothing that one looks at"""
    app = boot(apps, apps.graph({JOURNAL: "- first\n" + "".join(f"- row {i}\n" for i in range(60)), path(-1): "- before\n"}))  # start() would scroll up
    w = app.main
    app.wait(lambda: w.js(SCROLLER + ".scrollTop") > 0, "one sees the end of a long day, where one writes")
    w.js(SCROLLER + ".scrollTop = 0")
    app.wait(lambda: top_of(w, "first") is not None, "one has scrolled to its beginning")
    stood = top_of(w, "first")
    midnight(app, w, 3)
    app.wait(lambda: w.js(SCROLLER + ".scrollTop") > 0, "the new day stands above")
    time.sleep(0.5)
    assert abs(top_of(w, "first") - stood) < 1
    w.js(SCROLLER + ".scrollTop = 0")
    days_are_there(app, w, [title(3), title(0)], "days without anything in between are left out")


def test_who_goes_to_the_top_stays_there(apps):
    """also if the page gets the keys back in the same moment: Escape and Escape again, which opens the choice of a split and leaves it"""
    app = boot(apps, apps.graph({JOURNAL: "- first\n" + "".join(f"- row {i}\n" for i in range(60))}))
    w = app.main
    app.wait(lambda: w.js(SCROLLER + ".scrollTop") > 0, "one sees the end of a long day, where one writes")
    w.press("Escape", "Escape")
    for _ in range(8):
        w.press("ctrl+End")
        app.wait(lambda: w.js(SCROLLER + ".scrollTop") > 0, "the end")
        w.settle()
        w.press("ctrl+Home", "Escape", "Escape")
        w.settle()
        time.sleep(0.2)
        assert w.js(SCROLLER + ".scrollTop") == 0, "he has gone to the top"


def test_from_day_to_day(apps):
    app = start(apps, {JOURNAL: "- of today\n", path(-1): "- before\n"})
    w = app.main
    before = app.files()
    end_of(w, "before")
    command(app, w, "Go to the previous day")
    days_are_there(app, w, [title(-2)])
    command(app, w, "Go to the next day")
    expect(app, lambda: own_rows(w), ["before"], "the day after it")
    command(app, w, "Go to tomorrow")
    days_are_there(app, w, [title(1)])
    command(app, w, "Go to a day…")
    app.wait(lambda: w.js("document.activeElement.closest('.calendar') !== null"), "the calendar has the keys")
    w.press("Up", "Return")
    days_are_there(app, w, [title(-6)])
    assert app.files() == before, "looking makes no file"


@pytest.mark.parametrize("name, text", [(f"pages/{day(-2)}.md", "- a file by another program\n"), ("pages/Trip.md", f"title:: {title(-2)}\n\n- a file by another program\n")])
def test_a_page_named_or_titled_by_a_date_is_that_day(apps, name, text):
    app = start(apps, {JOURNAL: "- of today\n", name: text})
    w = app.main
    days_are_there(app, w, [title(0), title(-2)])
    end_of(w, "a file by another program")
    w.type("!")
    app.wait(lambda: app.read(name).endswith("- a file by another program!\n"), "the edit is in that file")
    assert path(-2) not in app.files()


def test_s087_one_day_in_two_places(apps):
    app = start(apps, {JOURNAL: "- of today\n", path(-2): "- in the folder\n", f"pages/{title(-2)}.md": "- among the pages\n"})
    w = app.main
    days_are_there(app, w, [title(0), title(-2)])
    end_of(w, "in the folder")
    w.type("!")
    app.wait(lambda: app.read(path(-2)) == "- in the folder!\n", "the one in the folder of the days is shown")
    assert app.read(f"pages/{title(-2)}.md") == "- among the pages\n" and "among the pages" not in own_rows(w)


def test_s073_today_twice_before_it_has_a_file(apps):
    app = boot(apps, apps.graph({path(-1): "- before\n"}))
    w = app.main
    days_are_there(app, w, [title(0), title(-1)])
    other = second_window(app, like=False)
    app.wait(lambda: other.js(TITLES)[:1] == [title(0)], "the second one too")
    w.type("one")
    app.wait(lambda: rows(other)[:1] == ["one"], "the other shows it")
    end_of(other, "one")
    other.press("Return")
    other.type("two")
    has(app, ["one", "two"], limit=20)  # the first save of a new page may wait for a busy disk
    assert app.read(JOURNAL) == "- one\n- two\n"


def test_days_are_called_as_the_graph_says(apps):
    files = {"logseq/config.edn": '{:journal/page-title-format "EEEE, dd.MM.yyyy"}\n', path(-1): "- before\n", "pages/Old.md": f"- [[{title(-3)}]] and [[{day(-4)}]]\n"}
    app = start(apps, files | {JOURNAL: "- of today\n"})
    days_are_there(app, app.main, [f"{day(n):%A, %d.%m.%Y}" for n in (0, -1, -3, -4)], "links in any of the usual ways reach their days")


TOP = """(() => { const b = document.querySelector('.split .cm-scroller'), t = b.getBoundingClientRect().top;
 const l = [...b.querySelectorAll('.cm-line')].find(l => l.getBoundingClientRect().bottom > t + 1);
 return l && [l.innerText, Math.round(l.getBoundingClientRect().top - t)] })()"""


def brought_up(app, w, text, by=9):
    """the row that begins so is the topmost, with some of it above the edge"""
    scrolled_to(app, w, text)

    def there():
        """again, as rows above it get their last height only when they are drawn"""
        w.settle()
        w.js(f"""(() => {{ const b = document.querySelector('.split .cm-scroller');
          const l = [...b.querySelectorAll('.cm-line')].find(l => l.textContent.startsWith({text!r}));
          if (l) b.scrollTop += l.getBoundingClientRect().top - b.getBoundingClientRect().top + {by}; }})()""")
        w.settle()
        now = w.js(TOP)
        return now and now[0].startswith(text) and now

    return app.wait(there, f"{text} is the topmost")


def is_back(app, w, before):
    """the same row, but for a few pixels: what is drawn above it has its last height only when it was drawn"""
    def there():
        now = w.js(TOP)
        return now and now[0] == before[0] and abs(now[1] - before[1]) <= 4

    app.wait(there, f"where one was: {before}")
    w.settle()
    assert there(), w.js(TOP)


@pytest.mark.parametrize("row", ["day 8 begins", "8 row 2", "seen on 8", "more on 8"])
@pytest.mark.parametrize("away", ["page", "tab", "today"])
def test_back_to_where_one_read(apps, row, away):
    """also in the references of a day, which come later than the day"""
    files = {path(-n): f"- day {n} begins [[Oslo]]\n" + "".join(f"- {n} row {i}\n" for i in range(4)) for n in range(1, 25)}
    files |= {f"pages/P{n}.md": f"- seen on {n}: [[{title(-n)}]]\n\t- more on {n}\n" for n in range(1, 25)}
    app = start(apps, files | {JOURNAL: "- of today\n", "pages/Oslo.md": "- town\n"})
    w = app.main
    before = brought_up(app, w, row)
    if away == "page":
        w.press("ctrl+k")
        w.type("Oslo")
        w.press("Return")
        app.wait(lambda: top_of(w, "town") is not None, "the other page")
    elif away == "tab":
        w.press("ctrl+t")
        app.wait(lambda: top_of(w, "of today") is not None, "a new tab")
    else:
        command(app, w, "Go to today, in the journals")
        app.wait(lambda: top_of(w, "of today") is not None, "today")
    w.press("ctrl+w" if away == "tab" else "alt+Left")
    is_back(app, w, before)


def test_back_to_where_one_read_though_another_program_wrote(apps):
    files = {path(-n): "".join(f"- {n} row {i}\n" for i in range(9)) for n in range(1, 25)}
    app = start(apps, files | {JOURNAL: "- of today [[Oslo]]\n", "pages/Oslo.md": "- town\n"})
    w = app.main
    brought_up(app, w, "8 row 4")
    w.press("ctrl+t")
    app.wait(lambda: top_of(w, "of today") is not None, "a new tab")
    write(app.graph, path(-8), files[path(-8)].replace("8 row 4", "8 other words"))
    write(app.graph, path(-3), files[path(-3)] + "- grown\n" * 9)
    w.settle()
    w.press("ctrl+w")
    app.wait(lambda: (w.js(TOP) or [""])[0].startswith("8 other words"), "the row in its place")


def test_back_into_the_references_of_a_page(apps):
    files = {f"pages/P{n:02}.md": f"- seen {n:02} [[Oslo]]\n\t- more {n:02}\n" for n in range(1, 30)}
    app = start(apps, files | {JOURNAL: "- of today [[Oslo]]\n", "pages/Oslo.md": "- town\n"})
    w = app.main
    w.click(".split .mark.PageLink", text="Oslo")
    before = brought_up(app, w, "seen 11")
    for _ in range(4):  # what stands there until the references come must not push along when they are there
        w.press("ctrl+t")
        app.wait(lambda: (w.js(TOP) or [""])[0].startswith("of today"), "a new tab")  # the row itself: the references of Oslo have it, too
        w.press("ctrl+w")
        is_back(app, w, before)


def test_midnight_while_he_is_elsewhere_and_he_goes_back(apps):
    """back in the journals he is where he was, and the new day stands above"""
    app = start(apps, {JOURNAL: "- first [[Ferry]]\n" + "".join(f"- row {i}\n" for i in range(60)), path(-1): "- before\n", "pages/Ferry.md": "- times\n"})
    w = app.main
    w.js(SCROLLER + ".scrollTop = 0")
    app.wait(lambda: top_of(w, "first") is not None, "its beginning")
    stood = top_of(w, "first")
    w.click(".mark.PageLink")
    expect(app, lambda: own_rows(w), ["times"], "the page")
    w.js(MIDNIGHT % 1)
    w.press("alt+Left")
    # the days above are first drawn by an estimate of their height
    app.wait(lambda: abs((top_of(w, "first") or 0) - stood) < 2, "the journals, where he was")
    w.js(SCROLLER + ".scrollTop = 0")
    days_are_there(app, w, [title(1), title(0)], "the new day stands above")
