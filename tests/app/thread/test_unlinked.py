"""Unlinked references (chapter 04): where the name of a page stands without a link, sought only while the list is open."""
import os, pathlib, time

import pytest

from tinekit import *

pytestmark = pytest.mark.needs("window")

HEAD = ".references.unlinked"
FOUND = "[...document.querySelectorAll('.mentions')].map(e => e.querySelector('.words').innerText.trim())"
SHOP = "- buy tea and **Tea**\n\t- `tea`\n- [[Tea]]\n- steam\n"


def opened(apps, files):
    app = start(apps, {JOURNAL: "- to [[Tea]]\n", "pages/Tea.md": "alias:: Green Tea\n\n- hot\n", "pages/Shop.md": SHOP, **files})
    w = app.main
    assert w.js(f"document.querySelector('{HEAD}')") is None, "not under each day of the journal"
    w.click(".mark.PageLink")
    app.wait(lambda: "hot" in rows(w), "the page")
    app.wait(lambda: w.js(f"document.querySelector('{HEAD}') !== null"), "its head is there")
    return app, w


def head(w):
    return w.js(f"document.querySelector('{HEAD} .list-name').innerText").replace("\n", " ").strip()


def test_they_are_sought_when_the_list_is_opened(apps):
    app, w = opened(apps, {"pages/Odd.md": "- a\n\t- green tea there\n"})
    still(app)
    assert head(w) == "Unlinked References" and w.js(FOUND) == [], "nothing is asked before"
    w.click(f"{HEAD} .list-name")
    expect(app, lambda: sorted(w.js(FOUND)), sorted(["buy tea and Tea", "tea", "green tea there"]), "each with the words round it")
    assert head(w) == "Unlinked References 3"
    assert w.js("[...document.querySelectorAll('.mention')].map(e => e.textContent)").count("tea") == 2
    if folder := os.environ.get("PICTURES"):
        time.sleep(1)
        app.picture(pathlib.Path(folder, "unlinked.png"))
        w.js("document.documentElement.dataset.look = 'Dark'")
        time.sleep(1)
        app.picture(pathlib.Path(folder, "unlinked-dark.png"))
    w.click(f"{HEAD} .list-name")
    app.wait(lambda: w.js(FOUND) == [], "shut")
    write(app.graph, "pages/Odd.md", "- a\n")
    assert head(w) == "Unlinked References 3 before", "the old number says that it is old"
    w.click(f"{HEAD} .list-name")
    app.wait(lambda: head(w) == "Unlinked References 2", "sought anew")


def test_a_place_becomes_a_link(apps):
    app, w = opened(apps, {})
    w.click(f"{HEAD} .list-name")
    app.wait(lambda: len(w.js(FOUND)) == 2, "both")
    assert w.js("[...document.querySelectorAll('.mentions .link')].map(e => e.innerText)") == ["Make 2 links"], "none in code"
    w.click(".mentions .link")
    app.wait(lambda: app.read("pages/Shop.md") == SHOP.replace("buy tea and **Tea**", "buy [[tea]] and **[[Tea]]**"), "links")
    expect(app, lambda: w.js(FOUND), ["tea"], "it has left the list")
    w.press("ctrl+z")
    app.wait(lambda: app.read("pages/Shop.md") == SHOP, "taken back in one step")
    app.wait(lambda: len(w.js(FOUND)) == 2, "and is there again")


def test_it_leads_there_with_the_words_selected(apps):
    app, w = opened(apps, {})
    w.click(f"{HEAD} .list-name")
    app.wait(lambda: len(w.js(FOUND)) == 2, "both")
    w.click(".mention")
    app.wait(lambda: "steam" in rows(w), "its page")
    app.wait(lambda: w.js("getSelection().toString()") == "tea", "selected")
    w.type("milk")
    app.wait(lambda: app.read("pages/Shop.md") == SHOP.replace("buy tea", "buy milk"), "the first of them")


def test_whole_blocks_are_written_in(apps):
    app, w = opened(apps, {})
    w.click(f"{HEAD} .list-name")
    app.wait(lambda: len(w.js(FOUND)) == 2, "both")
    w.click(f"{HEAD} .open-all")
    app.wait(lambda: "buy tea and Tea" in rows(w), "the block itself")
    assert len(w.js(FOUND)) == 2 and len([row for row in rows(w) if row == "tea"]) == 1, "what is under it is there once, and its place too"
    in_text(w, "buy tea and")
    w.press("End")
    w.type("!")
    app.wait(lambda: app.read("pages/Shop.md") == SHOP.replace("**Tea**", "**Tea**!"), "written where it stands")


LISTED = """[...document.querySelectorAll('.cm-content .references .list-name, .cm-content .group .page, .cm-content .mentions, .cm-content .cm-line')]
    .map(e => (e.matches('.mentions') ? e.querySelector('.words') : e).innerText.trim().split('\\n')[0]).filter(Boolean)"""


