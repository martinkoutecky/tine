"""An act over two files of which one can't be had: it waits, says so, and can be called off (chapter 12; T17)."""
from tinekit import *


def test_an_act_that_waits_says_so_and_is_called_off(apps):
    app = start(apps, {JOURNAL: "- a\n- goat\n", YESTERDAY: "- p\n- q\n"})
    w = app.main
    app.wait(lambda: "q" in rows(w), "yesterday is shown")
    files, folder = pages(app.graph), app.graph / "journals"
    folder.chmod(0)  # as a folder on a network that has gone
    try:
        w.click(text="goat")
        w.press("alt+shift+Down")
        app.wait(lambda: any("does not answer" in n for n in notices(w)), "it says what it waits for")
        w.click(text="Call it off")
        app.wait(lambda: not any("does not answer" in n for n in notices(w)), "it waits no more")
        assert any("called off" in n for n in notices(w)), notices(w)
    finally:
        folder.chmod(0o755)
    still(app), still(app, YESTERDAY)
    assert pages(app.graph) == files, "nothing was done"
    assert [r for r in rows(w) if r in ("a", "goat", "p", "q")] == ["a", "goat", "p", "q"]
    w.click(".notices", text="OK")
    w.click(text="goat")
    w.press("alt+shift+Down")
    has(app, ["a"]), has(app, ["goat", "p", "q"], YESTERDAY)
