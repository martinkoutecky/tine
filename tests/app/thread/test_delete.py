"""Deleting a page from the window: the question, the trash, the way back (chapter 04; X13)."""
from tinekit import *
from test_frame import begin, column, shows, tabs

TEXT = "- one [[Ferry]]\n- two\n"


def there(app):
    return (app.graph / "pages/Ferry.md").exists()


def command(w, words):
    w.press("ctrl+shift+p")
    w.type(words)
    w.press("Return")


def test_a_page_goes_to_the_trash_and_undo_brings_it_back(apps):
    app = begin(apps, TEXT)
    w = app.main
    w.click(".mark.PageLink")
    shows(app, w, ["ferry times", "bus"])
    before = app.read("pages/Ferry.md")
    command(w, "delete page")
    app.wait(lambda: "Delete Ferry?" in w.js("document.querySelector('[role=dialog]')?.innerText ?? ''"), "it asks")
    w.press("Escape")
    still(app)
    assert there(app), "nothing without a yes"
    command(w, "delete page")
    app.wait(lambda: w.js("!!document.querySelector('[role=dialog]')"), "it asks again")
    w.click("[role=dialog]", text="Delete the page")
    app.wait(lambda: not there(app), "the file is gone")
    assert trash(app.graph) == [before]
    shows(app, w, [])
    assert outline(app.read(JOURNAL)) == ["one [[Ferry]]", "two"], "links to it stay"
    app.wait(lambda: "Ferry" not in w.js("document.querySelector('.side.left').innerText"), "it leaves Recent, and with it goes the last that stood there")
    w.press("ctrl+z")
    app.wait(lambda: there(app) and app.read("pages/Ferry.md") == before, "it is back")
    shows(app, w, ["ferry times", "bus"])


def test_a_page_is_deleted_from_its_row_without_being_opened(apps):
    app = begin(apps, TEXT)
    w = app.main
    w.click(".mark.PageLink")
    shows(app, w, ["ferry times", "bus"])
    w.press("alt+Left")
    app.wait(lambda: "one Ferry" in rows(w), "the journal")
    assert "Dec " not in w.js("document.querySelector('.side.left').innerText"), "a journal of one day is no page one has visited"
    w.click(".side.left", text="Ferry", button=3)
    w.click("[role=menu]", text="Delete page…")
    app.wait(lambda: "Delete Ferry?" in w.js("document.querySelector('[role=dialog]')?.innerText ?? ''"), "it asks")
    w.click("[role=dialog]", text="Delete the page")
    app.wait(lambda: not there(app), "the file is gone")
    assert "one Ferry" in rows(w) and tabs(w) == ["*Journals"]


def test_in_the_journal_the_day_with_the_cursor_is_meant(apps):
    app = begin(apps, TEXT, **{YESTERDAY: "- rain\n"})
    w = app.main
    w.click(text="rain", at=(1, 0.5))
    command(w, "delete page")
    app.wait(lambda: w.js("!!document.querySelector('[role=dialog]')"), "it asks")
    w.click("[role=dialog]", text="Delete the page")
    app.wait(lambda: not (app.graph / YESTERDAY).exists(), "yesterday is gone")
    assert outline(app.read(JOURNAL)) == ["one [[Ferry]]", "two"], "today is not"


def test_a_page_comes_back_from_the_list_of_what_was_deleted(apps):
    app = begin(apps, TEXT)
    w = app.main
    w.click(".mark.PageLink")
    shows(app, w, ["ferry times", "bus"])
    before = app.read("pages/Ferry.md")
    command(w, "delete page")
    app.wait(lambda: w.js("!!document.querySelector('[role=dialog]')"), "it asks")
    w.click("[role=dialog]", text="Delete the page")
    app.wait(lambda: not there(app), "the file is gone")
    command(w, "deleted pages")
    app.wait(lambda: "Ferry" in w.js("document.querySelector('[role=dialog]')?.innerText ?? ''"), "it is in the list")
    if folder := os.environ.get("PICTURES"):
        time.sleep(1)
        app.picture(pathlib.Path(folder, "trash-list.png"))
    w.click("[role=dialog] button", text="Put back")
    app.wait(lambda: there(app) and app.read("pages/Ferry.md") == before, "it is back", 20)
    app.wait(lambda: "There is nothing" in w.js("document.querySelector('[role=dialog]').innerText"), "it left the list")
    w.press("Escape")
    shows(app, w, ["ferry times", "bus"])
    assert trash(app.graph) == []
    w.click(".notices button", text="Open")
    app.wait(lambda: w.js("document.querySelector('.title')?.dataset.title") == "Ferry", "its notice leads to the page")
    app.wait(lambda: "is back" not in w.js("document.querySelector('.notices').innerText"), "and has gone")


def test_delete_confirmation_warns_about_recent_unsaved_typing(apps):
    """04: 'The page has typing that was not yet saved. Tine says that it goes too, before you confirm.'"""
    app = begin(apps, TEXT)
    w = app.main
    w.click(".mark.PageLink")
    shows(app, w, ["ferry times", "bus"])
    folder = app.graph / "pages"
    file = folder / "Ferry.md"
    folder.chmod(0o500)
    file.chmod(0o400)
    try:
        end_of(w, "bus")
        w.type(" unsaved")
        app.wait(lambda: "bus unsaved" in rows(w), "the new words are in the window")
        w.settle()
        assert "unsaved" not in app.read("pages/Ferry.md"), "the typing is not in the file"
        command(w, "delete this page")
        app.wait(lambda: "Delete Ferry?" in w.js("document.querySelector('[role=dialog]')?.innerText ?? ''"), "it asks")
        dialog = w.js("document.querySelector('[role=dialog]')?.innerText ?? ''")
        assert "not in its file yet" in dialog, f"delete confirmation omitted unsaved-typing warning:\n{dialog}"
    finally:
        folder.chmod(0o700)
        file.chmod(0o644)
