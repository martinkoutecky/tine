"""The frame round the text (chapters 10 and 18; design/17, H2, H5): tabs, the split, side bars, menus, the list of commands, keys."""
import re

import pytest

import x11
from tinekit import *

pytestmark = pytest.mark.needs("window")

LONG = "".join(f"- line {n:03}\n" for n in range(300)).replace("- line 150\n", "- line 150 [[Ferry]]\n")
SMALL = "- one [[Ferry]]\n- two\n- three\n"
FERRY = {"pages/Ferry.md": "- ferry times\n- bus\n"}


def tabs(window, split=0):
    return window.js(f"[...(document.querySelectorAll('.split')[{split}]?.querySelectorAll('[role=tab]') ?? [])].map(t => (t.ariaSelected === 'true' ? '*' : '') + t.textContent.trim())")


def column(window, where):
    """the rows of one column: `.split:nth-of-type(1)`, `.parked`; without the references under them"""
    return own_rows(window, where)


def at_top(window):
    """the row at the upper edge of the first column, and where it stands"""
    return window.js("""(() => { const s = document.querySelector('.split .cm-scroller').getBoundingClientRect();
      const l = [...document.querySelectorAll('.split .cm-line')].find(l => l.getBoundingClientRect().bottom > s.top + 1);
      return [l.innerText.trim(), Math.round(l.getBoundingClientRect().top - s.top)]; })()""")


def comes_to(app, window, place):
    """the same row at the top at the same height, but for the rounding of pixels"""
    expect(app, lambda: (lambda now: place if now[0] == place[0] and abs(now[1] - place[1]) <= 2 else now)(at_top(window)), place, "the row at the top as it was")


def stands(app, window):
    """the wheel's scrolling has come to its end"""
    last = [None]

    def same():
        before, last[0] = last[0], at_top(window)
        time.sleep(0.15)
        return before == last[0]

    app.wait(same, "nothing moves any more")


def begin(apps, text, **files):
    return start(apps, {JOURNAL: text, **FERRY, **files})


def test_back_leads_to_the_same_place_with_the_words_written_there(apps):
    app = begin(apps, LONG)
    in_text(app.main, "line 005", at=(1, 0.5))
    while not app.main.js("[...document.querySelectorAll('.cm-line')].some(l => l.innerText.includes('line 150') && l.getBoundingClientRect().bottom < innerHeight - 200)"):
        app.main.wheel(5, ".split .column")
        stands(app, app.main)  # on a busy computer the turns of the wheel come late, and together they lead past it
    end_of(app.main, "line 148")
    app.type(" new")
    stands(app, app.main)
    before = at_top(app.main)
    app.main.click(".mark.PageLink", text="Ferry")
    shows(app, app.main, ["ferry times", "bus"])
    assert tabs(app.main) == ["*Ferry"]
    app.press("alt+Left")
    comes_to(app, app.main, before)
    assert "line 148 new" in rows(app.main)
    app.type("er")  # the cursor is where it was, too
    app.wait(lambda: "- line 148 newer\n" in app.read(JOURNAL), "the words are in the block he left")
    app.press("alt+Right")
    shows(app, app.main, ["ferry times", "bus"])


def test_four_ways_to_open_a_link(apps):
    app = begin(apps, SMALL)
    w = app.main
    day = tabs(w)[0]
    in_text(w, "two", at=(1, 0.5))
    w.click(".mark.PageLink", button=2)
    expect(app, lambda: tabs(w), [day, "Ferry"], "a tab behind")
    w.click(".mark.PageLink", mods=("shift",))
    expect(app, lambda: column(w, ".parked"), ["ferry times", "bus"], "the side bar has it")
    w.click(".mark.PageLink", mods=("ctrl", "shift"))
    expect(app, lambda: tabs(w, 1), ["*Ferry"], "the other split has it")
    assert tabs(w) == [day, "Ferry"]
    w.click(".mark.PageLink")
    expect(app, lambda: tabs(w), [day.lstrip("*"), "*Ferry"], "it was open already: its tab comes to the front")


def test_a_link_into_the_other_split_leaves_its_pinned_tab(apps):
    """chapter 10: a pinned tab keeps its page, also when one presses elsewhere; and one stays where one is"""
    app = begin(apps, "- one [[Ferry]] [[Bus]]\n- two\n", **{"pages/Bus.md": "- bus\n"})
    w = app.main
    in_text(w, "two", at=(1, 0.5))
    w.click(".mark.PageLink", text="Ferry", mods=("ctrl", "shift"))
    expect(app, lambda: tabs(w, 1), ["*Ferry"], "the other split has it")
    w.click(".split:last-of-type .tab", count=2)
    app.wait(lambda: w.js("!!document.querySelector('.split:last-of-type .tab.pinned')"), "pinned")
    in_text(w, "two", at=(1, 0.5))
    w.click(".mark.PageLink", text="Bus", mods=("ctrl", "shift"))
    expect(app, lambda: tabs(w, 1), ["Ferry", "*Bus"], "a tab of its own")
    app.type(" here")
    app.wait(lambda: "two here" in app.read(JOURNAL), "the keys are where they were")
    w.click(".mark.PageLink", text="Ferry", mods=("ctrl", "shift"))
    expect(app, lambda: tabs(w, 1), ["*Ferry", "Bus"], "it is open there: that tab comes to the front")
    app.type(" still")
    app.wait(lambda: "two here still" in app.read(JOURNAL), "and the keys stay all the same")


def test_what_is_parked_already_comes_up(apps):
    """chapter 10: "Parking something already there brings it up and unfolds it." """
    names = ["Ferry", "Bus", "Tram", "Boat", "Coach"]
    app = begin(apps, "- " + " ".join(f"[[{n}]]" for n in names) + "\n- two\n", **{f"pages/{n}.md": "".join(f"- {n} {i}\n" for i in range(30)) for n in names})
    w = app.main
    in_text(w, "two", at=(1, 0.5))
    parked = lambda: w.js("""[...document.querySelectorAll('.parked')].map(p => { const at = p.getBoundingClientRect(), side = p.closest('.side').getBoundingClientRect();
      return [p.ariaLabel, !p.matches('.folded'), at.top > side.top - 2 && at.bottom <= side.bottom + 2]; })""")
    for n in names:
        w.click(".mark.PageLink", text=n, mods=("shift",))
        app.wait(lambda: parked() and parked()[0] == [n, True, True], f"{n} stands at the top")
    last = lambda: parked()[-1]
    assert last() == ["Ferry", True, False]
    w.click(".mark.PageLink", text="Ferry", mods=("shift",))
    app.wait(lambda: last() == ["Ferry", True, True], "brought up, in its place")
    assert len(parked()) == len(names)
    w.click(".parked:last-of-type > header > .parked-name")
    app.wait(lambda: last()[1] is False, "folded")
    w.js("document.querySelector('.side.right').scrollTop = 0")
    w.click(".mark.PageLink", text="Ferry", mods=("shift",))
    app.wait(lambda: last() == ["Ferry", True, True], "unfolded, and all of it is seen")


