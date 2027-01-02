"""Every field of the window takes back what was typed in it, and never anything of the page behind it (chapters 02 and 20)."""
import pytest

from tinekit import *

FILES = {JOURNAL: "- one [[Oak]]\n- two\n", "pages/Oak.md": "- wood\n"}
VALUE = "(() => { const a = document.activeElement; return 'value' in a ? a.value : null; })()"


def opens(app, w, which):
    if which == "search":
        w.press("ctrl+k")
    elif which == "find":
        w.press("ctrl+f")
    elif which == "commands":
        w.press("ctrl+shift+p")
    elif which == "settings":
        w.press("ctrl+comma")
    elif which == "title":
        in_text(w, "two")  # where the cursor is, a click on a link only goes there
        w.click(".mark.PageLink")
        app.wait(lambda: "wood" in rows(w), "the page")
        w.click(".title")
        app.wait(lambda: w.js(VALUE) == "Oak", "its name can be written")
        w.press("ctrl+a")
    app.wait(lambda: w.js(VALUE) is not None, "a field has the keys")


@pytest.mark.parametrize("which", ["search", "find", "commands", "settings", "title"])
def test_undo_and_redo_in_a_field(apps, which):
    app = start(apps, FILES)
    w = app.main
    end_of(w, "one")
    app.type(" more")
    app.wait(lambda: "more" in app.read(JOURNAL), "a step on the page that could be taken back")
    opens(app, w, which)
    before = w.js(VALUE)
    app.type("abc")
    app.wait(lambda: w.js(VALUE) == "abc", "typed")
    for _ in range(4):
        w.press("ctrl+z")
    expect(app, lambda: w.js(VALUE), before, "taken back")
    w.press("ctrl+shift+z", "ctrl+shift+z", "ctrl+shift+z", "ctrl+shift+z")
    expect(app, lambda: w.js(VALUE), "abc", "and done again")
    w.press("ctrl+z", "ctrl+z", "ctrl+z", "ctrl+z")
    expect(app, lambda: w.js(VALUE), before, "taken back")
    w.press("ctrl+y", "ctrl+y", "ctrl+y", "ctrl+y")
    expect(app, lambda: w.js(VALUE), "abc", "and done again")
    assert "more" in still(app), "nothing of the page"
