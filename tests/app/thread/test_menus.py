"""What the menus of a page, a tab and a block hold, and in which order (chapters 02, 07 and 10; design/22, O2 and O3)."""
import json

import pytest

from test_everyday import snap
from test_frame import tabs
from tinekit import *

FILES = {
    "logseq/config.edn": '{:favorites ["Tea"]}\n',
    JOURNAL: "- one [[Ferry]]\n- call bank\n",
    "pages/Ferry.md": "- ferry times\n",
    "pages/Tea.md": "- green\n",
}
# the rows of colours and headings have signs, and no lines
LINES = """[...document.querySelectorAll('.layer.menu .entries > *:not(.strip, .strip + hr)')].map(e => e.tagName === 'HR' ? '-' :
    (e.ariaChecked === 'true' ? '*' : '') + e.querySelector('span').textContent)"""

# this line lies under the lower edge of the menu, which says that there is more
BELOW = """((line) => { const box = document.querySelector('.layer.menu .box.below'), e = [...box?.querySelectorAll('[role^=menuitem]') ?? []].find(e => e.textContent.includes(line));
    return !!e && e.getBoundingClientRect().bottom > box.getBoundingClientRect().bottom - 22 })(%s)"""

OPEN = ["Open in sidebar", "Open in new tab", "Open in other split"]
TAKE = ["-", "Copy link", "Copy page link for other programs", "Copy embed", "Copy / export as…", "Print / export to PDF…", "Show in folder", "Open with default app"]
CHANGE = ["-", "Set page icon…", "Rename page…", "Older versions…", "Delete page…"]


def menu(app, w, selector, **where):
    """what stands in the menu of this; it is closed again"""
    w.click(selector, button=3, **where)
    app.wait(lambda: w.js(LINES), "the menu")
    lines = w.js(LINES)
    w.press("Escape")
    app.wait(lambda: not w.js(LINES), "closed")
    return lines


def within(app, w, line, selector, **where):
    """what the menu behind this line holds; all are closed again"""
    w.click(selector, button=3, **where)
    app.wait(lambda: w.js(LINES), "the menu")
    w.click("[role^=menuitem]", text=line)
    app.wait(lambda: line not in w.js(LINES), "what is behind it")
    lines = w.js(LINES)
    w.press("Escape")
    app.wait(lambda: not w.js(LINES), "closed")
    return lines


def choose(app, w, selector, line, further=None, **where):
    """`further`: the line that opens the menu in which it is"""
    w.click(selector, button=3, **where)
    app.wait(lambda: w.js(LINES), "the menu")
    for one in filter(None, (further, line)):
        while w.js(BELOW % json.dumps(one)):
            w.wheel(1, ".layer.menu .box")  # in a low window the line may lie further down
        w.click("[role^=menuitem]", text=one)
    app.wait(lambda: not w.js(LINES), "closed")


def behind(app, w, *pages):
    for page in pages:
        w.press("ctrl+k")
        w.type(page)
        w.press("ctrl+Return")
        app.wait(lambda: f"*{page}" in tabs(w), "its tab comes to the front")
    w.press("ctrl+1")


def test_the_menu_of_a_page(apps):
    app = start(apps, FILES)
    w = app.main
    behind(app, w, "Ferry")
    expect(app, lambda: tabs(w), ["*Journals", "Ferry"], "visited")
    w.click(".tab:nth-child(2) [role=tab]")
    row = {"selector": ".side.left .place", "text": "Ferry"}
    app.wait(lambda: "Ferry" in w.js("document.querySelector('.side.left').innerText.split('Recent')[1]"), "in Recent")
    assert menu(app, w, **row) == ["Open", *OPEN, "Add to favorites", "Use as home page", *TAKE, *CHANGE]
    choose(app, w, **row, line="Use as home page")
    app.wait(lambda: ":default-home" in app.read("logseq/config.edn"), "written")
    app.wait(lambda: menu(app, w, **row) == ["Open", *OPEN, "Add to favorites", "Use the journals as home page", *TAKE, *CHANGE], "it is the home page")
    choose(app, w, **row, line="Use the journals as home page")
    app.wait(lambda: menu(app, w, **row)[5] == "Use as home page", "and no more")
    assert menu(app, w, ".favourites .place", text="Tea") == ["Open", *OPEN, "Remove from favorites", "Use as home page", *TAKE, *CHANGE]
    assert menu(app, w, ".side.left .place", text="Journals") == ["Open", *OPEN]
    assert menu(app, w, ".side.left .place", text="All pages") == ["Open", *OPEN]