def test_one_page_in_three_places(apps):
    app = begin(apps, SMALL)
    w = app.main
    w.click(".mark.PageLink", mods=("shift",))
    w.click(".mark.PageLink", mods=("ctrl", "shift"))
    app.wait(lambda: column(w, ".parked") == column(w, ".split:last-of-type") == ["ferry times", "bus"], "both show it")
    w.click(".parked .cm-line", at=(0.9, 0.5))
    w.press("End")
    w.type(" today")
    app.wait(lambda: column(w, ".split:last-of-type")[0] == "ferry times today", "the split shows what is typed in the side bar")
    w.type("z")
    w.click(".parked button[aria-label='Close']")  # at once: the words are in the page
    has(app, ["ferry times todayz", "bus"], "pages/Ferry.md")
    assert w.js("document.querySelectorAll('.parked').length") == 0


def test_what_is_folded_in_the_side_bar_or_shut_with_it_is_not_drawn(apps):
    """nothing of it is lost: not the last letters, nor what comes from elsewhere meanwhile, nor where he was in it"""
    long = "".join(f"- stop {i}\n" for i in range(300))
    app = begin(apps, SMALL, **{"pages/Ferry.md": long})
    w = app.main
    drawn = lambda: w.js("document.querySelectorAll('.parked .cm-editor').length")
    w.click(".mark.PageLink", mods=("shift",))
    app.wait(lambda: "stop 1" in column(w, ".parked"), "the side bar has it")
    w.click(".parked .cm-line", text="stop 3")
    w.press("End")
    w.type(" today")
    w.click(".parked-name")
    app.wait(lambda: drawn() == 0, "folded, it is not drawn")
    app.wait(lambda: "- stop 3 today\n" in app.read("pages/Ferry.md"), "the last letters are in the page")
    write(app.graph, "pages/Ferry.md", "- new\n" + app.read("pages/Ferry.md"))
    w.click(".parked-name")
    app.wait(lambda: {"new", "stop 3 today"} & set(column(w, ".parked")), "it is there again, as it is now")
    w.wheel(20, ".parked .cm-scroller"), w.wheel(20, ".parked .cm-scroller")
    app.wait(lambda: "stop 1" not in column(w, ".parked"), "he goes down in it")
    seen = """(() => { const b = document.querySelector('.parked .cm-scroller').getBoundingClientRect();
      return [...document.querySelectorAll('.parked .cm-line')].find((l) => l.getBoundingClientRect().bottom > b.top + 1)?.innerText.trim(); })()"""
    w.settle()
    top = w.js(seen)
    in_text(w, "two", at=(1, 0.5))
    w.press("Escape"), w.type("tr")
    app.wait(lambda: drawn() == 0, "shut, it is not drawn")
    w.type("tr")
    app.wait(lambda: drawn() == 1 and w.js(seen) == top, "and where he was, he is again")


@pytest.mark.parametrize("how", ["shut", "folded"])
def test_a_page_opens_after_the_right_side_bar_has_let_one_go(apps, how):
    """what is shut away has references under it, whose end must not close anything else"""
    app = start(apps, {JOURNAL: "- one [[Ferry]]\n- two\n", "pages/Ferry.md": "- ferry times\n"})
    w = app.main
    w.click(".mark.PageLink", text="Ferry", mods=("shift",))
    app.wait(lambda: w.js("!!document.querySelector('.parked .references')"), "with its references")
    if how == "shut":
        w.press("Escape", "Escape"), w.type("tr")
    else:
        w.click(".parked-name")
    app.wait(lambda: not w.js("!!document.querySelector('.parked .cm-line')"), "it is gone")
    w.click(".mark.PageLink", text="Ferry")
    app.wait(lambda: "ferry times" in rows(w), "the page is there")


def test_the_border_of_the_right_side_bar_can_be_dragged_whatever_was_done_before(apps):
    app = begin(apps, SMALL)
    w = app.main
    width = lambda: w.js("document.querySelector('.side.right').getBoundingClientRect().width")
    border = ".side.left ~ main ~ .border"

    def drags(beside=0):
        """there and back; it can be taken a little beside the line, too"""
        for by in (-60, 60):
            before = width()
            x, y = w.locate(border, at=(0.5 + beside, 0.5))  # in widths of the line, which is one pixel wide; nothing covers it
            app.screen.drag((x, y), (x + by, y))
            expect(app, lambda: round(width() - before), -by, "the side bar is as wide as he drew it")

    w.click(".mark.PageLink", mods=("shift",))
    expect(app, lambda: column(w, ".parked"), ["ferry times", "bus"], "the side bar has it")
    drags()
    w.wheel(3, ".parked .cm-content")  # (the first notch after the mouse has come may be lost)
    drags()
    w.click(".parked .cm-line", text="bus")
    w.press("End")
    w.type(" stop")
    has(app, ["ferry times", "bus stop"], "pages/Ferry.md")
    for beside in (-3, 0, 3):
        drags(beside)
    in_text(w, "two", at=(1, 0.5))
    w.type("!")
    drags()

    # the other button: no menu of the web view, and the line does not then follow a mouse with no button down
    w.js("document.addEventListener('contextmenu', e => window.menuKept = e.defaultPrevented)")
    before = width()
    x, y = w.locate(border)
    w.click(border, button=3)
    w.press("Escape")
    app.screen.move(x - 80, y)
    w.settle()
    assert w.js("window.menuKept") is True, "the web view's own menu would have opened"
    assert width() == before, "the line followed the mouse"
    drags()


def test_tabs_are_closed_and_opened_again_with_their_past(apps):
    app = begin(apps, SMALL)
    w = app.main
    w.click(".mark.PageLink")
    shows(app, w, ["ferry times", "bus"])
    w.press("ctrl+t")
    expect(app, lambda: tabs(w), ["Ferry", "*Journals"], "a new tab")
    w.press("ctrl+Page_Up")
    expect(app, lambda: tabs(w), ["*Ferry", "Journals"], "the one before")
    w.press("ctrl+w")
    expect(app, lambda: tabs(w), ["*Journals"], "closed")
    w.press("ctrl+shift+t")
    expect(app, lambda: tabs(w), ["Journals", "*Ferry"], "it is back")
    w.press("alt+Left")
    app.wait(lambda: (rows(w) or [""])[0].startswith("one"), "with its past")


