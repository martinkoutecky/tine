"""Unfinished tasks go on to today (chapter 06, row 43). Crashes, other programs and midnight: `authority/tests/carrying.rs`."""
import os, time

import pytest

from test_dates import command, day
from test_journal import midnight, path, title
from test_settings import look, press, show
from tinekit import *

pytestmark = pytest.mark.needs("window")

FILES = {JOURNAL: "- of today\n",
         path(-1): "- Garden\n\t- TODO dig\n\t\t- deep\n\t- DONE rake\n- of yesterday\n",
         path(-3): "- TODO call\n  id:: 65f0c1a2-0000-4000-8000-000000000001\n- old\n",
         path(-20): "- TODO long ago\n"}


def offers(w):
    """by the day: what the button beside its title says"""
    return w.js("Object.fromEntries([...document.querySelectorAll('.column .title')].map(t => [t.dataset.title, t.querySelector('.offer')?.ariaLabel ?? null]))")


def press_offer(app, w, n):
    button = f"[...document.querySelectorAll('.column .title')].find(t => t.dataset.title === {title(n)!r})?.querySelector('.offer')"
    app.wait(lambda: w.js(f"!!{button}"), "there is a button")
    w.js(f"{button}.setAttribute('id', 'pressed')")
    w.click("#pressed")


def is_said(app, w, words):
    app.wait(lambda: any(words in said for said in notices(w)), f"it is said: {words}")


def test_a_past_day_gives_its_tasks_and_undo_puts_them_back(apps):
    app = start(apps, FILES)
    w = app.main
    app.wait(lambda: offers(w).get(title(-3)) is not None, "the days are there")
    assert offers(w)[title(-1)] == "Carry unfinished tasks to today"
    if to := os.environ.get("PICTURES"):
        time.sleep(2)  # till it is painted; only for the picture
        app.picture(f"{to}/carrying.png")
    end_of(w, "of today")
    press_offer(app, w, -1)
    has(app, ["of today", "Garden", "  TODO dig", "    deep"])
    has(app, ["Garden", "  DONE rake", "of yesterday"], path(-1))
    is_said(app, w, f"1 unfinished task came to {title(0)}")
    app.wait(lambda: offers(w)[title(-1)] is None, "there is nothing more to carry")
    w.type(" too")
    has(app, ["of today too", "Garden", "  TODO dig", "    deep"])
    w.press("ctrl+z", "ctrl+z")
    has(app, ["of today"])
    has(app, ["Garden", "  TODO dig", "    deep", "  DONE rake", "of yesterday"], path(-1))
    assert app.read(path(-1)) == FILES[path(-1)] and app.read(JOURNAL) == FILES[JOURNAL]


def test_the_notice_puts_them_back_and_leaves_what_was_typed_since(apps):
    app = start(apps, FILES)
    w = app.main
    app.wait(lambda: offers(w).get(title(-3)) is not None, "the days are there")
    end_of(w, "of today")
    press_offer(app, w, -1)
    has(app, ["of today", "Garden", "  TODO dig", "    deep"])
    w.type(" too")
    has(app, ["of today too", "Garden", "  TODO dig", "    deep"])
    is_said(app, w, "1 unfinished task came")
    w.click(".notices button", text="Undo")
    has(app, ["of today too"])
    assert app.read(path(-1)) == FILES[path(-1)]


def test_today_fetches_by_the_title_and_by_command(apps):
    app = start(apps, FILES)
    w = app.main
    press_offer(app, w, 0)
    has(app, ["of today", "Garden", "  TODO dig", "    deep"])
    command(app, w, "Fetch unfinished tasks of the last week")
    has(app, ["of today", "Garden", "  TODO dig", "    deep", "TODO call"])
    assert "id:: 65f0c1a2-0000-4000-8000-000000000001" in app.read(JOURNAL), "links to it lead on"
    command(app, w, "Fetch unfinished tasks of the last week")
    is_said(app, w, "no unfinished tasks")
    assert app.read(path(-20)) == FILES[path(-20)]


def test_a_last_day_without_tasks_is_named(apps):
    app = start(apps, FILES | {path(-1): "- of yesterday\n"})
    w = app.main
    press_offer(app, w, 0)
    is_said(app, w, f"There were no unfinished tasks on {title(-1)}.")