def test_reopened_page_menu_shares_the_pending_copy(apps):
    app = start(apps, FILES)
    w = app.main
    w.js("""(() => {
        window.writes = []
        Object.defineProperty(navigator, 'clipboard', {value: {writeText: text => new Promise(ok => {
            window.writes.push(text)
            window.copied = ok
        })}})
    })()""")
    for _ in range(2):
        choose(app, w, ".favourites .place", "Copy link", text="Tea")
    assert w.js("window.writes") == ["[[Tea]]"]
    assert "already in progress" in w.js("document.body.innerText")
    w.js("window.copied()")
    choose(app, w, ".favourites .place", "Copy link", text="Tea")
    assert w.js("window.writes") == ["[[Tea]]", "[[Tea]]"]
    w.js("window.copied()")


def test_the_menu_of_a_tab(apps):
    app = start(apps, FILES)
    w = app.main
    assert menu(app, w, ".tab") == ["Close tab", *OPEN, "-", "Pin tab", "-", "Split right", "Split down", "Reopen closed tab"]
    behind(app, w, "Ferry", "Tea")
    expect(app, lambda: tabs(w), ["*Journals", "Ferry", "Tea"], "three")
    assert menu(app, w, ".tab:nth-child(1)") == ["Close tab", "Close other tabs", *OPEN, "-", "Pin tab", "-", "Split right", "Split down", "Reopen closed tab"]
    under = "Put under tab above"
    assert menu(app, w, ".tab:nth-child(2)") == ["Close tab", "Close other tabs", *OPEN, "-", "Pin tab", under, "-", "Split right", "Split down", "Reopen closed tab", "-", "Copy / export as…", "Print / export to PDF…", *CHANGE]
    choose(app, w, ".tab:nth-child(2)", under)
    assert menu(app, w, ".tab:nth-child(2)") == ["Close tab", "Close other tabs", *OPEN, "-", "Pin tab", "Take out of group", "-", "Split right", "Split down", "Reopen closed tab", "-", "Copy / export as…", "Print / export to PDF…", *CHANGE]
    choose(app, w, ".tab:nth-child(1)", "Pin tab")
    assert menu(app, w, ".tab:nth-child(1)") == ["Close tab", "Close other tabs", *OPEN, "-", "*Pin tab", "-", "Split right", "Split down", "Reopen closed tab"]
    choose(app, w, ".tab:nth-child(3)", "Open in other split")
    app.wait(lambda: tabs(w, 1) == ["*Tea"], "two splits")
    assert menu(app, w, ".split:last-of-type .tab") == ["Close tab", *OPEN, "-", "Pin tab", "-", "Split right", "Split down", "Let split fill the window", "Move tab to next split", "Close split", "Reopen closed tab", "-", "Copy / export as…", "Print / export to PDF…", *CHANGE]
    w.click(".side.left .place", text="All pages")
    app.wait(lambda: "All pages" in str(tabs(w)), "the list")
    assert menu(app, w, ".split:first-of-type .tab.front") == ["Close tab", "Close other tabs", *OPEN, "-", "Pin tab", "-", "Split right", "Split down", "Let split fill the window", "Move tab to next split", "Close split", "Reopen closed tab"], "behind a pinned one there is no group"


BLOCK = ["Insert block above", "Copy block ref", "Copy block embed", "Copy link to block", "Favorite block", "Copy block", "Copy / export as…", "Cut block", "Duplicate", "Numbered list",
         "Show children as table", "Show children as grid", "Move or sort…", "Task…", "Make a template…", "Delete block"]
