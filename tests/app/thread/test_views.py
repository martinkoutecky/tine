"""Views: what a tab, a split or the side bar shows that is no page (chapter 07; design/22, O5). They come back as they were left,
and one that this Tine doesn't know is kept. What a view is about is shown by one of an unknown name: it says what that is called."""
import json

from test_all_pages import MARKED, by_name, listed
from test_frame import tabs
from tinekit import *

FILES = {
    JOURNAL: "- [[Page 10]] [[Shed/Tools]] [[Page 10]]\n- two [[Page 10]]\n",
    "pages/Page 2.md": "- two [[Page 10]]\n",
    "pages/Page 10.md": "- ten\n",
    "pages/Shed___Tools.md": "- saw\n",
    "pages/apple.md": "- a\n",
    **{f"pages/many {n:03}.md": "- x\n" for n in range(120)},
}
FEW = {JOURNAL: "- [[Garden]]\n", "pages/Garden.md": "- roses\n- beans\n\t- by the wall\n- peas\n"}
TOP = """(where => { const e = document.querySelector(where + ' .all-pages > .rows'); if (!e) return null; const t = e.getBoundingClientRect().top;
    const r = [...e.children].find(r => r.getBoundingClientRect().bottom > t + 1); return r ? [r.querySelector('.place').textContent, Math.round(r.getBoundingClientRect().top - t)] : null })"""
CHOSEN = "[...document.querySelectorAll('.all-pages [role=radio][aria-checked=true], .all-pages [aria-pressed=true]')].map(b => b.textContent)"


def remembered(home):
    [path] = pathlib.Path(home.folder).rglob("windows.remembered")
    return path


def arrangement(home):
    return json.loads(remembered(home).read_text())["windows"][0]["arrangement"]


def visit(show, kept=None):
    return {"show": show, "place": None, "kept": kept}


def tab(*visits):
    return {"pinned": False, "level": 0, "folded": False, "visits": list(visits), "at": len(visits) - 1}


def of(name, about=None):
    return {"View": {"name": name, "about": about}}


def left_as(apps, files, change):
    """a graph whose window was left as `change` makes it from an arrangement the program has written itself"""
    graph, home = apps.graph(files), apps.home()
    app = boot(apps, graph, home)
    app.wait(lambda: rows(app.main), "today")
    app.main.press("ctrl+t")
    app.wait(lambda: list(pathlib.Path(home.folder).rglob("windows.remembered")), "the arrangement is written")
    app.settle()
    time.sleep(1)
    assert app.close() == 0
    file = json.loads(remembered(home).read_text())
    change(file["windows"][0]["arrangement"])
    remembered(home).write_text(json.dumps(file))
    return graph, home


def again(apps, app, graph, home):
    """closed and started anew"""
    app.settle()
    time.sleep(1)
    assert app.close() == 0
    return boot(apps, graph, home)


def text(w, where=".split"):
    return w.js(f"document.querySelector('{where}')?.innerText ?? ''")


def scrolled(app, w, where=".split"):
    w.wheel(15, f"{where} .all-pages > .rows")
    last = [None]

    def same():
        before, last[0] = last[0], w.js(f"{TOP}('{where}')")
        time.sleep(0.2)
        return before == last[0] and last[0][0].startswith("many")

    app.wait(same, "the wheel has come to its end")
    return last[0]


def comes_back(app, w, top, where=".split"):
    app.wait(lambda: (now := w.js(f"{TOP}('{where}')")) and now[0] == top[0] and abs(now[1] - top[1]) <= 2, f"{top} at the top again")


def test_the_list_of_all_pages_comes_back_as_it_was_left(apps):
    graph, home = apps.graph(FILES), apps.home()
    app = boot(apps, graph, home)
    w = app.main
    w.click(".side .place", text="All pages")
    app.wait(lambda: len(listed(app)) > 100, "the list")
    w.click(".all-pages [role=radio]", text="Backlinks")
    app.wait(lambda: listed(app)[0] == "Page 10", "sorted")
    top = scrolled(app, w)
    assert top[0] not in listed(app)[:8]
    w.press("ctrl+k")
    w.type("apple")
    w.press("Return")
    app.wait(lambda: tabs(w) == ["*apple"], "a page")
    w.press("alt+Left")
    comes_back(app, w, top)
    assert w.js(CHOSEN) == ["Backlinks"]
    # a second one, in a tab of its own: it begins afresh, and neither disturbs the other
    w.click(".side .place", text="All pages", button=2)
    app.wait(lambda: tabs(w) == ["*All pages", "All pages"], "two")
    w.press("ctrl+Page_Down")
    app.wait(lambda: w.js(CHOSEN) == ["Updated"], "the other begins afresh")
    by_name(w)
    app.wait(lambda: listed(app)[0] == "apple", "by name")
    w.click(".all-pages header input")
    w.type("page")
    app.wait(lambda: listed(app) == ["Page 2", "Page 10"], "filtered")
    w.press("Up")
    expect(app, lambda: w.js(MARKED), "Page 2", "a line of his own")
    w.press("ctrl+Page_Up")
    comes_back(app, w, top)
    assert w.js(CHOSEN) == ["Backlinks"]
    w.press("ctrl+Page_Down")
    expect(app, lambda: (listed(app), w.js(MARKED)), (["Page 2", "Page 10"], "Page 2"), "filtered as it was")
    assert w.js("document.activeElement.value") == "page", "one types on in it"
    app = again(apps, app, graph, home)
    w = app.main
    expect(app, lambda: (listed(app), w.js(MARKED)), (["Page 2", "Page 10"], "Page 2"), "after a restart too")
    w.press("ctrl+Page_Up")
    comes_back(app, w, top)
    assert w.js(CHOSEN) == ["Backlinks"]


