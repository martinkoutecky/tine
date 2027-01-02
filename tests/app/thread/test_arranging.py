"""What is arranged with whole blocks and not by moving them on one page (test_moving.py): copies of them, new ones beside
them, several made one, and the way from a Markdown day to an Org day (chapters 02, 13)."""
import pytest

from tinekit import *

A = "6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001"
ORG = YESTERDAY.replace(".md", ".org")


def file_is(app, text, what, name=JOURNAL):
    app.wait(lambda: app.read(name) == text, what)


@pytest.mark.parametrize("delay", ["0", "300"])
def test_a_copy_and_new_blocks_and_letters_right_behind(apps, delay):
    """the core does it all once more, and answers late: the letters stand where the cursor was seen to go"""
    before = f"- plan\n  id:: {A}\n\t- paint\n- end\n- see (({A}))\n"
    app = start(apps, before, answer_ms=delay)
    end_of(app.main, "plan")
    app.press("ctrl+d")
    app.type("!")
    copied = f"- plan\n  id:: {A}\n\t- paint\n- plan!\n\t- paint\n- end\n- see (({A}))\n"
    file_is(app, copied, "the copy has no id of the old one, and the letter")
    app.press("ctrl+shift+Enter")
    app.type("new")
    file_is(app, copied.replace("- end", "- new\n- end"), "a new block behind all that is under the copy")
    app.press("ctrl+z", "ctrl+z")
    file_is(app, copied, "Undo: the letters, the block")
    app.type("?")
    file_is(app, copied.replace("plan!", "plan!?"), "the cursor is where it was")
    app.press("ctrl+z", "ctrl+z", "ctrl+z")
    file_is(app, before, "Undo of all")
    app.type("~")
    file_is(app, before.replace("plan\n", "plan~\n", 1), "and the cursor in the old one")


def test_several_become_one(apps):
    folded = "\n  collapsed:: true\n"
    before = f"- a{folded}\t- under a\n- b{folded}\t- under b\n- c\n- {{{{query (task TODO)}}}}\n"
    app = start(apps, before)
    end_of(app.main, "a")
    app.press("Escape", "shift+Down", "shift+Down", "ctrl+shift+j")
    joined = "- a\n  b\n  c\n\t- under a\n\t- under b\n- {{query (task TODO)}}\n"
    file_is(app, joined, "one line each, and what was under them, in order, where one sees it")
    app.press("ctrl+z")
    file_is(app, before, "one step back")
    end_of(app.main, "c")
    app.press("Escape", "shift+Down", "ctrl+shift+j")
    app.wait(lambda: any("query" in n for n in notices(app.main)), "why not")
    assert still(app) == before


def test_from_a_markdown_day_to_an_org_day(apps):
    before = f"- one\n- **bold** end\n  id:: {A}\n\t- child\n"
    app = start(apps, {JOURNAL: before, ORG: "* old\n"})
    app.wait(lambda: "old" in rows(app.main), "yesterday is shown")
    end_of(app.main, "bold")
    app.press("alt+shift+Down")
    app.type("!")
    file_is(app, f"* *bold* end!\n:PROPERTIES:\n:id: {A}\n:END:\n** child\n* old\n", "it says the same in Org, the cursor at its letter", ORG)
    file_is(app, "- one\n", "and is gone here")
    app.press("alt+shift+Up")
    file_is(app, before.replace(" end", " end!"), "back again")
    file_is(app, "* old\n", "and is gone there", ORG)
    app.press("ctrl+z", "ctrl+z", "ctrl+z")
    file_is(app, before, "Undo of all")
    assert not [n for n in notices(app.main) if "id" in n or "link" in n]


def test_what_was_said_of_a_join_goes_with_its_undo_and_comes_with_redo(apps):
    before = f"- one\n- two\n  id:: {A}\n- see (({A}))\n"
    app = start(apps, before)
    said = lambda: any("joined block" in n for n in notices(app.main))
    end_of(app.main, "two", ["Home", "BackSpace"])
    app.wait(said, "where the link leads now")
    app.type("x")
    app.press("ctrl+z")
    time.sleep(0.5)
    assert said(), "it is so still"
    app.press("ctrl+z")
    file_is(app, before, "Undo")
    app.wait(lambda: not said(), "it is not so any more")
    app.press("ctrl+shift+z")
    app.wait(said, "it is so again")


def test_blocks_under_references_are_copied_and_moved_on_their_own_page(apps):
    before = "- up\n- the [[Garden]] suffers\n\t- below\n- down\n"
    app = start(apps, {JOURNAL: "- see [[Garden]]\n", "pages/Garden.md": "- beds\n", "pages/Soil.md": before})
    app.main.click(".mark.PageLink", text="Garden")
    is_soil = lambda text, what: file_is(app, text, what, "pages/Soil.md")
    end_of(app.main, "suffers")
    app.press("ctrl+d")
    is_soil(before.replace("- down", "- the [[Garden]] suffers\n\t- below\n- down"), "the copy stands beside it")
    app.press("ctrl+z")
    is_soil(before, "Undo")
    app.press("alt+shift+Down")
    is_soil("- up\n- down\n- the [[Garden]] suffers\n\t- below\n", "moved past what the list doesn't show")
    app.press("ctrl+z")
    is_soil(before, "Undo")
    app.press("tab")
    is_soil("- up\n\t- the [[Garden]] suffers\n\t\t- below\n- down\n", "under the one above it")
    app.press("ctrl+z")
    is_soil(before, "Undo")
    # what is under it doesn't leave it
    end_of(app.main, "below", ["alt+shift+Up", "shift+Tab"])
    assert still(app, "pages/Soil.md") == before


def test_a_key_for_blocks_without_any_says_why(apps):
    app = start(apps, "- a\n- b\n")
    app.press("Escape", "Escape", "Escape", "ctrl+shift+j")
    app.wait(lambda: any("needs the cursor in a block" in n for n in notices(app.main)), "why nothing happens")
    assert still(app) == "- a\n- b\n"