MOVING = ["Indent", "Outdent", "Move block up", "Move block down"]
TASKS = ["Change the task's state", "Choose a priority", "Schedule", "Set a deadline"]


def among(lines, names):
    """those of these names that the menu holds, as often and in the order it holds them; what else stands there is left out"""
    return [line for line in lines if line in names]


def test_the_menu_of_a_block(apps):
    app = start(apps, FILES)
    w = app.main
    in_text(w, "call bank")
    row = {"selector": ".split .cm-content", "text": "call bank", "at": (-0.2, 0.5)}  # its bullet
    one = ["Zoom into block", *OPEN, *BLOCK]
    assert among(menu(app, w, **row), one) == one
    assert within(app, w, "Task…", **row) == TASKS
    assert within(app, w, "Move or sort…", **row) == MOVING
    in_text(w, "call bank")
    w.press("Escape", "shift+Up")
    assert among(menu(app, w, **row), one) == [line for line in BLOCK if not line.startswith("Show children as")], "of several none can be opened"
    assert within(app, w, "Move or sort…", **row)[-1] == "Join selected blocks"


def test_colour_and_heading_by_their_signs(apps):
    """the first two rows of a block's menu: to the sides within a row, up and down past it"""
    app = start(apps, FILES)
    w = app.main
    bullet = {"selector": ".split .cm-content", "text": "call bank", "at": (-0.2, 0.5)}
    w.click(**bullet, button=3)
    app.wait(lambda: w.js(LINES), "the menu")
    w.click("[role^=menuitem][title='Heading 2']")
    app.wait(lambda: "- ## call bank\n" in app.read(JOURNAL), "written")
    assert not w.js(LINES)
    w.click(**bullet, button=3)
    app.wait(lambda: w.js("document.activeElement.innerText")[:4] == "Zoom", "Enter at once would change no look")
    w.press("Up", "Right", "Return")
    app.wait(lambda: "- # call bank\n" in app.read(JOURNAL), "the row of headings by key")


def test_more_of_a_block_opens_in_the_place_of_its_menu(apps):
    app = start(apps, FILES)
    w = app.main
    in_text(w, "call bank")
    w.click(".split .cm-content", button=3, text="call bank", at=(-0.2, 0.5))
    app.wait(lambda: w.js(LINES), "the menu")
    w.click("[role^=menuitem]", text="Move or sort…")
    app.wait(lambda: "Move block up" in w.js(LINES), "the ways to move it")
    w.click("[role^=menuitem]", text="Move block up")
    app.wait(lambda: app.read(JOURNAL) == "- call bank\n- one [[Ferry]]\n", "moved")
    assert not w.js(LINES)


@pytest.mark.parametrize("does", ["a menu of a block", "its state", "a box is ticked", "the title of a query"])
def test_what_one_does_far_from_the_cursor_leaves_the_view(apps, does):
    text = "".join(f"- line {n:03}\n" for n in range(100))
    app = start(apps, {**FILES, JOURNAL: text + '- call bank\n- shopping\n  + [ ] buy tea\n- {{query (task TODO) {:title "Work"}}}\n' + text.replace("line", "more"), "pages/Todo.md": "- TODO walk\n"})
    w = app.main
    in_text(w, "line 003", at=(1, 0.5))
    there = "document.querySelector('.split .cm-scroller').scrollTop"
    app.wait(lambda: w.js("""(() => { const l = [...document.querySelectorAll('.split .cm-line')].find(l => l.innerText.includes('call bank'));
        if (l && l.getBoundingClientRect().bottom < innerHeight / 2) return true;
        document.querySelector('.split .cm-scroller').scrollTop += 150; return false; })()"""), "scrolled to it", SLOWLY)
    app.wait(lambda: w.js(there) == (time.sleep(0.5), w.js(there))[1] and "walk" in "".join(rows(w)), "at rest")
    was = w.js(there)
    if does == "a menu of a block":
        choose(app, w, ".split .cm-content", "Copy block ref", text="call bank", at=(-0.2, 0.5))
        app.wait(lambda: "id:: " in app.read(JOURNAL), "it has an id")
    elif does == "its state":
        w.click(".split .cm-content", button=3, text="call bank", at=(-0.2, 0.5))
        w.click("[role^=menuitem]", text="Task…")
        w.click("[role^=menuitem]", text="Change the task's state")
        app.wait(lambda: " call bank" in app.read(JOURNAL).replace("- call", ""), "it has a state")
    elif does == "a box is ticked":
        w.click(".check")
        app.wait(lambda: "[x] buy tea" in app.read(JOURNAL), "ticked")
    else:
        w.click(".query .query-name")
        app.wait(lambda: w.js("document.activeElement.tagName") == "INPUT", "a line to write in")
        w.type("Mine")
        w.press("Return")
        app.wait(lambda: ':title "Mine"' in app.read(JOURNAL), "it has the title")
    w.settle()
    assert abs(w.js(there) - was) < 3