def test_all_is_there_after_a_restart(apps):
    graph, home = apps.graph({JOURNAL: LONG, **FERRY, "pages/Bus.md": LONG.replace("line", "stop")}), apps.home()
    app = boot(apps, graph, home)
    w = app.main
    app.wait(lambda: rows(w), "today")
    w.press("Escape", "Escape")
    w.press("ctrl+k")
    w.type("Bus")
    w.press("Return")
    app.wait(lambda: rows(w)[:1] == ["stop 000"], "the page")
    w.wheel(20, ".split .column")
    stands(app, w)
    w.press("ctrl+k")
    w.type("Ferry")
    w.press("shift+Return")
    w.press("F6")
    app.wait(lambda: len(column(w, ".parked")) == 2 and tabs(w, 1), "side bar and split")
    place = at_top(w)
    app.wait(lambda: '"parked":[{' in "".join(p.read_text() for p in pathlib.Path(home.folder).rglob("windows.remembered")), "it is kept")
    app.settle()
    time.sleep(1)
    before = (tabs(w), tabs(w, 1))
    assert app.close() == 0
    app = boot(apps, graph, home)
    w = app.main
    app.wait(lambda: len(column(w, ".parked")) == 2 and tabs(w, 1), "side bar and split again")
    assert (tabs(w), tabs(w, 1)) == before
    comes_to(app, w, place)


@pytest.mark.parametrize("keys", [0, 1], ids=["keys_left", "keys_right"])
def test_a_page_in_both_splits_opens_in_each_where_one_has_read(apps, keys):
    graph, home = apps.graph({JOURNAL: "- one\n", "pages/Bus.md": LONG.replace("line", "stop")}), apps.home()
    app = boot(apps, graph, home)
    w = app.main
    app.wait(lambda: rows(w), "today")
    w.press("ctrl+k")
    w.type("Bus")
    w.press("Return")
    app.wait(lambda: rows(w)[:1] == ["stop 000"], "the page")
    w.press("ctrl+backslash")
    app.wait(lambda: w.js("document.querySelectorAll('.split').length") == 2, "two splits")
    tops = lambda: w.js("Array.from(document.querySelectorAll('.split .cm-scroller'), (box) => Math.round(box.scrollTop / 20))")
    w.wheel(4, ".split:first-of-type .column")
    w.wheel(9, ".split:last-of-type .column")
    in_sight = w.js("""((box) => [...box.querySelectorAll('.cm-line.row')].findIndex((row) => row.getBoundingClientRect().top > box.getBoundingClientRect().top + 150))
        (document.querySelectorAll('.split .cm-scroller')[%d])""" % keys)
    w.click([".split:first-of-type .cm-line.row", ".split:last-of-type .cm-line.row"][keys], nth=in_sight)
    app.settle()
    time.sleep(1)
    before = tops()
    assert before[0] != before[1] and min(before) > 0, before
    assert app.close() == 0
    app = boot(apps, graph, home)
    w = app.main
    app.wait(lambda: len(tops()) == 2, "both splits again")
    try:
        app.wait(lambda: all(abs(a - b) <= 1 for a, b in zip(tops(), before)), "each where he has read")
    except TimeoutError:
        assert tops() == before


def test_a_tab_on_a_block_under_closed_folds_shows_it_when_one_comes_back(apps):
    ident = "11111111-2222-3333-4444-555555555555"
    garden = f"- beds\n  collapsed:: true\n\t- deep thing\n\t  id:: {ident}\n- shed\n"
    graph, home = apps.graph({JOURNAL: f"- see (({ident})) there\n", "pages/Garden.md": garden}), apps.home()
    app = boot(apps, graph, home)
    w = app.main
    w.click(".mark.BlockLink")
    shows(app, w, ["beds", "deep thing", "shed"])
    w.press("ctrl+t")
    app.wait(lambda: len(tabs(w)) == 2 and tabs(w)[1].startswith("*"), "another tab")
    w.press("ctrl+Page_Up")
    shows(app, w, ["beds", "deep thing", "shed"])
    app.wait(lambda: '"Garden"' in "".join(p.read_text() for p in pathlib.Path(home.folder).rglob("windows.remembered")), "it is kept")
    app.settle()
    time.sleep(1)
    assert app.close() == 0
    app = boot(apps, graph, home)
    shows(app, app.main, ["beds", "deep thing", "shed"])
    assert app.read("pages/Garden.md") == garden


def test_a_menu_is_seen_whole_and_takes_the_keys(apps):
    app = begin(apps, SMALL)
    w = app.main
    in_text(w, "two", at=(1, 0.5))
    w.press("Escape")  # the block is selected
    w.click("[role=tab]", button=3)
    app.wait(lambda: w.js("document.querySelectorAll('[role=menu]').length") == 1, "the menu")
    box = w.js("(() => { const r = document.querySelector('[role=menu]').getBoundingClientRect(); return r.left >= 0 && r.top >= 0 && r.right <= innerWidth && r.bottom <= innerHeight })()")
    assert box
    w.press("Delete", "Down", "Down")
    expect(app, lambda: w.js("document.activeElement.textContent"), "Open in new tab", "the third line")
    w.press("Escape")
    app.wait(lambda: w.js("document.querySelectorAll('[role=menu]').length") == 0, "closed")
    still(app)
    assert outline(app.read(JOURNAL)) == ["one [[Ferry]]", "two", "three"]
    w.press("Return")  # the selection is where it was
    w.type("!")
    has(app, ["one [[Ferry]]", "two!", "three"])


def test_the_browser_does_not_take_a_selected_block_away(apps):
    """when the text gets the focus back, the browser may set a cursor of its own: nobody has clicked, so the block stays selected (W3)"""
    app = begin(apps, SMALL)
    w = app.main
    in_text(w, "two", at=(1, 0.5))
    w.press("Escape")
    w.js("""(() => { const text = document.querySelector('.cm-content'); text.blur(); text.focus();
        getSelection().collapse([...text.querySelectorAll('.row')].find((r) => r.textContent.includes('two')).firstChild, 0); })()""")
    still(app)
    w.press("Return")
    w.type("!")
    has(app, ["one [[Ferry]]", "two!", "three"])


