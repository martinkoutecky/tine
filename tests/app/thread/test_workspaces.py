"""Arrangements with names (row 68; chapter 10, "Workspaces")."""
import os, pathlib, random, time

import pytest

from test_frame import at_top, comes_to, stands
from test_graphs import make_graph, open_switcher, open_via_dialog
from test_pdf import make_pdf, wait_pdf, wait_pdf_page, wait_pdf_text
from test_splits import boxes, opens
from tinekit import *

pytestmark = pytest.mark.needs("window")

LONG = "".join(f"- line {n:03}\n" for n in range(200))
FILES = {JOURNAL: "- today\n", "pages/Draft.md": "- draft one\n- draft two\n", "pages/Notes.md": LONG, "pages/Bills.md": "- rent\n- water\n", "pages/Old.md": "- old\n"}


def line(w):
    return w.js("document.querySelector('.workspace-switch')?.innerText.trim().split('\\n').at(-1) ?? null")


def keep(w, name):
    if folder := os.environ.get("PICTURES"):
        w.settle()
        time.sleep(0.4)
        w.app.picture(pathlib.Path(folder, f"{name}.png"))


def tabs_of(w):
    """by splits, the one in front with a star"""
    return w.js("""[...document.querySelectorAll('.split')].map((s) => [...s.querySelectorAll('.tabs .tab')].map((t) => (t.classList.contains('front') ? '*' : '') + t.innerText.trim()))""")


def recent(w):
    return w.js("""(() => { const s = [...document.querySelectorAll('.side.left section')].find((s) => s.innerText.trim().startsWith('Recent')); return s ? [...s.querySelectorAll('.place')].map((p) => p.innerText.trim()) : []; })()""")


def listed(w):
    return w.js("[...document.querySelectorAll('.picker [role=option]')].map((o) => o.innerText.replace(/\\s+/g, ' ').trim())")


def offers(w, name):
    return any(one.startswith(name) for one in listed(w)[:1])


def asks(app, w, which, name):
    w.press("ctrl+alt+w")
    app.wait(lambda: listed(w), "the list of workspaces")
    w.click(".picker [role=option]", text=which)
    app.wait(lambda: w.js("document.activeElement?.name === 'workspace'"), "the field for the name")
    w.press("ctrl+a")
    w.type(name)
    w.press("Return")


def name_it(app, w, name):
    asks(app, w, "Name what is open", name)
    expect(app, lambda: line(w), name, "it has the name")


def begin(app, w, name):
    asks(app, w, "New workspace", name)
    expect(app, lambda: line(w), name, "the new one is there")


def go(app, w, name=None):
    """without a name: an Enter at once, to the one before"""
    w.press("ctrl+alt+w")
    app.wait(lambda: listed(w), "the list of workspaces")
    if name:
        w.type(name)
        app.wait(lambda: offers(w, name), "it is found")
    w.press("Return")


def in_graph(app):
    """all but the graph's mark, and the files that a page is written to before it takes its place"""
    return sorted(str(p.relative_to(app.graph)) for p in app.graph.rglob("*") if not {".tine-tmp", "tine-graph-id"} & set(p.parts))


def writing(apps, **how):
    app = start(apps, FILES, **how)
    w = app.main
    opens(app, w, "Draft")
    opens(app, w, "Notes")
    name_it(app, w, "Writing")
    return app, w


def test_two_arrangements_and_back_by_key(apps):
    app, w = writing(apps)
    w.press("ctrl+backslash")
    expect(app, lambda: len(boxes(w)), 2, "two splits")
    w.press("ctrl+t")
    opens(app, w, "Draft")
    end_of(w, "draft one")
    had = tabs_of(w)
    pages = recent(w)
    assert pages[:2] == ["Draft", "Notes"]
    before = in_graph(app)
    w.type(" more")  # and at once away
    begin(app, w, "Admin")
    has(app, ["draft one more", "draft two"], "pages/Draft.md")
    assert len(boxes(w)) == 1 and recent(w) == []
    opens(app, w, "Bills")
    end_of(w, "water")
    keep(w, "admin")
    go(app, w)
    expect(app, lambda: line(w), "Writing", "back")
    expect(app, lambda: tabs_of(w), had, "all tabs")
    expect(app, lambda: recent(w), pages, "its own recent pages")
    app.wait(lambda: "draft one more" in rows(w), "the page")
    w.type("!")  # the cursor is where it was
    has(app, ["draft one more!", "draft two"], "pages/Draft.md")
    keep(w, "writing")
    go(app, w)
    expect(app, lambda: line(w), "Admin", "the other one")
    expect(app, lambda: recent(w), ["Bills"], "only where he was there")
    app.wait(lambda: rows(w) == ["rent", "water"], "its page")
    w.type(" bill")
    has(app, ["rent", "water bill"], "pages/Bills.md")
    assert in_graph(app) == before, "nothing of it in the graph"
    assert app.main.js("document.querySelectorAll('.notice').length") == 0