PAGE = ["Open", *OPEN, "Add to favorites", "Use as home page", *TAKE, *CHANGE]
MENUS = "document.querySelectorAll('.layer.menu').length"
WORDS = ["Cut", "Copy", "Paste", "Paste as plain text"]


def test_a_title_has_one_menu(apps):
    app = start(apps, FILES)
    w = app.main
    w.click(".split .mark.PageLink", text="Ferry")
    app.wait(lambda: "ferry times" in rows(w), "the page")
    for across in (0.02, 0.1, 0.5):
        w.click(".split .title", button=3, at=(across, 0.5))
        app.wait(lambda: w.js(LINES), "the menu")
        assert (w.js(MENUS), w.js(LINES)) == (1, PAGE), across
        w.press("Escape")
        app.wait(lambda: not w.js(LINES), "closed")


def test_every_name_of_a_page_has_its_menu(apps):
    app = start(apps, {**FILES, JOURNAL: "- one [[Ferry]] #Tea\n- call bank\n- {{embed [[Tea]]}}\n"})
    w = app.main
    end_of(w, "call bank")
    assert menu(app, w, ".split .mark.PageLink", text="Ferry") == PAGE
    assert menu(app, w, ".split .mark.Tag", text="Tea")[4] == "Remove from favorites"
    w.type("!")
    app.wait(lambda: "- call bank!\n" in app.read(JOURNAL), "the cursor is where it was")
    choose(app, w, ".split .mark.PageLink", "Open in sidebar", text="Ferry")
    app.wait(lambda: "ferry times" in w.js("document.querySelector('.parked')?.innerText ?? ''"), "it is done with that page")
    w.press("ctrl+k")
    w.type("ferr")
    w.click("[role=option]", button=3, text="Ferry")
    app.wait(lambda: w.js(LINES) == PAGE, "in the search box")
    w.click("[role^=menuitem]", text="Open")
    app.wait(lambda: "*Ferry" in tabs(w) and not w.js("document.querySelector('.layer')"), "opened, and nothing lies over it")


def test_text_and_fields_have_a_menu_of_tine(apps):
    app = start(apps, FILES)
    w = app.main
    in_text(w, "call bank")
    assert menu(app, w, ".split .cm-line", text="call bank") == WORDS[2:]
    end_of(w, "call bank")
    w.press("ctrl+shift+Left")
    assert menu(app, w, ".split .cm-content", text="call bank", at=(0.8, 0.5)) == WORDS, "of what is selected"
    choose(app, w, ".split .cm-content", "Copy", text="call bank", at=(0.8, 0.5))
    w.click(".split .cm-content", text="one", button=3, at=(0.02, 0.5))
    app.wait(lambda: w.js(LINES) == WORDS[2:], "the menu of the text")
    w.click("[role^=menuitem]", text="Paste")
    app.wait(lambda: "- bankone [[Ferry]]\n" in app.read(JOURNAL), "copied and pasted")
    w.press("ctrl+k")
    w.type("abc")
    w.click(".picker input", button=3)
    app.wait(lambda: w.js(LINES) == ["Paste"], "of a field")
    w.click("[role^=menuitem]", text="Paste")
    app.wait(lambda: "bank" in w.js("document.querySelector('.picker input').value"), "pasted there")


