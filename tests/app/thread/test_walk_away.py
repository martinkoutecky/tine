"""Chapter 12. Leave the app open and touch nothing until the whole file agrees."""
import time

import pytest

from test_capture import files, goes_to, open_capture
from test_dragging import UPPER, drags
from tinekit import JOURNAL, boot, end_of, in_text, rows, saving, start

pytestmark = pytest.mark.needs("window")


def follows(app, action, wanted, path=JOURNAL):
    began = time.monotonic()
    changes = []
    while True:
        actual = app.read(path)
        elapsed = time.monotonic() - began
        if not changes or changes[-1][1] != actual:
            changes.append((round(elapsed, 3), actual))
        if actual == wanted:
            print(action, changes, flush=True)
            return
        if elapsed >= 30:
            pytest.fail(f"{action} after {elapsed}s, wanted {wanted!r}, saw {changes}, screen {rows(app.main)}")
        time.sleep(0.025)


def test_walk_away_after_pasting_and_cutting_the_head(apps):
    path = "pages/Notes.md"
    head = "---\nwho: ann\nwho: bob\n---\n\n"
    app = boot(apps, apps.graph({JOURNAL: "- day\n", path: head + "- endrow\n"}))
    w = app.main
    w.press("ctrl+k")
    w.type("Notes")
    w.press("Return")
    app.wait(lambda: any("bob" in r for r in rows(w)), "the page")
    box = open_capture(app)
    goes_to(app, box, "Notes")
    box.type("caught")
    files(app, box)
    body = "- endrow\n- caught\n"
    follows(app, "capture", head + body, path)
    in_text(w, "bob", at=(1, 0.5))
    w.press("ctrl+a", "ctrl+c")
    time.sleep(0.5)
    in_text(w, "caught", at=(1, 0.5))
    w.press("Return", "ctrl+v")
    body += "- ---\n  who: ann\n  who: bob\n  ---\n"
    follows(app, "paste", head + body, path)
    in_text(w, "bob", at=(1, 0.5))
    w.press("ctrl+Home", "ctrl+a", "ctrl+x")
    follows(app, "cut", body, path)
    w.press("ctrl+z")
    follows(app, "undo", head + body, path)


def test_walk_away_after_indent(apps):
    app = start(apps, "- first\n- TODO call bank\n")
    end_of(app.main, "call bank", ["Tab"])
    follows(app, "indent", "- first\n\t- TODO call bank\n")


@pytest.mark.needs("save switch")
def test_walk_away_after_indent_during_a_save(apps):
    app = start(apps, "- first\n- second\n", save_ms=2000)
    end_of(app.main, "second")
    app.type("x")
    app.wait(lambda: saving(app.graph), "the previous text is waiting to replace the file")
    app.press("Tab")
    follows(app, "indent during save", "- first\n\t- secondx\n")


def test_walk_away_after_drop(apps):
    app = start(apps, "- first\n- second\n- third\n")
    drags(app.main, "third", "second", UPPER, shows=[0, False])
    follows(app, "drop", "- first\n- third\n- second\n")


def test_walk_away_after_menu_command(apps):
    app = start(apps, "- call bank\n")
    w = app.main
    w.click(".split .cm-content", text="call bank", at=(-0.2, 0.5), button=3)
    w.click("[role^=menuitem][title='Heading 2']")
    follows(app, "menu", "- ## call bank\n")
