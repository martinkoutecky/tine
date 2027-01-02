"""What he acts on stays where it is on the screen (02, Folding and Selecting): folding far from the cursor, and keys on selected blocks."""
import pytest
from test_dragging import place
from test_journal import top_of
from test_selecting import chosen
from tinekit import *

MANY = "".join(f"- row {i:03}\n\t- under {i:03} one\n\t- under {i:03} two\n\t\t- deep {i:03}\n" for i in range(60))
CONFIG = "logseq/config.edn"
ROWS = "".join(f"- line {i:03}\n" for i in range(150))


def scrolls(app, w, text, to):
    """until this row is there, so far under the upper edge"""
    w.js("""window.__brings = (text, to) => { const box = document.querySelector('.cm-scroller'), l = [...document.querySelectorAll('.column .cm-line')].find(l => l.textContent.startsWith(text));
      if (!l) { box.scrollTop += 300; return false; }
      const off = l.getBoundingClientRect().top - box.getBoundingClientRect().top - to;
      if (Math.abs(off) > 2) box.scrollTop += off;
      return Math.abs(off) <= 2; }""")
    app.wait(lambda: w.js(f"window.__brings({text!r}, {to})"), f"{text} is scrolled to", SLOWLY)


def stands(app, w, text, was, what):
    still(app)
    now = top_of(w, text)
    assert now is not None and abs(now - was) < 4, f"{what}: it stood at {was}, and now at {now}"


@pytest.mark.parametrize("how", ["arrow", "guide", "menu"])
def test_what_is_folded_stands_still_above_the_cursor(apps, how):
    app = start(apps, MANY)
    w = app.main
    scrolls(app, w, "row 030", 120)
    in_text(w, "row 034")
    app.wait(lambda: w.js("document.hasFocus()"), "the cursor is there")
    was = top_of(w, "row 030")
    if how == "arrow":
        w.app._sync_keys()
        w.screen.click(*place(w, "row 030", ems=-1.7))
    elif how == "guide":
        w.app._sync_keys()
        w.screen.click(*place(w, "under 030", ems=-2.75))  # a step and the way to the bullet; it folds what stands under the children
    else:
        w.click(".split .cm-content", text="row 030", at=(-0.15, 0.5), button=3)
        w.click("[role^=menuitem]", text="Collapse")
    app.wait(lambda: top_of(w, "deep 030" if how == "guide" else "under 030") is None, "it is folded")
    stands(app, w, "row 030", was, "the row that was folded")


@pytest.mark.parametrize("key", ["ctrl+Return", "Tab", "ctrl+d"])
def test_keys_on_a_selected_block_don_t_go_back_to_where_one_wrote(apps, key):
    app = start(apps, ROWS)
    w = app.main
    end_of(w, "line 003")
    app.press("Escape", *["Down"] * 80)
    app.wait(lambda: chosen(w) == ["line 083"], "it is selected, far below", SLOWLY)
    app.press(*["Up"] * 10)
    app.wait(lambda: chosen(w) == ["line 073"], "in the middle: there is room for what comes under it")
    app.settle()
    was = top_of(w, "line 072")
    app.press(key)
    app.wait(lambda: app.read(JOURNAL) != ROWS, "it is done")
    stands(app, w, "line 072", was, "the row above it")


def test_all_of_the_block_he_left_by_escape(apps):
    app = start(apps, ROWS)
    w = app.main
    end_of(w, "line 003")
    app.press("Escape", *["Down"] * 5)
    app.wait(lambda: chosen(w) == ["line 008"], "it is selected")
    app.press("Escape", "ctrl+a")
    app.wait(lambda: chosen(w) == ["line 008"], "the same one again")


@pytest.mark.parametrize("head", ["", "alias:: today's\n\n"])
@pytest.mark.parametrize("keys", [["Up"] * 5, ["ctrl+Home"], ["shift+Up"] * 5])
def test_a_selection_ends_at_the_first_block(apps, head, keys):
    """the head of a page is no block: who goes up to it stays on the first one"""
    app = start(apps, {JOURNAL: head + "- one\n- two\n- three\n"})
    w = app.main
    end_of(w, "three")
    app.press("Escape")
    app.wait(lambda: chosen(w) == ["three"], "selected")
    app.press(*keys)
    app.settle()
    assert chosen(w) == (["one", "two", "three"] if "shift+Up" in keys else ["one"])


def test_a_block_with_nothing_under_it_shows_all_its_lines(apps):
    """02, "Choose that folding a block also hides all but its first line": with nothing under it there is no arrow that would open it again"""
    app = start(apps, {JOURNAL: "- zero\n- one\n  second\n  collapsed:: true\n- two\n  hidden\n  collapsed:: true\n\t- under\n- three\n", CONFIG: "{:outliner/block-title-collapse-enabled? true}\n"})
    w = app.main
    app.wait(lambda: "three" in rows(w), "shown")
    assert "second" in rows(w) and not any("hidden" in r or "under" in r for r in rows(w)), rows(w)


@pytest.mark.parametrize("what", ["| a | b |\n  | --- | --- |\n" + "".join(f"  | cell {n} | x |\n" for n in range(60)), '{{query (task TODO) {:title "Work"}}}\n', "```\n  some code\n" + "  more\n" * 60 + "  ```\n"], ids=["table", "query", "code"])
def test_one_comes_to_a_block_that_is_drawn_as_a_box(apps, what):
    """it is the block itself that comes into sight, not the row behind it"""
    there = "6a3f0c1e-0001-4c2b-9d5a-7e10b2c40009"
    page = "".join(f"- before {n}\n" for n in range(80)) + f"- {what}  id:: {there}\n" + "".join(f"- after {n}\n" for n in range(80))
    app = start(apps, {JOURNAL: f"- see (({there}))\n- two\n", "pages/Long.md": page, "pages/Tasks.md": "".join(f"- TODO task {n}\n" for n in range(60))})
    w = app.main
    end_of(w, "two")
    w.click(".slot.reference")
    app.wait(lambda: any("before 79" in r for r in rows(w)), "the page", SLOWLY)
    app.settle()
    at = lambda text: w.js(f"""(() => {{ const l = [...document.querySelectorAll('.column .cm-line')].find(l => l.textContent === {text!r}), box = document.querySelector('.column .cm-scroller').getBoundingClientRect();
      return l ? Math.round(l.getBoundingClientRect().bottom - box.top) : null; }})()""")
    app.wait(lambda: (at("before 79") or -1000) > -40, "what stands before it is at the upper edge, and the box is seen from its beginning")