def test_a_list_in_the_side_bar_is_one_of_its_own(apps):
    graph, home = apps.graph(FILES), apps.home()
    app = boot(apps, graph, home)
    w = app.main
    w.click(".side .place", text="All pages", mods=("shift",))
    app.wait(lambda: len(listed(app)) > 100, "in the side bar")
    by_name(w, ".parked .all-pages")
    w.click(".parked .all-pages header button", text="As a tree")
    w.click(".parked .all-pages header button", text="Collapse all")
    app.wait(lambda: "Tools" not in listed(app) and "Shed" in listed(app), "folded")
    top = scrolled(app, w, ".parked")
    w.click(".side .place", text="All pages")
    app.wait(lambda: w.js("document.querySelectorAll('.all-pages').length") == 2, "and in the split")
    assert w.js("document.querySelector('.split .all-pages [aria-pressed=true]')") is None
    w.click(".parked-name")
    app.wait(lambda: w.js("document.querySelectorAll('.all-pages').length") == 1, "the one in the side bar is folded")
    w.click(".parked-name")
    comes_back(app, w, top, ".parked")
    app = again(apps, app, graph, home)
    comes_back(app, app.main, top, ".parked")
    assert app.main.js(CHOSEN) == ["Updated", "As a tree", "Page"]


def test_what_an_earlier_tine_has_left_opens_as_it_was(apps):
    def before(all):
        old = {"show": "AllPages", "place": None}
        all["splits"] = [{"tabs": [tab(old), tab(old, {"show": {"Page": "Garden"}, "place": None})], "front": 0}]
        all["parked"] = [{"show": "AllPages", "folded": False}]
        all["right"]["open"] = True

    graph, home = left_as(apps, FEW, before)
    app = boot(apps, graph, home)
    w = app.main
    expect(app, lambda: tabs(w), ["*All pages", "Garden"], "the tabs")
    app.wait(lambda: w.js("document.querySelectorAll('.split .all-pages .entry, .parked .all-pages .entry').length") == 2, "both lists")
    w.press("ctrl+2")
    app.wait(lambda: "roses" in own_rows(w), "the page")
    w.press("alt+Left")
    expect(app, lambda: tabs(w), ["All pages", "*All pages"], "in its past")


KEPT = "page=7&zoom=1.5 \"“"


def test_a_view_of_an_unknown_name_is_kept(apps):
    file = of("reader/pdf", {"File": {"at": "assets/a.pdf", "part": [1, 2.5, None]}})

    def later(all):
        all["splits"] = [{"tabs": [tab(visit(file, KEPT)), tab(visit(of("map"), "x"), visit("Journal"))], "front": 0}]
        all["parked"] = [{"show": of("map", {"Page": "Garden"}), "folded": False, "kept": KEPT}]
        all["right"]["open"] = True

    graph, home = left_as(apps, FEW, later)
    first = None
    for _ in range(2):
        app = boot(apps, graph, home)
        w = app.main
        expect(app, lambda: tabs(w), ["*reader/pdf", "Journals"], "the tabs")
        app.wait(lambda: "cannot show “reader/pdf”" in text(w) and "“map: Garden”" in text(w, ".parked"), "it says so")
        w.press("ctrl+2")
        w.press("ctrl+1")
        app.settle()
        time.sleep(1)
        assert app.close() == 0
        now = arrangement(home)
        [shown], [past, _] = now["splits"][0]["tabs"][0]["visits"], now["splits"][0]["tabs"][1]["visits"]
        assert (past["show"], past["kept"]) == (of("map"), "x")
        assert (now["parked"][0]["show"], now["parked"][0]["kept"]) == (of("map", {"Page": "Garden"}), KEPT)
        assert (shown["show"]["View"]["name"], shown["kept"]) == ("reader/pdf", KEPT)
        assert json.loads(shown["show"]["View"]["about"]["Later"]) == file["View"]["about"], "for one that knows what it is"
        assert first in (None, shown), "the same as after the first start"
        first = shown


