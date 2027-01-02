"""Lists in a block and numbered blocks (chapter 02, Typing)"""
from test_menu import begin, end_of, has
from tinekit import JOURNAL, boot, outline, rows

N = "logseq.order-list-type:: number"


def test_a_list_goes_on_and_ends(apps):
    app = begin(apps, "- buy\n- next\n")
    end_of(app.main, "buy")
    app.press("shift+Return")
    app.type("1. milk")
    app.press("Return")
    app.type("eggs")
    app.press("Return")
    app.press("Tab")
    app.type("brown")
    app.wait(lambda: app.read(JOURNAL).strip() == "- buy\n  1. milk\n  2. eggs\n     1. brown\n- next", "a list in the list")
    app.press("shift+Tab")
    has(app, ["buy\n1. milk\n2. eggs\n3. brown", "next"])
    app.press("Return")
    app.press("Return")
    app.type("done")
    has(app, ["buy\n1. milk\n2. eggs\n3. brown\ndone", "next"])


def test_backspace_takes_the_signs(apps):
    app = begin(apps, "- buy\n- next\n")
    end_of(app.main, "buy")
    app.press("shift+Return")
    app.type("* [ ] milk")
    has(app, ["buy\n* [ ] milk", "next"])
    app.press(*["Left"] * len("milk"))
    app.press("BackSpace")
    has(app, ["buy\nmilk", "next"])
    app.press("ctrl+z")
    has(app, ["buy\n* [ ] milk", "next"])


def numbers(app):
    return app.js("[...document.querySelectorAll('.cm-line.row')].map((l) => l.dataset.number ?? '')")


def test_numbered_blocks(apps):
    app = begin(apps, "- before\n")
    end_of(app.main, "before")
    app.press("Return")
    app.type("1. one")
    app.wait(lambda: outline(app.read(JOURNAL)) == ["before", f"one\n{N}"], "the signs became a number")
    app.press("Return")
    app.type("two")
    app.press("Return")
    app.press("Tab")
    app.type("under it")
    app.wait(lambda: numbers(app)[:4] == ["", "1.", "2.", "a."], "the numbers")
    app.press("Return")
    app.press("Return")
    app.type("plain")
    app.wait(lambda: outline(app.read(JOURNAL)) == ["before", f"one\n{N}", f"two\n{N}", f"  under it\n{N}", "  plain"], "an empty one ended it")
    assert rows(app.main) == ["before", "one", "two", "under it", "plain"]


def test_backspace_at_the_start_ends_the_numbering(apps):
    app = begin(apps, f"- alpha\n- beta\n  {N}\n")
    app.click(text="beta")
    app.press("Home")
    app.press("BackSpace")
    has(app, ["alpha", "beta"])
    app.press("BackSpace")
    has(app, ["alphabeta"])


def test_tab_in_an_embedded_list_indents_the_list_not_the_holder(apps):
    """02: 'Tab and Shift+Tab move the list line'; Q41 (3): 'Tab in a line of a list inside a block never moves the block'."""
    block_id = "6a1f3c2e-1111-4222-8333-444455557701"
    embed = f"{{{{embed (({block_id}))}}}}"
    source = "pages/source.md"
    files = {
        source: f"- buy\n  * milk\n  * eggs\n  id:: {block_id}\n",
        JOURNAL: f"- before\n- {embed}\n",
    }
    app = boot(apps, apps.graph(files))
    w = app.main
    app.wait(lambda: any("eggs" in r for r in rows(w)), "the embedded list is shown")
    w.click(text="eggs", at=(1, 0.5))
    app.press("Tab")
    app.wait(lambda: app.read(source) != files[source] or app.read(JOURNAL) != files[JOURNAL], "Tab wrote a change")
    assert app.read(JOURNAL) == files[JOURNAL], f"Tab indented the embed holder on the host page:\n{app.read(JOURNAL)}"
    assert "    * eggs\n" in app.read(source), f"Tab did not indent the list line in the source:\n{app.read(source)}"
