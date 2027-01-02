"""Scheduled and deadline from the small calendar (chapter 06, row 39)."""
import datetime, os, pathlib, time

import pytest

from tinekit import *

pytestmark = pytest.mark.needs("window")
MARKED = "document.querySelector('.calendar [aria-pressed=true]')"


def day(n):
    return TODAY + datetime.timedelta(days=n)


def stamp(d, rest=""):
    return f"<{d:%Y-%m-%d %a}{rest}>"


def opens(app, w, which):
    app.wait(lambda: w.js(f"document.activeElement === {MARKED} && document.querySelector('.calendar h2').textContent.startsWith('{which}')"), "the calendar has the keys")


def closes(app, w):
    app.wait(lambda: w.js("!document.querySelector('.calendar')"), "the calendar is gone")


def command(app, w, words):
    w.press("ctrl+shift+p")
    w.type(words)
    app.wait(lambda: w.js("document.querySelector('[aria-selected=true][role=option] span')?.textContent") == words, "the command")
    w.press("Return")


def said(d):
    return f"{d:%A}, {d:%B} {d.day}, {d.year}"


def label(d):
    return f".calendar [aria-label^='{said(d)}']"


def test_a_date_by_key_and_one_undo(apps):
    app = start(apps, "- top\n- TODO pay\n  area:: home\n- two\n")
    w = app.main
    end_of(w, "pay")
    w.press("ctrl+shift+d")
    opens(app, w, "Scheduled")
    w.press("Right", "Down", "Return")
    closes(app, w)
    dated = f"TODO pay\nSCHEDULED: {stamp(day(8))}\narea:: home"
    has(app, ["top", dated, "two"])
    w.press("ctrl+shift+d")
    opens(app, w, "Scheduled")
    w.press("d")  # that key alone has no Ctrl+Alt in it, which writes letters on Windows (18)
    opens(app, w, "Deadline")
    w.press("Return")
    closes(app, w)
    both = dated.replace("\narea", f"\nDEADLINE: {stamp(TODAY)}\narea")
    has(app, ["top", both, "two"])
    w.press("ctrl+z")
    has(app, ["top", dated, "two"])
    w.press("ctrl+z")
    has(app, ["top", "TODO pay\narea:: home", "two"])
    w.type("!")  # the cursor is where it was
    has(app, ["top", "TODO pay!\narea:: home", "two"])


def test_escape_changes_nothing_and_the_cursor_is_where_it_was(apps):
    app = start(apps, "- pay\n- two\n")
    w = app.main
    end_of(w, "pay", ["Left"])
    w.press("ctrl+shift+d")
    opens(app, w, "Scheduled")
    w.press("Down", "Escape")
    closes(app, w)
    w.type("x")
    has(app, ["paxy", "two"])


def test_a_click_on_the_date_changes_and_clears_it(apps):
    app = start(apps, f"- top\n- pay\n  SCHEDULED: {stamp(TODAY, ' 09:00 +1w')} soon\n- two\n")
    w = app.main
    end_of(w, "two")
    w.click(".date-chip")
    opens(app, w, "Scheduled")
    assert w.js("document.querySelector('.calendar input').value") == "09:00"
    w.click(".calendar input", count=3)
    w.type("5pm")
    w.click(text="top", at=(1, 0.5))  # beside it: what was chosen stays
    closes(app, w)
    has(app, ["top", f"pay\nSCHEDULED: {stamp(TODAY, ' 17:00 +1w')} soon", "two"])
    w.click(".date-chip")
    opens(app, w, "Scheduled")
    other = day(1) if day(1).month == TODAY.month else day(-1)
    w.click(label(other))
    closes(app, w)
    has(app, ["top", f"pay\nSCHEDULED: {stamp(other, ' 17:00 +1w')} soon", "two"])
    w.click(".date-chip")
    opens(app, w, "Scheduled")
    w.click(".calendar .buttons button", text="No date")
    closes(app, w)
    has(app, ["top", "pay\nsoon", "two"])


def test_s158_the_block_was_rewritten_while_the_calendar_was_open(apps):
    app = start(apps, "- TODO pay\n- two\n")
    w = app.main
    end_of(w, "pay")
    w.press("ctrl+shift+d")
    opens(app, w, "Scheduled")
    write(app.graph, JOURNAL, "- TODO pay rent to Vera\n- two\n")
    app.wait(lambda: rows(w)[0] == "TODO pay rent to Vera", "the other program's words")
    w.press("Return")
    closes(app, w)
    has(app, [f"TODO pay rent to Vera\nSCHEDULED: {stamp(TODAY)}", "two"])