def test_the_first_one_is_kept_and_an_empty_one_is_not(apps):
    app = start(apps, FILES)
    w = app.main
    assert line(w) == "Default"
    begin(app, w, "Admin")
    w.press("ctrl+alt+w")
    app.wait(lambda: listed(w), "the list")
    assert not any(one.startswith("Default") for one in listed(w)), listed(w)
    w.press("Escape")
    opens(app, w, "Bills")
    w2 = second_window(app, like=False)
    opens(app, w2, "Draft"), opens(app, w2, "Notes")
    begin(app, w2, "Third")
    go(app, w2, "Default")
    expect(app, lambda: line(w2), "Default", "kept under this name")
    app.wait(lambda: w2.js("document.title").startswith("Notes"), "its page")


def test_way_back_and_place_hold(apps):
    app, w = writing(apps)
    w.js("void (document.querySelector('.cm-scroller').scrollTop = 1500)")
    w.settle()
    top = w.js("document.querySelector('.cm-scroller').scrollTop")
    time.sleep(0.5)
    begin(app, w, "Admin")
    go(app, w)
    app.wait(lambda: abs(w.js("document.querySelector('.cm-scroller').scrollTop") - top) < 3, "the place")
    w.press("alt+Left")
    app.wait(lambda: rows(w)[:1] == ["draft one"], "the way back")


def test_renamed_and_deleted_while_it_sleeps(apps):
    app, w = writing(apps)
    opens(app, w, "Old")
    opens(app, w, "Notes")
    begin(app, w, "Admin")
    opens(app, w, "Draft")
    w.click(".side.left", text="Draft", button=3)
    w.click("[role=menu]", text="Rename page…")
    app.wait(lambda: "Rename Draft" in (w.text("[role=dialog]") or ""), "it asks")
    w.type("Sketch/Draft")
    w.press("Return")
    app.wait(lambda: any("Sketch" in str(p) for p in app.graph.rglob("*.md")), "renamed")
    (app.graph / "pages/Old.md").unlink()
    time.sleep(2)
    go(app, w)
    expect(app, lambda: line(w), "Writing", "back")
    expect(app, lambda: recent(w), ["Notes", "Sketch/Draft"], "one renamed, one gone")
    for title in ("Old", "Notes", "Sketch/Draft"):  # a page that is gone stays in the way back, and is empty
        w.press("alt+Left")
        app.wait(lambda: w.js("document.querySelector('.tab.front').innerText.trim()") == title, title)
    app.wait(lambda: rows(w)[:1] == ["draft one"], "the way back leads to the page under its new name")


def test_one_in_another_window_comes_forward(apps):
    app, w = writing(apps)
    w2 = second_window(app, like=False)
    opens(app, w2, "Bills")
    go(app, w2, "Writing")
    app.wait(lambda: w.js("document.hasFocus()"), "the window that has it is in front")
    assert line(w) == "Writing" and line(w2) == "Default" and rows(w2) == ["rent", "water"]
    w.close()
    app.wait(lambda: len(app.windows()) == 1, "closed")
    go(app, w2, "Writing")
    expect(app, lambda: line(w2), "Writing", "what was closed had a name, and is there")
    expect(app, lambda: [len(s) for s in tabs_of(w2)], [1], "as it was")
    app.wait(lambda: "line 001" in rows(w2), "its page")


def test_after_a_kill_each_name_is_there(apps):
    graph, home = apps.graph(FILES), apps.home()
    app = boot(apps, graph, home=home)
    w = app.main
    opens(app, w, "Draft"), opens(app, w, "Notes")
    name_it(app, w, "Writing")
    begin(app, w, "Admin")
    opens(app, w, "Bills")
    time.sleep(1.2)
    begin(app, w, "Third")
    app.kill()
    app = boot(apps, graph, home=home)
    w = app.main
    expect(app, lambda: line(w) in ("Third", "Admin") or [line(w), {p.name: p.read_text() for p in pathlib.Path(home.folder).rglob("*.remembered")}], True, "with the last, or the one before")
    for name, title in (("Writing", "Notes"), ("Admin", "Bills"), ("Third", "Journals")):
        if line(w) != name:
            go(app, w, name)
        expect(app, lambda: line(w), name, "it is there")
        app.wait(lambda: w.js("document.title").startswith(title), f"{title} in {name}")