def test_the_menu_in_a_text_that_the_press_itself_moves(apps):
    """the empty row of today, where one could write, goes as the cursor leaves it: all below comes up under the mouse"""
    app = start(apps, {JOURNAL: "- one\n", YESTERDAY: "- older words\n"})
    w = app.main
    app.wait(lambda: rows(w) == ["one", "", "older words"], "the empty row under today")
    w.click(".split .cm-content", text="older words", button=3)
    app.wait(lambda: w.js("document.querySelector('.layer.menu')?.innerText ?? ''").strip().startswith("Paste"), "the menu of a text")
    assert rows(w) == ["one", "older words"]


def test_in_a_title_that_is_written(apps):
    """the menu of the field is no end of writing"""
    app = start(apps, {JOURNAL: "- [[Ferry]]\n", "pages/Ferry.md": "- times\n"})
    w = app.main
    w.click(".split .mark.PageLink", text="Ferry")
    line = "document.querySelector('.written-title input')?.value ?? null"
    app.wait(lambda: "times" in rows(w), "the page")
    w.click(".split .title")
    app.wait(lambda: w.js(line) == "Ferry", "its title is written")
    choose(app, w, ".written-title input", "Copy")
    w.press("End")
    w.click(".written-title input", button=3, at=(0.02, 0.5))
    app.wait(lambda: "Paste" in w.js(LINES), "the menu again")
    w.click("[role^=menuitem]", text="Paste")
    app.wait(lambda: w.js(line) not in (None, "Ferry"), "pasted there, and still written")
    w.press("Escape")
    app.wait(lambda: w.js(line) is None, "given up")
    assert app.read("pages/Ferry.md") == "- times\n", "it has its name"


def test_what_is_done_to_a_block_in_the_side_bar_leaves_the_cursor_where_it_was(apps):
    app = start(apps, {**FILES, "pages/Ferry.md": "- first\n- second\n"})
    w = app.main
    w.click(".split .mark.PageLink", text="Ferry", mods=("shift",))
    app.wait(lambda: "second" in w.js("document.querySelector('.parked')?.innerText ?? ''"), "in the side bar")
    end_of(w, "call bank")
    w.click(".parked .cm-content", button=3, text="second", at=(-0.2, 0.5))
    w.click("[role^=menuitem]", text="Move or sort…")
    w.click("[role^=menuitem]", text="Move block up")
    app.wait(lambda: app.read("pages/Ferry.md").split() == ["-", "second", "-", "first"], "moved")
    w.type("!")
    app.wait(lambda: "- call bank!\n" in app.read(JOURNAL), "he goes on writing")
    # and if he was writing there, he still is
    w.click(".parked .cm-content", text="first")
    w.press("End")
    w.click(".parked .cm-content", button=3, text="second", at=(-0.2, 0.5))
    w.click("[role^=menuitem]", text="Move or sort…")
    w.click("[role^=menuitem]", text="Move block down")
    app.wait(lambda: app.read("pages/Ferry.md").split() == ["-", "first", "-", "second"], "moved back")
    w.type("?")
    app.wait(lambda: "- first?\n" in app.read("pages/Ferry.md"), "in the side bar too")


def test_the_key_of_menus(apps):
    app = start(apps, FILES)
    w = app.main
    end_of(w, "call bank")
    for key in ("Menu", "shift+F10"):
        w.press(key)
        app.wait(lambda: w.js(LINES)[:5] == ["Zoom into block", *OPEN, "-"], f"{key}: the menu of the block")
        assert w.js(MENUS) == 1
        w.press("Escape")
        app.wait(lambda: not w.js(LINES), "closed")


MERGE = "- before\n<<<<<<< ours\n- a\n=======\n- b\n>>>>>>> theirs\n"


