"""What a day's reading met (build 20): a clock that runs is seen, boxes to tick stand on the line, what is wider than its place says so."""
import datetime

import pytest

from tinekit import *

pytestmark = pytest.mark.needs("window")
ID = "66b0a1c2-0000-4000-8000-000000000001"
TASKS = "".join(f"- {state} {'Prepare the examples for the third lecture ' * 2}{n} #course\n  hours:: {n}\n  waiting-for:: an-answer-of-somebody\n  room-and-building:: Troja-and-Karlin\n  SCHEDULED: <2027-01-0{n} Fri>\n"
                for n, state in enumerate(("TODO", "DOING", "TODO"), 1))
TABLE = "- {{query (and (task TODO DOING) [[course]])}}\n  query-table:: true\n  query-properties:: [%s]\n"
IN_VIEW = "(s, n) => { const r = [...document.querySelectorAll(s)][n].getBoundingClientRect(); return [r.top, r.bottom]; }"


def opened(apps, text, **pages):
    app = boot(apps, apps.graph({JOURNAL: text, **{f"pages/{name}.md": said for name, said in pages.items()}}))
    app.screen.move(5, 600)
    return app, app.main


def test_a_running_clock_is_seen(apps):
    begun = (datetime.datetime.now() - datetime.timedelta(minutes=12)).strftime("%Y-%m-%d %a %H:%M:%S")
    app, w = opened(apps, f"- DOING mark the essays\n  :LOGBOOK:\n  CLOCK: [{begun}]\n  :END:\n- another\n")
    app.wait(lambda: w.js("(e => e && [e.textContent, getComputedStyle(e).opacity])(document.querySelector('.worked.runs'))") in (["12 min", "1"], ["13 min", "1"]), "how long it takes so far")


def test_a_box_to_tick_stands_on_its_line_in_the_colour_of_its_state(apps):
    app, w = opened(apps, f"- here\n- a reference: (({ID})) and words\n" + TABLE % ":block :hours", Tasks=f"- DOING check the bound #course\n  id:: {ID}\n  hours:: 1\n")
    sees = """(() => [...document.querySelectorAll('.slot.reference .tick, .answer-table .tick')].map((tick) => {
        const line = document.createRange(), next = tick.nextSibling; line.selectNodeContents(next.nodeType === 3 ? next : next.firstChild ?? next);
        const [a, b] = [tick.getBoundingClientRect(), line.getClientRects()[0]];
        return [Math.abs((a.top + a.bottom) / 2 - (b.top + b.bottom) / 2) < 4, getComputedStyle(tick).borderTopColor]; }))()"""
    app.wait(lambda: len(w.js(sees)) == 2, "both boxes")
    (in_reference, colour), (in_table, _) = w.js(sees)
    assert in_reference and in_table and colour == w.js("(e => getComputedStyle(e).color)(document.querySelector('.slot.reference .mark.State'))"), w.js(sees)


def test_what_is_wider_than_its_place_fades_where_it_goes_on(apps):
    wide = "| " + " | ".join(f"no{n}" for n in range(30)) + " |"  # long words break, and then all has its place
    app, w = opened(apps, TABLE % ":block :hours :waiting-for :room-and-building :scheduled :deadline :priority :state :page" + f"- {wide}\n  |{'--|' * 30}\n  {wide}\n- | a | b |\n  |--|--|\n  | 1 | 2 |\n", Tasks=TASKS)
    sees = lambda nth: w.js(f"(e => e && ['before', 'behind'].map((end) => getComputedStyle(e).getPropertyValue('--more-' + end)))(document.querySelectorAll('.sideways')[{nth}])")
    # the table of a query may be drawn once more while its page opens, and begins at its beginning then
    at = lambda nth, to: w.js(f"(e => e.scrollLeft = {to})(document.querySelectorAll('.sideways')[{nth}])") or True
    for nth in (0, 1):
        app.wait(lambda: sees(nth) == ["0px", "28px"], "there is more behind")
        app.wait(lambda: at(nth, "(e.scrollWidth - e.clientWidth) / 2") and sees(nth) == ["28px", "28px"], "and before")
        app.wait(lambda: at(nth, 9999) and sees(nth) == ["28px", "0px"], "only before")
    app.settle()
    assert [sees(nth) for nth in (0, 1)] == [["28px", "0px"]] * 2, "it stays where it was moved to"
    assert sees(2) == ["0px", "0px"], "all of it is seen"


def test_no_line_ends_between_a_link_and_its_brackets(apps):
    rows = [f"{'word ' * 12}{'i' * n} [[Oaks]] and so on" for n in range(4, 44)]
    app, w = opened(apps, "- here\n" + "".join(f"- {row}\n" for row in rows), Oaks="- a\n")
    sees = """(() => [...document.querySelectorAll('.bracket.opens')].map((b) => { const name = b.parentElement.closest('.row'), tops = [...name.querySelectorAll('.bracket, .mark.PageLink')].map((e) => Math.round(e.getClientRects()[0].bottom));
        return [tops.every((t) => Math.abs(t - tops[0]) < 6), b.getBoundingClientRect().left]; }))()"""
    app.wait(lambda: len(w.js(sees)) >= 20, "links with brackets")
    seen = w.js(sees)
    assert all(together for together, _ in seen), seen
    assert min(left for _, left in seen) < max(left for _, left in seen) - 300, "in some rows it begins the next line"