def test_rename_delete_and_hide(apps):
    app, w = writing(apps)
    begin(app, w, "Admin")
    asks(app, w, "Rename this", "writing ")
    app.wait(lambda: "already" in w.text(".layer"), "that name is taken")
    w.press("ctrl+a")
    w.type("Office")
    w.press("Return")
    expect(app, lambda: line(w), "Office", "renamed")
    w.press("ctrl+alt+w")
    app.wait(lambda: listed(w), "the list")
    keep(w, "list")
    w.click(".picker [role=option] .icon[data-of=more]")
    w.click("[role=menu]", text="Delete")
    app.wait(lambda: "way back" in w.text(".layer"), "it is asked")
    keep(w, "delete")
    w.press("Tab"), w.press("Return")
    w.press("ctrl+alt+w")
    app.wait(lambda: listed(w), "the list")
    assert not any("Writing" in one for one in listed(w)), listed(w)
    w.press("Escape")
    w.press("ctrl+comma")
    app.wait(lambda: w.js("!!document.querySelector('#setting-workspaces')"), "the settings")
    w.js("document.querySelector('#setting-workspaces').scrollIntoView({ block: 'center' })")  # as one turns the wheel: where the letters are larger it stands below the edge
    w.click(".setting:has(#setting-workspaces) button.switch")
    w.press("Escape")
    expect(app, lambda: line(w), None, "nothing is seen of them")


def test_keys_that_wait_for_a_page_go_there(apps):
    app, w = writing(apps, answer_ms=300)
    opens(app, w, "Draft")
    end_of(w, "draft two")
    begin(app, w, "Admin")
    go(app, w)
    expect(app, lambda: line(w), "Writing", "back")
    w.type("abc")  # its page may still be on its way
    go(app, w)
    expect(app, lambda: line(w), "Admin", "the other one")
    has(app, ["draft one", "draft twoabc"], "pages/Draft.md")
    has(app, ["today"])


def side_bar(w):
    return w.js("[...document.querySelectorAll('.side.right .parked')].map((p) => p.innerText.trim().split('\\n')[0])")


def test_it_wakes_beside_all_that_can_stand_in_a_window(apps):
    """several days, an Org page, an embed, a block of its own, a pinned tab, a PDF, the right side bar, a narrow split"""
    files = {**FILES, "journals/2026_01_02.md": "- a day before\n", "pages/Org.org": "* TODO an item\n* other\n", "pages/Head.md": "title:: Head\ntype:: x\n\n- below {{embed [[Draft]]}}\n- see [[Draft]]\n",
             JOURNAL: "- today ![Sample.pdf](../assets/Sample.pdf)\n- more\n"}
    graph = apps.graph(files)
    (graph / "assets").mkdir()
    (graph / "assets/Sample.pdf").write_bytes(make_pdf(["Chapter One", "Chapter Two", "Chapter Three"]))
    app = boot(apps, graph)
    w = app.main
    app.wait(lambda: rows(w), "today")
    opens(app, w, "Org")
    w.press("ctrl+t")
    opens(app, w, "Draft")
    w.click(".tab.front [role=tab]", count=2)  # pinned
    app.wait(lambda: w.js("!!document.querySelector('.tab .pin')"), "pinned")
    w.press("ctrl+backslash")
    expect(app, lambda: len(boxes(w)), 2, "two")
    opens(app, w, "Head")
    w.press("ctrl+k")
    w.type("Bills")
    w.press("shift+Return")
    app.wait(lambda: len(side_bar(w)) == 1, "in the right side bar")
    time.sleep(0.5)
    look = lambda: (tabs_of(w), boxes(w), side_bar(w), w.js("document.querySelectorAll('.tab .pin').length"), recent(w))
    had = look()
    keep(w, "full")
    name_it(app, w, "Writing")
    begin(app, w, "Admin")
    expect(app, lambda: (len(boxes(w)), side_bar(w)), (1, []), "nothing of it")
    keep(w, "empty")
    go(app, w)
    expect(app, look, had, "all as it was")
    w.js("document.documentElement.dataset.look = 'Dark'")
    w.press("ctrl+alt+w")
    app.wait(lambda: listed(w), "the list")
    keep(w, "dark")
    w.press("Escape")
    go(app, w)
    expect(app, lambda: line(w), "Admin", "there")
    in_text(w, "Sample.pdf")
    page = wait_pdf(app, 1)[0]
    wait_pdf_text(app, page, "Chapter One")
    page.evaluate("(() => { const i = document.querySelector('.pdf-page-input'); i.value = '3'; i.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); })()")
    wait_pdf_page(app, page, 3)
    time.sleep(1)
    go(app, w)
    expect(app, look, had, "as it was")
    go(app, w)
    expect(app, lambda: line(w), "Admin", "there")
    page = wait_pdf(app, 1)[0]
    wait_pdf_text(app, page, "Chapter")
    wait_pdf_page(app, page, 3)
    assert w.js("document.querySelectorAll('.notice').length") == 0
    app.close()