def test_a_page_that_can_only_be_read_says_so(apps):
    app = start(apps, {**FILES, "pages/Merge.md": MERGE})
    w = app.main
    w.press("ctrl+k")
    w.type("Merge")
    w.press("Return")
    app.wait(lambda: "before" in rows(w), "the page")
    said = lambda: w.js("[...document.querySelectorAll('.notices')].map(n => n.innerText).join()").count("marks of a merge")  # it stands above the page too
    in_text(w, "before")
    for key in ("ctrl+b", "ctrl+Return", "Tab", "ctrl+d", "ctrl+x"):
        w.press(key)
        app.wait(lambda: said() == 1, f"{key}: the true reason")
        w.press("ctrl+c")  # it passes with the next key
        app.wait(lambda: said() == 0, "gone")
    w.paste("words")
    app.wait(lambda: said() == 1, "pasted: the true reason")
    w.click(".notices button")
    app.wait(lambda: said() == 0, "away")
    w.press("ctrl+shift+p")
    w.type("Duplicate above")
    w.press("Return")
    app.wait(lambda: said() == 1, "from the list too")
    assert app.read("pages/Merge.md") == MERGE


def test_a_press_on_the_darkened_window_only_closes_the_box(apps):
    app = start(apps, FILES)
    w = app.main
    w.press("ctrl+k")
    app.wait(lambda: w.js("!!document.querySelector('.layer .picker input')"), "the search box")
    w.click(".side.left .place", text="All pages")
    app.wait(lambda: not w.js("!!document.querySelector('.layer')"), "it is closed")
    still(app)
    assert not w.js("!!document.querySelector('.all-pages')"), "and the button behind it was not pressed"
    w.click(".side.left .place", text="All pages")
    app.wait(lambda: w.js("!!document.querySelector('.all-pages')"), "the next press is for it")


def test_letters_at_a_question_go_nowhere(apps):
    """also when he has been in another program meanwhile: WebKit then writes at what is selected behind the question"""
    from test_tine_links import Browser  # which takes `choose` from here
    app = start(apps, FILES)
    w = app.main
    in_text(w, "call bank")
    before = app.read(JOURNAL)
    w.click(".title", button=3)
    w.click("[role=menu]", text="Delete page…")
    asks = "!!document.querySelector('.layer.dialog')"
    app.wait(lambda: w.js(asks), "the question")
    Browser(app)
    app.screen.activate(w.xid)
    app.wait(lambda: w.js("document.hasFocus()"), "he is back")
    w.type("zz")
    w.press("BackSpace")
    assert w.js(asks)
    w.press("Escape")
    app.wait(lambda: not w.js(asks), "closed")
    still(app)
    assert app.read(JOURNAL) == before


def test_a_block_gone_under_its_menu(apps):
    app = start(apps, FILES)
    w = app.main
    in_text(w, "one")
    w.click(".split .cm-content", button=3, text="call bank", at=(-0.2, 0.5))
    app.wait(lambda: w.js(LINES), "the menu")
    write(app.graph, JOURNAL, "- one [[Ferry]]\n- another\n- third\n")
    app.wait(lambda: "another" in rows(w), "another program has written")
    write(app.graph, JOURNAL, "- one [[Ferry]]\n")
    app.wait(lambda: "another" not in rows(w), "and removed it")
    w.press("End")  # this menu is longer than the window, and scrolls
    w.click("[role^=menuitem]", text="Delete block")
    app.wait(lambda: any("nothing here to do that with" in n for n in notices(w)), "it is said")
    assert still(app) == "- one [[Ferry]]\n"


def test_the_list_of_commands_comes_over_settings_and_search(apps):
    app = start(apps, FILES)
    w = app.main
    hint = "document.querySelector('.picker input')?.placeholder"
    end_of(w, "call bank")
    for key in ("ctrl+comma", "ctrl+k"):
        w.press(key)
        app.wait(lambda: w.js("document.querySelectorAll('.layer').length") == 1, key)
        w.press("ctrl+shift+p")
        app.wait(lambda: "command" in (w.js(hint) or "").lower(), "the list")
        assert w.js("document.querySelectorAll('.layer').length") == 1
        w.type("Duplicate")
        w.press("Escape")
    w.type("!")
    app.wait(lambda: "- call bank!\n" in app.read(JOURNAL), "one writes on where one was")