def test_a_command_from_the_list_acts_where_one_was(apps):
    app = begin(apps, SMALL)
    w = app.main
    in_text(w, "two", at=(1, 0.5))
    w.press("ctrl+shift+p")
    w.type("indent")
    app.wait(lambda: w.js("document.querySelector('[aria-selected=true][role=option] span')?.textContent") == "Indent", "the first line")
    w.press("Return")
    has(app, ["one [[Ferry]]", "  two", "three"])
    w.type("!")
    has(app, ["one [[Ferry]]", "  two!", "three"])


def test_a_new_page_has_no_file_until_something_is_written(apps):
    app = begin(apps, SMALL)
    w = app.main
    files = app.files()
    w.press("ctrl+k")
    w.type("Tea house")
    w.press("Return")
    expect(app, lambda: tabs(w), ["*Tea house"], "it is open")
    app.settle()
    assert [f for f in app.files() if f.startswith("pages/")] == [f for f in files if f.startswith("pages/")]
    w.type("green")
    has(app, ["green"], "pages/Tea house.md")


def test_keys_with_a_russian_keyboard(apps):
    app = begin(apps, SMALL)
    w = app.main
    in_text(w, "two", at=(1, 0.5))
    w.press("Tab")
    has(app, ["one [[Ferry]]", "  two", "three"])
    app.screen.layout("ru")
    app.screen._key(37, True), app.screen._key(52, True), app.screen._key(52, False), app.screen._key(37, False)  # Ctrl and the key of Z
    x11.L.XSync(app.screen.x.d, 0)
    has(app, ["one [[Ferry]]", "two", "three"])


@pytest.mark.parametrize("dir", ["ltr", "rtl"])
def test_the_plus_stands_right_behind_the_last_tab(apps, dir):
    """also behind that of a page with a long name, and behind their row when there are so many that it scrolls. And no cross
    ever stands on a name: it has its room also where it is not seen"""
    name = "A page with a name that is a good deal longer than a tab can be, so that it ends in dots"
    app = begin(apps, f"- one [[{name}]] [[Ferry]]\n- two\n", **{f"pages/{name}.md": "- long\n"})
    w = app.main
    w.js(f"document.documentElement.dir = '{dir}'")
    def places():
        return w.js("""(() => { const box = (e) => e.getBoundingClientRect(), tabs = [...document.querySelectorAll('.split .tabs > .tab')], row = document.querySelector('.split .tabs'), last = box(row.scrollWidth > row.clientWidth ? row : tabs.at(-1)), plus = box(document.querySelector('.split .tabs + .picture'));
          const gap = document.documentElement.dir === 'rtl' ? last.left - plus.right : plus.left - last.right; return [tabs.length, (gap >= 0 && gap < 16) || gap, tabs.every((t) => t.offsetWidth <= 260)]; })()""")
    crossed = lambda: w.js("""[...document.querySelectorAll('.tab')].filter((t) => { const name = t.querySelector('[role=tab]').getBoundingClientRect(), cross = t.querySelector('.close').getBoundingClientRect();
        return name.width < 30 || (name.left < cross.right && cross.left < name.right); }).map((t) => t.innerText)""")
    w.click(".mark.PageLink", text="A page with")
    expect(app, lambda: [tabs(w)[0][:7], *places()], ["*A page", 1, True, True], "one tab")
    w.click(".tab [role=tab]", count=2)
    app.wait(lambda: w.js("document.querySelector('.tab.pinned') !== null"), "pinned")
    assert crossed() == [], "in front"
    for n in range(2, 12):
        w.click(".split .tabs + .picture")
        expect(app, lambda: places()[0], n, "one more")
    expect(app, places, [11, True, True], "right behind the last of many")
    assert crossed() == [], "behind the one in front, pinned and not, at their narrowest"


def test_a_click_on_the_tab_in_front_changes_nothing_and_two_pin_it(apps):
    app = begin(apps, LONG, **{"pages/Bus.md": "- bus\n"})
    w = app.main
    w.wheel(5, ".split .column")
    app.wait(lambda: at_top(w)[0] > "line 003", "further down")
    app.settle()
    in_text(w, w.js("[...document.querySelectorAll('.split .cm-line')].find((l) => l.getBoundingClientRect().top > 300).innerText.trim()"), at=(1, 0.5))
    app.settle()
    state = lambda: w.js("[document.querySelector('.cm-scroller').scrollTop, document.activeElement.className, getSelection().anchorNode.textContent, getSelection().anchorOffset, document.querySelector('.cm-content').innerText]")
    before = state()
    w.js("window.seen = 0; new MutationObserver((all) => (window.seen += all.length)).observe(document.querySelector('.cm-content'), { subtree: true, childList: true, attributes: true, characterData: true })")
    w.click(".tab [role=tab]")
    app.settle()
    assert state() == before and w.js("window.seen") == 0, w.js("window.seen")
    pinned = lambda: w.js("[...document.querySelectorAll('.tab')].map((t) => [t.matches('.pinned'), t.querySelector('[role=tab]').title.split('\\n')[1]])")
    w.click(".tab [role=tab]", count=2)
    expect(app, pinned, [[True, "Pinned: links open in a new tab. Double-click to unpin"]], "pinned")
    w.click(".tab [role=tab]", count=2)
    expect(app, pinned, [[False, "Double-click to pin"]], "and no more")
    assert state() == before and w.js("window.seen") == 0, "he is where he was"