def test_many_leave_what_is_done_with_them_in_sight_and_an_unread_file_is_told(apps):
    graph, home = apps.graph(FILES), apps.home()
    app = boot(apps, graph, home=home)
    w = app.main
    for n in range(16):
        begin(app, w, f"Number {n}")
    for keys in ((), ("Down",) * 9, ("End",)):
        w.press("ctrl+alt+w")
        app.wait(lambda: len(listed(w)) == 18, "all")
        w.press(*keys) if keys else None
        w.settle()
        seen = w.js("""(() => { const list = document.querySelector('.picker .list'), at = list.getBoundingClientRect();
          return [...list.querySelectorAll('[role=option]')].filter((o) => o.querySelector('.stays') || o.ariaSelected === 'true').map((o) => { const b = o.getBoundingClientRect();
            return o.contains(document.elementFromPoint(b.left + 20, b.top + b.height / 2)) && b.top >= at.top && b.bottom <= at.bottom + 1; }); })()""")
        assert all(seen) and len(seen) >= 2, (keys, seen)
        keep(w, f"many-{len(keys)}")
        w.press("Escape")
    time.sleep(1)
    assert app.close() == 0
    file, = pathlib.Path(home.folder).rglob("workspaces.remembered")
    file.write_text(file.read_text()[:-40])
    bad = file.read_text()
    app = boot(apps, graph, home=home)
    app.wait(lambda: "can't be read" in app.main.js("document.body.innerText"), "it is told")
    keep(app.main, "unread")
    assert bad in [p.read_text() for p in file.parent.glob("workspaces-unread*")]


def test_each_graph_has_its_own(apps, tmp_path):
    alpha = make_graph(tmp_path, "Alpha", {JOURNAL: "- alpha day\n", "pages/A.md": "- in a\n"})
    beta = make_graph(tmp_path, "Beta", {JOURNAL: "- beta day\n"})
    app = boot(apps, alpha)
    w = app.main
    app.wait(lambda: "alpha day" in rows(w), "alpha")
    opens(app, w, "A")
    app.wait(lambda: rows(w) == ["in a"], "its page")
    name_it(app, w, "Writing")
    begin(app, w, "Admin")
    was = w
    w = app.new_window(lambda: open_via_dialog(app, was, beta))
    app.wait(lambda: len(app.windows()) == 1 and "beta day" in rows(w), "beta")
    expect(app, lambda: line(w), "Default", "nothing of the other graph")
    begin(app, w, "Third")
    other = w
    open_switcher(app, other)
    w = app.new_window(lambda: other.click(".picker [role=option]", text="Alpha"))
    app.wait(lambda: len(app.windows()) == 1 and "alpha day" in rows(w), "alpha again")
    expect(app, lambda: line(w), "Admin", "as it was left")
    go(app, w)
    expect(app, lambda: line(w), "Writing", "the one before")
    app.wait(lambda: rows(w) == ["in a"], "its page")