def test_a_day_chosen_as_scheduled_becomes_a_deadline(apps):
    app = start(apps, "- top\n- pay\n")
    w = app.main
    end_of(w, "pay")
    w.press("ctrl+shift+d")
    opens(app, w, "Scheduled")
    w.press("Down")
    w.click(".calendar .turn")
    opens(app, w, "Deadline")
    w.click(text="top")  # beside it: what was chosen stays
    closes(app, w)
    has(app, ["top", f"pay\nDEADLINE: {stamp(day(7))}"])


def test_priority_by_command(apps):
    app = start(apps, "- TODO pay\n")
    w = app.main
    end_of(w, "pay")
    command(app, w, "Give priority A")
    has(app, ["TODO [#A] pay"])
    w.press("ctrl+z")
    has(app, ["TODO pay"])


def test_a_repetition_is_chosen_by_mouse_and_by_key(apps):
    app = start(apps, "- TODO water\n- two\n")
    w = app.main
    end_of(w, "water")
    w.press("ctrl+shift+d")
    opens(app, w, "Scheduled")
    w.click(".calendar .chosen")
    app.wait(lambda: w.js("document.activeElement.textContent") == "Never", "the menu has the keys")
    w.press("Down", "Down", "Return")
    app.wait(lambda: w.js("document.querySelector('.calendar .chosen').textContent") == "weeks", "it repeats by the week")
    w.click(".calendar .every", count=3)
    w.type("2")
    w.click(".calendar .buttons .yes")
    closes(app, w)
    has(app, [f"TODO water\nSCHEDULED: {stamp(TODAY, ' +2w')}", "two"])


def test_a_typed_date_goes_to_its_place_when_the_block_is_left(apps):
    app = start(apps, "- top\n- pay\n  area:: home\n- two\n")
    w = app.main
    end_of(w, "home")
    w.press("shift+Return")
    w.type("DEADLINE: <2026-12-24 Thu>")
    has(app, ["top", "pay\narea:: home\nDEADLINE: <2026-12-24 Thu>", "two"])
    end_of(w, "two")
    has(app, ["top", "pay\nDEADLINE: <2026-12-24 Thu>\narea:: home", "two"])


def test_who_writes_goes_on_writing_after_a_date_was_clicked_elsewhere(apps):
    app = start(apps, f"- top\n- pay\n  SCHEDULED: {stamp(TODAY)}\n- two\n")
    w = app.main
    end_of(w, "top")
    w.type(" a")
    w.click(".date-chip")
    opens(app, w, "Scheduled")
    w.press("Right", "Return")
    closes(app, w)
    w.type("b")
    has(app, ["top ab", f"pay\nSCHEDULED: {stamp(day(1))}", "two"])
    w.press("ctrl+z", "ctrl+z")
    has(app, ["top a", f"pay\nSCHEDULED: {stamp(TODAY)}", "two"])


def test_a_date_in_an_embed_is_its_sources(apps):
    id = "6a1f3c2e-1111-4222-8333-444455557777"
    source, embed = "pages/source.md", f"{{{{embed (({id}))}}}}"
    first = f"the plan\nSCHEDULED: {stamp(TODAY)}"
    app = start(apps, {source: f"- the plan\n  SCHEDULED: {stamp(TODAY)}\n  id:: {id}\n\t- walls\n", JOURNAL: f"- top\n- {embed}\n- after\n"})
    w = app.main
    end_of(w, "after")
    w.click(".date-chip")  # in the row that shares its bullet with the block that holds the embed
    opens(app, w, "Scheduled")
    w.press("Right", "Return")
    closes(app, w)
    first = first.replace(stamp(TODAY), stamp(day(1)))
    has(app, [first, "  walls"], source)
    end_of(w, "walls")
    command(app, w, "Set a deadline")
    opens(app, w, "Deadline")
    w.press("Return")
    closes(app, w)
    has(app, [first, f"  walls\nDEADLINE: {stamp(TODAY)}"], source)
    has(app, ["top", embed, "after"])


def test_priority_by_a_click_and_by_key(apps):
    app = start(apps, "- TODO [#A] pay\n- two\n")
    w = app.main
    end_of(w, "two")
    w.click(".mark.Priority")
    app.wait(lambda: w.js("document.activeElement.textContent") == "A", "the menu has the keys")
    w.press("Down", "Return")
    has(app, ["TODO [#B] pay", "two"])
    w.type("!")  # the cursor has stayed
    has(app, ["TODO [#B] pay", "two!"])
    command(app, w, "Choose a priority")
    app.wait(lambda: w.js("document.activeElement.textContent") == "A", "the menu has the keys")
    w.press("Down", "Down", "Return")
    has(app, ["TODO [#B] pay", "[#C] two!"])