def test_the_menu_of_a_day_and_the_settings(apps):
    app = start(apps, FILES)
    w = app.main
    app.wait(lambda: offers(w).get(title(-1)) is not None, "the days are there")
    show(app, w, "Journals")
    for words, now in (("Carried tasks bring their outline along", "false"), ("Carried tasks get a heading", "true"), ("Buttons beside the titles of days", "false")):
        press(w, words)
        expect(app, lambda: look(w).get(words), now, words)
    w.press("Escape")
    app.wait(lambda: not any(offers(w).values()), "nothing is offered beside the titles")
    w.click(f".title[data-title='{title(-1)}']", button=3)
    app.wait(lambda: w.js("document.querySelector('[role=menu]')?.textContent ?? ''").find("Carry unfinished tasks to today") >= 0, "its menu has it")
    w.click("[role=menuitem]", text="Carry unfinished tasks to today")
    has(app, ["of today", "## Carried over", "  TODO dig", "    deep"])


def test_after_midnight_the_day_that_was_today_offers_its_own(apps):
    app = start(apps, {JOURNAL: "- TODO late\n"})
    w = app.main
    app.wait(lambda: offers(w) == {title(0): "Fetch unfinished tasks"}, "today")
    midnight(app, w)
    app.wait(lambda: offers(w).get(title(0)) == "Carry unfinished tasks to today", "it is past now")


def test_a_double_click_carries_once_and_says_how_many(apps):
    app = start(apps, FILES)
    w = app.main
    app.wait(lambda: offers(w).get(title(0)) is not None, "there is a button")
    w.js(f"[...document.querySelectorAll('.column .title')].find(t => t.dataset.title === {title(0)!r}).querySelector('.offer').setAttribute('id', 'pressed')")
    w.click("#pressed", count=2)
    is_said(app, w, "1 unfinished task came")
    app.settle()
    assert any("1 unfinished task came" in n for n in notices(w)) and not any("no unfinished" in n for n in notices(w)), notices(w)


def test_what_is_fetched_is_seen_under_the_title(apps):
    app = start(apps, FILES | {path(-1): "".join(f"- TODO number {n}\n" for n in range(40))})
    w = app.main
    at = lambda: w.js(f"[...document.querySelectorAll('.column .title')].find(t => t.dataset.title === {title(0)!r})?.getBoundingClientRect().top")
    app.wait(lambda: offers(w).get(title(0)) is not None, "there is a button")
    before = at()
    press_offer(app, w, 0)
    is_said(app, w, "40 unfinished tasks came")
    app.settle()
    time.sleep(0.3)  # what brings a row to its place goes on for some frames
    assert at() == before


@pytest.mark.parametrize("long", [1, 9, 14])
@pytest.mark.parametrize("before", ["nothing", "a carry taken back", "the cursor in yesterday"])
def test_what_comes_from_many_days_is_seen_under_the_title(apps, before, long):
    """also where days are left empty, and where he was elsewhere in the journal just before"""
    week = {path(-n): f"- TODO only {n}\n" + "".join(f"\t- with {n} {i}\n" for i in range(4)) for n in range(2, 7)}
    app = start(apps, FILES | week | {path(-1): "- Morning\n\t- TODO draft\n\t- DONE Coffee\n- Quiet\n",
                             JOURNAL: "".join(f"- of today {n}\n" for n in range(long))})
    w = app.main
    at = lambda: w.js(f"[...document.querySelectorAll('.column .title')].find(t => t.dataset.title === {title(0)!r})?.getBoundingClientRect().top")
    uppermost = """(() => { const top = document.querySelector('.column .cm-scroller').getBoundingClientRect().top;
      const row = [...document.querySelectorAll('.column .cm-line')].find(l => l.getBoundingClientRect().top >= top);
      return [row.innerText, Math.round(row.getBoundingClientRect().top)]; })()"""
    app.wait(lambda: offers(w).get(title(0)) is not None, "there is a button")
    was = at()
    if before == "a carry taken back":
        press_offer(app, w, 0)
        is_said(app, w, "1 unfinished task came")
        w.press("ctrl+z")
        app.wait(lambda: "TODO draft" in app.read(path(-1)), "taken back")
    elif before == "the cursor in yesterday":
        w.js("[...document.querySelectorAll('.cm-line')].find(l => l.textContent === 'Quiet').scrollIntoView({block: 'nearest'})")
        app.settle()
        end_of(w, "Quiet")
    still(app)
    seen = w.js(uppermost)
    top = w.js("document.querySelector('.cm-scroller').scrollTop")
    if top == 0:
        assert at() == was
    command(app, w, "Fetch unfinished tasks of the last week")
    is_said(app, w, "6 unfinished tasks came")
    still(app)
    time.sleep(0.3)  # what brings a row to its place goes on for some frames
    if top == 0:
        assert at() == was, f"the title was at {was}"
    else:
        now = w.js(uppermost)
        assert now[0] == seen[0] and abs(now[1] - seen[1]) <= 1, f"scrolled by {top}: {seen} was the uppermost, now {now}"