@pytest.mark.parametrize("words, before, sign", [("Task: TODO", "", "TODO "), ("Task: TODO", "- one\n", "TODO "), ("Heading 1", "", "# "), ("Heading 1", "- one\n", "# ")])
def test_a_command_for_the_empty_row_where_one_begins(apps, words, before, sign):
    """it is no block yet, and becomes one as by a letter"""
    app = start(apps, {"pages/x.md": "- x\n"} | ({JOURNAL: before} if before else {}))
    w = app.main
    app.wait(lambda: "cm-content" in w.js("document.activeElement.className"), "one can write")
    w.press("ctrl+shift+p")
    w.type(words)
    w.press("Return")
    w.type("call")
    expect(app, lambda: app.read(JOURNAL), before + f"- {sign}call\n", "the block has come", SLOWLY)


def test_a_key_for_the_empty_row_where_one_begins(apps):
    app = start(apps, {JOURNAL: "- one\n"})
    w = app.main
    app.wait(lambda: "cm-content" in w.js("document.activeElement.className"), "one can write")
    w.press("ctrl+Return")
    w.type("call")
    expect(app, lambda: app.read(JOURNAL), "- one\n- LATER call\n", "a task", SLOWLY)
    w.press("ctrl+z", "ctrl+z")
    expect(app, lambda: app.read(JOURNAL), "- one\n", "and none", SLOWLY)


def test_a_menu_higher_than_the_window(apps):
    """an arrow at its edge says that there is more; the wheel and the keys bring it, and no arrow lies over what is chosen"""
    app = start(apps, "- first\n- second\n")
    w = app.main
    app.screen.place(w.xid, 0, 0, 900, 500)
    app.wait(lambda: w.js("innerHeight") == 500, "low")
    arrows = """(() => { const b = document.querySelector('.layer.menu > .box'); const r = b.getBoundingClientRect();
        return r.top >= 0 && r.bottom <= innerHeight && ['::before', '::after'].map(p => getComputedStyle(b, p).content !== 'none') })()"""
    chosen = """(() => { const b = document.querySelector('.layer.menu > .box'), e = document.activeElement, r = b.getBoundingClientRect(), c = e.getBoundingClientRect();
        const [above, below] = ['::before', '::after'].map(p => getComputedStyle(b, p).content === 'none' ? 0 : 22);
        return c.top >= r.top + above - 1 && c.bottom <= r.bottom - below + 1 && e.textContent })()"""
    lines = lambda: [line for line in w.js(LINES) if line != "-"]

    def opens():
        w.click(".split .cm-content", text="second", at=(-0.4, 0.5), button=3)
        app.wait(lambda: w.js(LINES), "the menu")
        expect(app, lambda: w.js(arrows), [False, True], "there is more below")

    opens()
    snap(app, "low-menu")
    w.wheel(1, ".layer.menu .box")
    expect(app, lambda: w.js(arrows), [True, True], "above and below")
    snap(app, "low-menu-middle")
    w.wheel(30, ".layer.menu .box")
    expect(app, lambda: w.js(arrows), [True, False], "the end")
    w.press("Escape")
    opens()
    for line in lines()[1:]:
        w.press("Down")
        app.wait(lambda: w.js(chosen) and w.js(chosen).startswith(line.lstrip("*")), f"{line} is seen")
    expect(app, lambda: w.js(arrows), [True, False], "the end by keys")
    w.press("Down")
    expect(app, lambda: w.js(arrows), [False, True], "from the last to the first")
    w.press("Escape")
    app.wait(lambda: not w.js(LINES), "closed")
    choose(app, w, ".split .cm-content", "Delete block", text="second", at=(-0.4, 0.5))
    expect(app, lambda: rows(w), ["first"], "the last line of it does what it says")
