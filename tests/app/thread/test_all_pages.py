"""The list of all pages in the real window (07, S097): what is in it, the order of the language, the tree, the filter."""
from test_dates import command
from tinekit import *

FILES = {
    JOURNAL: "- [[Page 10]] [[Shed/Tools]] [[draws/x.excalidraw]]\n",
    "pages/Page 2.md": "- two [[Page 10]]\n",
    "pages/apple.md": "- a\n",
}
LISTED = """Array.from(document.querySelectorAll('.all-pages .entry .place'), b => b.textContent)"""


def listed(app):
    return app.main.js(LISTED)


def by_name(w, within=".all-pages"):
    """the order of the names; at first the page changed last stands on top"""
    w.click(f"{within} [role=radio]", text="Page")


def test_all_pages_in_the_order_of_the_language_and_as_a_tree(apps):
    app = start(apps, FILES)
    w = app.main
    w.click(".side .place", text="All pages")
    assert w.js("document.querySelector('.all-pages [role=radio][aria-checked=true]').textContent") == "Updated"
    by_name(w)
    expect(app, lambda: listed(app), ["apple", "Page 2", "Page 10", "Shed/Tools"], "the pages by name")
    w.click(".all-pages header button", text="As a tree")
    expect(app, lambda: listed(app), ["apple", "Page 2", "Page 10", "Shed", "Tools"], "slashes make a tree")
    w.click(".all-pages header input")
    w.type("too")
    expect(app, lambda: listed(app), ["Shed", "Tools"], "filtered by a part of the path")
    w.click(".all-pages .entry .place", text="Tools")
    app.wait(lambda: w.js("document.querySelector('.title')?.dataset.title") == "Shed/Tools", "the page is opened")


def test_what_fits_is_in_sight_under_a_folded_name(apps):
    app = start(apps, FILES)
    w = app.main
    w.click(".side .place", text="All pages")
    app.wait(lambda: listed(app), "the list")
    by_name(w)
    w.click(".all-pages header button", text="As a tree")
    w.click(".all-pages .entry .twist[aria-expanded=true]:not([disabled])")
    expect(app, lambda: listed(app), ["apple", "Page 2", "Page 10", "Shed"], "folded")
    w.click(".all-pages header input")
    w.type("too")
    expect(app, lambda: listed(app), ["Shed", "Tools"], "what fits is in sight")
    expect(app, lambda: w.js(MARKED), "Tools", "and is what Enter opens, not the name above it")
    w.press("Escape")
    expect(app, lambda: listed(app), ["apple", "Page 2", "Page 10", "Shed"], "as he had folded it")
    w.type("too")
    expect(app, lambda: w.js(MARKED), "Tools", "again")
    w.press("Return")
    expect(app, lambda: w.js(TITLE), "Shed/Tools", "it opens")


MARKED = "document.querySelector('.all-pages .entry[aria-selected=true] .place')?.textContent ?? null"
TITLE = "document.querySelector('.title')?.dataset.title ?? null"


def test_the_list_of_all_pages_by_keyboard(apps):
    app = start(apps, {JOURNAL: "- [[Garden]]\n", "pages/Big Garden.md": "- x\n", "pages/Garden.md": "- the garden\n", "pages/kun.md": "title:: Příliš žluťoučký kůň\n\n- x\n"})
    w = app.main
    w.click(".side .place", text="All pages")
    app.wait(lambda: listed(app), "the list")
    by_name(w)
    w.click(".all-pages header input")
    w.type("garden")
    expect(app, lambda: listed(app), ["Big Garden", "Garden"], "filtered")
    expect(app, lambda: w.js(MARKED), "Garden", "the name itself is meant")
    w.press("Up")
    expect(app, lambda: w.js(MARKED), "Big Garden", "the line above")
    w.press("ctrl+k")
    app.wait(lambda: w.js("!!document.querySelector('.picker')"), "search opens from there")
    w.press("Escape")
    w.press("Escape")
    app.wait(lambda: len(listed(app)) == 3, "nothing is sought any more")
    w.type("kun")
    w.press("Return")
    expect(app, lambda: w.js(TITLE), "Příliš žluťoučký kůň", "the only one opens, and accents don't count")