def test_the_first_letter_after_it_brings_the_cursor_into_sight(apps):
    app = start(apps, FILES | {path(-1): "- of yesterday\n" + "".join(f"- TODO number {n}\n" for n in range(60))})
    w = app.main
    end_of(w, "of yesterday")
    press_offer(app, w, 0)
    is_said(app, w, "60 unfinished tasks came")
    app.settle()
    seen = lambda: w.js("""(() => { const at = document.querySelector('.column .cm-scroller').getBoundingClientRect();
      const row = [...document.querySelectorAll('.cm-line')].find(l => l.textContent.startsWith('of yesterday'))?.getBoundingClientRect();
      return !!row && row.top >= at.top && row.bottom <= at.bottom; })()""")
    assert not seen(), "today's title is what one goes on seeing"
    w.type("!")
    app.wait(lambda: "of yesterday!" in rows(w), "it is written")
    app.wait(seen, "the row with the cursor is in sight")


def test_the_list_of_commands_has_it_on_a_past_day_only(apps):
    app = start(apps, FILES | {"pages/Plan.md": "- plan\n", JOURNAL: "- [[Plan]]\n"})
    w = app.main
    listed = "[...document.querySelectorAll('[role=option]')].map(o => o.textContent)"
    in_text(w, "Plan")
    app.wait(lambda: "plan" in rows(w), "the page")
    w.press("ctrl+shift+p")
    w.type("unfinished")
    app.wait(lambda: any("last week" in one for one in w.js(listed)), "the others are listed")
    assert not any("this day" in one for one in w.js(listed)), w.js(listed)


def test_a_day_with_marks_is_named_with_its_reason(apps):
    app = start(apps, FILES)
    w = app.main
    app.wait(lambda: offers(w).get(title(-3)) is not None, "the days are there")
    w.js("""(() => { window.allSaid = []; const at = document.querySelector('.notices');
      new MutationObserver(() => window.allSaid.push(at.innerText)).observe(at, { childList: true, subtree: true, characterData: true }); })()""")
    write(app.graph, path(-3), "<<<<<<< a\n- TODO call\n=======\n- TODO calls\n>>>>>>> b\n- old\n")  # with its last line: a file cut short is waited for (D9)
    command(app, w, "Fetch unfinished tasks of the last week")
    is_said(app, w, f"The unfinished tasks of {title(-3)} stayed there. ")
    is_said(app, w, "holds the marks of a merge")
    has(app, ["of today", "Garden", "  TODO dig", "    deep"])
    assert not [said for said in w.js("window.allSaid") if "to  is" in said or "of  does" in said], "never without the name"


def test_the_choices_can_be_read(apps):
    app = start(apps, FILES)
    w = app.main
    show(app, w, "fetched from")
    app.wait(lambda: len(look(w)) == 1, "found")
    cut = w.js("[...document.querySelectorAll('.setting .choices button')].filter(b => b.scrollWidth > b.clientWidth).map(b => b.innerText)")
    assert cut == [], cut
    if to := os.environ.get("PICTURES"):
        time.sleep(2)
        app.picture(f"{to}/choices.png")


def test_to_an_org_day(apps):
    org = JOURNAL.replace(".md", ".org")
    app = start(apps, {org: "* of today\n", path(-1): FILES[path(-1)]})
    w = app.main
    press_offer(app, w, 0)
    app.wait(lambda: app.read(org) == "* of today\n* Garden\n** TODO dig\n*** deep\n", "in its form")
    has(app, ["Garden", "  DONE rake", "of yesterday"], path(-1))
    end_of(w, "of yesterday")
    w.press("ctrl+z")
    app.wait(lambda: app.read(org) == "* of today\n" and app.read(path(-1)) == FILES[path(-1)], "as before")