def test_tabs_are_pinned_moved_listed_and_grouped(apps):
    app = begin(apps, "- one [[Tea]] [[Bus]] [[Ferry]]\n- two\n- three\n", **{"pages/Bus.md": "- bus\n"})
    w = app.main
    in_text(w, "two", at=(1, 0.5))
    for page in ("Tea", "Bus", "Ferry"):
        w.click(".mark.PageLink", text=page, button=2)
    expect(app, lambda: tabs(w), ["*Journals", "Tea", "Bus", "Ferry"], "behind the one in front, in their order")
    w.press("ctrl+shift+Page_Down")
    expect(app, lambda: tabs(w), ["Tea", "*Journals", "Bus", "Ferry"], "moved by key")
    w.drag({"selector": ".tab:nth-child(4)"}, {"selector": ".tab:nth-child(1)", "at": (0.1, 0.5)})
    expect(app, lambda: tabs(w), ["Ferry", "Tea", "*Journals", "Bus"], "moved with the mouse")
    w.click(".tab:nth-child(4)", button=3)
    w.click("[role=menu]", text="Pin tab")
    expect(app, lambda: tabs(w), ["Bus", "Ferry", "Tea", "*Journals"], "a pinned one stands first")
    w.press("ctrl+1")
    shows(app, w, ["bus"])
    w.press("ctrl+k")
    w.type("New")
    w.press("Return")
    expect(app, lambda: tabs(w), ["Bus", "*New", "Ferry", "Tea", "Journals"], "the pinned one keeps its page")
    w.press("ctrl+1", "ctrl+w")
    app.wait(lambda: w.js("document.querySelectorAll('.dialog').length") == 1, "it asks")
    w.press("Escape")
    app.wait(lambda: w.js("document.querySelectorAll('.dialog').length") == 0, "no")
    assert len(tabs(w)) == 5
    w.press("ctrl+w", "Return")
    expect(app, lambda: tabs(w), ["*New", "Ferry", "Tea", "Journals"], "yes")
    w.press("ctrl+shift+a")
    w.type("fer")
    w.press("Return")
    expect(app, lambda: tabs(w), ["New", "*Ferry", "Tea", "Journals"], "by its name")
    w.click(".tab:nth-child(3)", button=3)
    w.click("[role=menu]", text="Put under tab above")
    w.click(".side.left", text="Tabs")
    column = "[...document.querySelectorAll('.tab-column [role=tab]')].map(t => t.textContent)"
    expect(app, lambda: w.js(column), ["New", "Ferry", "Tea", "Journals"], "the column")
    w.click(".tab-column .fold")
    expect(app, lambda: w.js(column), ["New", "Ferry", "Journals"], "the group is folded")
    assert tabs(w) == ["New", "*Ferry", "Tea", "Journals"]


def test_delete_straight_after_changing_the_tab(apps):  # S124
    app = begin(apps, SMALL)
    w = app.main
    w.click(".mark.PageLink", button=2)
    expect(app, lambda: len(tabs(w)), 2, "a tab behind")
    w.press("ctrl+2")
    in_text(w, "bus", at=(1, 0.5))
    w.press("Escape")  # selected
    w.press("ctrl+1")
    in_text(w, "two", at=(1, 0.5))
    w.press("ctrl+2", "Delete")
    still(app)
    assert outline(app.read(JOURNAL)) == ["one [[Ferry]]", "two", "three"]
    assert outline(app.read("pages/Ferry.md")) == ["ferry times", "bus"]


def test_the_buttons_at_the_side_of_the_mouse(apps):
    app = begin(apps, SMALL)
    w = app.main
    w.click(".mark.PageLink")
    shows(app, w, ["ferry times", "bus"])
    press = lambda button: app.screen.click(*w.locate(".split .cm-content"), button)  # the driver waits for the page's own events; these are made for it
    press(8)
    app.wait(lambda: [row[:3] for row in rows(w)[:1]] == ["one"], "back")
    press(9)
    shows(app, w, ["ferry times", "bus"])


@pytest.mark.parametrize("late", [0, 300])
def test_each_press_of_a_side_button_is_one_step(apps, late):
    """however fast they come, also while the pages passed on the way have not been drawn yet"""
    last = 7
    pages = {f"pages/P{n}.md": f"- this is {n}\n" + (f"- on [[P{n + 1}]]\n" if n < last else "") for n in range(1, last + 1)}
    app = start(apps, {JOURNAL: LONG.replace("[[Ferry]]", "[[P1]]"), **pages}, answer_ms=late)
    w = app.main
    on = lambda n, what: expect(app, lambda: (own_rows(w)[:1], tabs(w)), ([f"this is {n}"], [f"*P{n}"]), what)
    in_text(w, "line 005", at=(1, 0.5))
    while not w.js("[...document.querySelectorAll('.cm-line')].some(l => l.innerText.includes('line 150') && l.getBoundingClientRect().bottom < innerHeight - 200)"):
        w.wheel(5, ".split .column")
        stands(app, w)
    before = at_top(w)
    for n in range(1, last + 1):
        w.click(".mark.PageLink", text=f"P{n}")
        on(n, "there by the link")

    app.screen.move(*w.locate(".split .cm-content"))

    def press(button, times, pause):
        for _ in range(times):
            app.screen.button(True, button)
            app.screen.button(False, button)
            time.sleep(pause)

    at = last
    for button, times, pause in [(8, 3, 0.1), (9, 2, 0.05), (8, 5, 0), (9, 4, 0.02), (8, 2, 0.25)]:
        press(button, times, pause)
        at += times if button == 9 else -times
        on(at, f"{times} times {button}, every {pause} s")
        time.sleep(0.4)
        on(at, "and no further")
    press(8, at, 0)
    comes_to(app, w, before)
    press(9, last + 3, 0)  # more than there are
    on(last, "at the end")
    press(8, 1, 0)
    on(last - 1, "what was too much is not owed")


BOXES = {
    "the search box": lambda w: w.press("ctrl+k"),
    "the list of commands": lambda w: w.press("ctrl+shift+p"),
    "the settings": lambda w: w.press("ctrl+comma"),
    "a menu": lambda w: w.click(".split [role=tab]", button=3),
}


@pytest.mark.parametrize("box", BOXES)
def test_a_side_button_turns_no_page_behind_a_box(apps, box):
    app = begin(apps, SMALL)
    w = app.main
    w.click(".mark.PageLink")
    shows(app, w, ["ferry times", "bus"])
    BOXES[box](w)
    is_open = lambda: w.js("!!document.querySelector('.layer .box')")
    app.wait(is_open, box)
    inside = w.locate(".layer .box", at=(0.5, 0.1))
    for at in (inside, w.on_screen(5, w.js("innerHeight") - 5)):  # on it and beside it
        for button in (8, 9):
            app.screen.click(*at, button)
            app.settle()
            assert (own_rows(w), is_open()) == (["ferry times", "bus"], True), f"{box}, {button} at {at}"
    w.press("Escape")
    app.wait(lambda: not is_open(), "it is shut")
    app.screen.click(*w.locate(".split .cm-content"), 8)
    app.wait(lambda: [row[:3] for row in rows(w)[:1]] == ["one"], "now it goes back")


def test_the_link_at_the_cursor_by_key(apps):
    app = begin(apps, "- see [[Ferry]]\n- and #Tea\n")
    w = app.main
    in_text(w, "and", at=(0, 0.5))
    w.press("End", "ctrl+shift+p")  # no key of its own: with Ctrl+Alt people type letters (chapter 18)
    w.type("background")
    app.wait(lambda: "background" in (w.js("document.querySelector('[aria-selected=true][role=option]')?.innerText") or ""), "the command")
    w.press("Return")
    expect(app, lambda: tabs(w), ["*Journals", "Tea"], "a tab behind")
    w.press("Up", "End", "ctrl+shift+o")
    expect(app, lambda: column(w, ".parked"), ["ferry times", "bus"], "at hand")
    w.press("ctrl+o")
    expect(app, lambda: tabs(w), ["*Ferry", "Tea"], "here")
    still(app)
    assert outline(app.read(JOURNAL)) == ["see [[Ferry]]", "and #Tea"]