def test_days_and_place_in_a_narrow_window_with_a_setting_changed_meanwhile(apps):
    days = {f"journals/2026_12_{day:02}.md": "".join(f"- day {day} line {n}\n" for n in range(12)) for day in range(10, 31)}
    app = start(apps, {**FILES, **days})
    w = app.main
    name_it(app, w, "Writing")
    w.wheel(40, ".split .column")
    stands(app, w)
    place = at_top(w)
    assert place[0].startswith("day "), place
    begin(app, w, "Admin")
    app.screen.place(w.xid, 40, 40, 500, 530)
    app.wait(lambda: w.js("innerWidth === 500"), "narrow")
    w.press("ctrl+alt+w")
    app.wait(lambda: listed(w), "the list")
    keep(w, "narrow")
    w.press("Escape")
    w.js("document.documentElement.dataset.look = 'Dark'")
    w.press("ctrl+comma")
    app.wait(lambda: w.js("!!document.querySelector('.setting')"), "the settings")
    w.press("Escape")
    app.screen.place(w.xid, 40, 50, 1200, 800)
    app.wait(lambda: w.js("innerWidth") > 1000, "wide again")
    go(app, w)
    expect(app, lambda: line(w), "Writing", "back")
    comes_to(app, w, place)


@pytest.mark.parametrize("seed", range(*map(int, os.environ.get("SEEDS", "0:2").split(":"))))
def test_to_and_fro_by_chance(apps, seed):
    """each is as it was left, whatever was done; no letter is lost, answers come late"""
    by = random.Random(seed)
    app, w = writing(apps, answer_ms=by.choice([0, 200]))
    for name in ("Admin", "Third"):
        begin(app, w, name)
    left, now, typed, did = {}, "Third", [], []
    for step in range(int(os.environ.get("STEPS", 30))):
        act = by.choice(["open", "tab", "split", "close", "back", "type", "type", "go", "go", "go"])
        did.append(act)
        if act == "open":
            did[-1] = by.choice(["Draft", "Notes", "Bills"])
            opens(app, w, did[-1])
            app.wait(lambda: f"*{did[-1]}" in sum(tabs_of(w), []), f"it is opened: {did}")
        elif act == "tab":
            w.press("ctrl+t")
        elif act == "split" and len(boxes(w)) < 3:
            w.press("ctrl+backslash")
        elif act == "close" and sum(map(len, tabs_of(w))) > 1:
            w.press("ctrl+w")
        elif act == "back":
            w.press("alt+Left")
        elif act == "type":
            w.settle()
            app.wait(lambda: w.js("!!document.activeElement?.closest('.cm-content')"), f"a page has the keys: {did}")
            row = lambda: w.js("""(() => { const here = document.activeElement.closest('.split'), at = here?.querySelector('.cm-scroller').getBoundingClientRect();
              // letters typed before the page has come go there or are offered in a notice (S120)
              if (!here?.querySelector('.cm-content').innerText.includes({ Bills: 'rent', Draft: 'draft one', Notes: 'line ', Journals: 'today' }[here.querySelector('.tab.front').innerText.trim()])) return -1;
              return [...document.querySelectorAll('.split .cm-line')].findIndex((l) => { const b = l.getBoundingClientRect(); return here?.contains(l) && b.top > at.top && b.bottom < at.bottom && b.height > 9; }); })()""")
            app.wait(lambda: row() >= 0, f"the page is there: {did}")
            w.click(".split .cm-line", nth=row(), at=(0.9, 0.5))
            w.press("End")
            typed.append(f"q{seed}w{step}x")
            did[-1] += f" {typed[-1]} in {w.js('document.title')}"
            w.press("Return")  # a row of its own: a long one is broken somewhere in a narrow split, and End goes only as far
            w.type(typed[-1])
            app.wait(lambda: any(typed[-1] in one for one in w.js("[...document.querySelectorAll('.cm-line')].map((l) => l.innerText)")), f"it is seen: {did}")
        elif act == "go":
            if by.random() < 0.7:
                w.settle()
            to = by.choice([name for name in ("Writing", "Admin", "Third") if name != now])
            w.press("ctrl+alt+w")
            app.wait(lambda: listed(w), "the list of workspaces")
            left[now] = tabs_of(w)
            did[-1] = f"{left[now]}, go to {to}"
            w.type(to)
            app.wait(lambda: offers(w, to), "it is found")
            w.press("Return")
            expect(app, lambda: line(w), to, f"{did}")
            now = to
            if now in left:
                expect(app, lambda: tabs_of(w), left[now], f"{did}")
    w.press("Escape")
    words = lambda: "".join(p.read_text() for p in app.graph.rglob("*.md"))
    expect(app, lambda: [[one for one in typed if words().count(one) != 1], [l for l in words().split("\n") if "q" in l]][: 1 + any(words().count(one) != 1 for one in typed)], [[]], f"every letter once: {did}")
    assert w.js("document.querySelectorAll('.notice').length") == 0