def test_the_row_with_the_cursor_stays_in_its_own_list(apps):
    """B3: folded with the cursor in it, the linked references left that row under the first page of the unlinked ones"""
    app, w = opened(apps, {"pages/Visit.md": "- a visit to [[Tea]]\n"})
    app.wait(lambda: "a visit to Tea" in rows(w), "the linked ones")
    w.click(f"{HEAD} .list-name")
    app.wait(lambda: len(w.js(FOUND)) == 2, "the unlinked ones")
    end_of(w, "a visit to")
    w.click(".references:not(.unlinked) .list-name")
    app.wait(lambda: len([row for row in w.js(LISTED) if row == "Tea"]) == 0, "the other linked ones are folded")
    seen = w.js(LISTED)
    at = [next(i for i, row in enumerate(seen) if row.startswith(words)) for words in ("Linked References", "Visit", "a visit to", "Unlinked References", "Shop")]
    assert at == sorted(at), f"under its own page, in its own list: {seen}"
    w.click(".cm-line", text="hot")
    app.wait(lambda: not any(row.startswith(("Visit", "a visit to")) for row in w.js(LISTED)), "when the cursor has left it is gone, with its page's name")


def test_open_as_long_as_one_stays(apps):
    """B4: another tab, or a second split, is no going away; who comes to the page again is told how many there were"""
    app, w = opened(apps, {})
    w.click(f"{HEAD} .list-name")
    app.wait(lambda: head(w) == "Unlinked References 2", "open")
    w.click(f"{HEAD} .open-all")
    app.wait(lambda: "buy tea and Tea" in rows(w), "whole blocks")
    w.press("ctrl+t")
    app.wait(lambda: w.js(f"document.querySelector('{HEAD}')") is None, "the journal, in another tab")
    w.press("ctrl+shift+Tab")
    app.wait(lambda: w.js(f"document.querySelector('{HEAD}') !== null") and head(w) == "Unlinked References 2", "open again")
    app.wait(lambda: "buy tea and Tea" in rows(w), "and as it was")
    w.press("ctrl+backslash")
    app.wait(lambda: w.js(f"[...document.querySelectorAll('{HEAD} .list-name')].map(e => e.ariaExpanded).join()") == "true,true", "in both halves")
    w.click(f"{HEAD} .list-name", nth=1)
    app.wait(lambda: w.js(f"[...document.querySelectorAll('{HEAD} .list-name')].map(e => e.ariaExpanded).sort().join()") == "false,true", "each by itself")


def test_who_comes_again_sees_how_many_there_were(apps):
    app, w = opened(apps, {})
    w.click(f"{HEAD} .list-name")
    app.wait(lambda: head(w) == "Unlinked References 2", "open")
    w.click(".mention")
    app.wait(lambda: "steam" in rows(w), "its page")
    w.press("alt+Left")
    app.wait(lambda: "hot" in rows(w) and w.js(f"document.querySelector('{HEAD}') !== null"), "back")
    expect(app, lambda: head(w), "Unlinked References 2 before", "shut, with the number of then")


def test_by_the_keyboard_alone(apps):
    """B2"""
    app, w = opened(apps, {"pages/Later.md": "- more tea\n- last tea\n"})
    w.press("ctrl+shift+p")
    app.wait(lambda: w.js("!!document.querySelector('.picker input')"), "the list of commands")
    w.type("unlinked")
    app.wait(lambda: "Show unlinked references" in w.js("document.querySelector('.picker [role=option]')?.innerText ?? ''"), "it is among them")
    w.press("Return")
    app.wait(lambda: w.js(f"document.activeElement.matches('{HEAD} .list-name') && document.activeElement.ariaExpanded") == "true", "the keys are at its head, and it is open")
    app.wait(lambda: len(w.js(FOUND)) == 4, "all")
    for _ in range(20):
        w.press("Tab")
        if w.js("document.activeElement.matches('.mentions .link')"):
            break
    first = w.js("document.activeElement.closest('.mentions').querySelector('.words').innerText")
    w.press("Return")
    app.wait(lambda: len(w.js(FOUND)) == 3, "it has left the list")
    assert first == "more tea"
    expect(app, lambda: w.js("document.activeElement.querySelector(':scope > .words')?.innerText"), "last tea", "the keys are at the next one")
    w.press("Tab", "Tab", "Return")
    app.wait(lambda: app.read("pages/Later.md") == "- more [[tea]]\n- last [[tea]]\n", "and so on")


def test_read_from_the_right(apps):
    """B1: the sentence ends with the name, so that stands at the left, and the line begins at the right"""
    words = "خط شماره 1 درباره Tea"
    app, w = opened(apps, {"pages/Shop.md": f"- {words}\n"})
    w.click(f"{HEAD} .list-name")
    expect(app, lambda: w.js(FOUND), [words], "found")
    name, line = w.js("[document.querySelector('.mention'), document.querySelector('.mentions')].map(e => (({left, right}) => [left, right])(e.getBoundingClientRect()))")
    begins = w.js("(() => { const r = document.createRange(); r.setStart(document.querySelector('.mentions .words').firstChild, 0); r.setEnd(r.startContainer, 2); return r.getBoundingClientRect().right; })()")
    assert name[1] < begins - 50, "the name is left of where the line begins"
    assert begins > (line[0] + line[1]) / 2, "which is at the right"