def test_letters_typed_before_a_page_has_come_go_there_or_nowhere(apps):  # S120
    app = begin(apps, SMALL, **{"pages/Long.md": LONG})
    w = app.main
    in_text(w, "two", at=(1, 0.5))
    w.press("ctrl+k")
    w.type("Tea")
    w.press("Return")
    w.type("abc")  # at once: the page is new, one writes in it
    has(app, ["abc"], "pages/Tea.md")
    w.press("ctrl+k")
    w.type("Long")
    w.press("Return")
    w.type("xyz")  # no block has the cursor there
    still(app)
    assert outline(app.read(JOURNAL)) == ["one [[Ferry]]", "two", "three"]
    assert "xyz" not in app.read("pages/Long.md") and "xyz" not in app.read("pages/Tea.md")


def test_a_closed_split_is_left_as_any_block_is(apps):
    app = begin(apps, SMALL)
    w = app.main
    w.click(".mark.PageLink", mods=("ctrl", "shift"))
    app.wait(lambda: column(w, ".split:last-of-type") == ["ferry times", "bus"], "the other split")
    w.click(".split:last-of-type .cm-line", text="bus")  # not the last line: that is a reference to the page
    w.press("End", "shift+Return")
    w.type("- milk")
    w.click(".split:last-of-type .tab .close")
    has(app, ["ferry times", "bus", "  milk"], "pages/Ferry.md")
    w.click(".mark.PageLink")
    shows(app, w, ["ferry times", "bus", "milk"])  # a block of its own, as in the file


def test_a_middle_click_on_a_link_puts_nothing_into_the_text(apps):
    app = begin(apps, SMALL)
    w = app.main
    in_text(w, "three", count=2)  # the system pastes with the middle button what is chosen
    w.click(".mark.PageLink", button=2)
    expect(app, lambda: len(tabs(w)), 2, "a tab behind")
    still(app)
    assert outline(app.read(JOURNAL)) == ["one [[Ferry]]", "two", "three"]
    w.click("[role=tab]:not([aria-selected=true])", button=2)  # nor one on a tab
    expect(app, lambda: len(tabs(w)), 1, "closed")
    still(app)
    assert outline(app.read(JOURNAL)) == ["one [[Ferry]]", "two", "three"]


def test_a_web_or_mail_address_is_given_to_the_system_and_for_others_one_is_asked(apps, tmp_path):  # chapter 03
    took = tmp_path / "took"
    (tmp_path / "xdg-open").write_text(f'#!/bin/sh\nprintf "%s\\n" "$@" >> {took}\n')
    (tmp_path / "xdg-open").chmod(0o755)
    text = (
        "- see https://example.org/a?b=c#d there\n- [Ada](mailto:ada@example.org)\n- [mine](file:///etc/passwd)\n"
        "- [paper](zotero://select/items/1_AB)\n- [turned](file:///a/\u202etxt.exe)\n- [script](javascript://a.b/%0Aalert)\n"
    )
    app = start(apps, text, PATH=f"{tmp_path}:{os.environ['PATH']}")
    w = app.main
    read = lambda: took.read_text().split() if took.exists() else []
    asked = lambda: w.js("document.querySelector('[role=dialog]')?.innerText ?? ''")
    in_text(w, "example.org/a")
    expect(app, read, web := ["https://example.org/a?b=c#d"], "the browser is asked")
    in_text(w, "Ada")
    expect(app, read, web := [*web, "mailto:ada@example.org"], "the mail program is asked")
    in_text(w, "mine")
    app.wait(lambda: "file:///etc/passwd" in asked(), "he sees what would open")
    w.press("Escape")
    app.wait(lambda: not asked(), "he said no")
    in_text(w, "turned")
    app.wait(lambda: "file:///a/[U+202E]txt.exe" in asked(), "what hides in it is seen")
    w.press("Escape")
    app.wait(lambda: not asked(), "no again")
    in_text(w, "paper")
    app.wait(lambda: "zotero://select/items/1_AB" in asked(), "the other program's address")
    assert read() == web, "nothing without a yes"
    w.click("[role=dialog] .yes")
    expect(app, read, [*web, "zotero://select/items/1_AB"], "with a yes it opens")
    in_text(w, "script")
    app.wait(lambda: any("could not be opened" in line for line in notices(w)), "a script never does")
    assert not asked() and len(read()) == 3
    assert app.read(JOURNAL) == text


def test_a_link_to_a_page_that_is_not_there_is_weaker_until_one_writes_on_it(apps):
    app = begin(apps, "- one #Ferry [[Ferry]]\n- two [[Nowhere]] #nothing\n")
    w = app.main
    weak = lambda: w.js("""(() => {
        const links = [...document.querySelectorAll('.mark.PageLink, .mark.Tag')], colour = (e) => getComputedStyle(e).color;
        const first = (e) => links.find((l) => l.classList.contains('Tag') === e.classList.contains('Tag'));
        return links.filter((e) => colour(e) !== colour(first(e))).map((e) => e.innerText);
    })()""")
    expect(app, weak, ["Nowhere"], "only the missing page's link is weaker, and no tag")
    in_text(w, "Nowhere")
    shows(app, w, [])
    w.type("now it is")
    w.press("alt+Left")
    app.wait(lambda: "one #Ferry Ferry" in rows(w), "back")
    expect(app, weak, [], "the page is there")