def test_links_to_days(apps):
    app = start(apps, {"logseq/config.edn": '{:journal/page-title-format "yyyy-MM-dd"}\n', JOURNAL: "- see  soon\n"})
    w = app.main
    end_of(w, "soon", ["Home", "ctrl+Right", "Right"])
    command(app, w, "Insert a link to a day")
    opens(app, w, "Link to a day")
    w.press("Down", "Return")
    closes(app, w)
    has(app, [f"see [[{day(7):%Y-%m-%d}]] soon"])
    command(app, w, "Insert a link to tomorrow")
    has(app, [f"see [[{day(7):%Y-%m-%d}]][[{day(1):%Y-%m-%d}]] soon"])
    w.press("ctrl+z", "ctrl+z")
    has(app, ["see  soon"])
    command(app, w, "Insert a link to the day you are in")
    has(app, [f"see [[{TODAY:%Y-%m-%d}]] soon"])


def test_days_with_notes_are_marked(apps):
    past = day(-3)
    app = start(apps, {JOURNAL: "- top\n", f"journals/{past:%Y_%m_%d}.md": "- was here\n"})
    w = app.main
    end_of(w, "top")
    w.press("ctrl+shift+d")
    opens(app, w, "Scheduled")
    marked = "[...document.querySelectorAll('.calendar .noted')].map(b => b.ariaLabel)"
    if past.month != TODAY.month:
        w.click(".calendar header button")
    app.wait(lambda: f"{said(past)}, has notes" in w.js(marked), "the day is marked")
    assert f"{said(day(-4))}, has notes" not in w.js(marked)
    drawn = "[...document.querySelectorAll('.calendar td button')].filter(b => getComputedStyle(b).textDecorationLine === 'underline').map(b => b.ariaLabel)"
    assert w.js(drawn) == w.js(marked) != [], "one can see it"
    if folder := os.environ.get("PICTURES"):
        time.sleep(1)  # the document has it before the screen
        app.picture(pathlib.Path(folder, "calendar.png"))


def test_a_day_for_all_selected_blocks(apps):
    app = start(apps, f"- top\n- pay\n  SCHEDULED: {stamp(TODAY, ' 09:00 +1w')}\n- two\n- three\n")
    w = app.main
    end_of(w, "pay")
    w.press("Escape", "shift+Down")
    w.press("ctrl+shift+d")
    app.wait(lambda: w.js("!!document.querySelector('.calendar') && !document.querySelector('.calendar input')"), "a calendar without a time")
    assert w.js(f"{MARKED} === null"), "their days differ"
    w.press("Down", "Return")
    closes(app, w)
    new = [f"pay\nSCHEDULED: {stamp(day(7), ' 09:00 +1w')}", f"two\nSCHEDULED: {stamp(day(7))}"]
    has(app, ["top", *new, "three"])
    command(app, w, "Give priority B")
    has(app, ["top", *("[#B] " + line for line in new), "three"])
    w.press("ctrl+z", "ctrl+z")
    has(app, ["top", f"pay\nSCHEDULED: {stamp(TODAY, ' 09:00 +1w')}", "two", "three"])


def test_a_state_for_all_selected_blocks(apps):
    app = start(apps, "- top\n- pay\n- TODO two\n- three\n")
    w = app.main
    end_of(w, "pay")
    w.press("Escape", "shift+Down")
    command(app, w, "Task: TODO")
    has(app, ["top", "TODO pay", "TODO two", "three"])
    w.press("ctrl+Return")
    app.wait(lambda: [b.split("\n")[0] for b in outline(app.read(JOURNAL))] == ["top", "DOING pay", "DOING two", "three"], "both go on")
    w.press("ctrl+z", "ctrl+z")
    has(app, ["top", "pay", "TODO two", "three"])


OLD = (TODAY - datetime.timedelta(days=270)).replace(day=10)
ONLY_LINKED, EMPTIED, WRITTEN = (OLD.replace(day=n) for n in (12, 14, 16))


def file_of(d):
    return f"journals/{d:%Y_%m_%d}.md"


def marks(w):
    """what is said of the days in the calendar, by the class that draws it"""
    return {c: w.js(f"[...document.querySelectorAll('.calendar .{c}')].map(b => b.ariaLabel)") for c in ("noted", "mentioned")}


def shown(w):
    return w.js(f"[{MARKED}.ariaLabel, document.querySelector('.calendar h2').textContent]")