def test_a_view_is_about_the_page_and_the_block_under_whatever_name(apps):
    """a rename reaches it; a block is found after a restart, with other words before it and in it; and one that is gone is said to be"""
    def known(all):
        found = all["splits"][0]["tabs"][0]["visits"][-1]["show"]["Block"]
        all["splits"] = [{"tabs": [tab(visit(of("map", {"Page": "Garden"}))), tab(visit(of("map", {"Block": found}))), tab(visit({"Page": "Garden"}))], "front": 1}]

    graph, home = apps.graph(FEW), apps.home()
    app = boot(apps, graph, home)
    w = app.main
    w.click(".mark.PageLink", text="Garden")
    app.wait(lambda: "beans" in own_rows(w), "the page")
    in_text(w, "beans")
    w.press("ctrl+period")
    app.wait(lambda: tabs(w) == ["*beans"], "the block alone")
    app = again(apps, app, graph, home)
    app.wait(lambda: tabs(app.main) == ["*beans"], "it is there again")
    assert app.close() == 0
    file = json.loads(remembered(home).read_text())
    known(file["windows"][0]["arrangement"])
    remembered(home).write_text(json.dumps(file))

    app = boot(apps, graph, home)
    w = app.main
    expect(app, lambda: tabs(w), ["map: Garden", "*map: beans", "Garden"], "by what they are about")
    app.wait(lambda: "cannot show “map: beans”" in text(w), "it is found")
    w.press("ctrl+3")
    app.wait(lambda: "beans" in own_rows(w), "the page")
    w.click(".tab:nth-child(2)", button=3)
    w.click("[role=menuitem]", text="Open in other split")
    app.wait(lambda: tabs(w, 1) == ["*map: beans"], "beside the page")
    in_text(w, "beans", at=(1, 0.5))
    w.press("End")
    w.type(" and more")
    expect(app, lambda: tabs(w, 1), ["*map: beans and more"], "as it reads now")
    end_of(w, "roses")
    w.press("Return")
    w.type("thorns")
    w.press("ctrl+shift+p")
    w.type("rename page")
    w.press("Return")
    app.wait(lambda: w.js("!!document.querySelector('[role=dialog] input')"), "it asks")
    w.press("ctrl+a")
    w.type("Yard")
    w.press("Return")
    expect(app, lambda: tabs(w)[0], "map: Yard", "the new name")
    app.wait(lambda: (graph / "pages/Yard.md").exists(), "renamed")
    app = again(apps, app, graph, home)
    w = app.main
    expect(app, lambda: tabs(w, 1), ["*map: beans and more"], "after a restart")
    app.wait(lambda: "cannot show “map: beans and more”" in text(w, ".split:last-of-type"), "found among others")
    in_text(w, "beans and more")
    w.press("Escape", "Delete")
    app.wait(lambda: "This block is gone." in text(w, ".split:last-of-type"), "deleted")
    w.press("ctrl+z")
    app.wait(lambda: "cannot show" in text(w, ".split:last-of-type"), "it is back")
    w.press("ctrl+shift+z")
    app.wait(lambda: "This block is gone." in text(w, ".split:last-of-type"), "deleted again")
    app = again(apps, app, graph, home)
    app.wait(lambda: "This block is gone." in text(app.main, ".split:last-of-type"), "gone after a restart too")


def test_a_closed_split_gives_its_views_to_the_other(apps):
    """but for those that are there already, and were left alike"""
    def two(all):
        one = lambda kept: tab(visit(of("map"), kept))
        all["splits"] = [{"tabs": [one("a"), one("b")], "front": 0}, {"tabs": [one("c"), one("b"), tab(visit("Journal"))], "front": 0}]

    graph, home = left_as(apps, FEW, two)
    app = boot(apps, graph, home)
    w = app.main
    expect(app, lambda: (tabs(w), tabs(w, 1)), (["*map", "map"], ["*map", "map", "Journals"]), "two splits")
    w.click(".split:last-of-type .tab", button=3)
    w.click("[role=menuitem]", text="Close split")
    expect(app, lambda: (tabs(w), tabs(w, 1)), (["*map", "map", "map", "Journals"], []), "one")
    app.settle()
    time.sleep(1)
    assert app.close() == 0
    assert [t["visits"][0]["kept"] for t in arrangement(home)["splits"][0]["tabs"]] == ["a", "b", "c", None]


def test_a_key_in_the_moment_of_going_to_a_view_holds_nothing_up(apps):
    """a view has no pages that could still come: the key waited for them, and the window could not close"""
    app = boot(apps, apps.graph(FEW))
    w = app.main
    w.press("ctrl+t")
    w.click(".side.left", text="All pages")
    expect(app, lambda: tabs(w), ["Journals", "*All pages"], "a view in the second tab")
    w.press("ctrl+1")
    app.wait(lambda: rows(w), "the journal")
    w.js("""(() => { const all = [...document.querySelectorAll('[role=tab]')]; const text = document.querySelector('.cm-content'); all[1].click();
        text.dispatchEvent(new KeyboardEvent('keydown', { key: 'F9', code: 'F9', bubbles: true, cancelable: true })); })()""")
    expect(app, lambda: tabs(w), ["Journals", "*All pages"], "the view again")
    assert app.close() == 0