def test_a_link_or_tag_keeps_its_colour_while_the_cursor_stands_in_it(apps):
    """no flicker to weak-link while typing a name; decided once the cursor leaves, also for tags"""
    app = begin(apps, "- one [[Ferry]]\n- two [[Missing]]\n- tags:: Seed\n- work\n", **{"pages/Seed.md": "- s\n"})
    w = app.main
    colour = lambda sel: w.js(f"(() => {{ const e = document.querySelector({sel!r}); return e && getComputedStyle(e).color; }})()")
    app.wait(lambda: colour('.mark.PageLink[data-to="Ferry"]') != colour('.mark.PageLink[data-to="Missing"]'), "known colours")
    normal = colour('.mark.PageLink[data-to="Ferry"]')
    weak = colour('.mark.PageLink[data-to="Missing"]')
    # Typing a missing link: stays normal while cursor is inside, turns weak once cursor leaves
    end_of(w, "work")
    w.type(" [[NotThere")
    app.wait(lambda: colour('.mark.PageLink[data-to="NotThere"]') is not None, "typed link")
    time.sleep(0.5)
    assert colour('.mark.PageLink[data-to="NotThere"]') == normal, "stays normal while cursor stands in link"
    w.press("Right", "Right")
    app.wait(lambda: colour('.mark.PageLink[data-to="NotThere"]') == weak, "turns weak when cursor leaves link")
    # Moving cursor back into an already-missing link keeps it weak
    w.press("Left", "Left", "Left")
    time.sleep(0.4)
    assert colour('.mark.PageLink[data-to="NotThere"]') == weak, "already-missing link stays weak when cursor enters"
    # Typing a missing bare tag: stays normal while cursor is in it, turns weak once cursor leaves
    w.press("Up", "End")
    w.type(", NewTag")
    app.wait(lambda: colour('.mark.Tag.bare[data-to="NewTag"]') is not None, "typed bare tag")
    time.sleep(0.5)
    assert colour('.mark.Tag.bare[data-to="NewTag"]') == normal, "stays normal while cursor stands in bare tag"
    in_text(w, "work")
    app.wait(lambda: colour('.mark.Tag.bare[data-to="NewTag"]') == weak, "bare tag turns weak once cursor leaves")
    # Typing a #tag: stays tag colour while cursor is in it and after leaving
    end_of(w, "work")
    w.press("End")
    w.type(" #FreshTag")
    app.wait(lambda: colour('.mark.Tag[data-to="FreshTag"]') is not None, "typed #tag")
    tag_colour = colour('.mark.Tag[data-to="FreshTag"]')
    time.sleep(0.5)
    assert colour('.mark.Tag[data-to="FreshTag"]') == tag_colour != weak
    w.press("space")
    time.sleep(0.4)
    assert colour('.mark.Tag[data-to="FreshTag"]') == tag_colour != weak


def test_a_reference_looks_broken_only_when_every_page_could_be_read(apps):  # F5
    here = "6530a1b2-0000-4000-8000-000000000001"
    graph = apps.graph({JOURNAL: f"- two [[Nowhere]] links\n- see (({here}))\n", "pages/Far.md": f"- the goal\n  id:: {here}\n"})
    far = graph / "pages/Far.md"
    far.chmod(0)
    try:
        app = boot(apps, graph)
        w = app.main
        look = lambda: w.js("""[...document.querySelectorAll('.mark.PageLink, .mark.BlockLink')].map((e) => getComputedStyle(e))
            .map((s) => [s.color, s.textDecorationLine])""")
        app.wait(lambda: len(now := look()) == 2 and now[0][0] != now[1][0], "the links have been looked through")
        still(app)
        assert look()[1][1] == "none", "it may stand on the page that can't be read"
    finally:
        far.chmod(0o644)


def recent(w):
    return w.js("document.querySelector('.side.left').innerText").partition("Recent")[2].split("\n")[1:]


def both_visited(apps):
    """Ferry has a file, Ada is only linked to"""
    graph, home = apps.graph({JOURNAL: "- one [[Ferry]]\n- two [[Ada]]\n", **FERRY}), apps.home()
    app = boot(apps, graph, home)
    w = app.main
    app.wait(lambda: "two Ada" in rows(w), "today")
    w.click(".mark.PageLink", text="Ferry")
    expect(app, lambda: listed(w), ["Ferry"], "the first")
    w.press("alt+Left")
    in_today = lambda: "two Ada" in rows(w)
    app.wait(in_today, "today again")
    w.click('.mark.PageLink[data-to="Ada"]')
    expect(app, lambda: listed(w), ["Ada", "Ferry"], "a page that is only linked to, too")
    return app, graph, home


def listed(w):
    return [line.strip() for line in recent(w) if line.strip() in ("Ferry", "Ada")]


def test_recent_keeps_a_page_without_a_file(apps):  # chapter 07
    app, graph, home = both_visited(apps)
    app.settle()
    time.sleep(1)
    assert app.close() == 0
    app = boot(apps, graph, home)
    expect(app, lambda: listed(app.main), ["Ada", "Ferry"], "after a new start")


def test_recent_loses_a_page_that_another_program_deletes(apps):
    app, graph, _ = both_visited(apps)
    (graph / "pages/Ferry.md").unlink()
    expect(app, lambda: listed(app.main), ["Ada"], "the link to it is still there")


def test_names_of_missing_pages_are_only_names(apps):
    """a name with whatever signs in it breaks no other link's look"""
    odd = 'a"] { } b\\, c'
    app = begin(apps, f"- one [[Ferry]]\n- two [[{odd}]]\n- three [[Nowhere]]\n")
    colours = lambda: app.main.js("[...document.querySelectorAll('.mark.PageLink')].map(e => getComputedStyle(e).color)")
    app.wait(lambda: len(c := colours()) == 3 and c[0] != c[1] == c[2], "both missing ones are weaker")


def contrast(one, other):
    """as WCAG counts it, of two colours as the style sheet gives them"""
    def light(colour):
        parts = [int(v) / 255 for v in re.findall(r"\d+", colour)[:3]]
        r, g, b = (v / 12.92 if v <= 0.03928 else ((v + 0.055) / 1.055) ** 2.4 for v in parts)
        return 0.2126 * r + 0.7152 * g + 0.0722 * b
    dark, bright = sorted((light(one), light(other)))
    return (bright + 0.05) / (dark + 0.05)