def test_the_page_changed_last_is_first(apps):
    import os
    app = start(apps, {JOURNAL: "- one\n", "pages/a.md": "- a\n", "pages/b.md": "- b\n", "pages/c.md": "- c\n"})
    w = app.main
    for n, name in enumerate(["b", "c", "a"]):
        os.utime(app.graph / f"pages/{name}.md", (1_700_000_000 + n, 1_700_000_000 + n))
    w.click(".side .place", text="All pages")
    app.wait(lambda: listed(app), "the list")
    expect(app, lambda: listed(app), ["a", "c", "b"], "the newest first")
    assert w.js("document.querySelector('.all-pages [role=radio][aria-checked=true]').textContent") == "Updated"
    # the list of names is the same, only the time of one is another
    w.js("document.querySelectorAll('.all-pages .entry').forEach(e => e.wasThere = true)")
    (app.graph / "pages/b.md").write_text("- b\n- more\n")
    expect(app, lambda: listed(app), ["b", "a", "c"], "and stays so")
    assert w.js("[...document.querySelectorAll('.all-pages .entry')].every(e => e.wasThere)"), "no line is made anew"


def test_in_half_a_window(apps):
    """F6 from the filter makes a split and goes there and back; in half a window each order can be read"""
    app = start(apps, {JOURNAL: "- one\n", "pages/Tea.md": "- green\n"})
    w = app.main
    w.press("ctrl+shift+p")
    w.type("go to the list of all")
    w.press("Return")
    app.wait(lambda: w.js("document.activeElement.type") == "search", "one types in the filter")
    splits = "document.querySelectorAll('.split').length"
    w.press("F6")
    app.wait(lambda: w.js(splits) == 2, "a split")
    w.click(".split:first-of-type .all-pages input")
    w.press("F6")
    app.wait(lambda: w.js("!document.activeElement.closest('.split:first-of-type')"), "the keys go to the other one")
    w.press("F6")
    app.wait(lambda: w.js("!!document.activeElement.closest('.split:first-of-type .all-pages')"), "and back")
    cut = "[...document.querySelectorAll('.split:first-of-type .orders button')].filter(b => b.scrollWidth > b.clientWidth).map(b => b.textContent)"
    assert w.js("document.querySelectorAll('.split:first-of-type .orders button').length") == 3
    assert w.js(cut) == [], "nothing is cut off"


def renamed(app, w, old, new):
    """in another window"""
    w.press("ctrl+k")
    w.type(old)
    w.press("Return")
    expect(app, lambda: w.js(TITLE), old, "the page")
    command(app, w, "Rename page…")
    app.wait(lambda: f"Rename {old}" in w.js("document.querySelector('[role=dialog]')?.innerText ?? ''"), "it asks")
    w.type(new)
    w.press("Return")
    expect(app, lambda: w.js(TITLE), new, "renamed")


def test_a_rename_keeps_what_is_folded(apps):
    """while one looks at the list, and while it is a visit one comes back to"""
    app = start(apps, {JOURNAL: "- one\n", "pages/Shed.md": "- s\n", "pages/Shed___Tools.md": "- t\n", "pages/apple.md": "- a\n"})
    w = app.main
    w.click(".side .place", text="All pages")
    app.wait(lambda: listed(app), "the list")
    by_name(w)
    w.click(".all-pages header button", text="As a tree")
    w.click(".all-pages .entry .twist[aria-expanded=true]:not([disabled])")
    expect(app, lambda: listed(app), ["apple", "Shed"], "folded")
    other = app.new_window(lambda: w.press("ctrl+n"))
    app.wait(lambda: other.js(LISTED), "the other window has the list too")
    renamed(app, other, "Shed", "Barn")
    expect(app, lambda: listed(app), ["apple", "Barn"], "still folded")
    w.click(".all-pages .entry .place", text="apple")
    expect(app, lambda: w.js(TITLE), "apple", "another page")
    renamed(app, other, "Barn", "House")
    w.press("alt+Left")
    expect(app, lambda: listed(app), ["apple", "House"], "and after Back")