def old_days(apps):
    """on the page of a day long ago, which one block of another page links to"""
    app = start(apps, {
        JOURNAL: f"- to [[{OLD}]]\n- see [[{ONLY_LINKED}]] and [[{EMPTIED:%Y_%m_%d}]]\n",
        file_of(OLD): f"- long ago\n- dated\n  SCHEDULED: {stamp(WRITTEN)}\n",
        file_of(EMPTIED): "- \n",
        file_of(WRITTEN): "- was here\n",
        "pages/Soil.md": f"- dry since [[{OLD}]]\n",
    })
    app.main.click(".mark.PageLink", text=str(OLD))
    app.wait(lambda: any("dry since" in r for r in rows(app.main)), "the day and what refers to it")
    return app


def test_the_calendar_opens_where_one_is_and_looking_writes_nothing(apps):
    app = old_days(apps)
    w = app.main
    before = {name: app.read(name) for name in app.files()}
    here = [f"{said(OLD)}, has notes", f"{OLD:%B} {OLD.year}"]
    for text, opened in [("long ago", "ctrl+shift+d"), ("long ago", "Insert a link to a day"), ("dry since", "ctrl+shift+d")]:  # the last is written elsewhere, but read here
        end_of(w, text)
        w.press(opened) if "+" in opened else command(app, w, opened)
        opens(app, w, "Link to a day" if "+" not in opened else "Scheduled")
        app.wait(lambda: marks(w) == {"noted": [f"{said(OLD)}, has notes", f"{said(WRITTEN)}, has notes"],
                                      "mentioned": [f"{said(d)}, no notes, but mentioned" for d in (ONLY_LINKED, EMPTIED)]}, "both kinds of days are marked")
        label, title = shown(w)
        assert label == here[0] and title.endswith(here[1])
        look = "(c => { const s = getComputedStyle(document.querySelector('.calendar .' + c)); return [s.textDecorationLine, s.textDecorationStyle]; })"
        assert w.js(f"{look}('noted')") == ["underline", "solid"] and w.js(f"{look}('mentioned')") == ["underline", "dotted"]
        if folder := os.environ.get("PICTURES"):
            time.sleep(1)  # the document has it before the screen
            app.picture(pathlib.Path(folder, "calendar-old.png"))
        w.click(".calendar header button")
        w.click(".calendar header button")
        w.press("Escape")
        closes(app, w)
    still(app)
    assert {name: app.read(name) for name in app.files()} == before


def test_a_date_that_is_there_goes_before_the_day_one_is_in(apps):
    app = old_days(apps)
    w = app.main
    end_of(w, "dated")
    w.press("ctrl+shift+d")
    opens(app, w, "Scheduled")
    assert shown(w)[0].startswith(said(WRITTEN))
    w.press("Escape")
    closes(app, w)


def test_today_is_one_press_from_an_old_day(apps):
    app = old_days(apps)
    w = app.main
    end_of(w, "long ago", ["ctrl+shift+d"])
    opens(app, w, "Scheduled")
    w.press("t")
    opens(app, w, "Scheduled")
    marked, title = shown(w)  # read once: that a day has notes comes a moment later
    assert marked.startswith(said(TODAY)) and title == f"Scheduled: {TODAY:%B} {TODAY.year}"
    w.press("Down", "Return")  # a week from today, planned on a day long ago
    closes(app, w)
    app.wait(lambda: f"SCHEDULED: {stamp(day(7))}" in app.read(file_of(OLD)), "it is set")
    end_of(w, "long ago", ["ctrl+shift+d"])
    opens(app, w, "Scheduled")
    w.click(".calendar header button")
    w.click(".calendar .now")
    opens(app, w, "Scheduled")
    assert shown(w)[0].startswith(said(TODAY))
    w.press("Escape")
    closes(app, w)


def test_in_the_journal_it_is_the_day_with_the_cursor_and_on_a_page_today(apps):
    app = start(apps, {JOURNAL: "- top [[Soil]]\n", YESTERDAY: "- of yesterday\n", "pages/Soil.md": "- dry\n"})
    w = app.main
    for text, wanted, first in [("of yesterday", day(-1), []), ("of yesterday", day(-1), ["Escape"]), ("top", TODAY, []), ("dry", TODAY, [])]:  # Escape: chosen, with no cursor
        if text == "dry":
            w.press("Escape", "Escape")
            w.click(".mark.PageLink", text="Soil")
        end_of(w, text, first)
        w.press("ctrl+shift+d")
        opens(app, w, "Scheduled")
        assert shown(w)[0].startswith(said(wanted))
        w.press("Escape")
        closes(app, w)