@pytest.mark.parametrize("theme", ["light", "dark"])
def test_the_cursor_and_the_selection_are_seen(apps, theme):
    """by the pixels: CodeMirror has a colour of its own for the cursor, black"""
    app = start(apps, "- wwwwwwwwww\n- two\n", **({"GTK_THEME": "Adwaita:dark"} if theme == "dark" else {}))
    w = app.main
    strongest = lambda pixels, ground: max(contrast(str(p), str(ground)) for p in set(pixels))
    x, y = w.locate(".cm-content", text="wwwwwwwwww", at=(1, 0.5))
    in_text(w, "two", at=(1, 0.5))
    behind = lambda: app.screen.colours(x - 7, y - 6, 11, 12)  # the last letter and what is right behind it
    around = lambda: app.screen.colours(x + 40, y - 6, 9, 12)
    ground = lambda: max(set(there := around()), key=there.count)
    app.settle()
    seen = []
    still = lambda: seen.append(behind()) or (len(seen) > 8 and len(set(map(tuple, seen[-8:]))) == 1 and strongest(seen[-1], ground()) >= 4.5)
    app.wait(still, "the letter is there, and nothing is drawn there any more")
    ground = ground()
    assert (sum(ground) < 3 * 128) == (theme == "dark"), ground
    without = seen[-1]
    w.press("Up", "End")
    cursor = lambda: [b for a, b in zip(without, behind()) if a != b]
    app.wait(lambda: len(cursor()) >= 10, "it is drawn at the end of the word")
    app.wait(lambda: len(c := cursor()) >= 10 and all(contrast(str(p), str(ground)) >= 4.5 for p in c), "all of it stands out from the page")
    w.press("shift+Home")
    word = lambda: app.screen.colours(x - 60, y - 8, 50, 16)
    under = lambda pixels: max(set(pixels), key=pixels.count)
    app.wait(lambda: under(word()) != ground, "what is selected is seen")
    assert strongest(word(), under(word())) >= 4.5, "and can be read"


@pytest.mark.parametrize("theme", ["light", "dark"])
def test_weaker_links_are_still_readable(apps, theme):  # chapter 17
    gone = "6530a1b2-0000-4000-8000-000000000002"
    app = start(apps, {JOURNAL: f"- one [[Ferry]]\n- two [[Nowhere]]\n- three (({gone}))\n", **FERRY}, **({"GTK_THEME": "Adwaita:dark"} if theme == "dark" else {}))
    look = lambda: app.main.js("""(() => {
        const of = (e) => getComputedStyle(e);
        return [of(document.body).backgroundColor, ...[...document.querySelectorAll('.mark.PageLink, .mark.BlockLink')].map((e) => [of(e).color, of(e).opacity])];
    })()""")
    app.wait(lambda: len(l := look()) == 4 and l[1] != l[2] and l[3][0] not in (l[1][0], l[2][0]), "all three look otherwise")
    back, *links = look()
    assert (contrast(back, "rgb(0, 0, 0)") < 3) == (theme == "dark"), back
    for colour, opacity in links:
        assert float(opacity) == 1 and contrast(back, colour) >= 4.5, (colour, back)


def test_a_page_is_found_by_name_and_by_alias(apps):
    app = begin(apps, SMALL, **{"pages/Machine Learning.md": "alias:: ML\n\n- nets\n"})
    w = app.main
    lines = lambda: w.js("[...document.querySelectorAll('.picker [role=option]')].map(o => o.innerText.replace(/\\s+/g, ' ').trim())")
    w.press("ctrl+k")
    w.type("mach")
    expect(app, lines, ["Machine Learning", "Create page: mach", "Keep as a search tab: mach"], "a name that begins so stands first")
    w.press("Escape")
    w.press("ctrl+k")
    w.type("ml")
    w.press("Return")  # before any answer can have come
    expect(app, lambda: tabs(w)[0], "*Machine Learning", "the page the name leads to, and no second one")
    app.wait(lambda: "nets" in rows(w), "its text")
    assert not (app.graph / "pages/ml.md").exists()


def test_a_reference_leads_to_its_block_and_looks_broken_without_one(apps):
    far = "".join(f"- line {i:03}\n" for i in range(120))
    here, gone = "6530a1b2-0000-4000-8000-000000000001", "6530a1b2-0000-4000-8000-000000000002"
    app = begin(apps, f"- two references\n- see (({here}))\n- lost (({gone}))\n", **{"pages/Far.md": far + f"- the goal\n  id:: {here}\n" + far})
    w = app.main
    shown = lambda: w.js("[...document.querySelectorAll('.slot.reference')].map(e => [e.innerText, getComputedStyle(e).borderBottomStyle])")
    expect(app, shown, [["the goal", "solid"], ["this block is gone", "dashed"]], "the one nobody has looks broken")
    w.click(".slot.reference")
    app.wait(lambda: "the goal" in rows(w), "at the block")
    w.type("! ")
    app.wait(lambda: "- ! the goal" in app.read("pages/Far.md"), "the cursor is in it")
    w.press("alt+Left")
    app.wait(lambda: "lost" in " ".join(rows(w)), "back")
    w.click(".slot.reference.gone")
    app.wait(lambda: any("No block" in line for line in notices(w)), "he is told")


def test_a_notice_that_asks_nothing_goes_by_itself(apps):
    app = begin(apps, "- one\n- two\n")
    w = app.main
    told = lambda: w.js("document.querySelector('.notices').innerText")
    in_text(w, "one", at=(1, 0.5))
    w.press("ctrl+z")
    app.wait(lambda: "nothing more to undo" in told(), "it is said")
    w.press("End")
    app.wait(lambda: told().strip() == "", "the next key takes it away", 2)
    w.press("ctrl+z")
    app.wait(lambda: "nothing more to undo" in told(), "said again")
    app.wait(lambda: told().strip() == "", "and it goes after a moment")
    w.press("ctrl+shift+z")
    app.wait(lambda: "nothing to redo" in told(), "what he asked for")


def test_a_page_under_another_name_opens_no_second_time(apps):
    app = begin(apps, "- [[JN]] and [[2020-01-02]]\n", **{"pages/Jan Novak.md": "alias:: JN\n\n- the man\n", "journals/2020_01_02.md": "- that day\n"})
    w = app.main
    links = {"JN": "Jan Novak", "2020-01-02": "Jan 2nd, 2020"}
    for link, title in links.items():
        w.click(".mark.PageLink", text=link, mods=("ctrl",))
        app.wait(lambda: len(tabs(w)) == 2 + list(links).index(link), f"{title} stands behind")
        w.click(".tab", text=link)
        app.wait(lambda: "*" + title in tabs(w), "a tab has the page's own name once it was seen")
        w.click(".tab", text="Journals")
        app.wait(lambda: "*Journals" in tabs(w), "the journals again")
    all_tabs = [t.replace("*", "") for t in tabs(w)]
    for link, title in links.items():
        w.click(".mark.PageLink", text=link)
        expect(app, lambda: tabs(w), [("*" if t == title else "") + t for t in all_tabs], f"{link} is the tab of {title}")
        w.click(".tab", text="Journals")
        app.wait(lambda: "*Journals" in tabs(w), "the journals again")
    parked = "[...document.querySelectorAll('.parked-name')].map(e => e.textContent)"
    for _ in range(2):
        w.click(".mark.PageLink", text="JN", mods=("shift",))
        expect(app, lambda: w.js(parked), ["Jan Novak"], "once at the side")
        w.settle()
