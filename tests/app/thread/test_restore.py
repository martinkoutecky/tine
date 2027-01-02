"""Going back to a backup, for all or for one page (chapter 12), as one does it in the window."""
import json
import shutil

from tinekit import *
from test_backup import backups, files_in
from test_delete import command

FILES = {JOURNAL: "- one\n", "pages/a.md": "- as it was\n", "logseq/custom.css": "/* then */\n"}


# the older text, which stands beside today's
THEN = "[...document.querySelectorAll('.compared > .then > .line')].map(l => l.innerText).join('\\n')"


def dialog(w):
    return w.js("document.querySelector('[role=dialog]')?.innerText ?? ''")


def begun(apps):
    """with a backup; then a page, a look and the day have changed, and there is a new page"""
    app = start(apps, FILES)
    app.wait(lambda: len(backups(app)) == 1, "a backup after the opening")
    end_of(app.main, "one")
    app.type(" more")
    app.wait(lambda: app.read(JOURNAL) == "- one more\n", "saved")
    for path, text in {"pages/a.md": "- as it is\n", "pages/new.md": "- made since\n", "logseq/custom.css": "/* now */\n"}.items():
        (app.graph / path).write_text(text)
    app.settle()
    return app


def test_a_backup_is_restored_and_that_is_undone(apps):
    app = begun(apps)
    w = app.main
    command(w, "show the backups")
    app.wait(lambda: "Restore…" in dialog(w), "it is listed")
    app.picture(os.environ.get("PICS", str(app.home.folder)) + "/restore-list.png")
    w.click("[role=dialog] li button", text="Restore…")
    app.wait(lambda: "Restore the backup of" in dialog(w), "it asks")
    app.picture(os.environ.get("PICS", str(app.home.folder)) + "/restore-ask.png")
    assert "1 page changes." in dialog(w) and "1 page that the backup doesn't have goes to the trash" in dialog(w)
    w.press("Escape")
    still(app)
    assert app.read(JOURNAL) == "- one more\n", "nothing without a yes"
    command(w, "show the backups")
    app.wait(lambda: "Restore…" in dialog(w), "it is listed")
    w.click("[role=dialog] li button", text="Restore…")
    app.wait(lambda: "Restore the backup of" in dialog(w), "it asks")
    w.click("[role=dialog] button.yes")
    app.wait(lambda: all(app.read(path) == text for path, text in FILES.items()), "all is as it was", 20)
    app.wait(lambda: not (app.graph / "pages/new.md").exists(), "what was made since is gone")
    assert sorted(trash(app.graph)) == ["- made since\n", "/* now */\n"]
    app.wait(lambda: rows(w) == ["one"], "the window shows it")
    app.wait(lambda: "The backup is restored" in w.js("document.querySelector('.notices').innerText"), "it is said")
    held = files_in(backups(app)[-1])
    assert held[JOURNAL] == "- one more\n" and held["pages/new.md"] == "- made since\n", "what stood before is backed up"
    w.press("ctrl+z")
    app.wait(lambda: app.read(JOURNAL) == "- one more\n" and app.read("pages/a.md") == "- as it is\n", "the pages are back", 20)
    app.wait(lambda: (app.graph / "pages/new.md").exists() and app.read("pages/new.md") == "- made since\n", "the new one, too")
    assert app.read("logseq/custom.css") == "/* then */\n", "Undo is about pages"
    app.wait(lambda: "are still those of the backup" in w.js("document.querySelector('.notices').innerText"), "and that is said")
    w.settle()
    app.picture(os.environ.get("PICS", str(app.home.folder)) + "/restore-undone.png")
    w.js("""(() => {
        const b = [...document.querySelectorAll('.notices button')].find(b => b.innerText === 'Take them back too')
        b.click()
        b.click()
    })()""")
    assert "already in progress" in w.js("document.body.innerText")
    app.wait(lambda: "Restore the backup of" in dialog(w), "a notice asks as the list does")
    w.press("Escape")
    still(app)
    assert app.read("logseq/custom.css") == "/* then */\n", "nothing without a yes"
    w.click(".notices button", text="Take them back too")
    app.wait(lambda: "The pages stay as they are." in dialog(w), "it says what would change")
    w.click("[role=dialog] button.yes")
    app.wait(lambda: app.read("logseq/custom.css") == "/* now */\n", "the look, too", 20)
    assert app.read(JOURNAL) == "- one more\n" and app.read("pages/new.md") == "- made since\n"


def test_a_restore_that_was_cut_off_is_told(apps):
    app = begun(apps)
    (then,) = backups(app)
    app.kill()
    drawer = then.parents[2] / then.parent.name
    note = {"asked": {"log": 1, "count": 9, "number": 9}, "cut": {"backup": {"of": None, "name": then.name}, "before": None}}
    (drawer / "replacing").write_text(json.dumps(note))
    app = boot(apps, app.graph, home=app.home)
    w = app.main
    said = lambda: w.js("document.querySelector('.notices')?.innerText ?? ''")
    app.wait(lambda: "was interrupted" in said(), "it is said")
    assert then.name not in said() and "Back to what it was" not in said(), "the day in words, and only what there is"
    assert app.read(JOURNAL) == "- one more\n", "nothing goes on by itself"
    w.settle()
    app.picture(os.environ.get("PICS", str(app.home.folder)) + "/restore-cut.png")
    (app.graph / "pages/late.md").write_text("- made after the interruption\n")

    def asks():
        """what it says when it is asked; the page made since counts from when the program has seen its file"""
        w.click(".notices button", text="Restore again")
        app.wait(lambda: "the backup doesn't have" in dialog(w), "it asks")
        if "2 pages that the backup doesn't have go to the trash." in dialog(w):
            return True
        w.press("Escape")
        app.wait(lambda: not dialog(w), "it is closed")

    app.wait(asks, "with the page made since", 20)
    assert "was interrupted" in said(), "it stays until he has said yes"
    w.settle()
    app.picture(os.environ.get("PICS", str(app.home.folder)) + "/restore-again.png")
    w.click("[role=dialog] button.yes")
    app.wait(lambda: all(app.read(path) == text for path, text in FILES.items()), "all is as it was", 20)
    app.wait(lambda: not (drawer / "replacing").exists(), "that is over")
    assert "was interrupted" not in said()


def test_one_page_gets_an_older_text(apps):
    app = begun(apps)
    w = app.main
    command(w, "older versions")
    app.wait(lambda: "from a backup" in w.js("document.querySelector('.older')?.innerText ?? ''"), "the backup is among them")
    assert w.js("document.querySelectorAll('.older button').length") > 1, "and what the history has"
    w.click(".older button", text="from a backup")
    app.wait(lambda: w.js(THEN) == "- one", "its text is shown")
    app.picture(os.environ.get("PICS", str(app.home.folder)) + "/older.png")
    w.js("""(() => {
        const b = document.querySelector('.of-older .yes')
        b.click()
        b.click()
    })()""")
    assert "already in progress" in w.js("document.body.innerText")
    app.wait(lambda: not dialog(w), "accepted the restore")
    app.wait(lambda: app.read(JOURNAL) == "- one\n" and rows(w) == ["one"], "the page has it", 20)
    assert app.read("pages/a.md") == "- as it is\n" and (app.graph / "pages/new.md").exists(), "nothing else has changed"
    w.press("ctrl+z")
    app.wait(lambda: app.read(JOURNAL) == "- one more\n", "and back")


def test_a_page_gets_a_text_out_of_its_history(apps):
    app = begun(apps)
    w = app.main
    command(w, "older versions")
    app.wait(lambda: w.js("document.querySelectorAll('.older button').length") > 1, "those there are")
    for i in range(w.js("document.querySelectorAll('.older button').length")):
        w.js(f"document.querySelectorAll('.older button')[{i}].click()")
        app.wait(lambda: w.js(THEN), "a text")
        is_backup = "from a backup" in w.js(f"document.querySelectorAll('.older button')[{i}].innerText")
        if not is_backup and w.js(THEN) == "- one":
            break
    else:
        raise AssertionError("the history doesn't have it")
    w.click("[role=dialog] button", text="Restore this version")
    app.wait(lambda: app.read(JOURNAL) == "- one\n" and rows(w) == ["one"], "the page has it", 20)
    w.press("ctrl+z")
    app.wait(lambda: app.read(JOURNAL) == "- one more\n", "and back")


def test_the_backups_of_a_graph_that_moved(apps):
    app = start(apps, FILES)
    app.wait(lambda: len(backups(app)) == 1, "a backup after the opening")
    app.close()
    old = app.graph
    new = old.with_name("moved")
    shutil.copytree(old, new)  # not renamed: that one is known again by its folder
    shutil.rmtree(old)
    (new / JOURNAL).write_text("- lost\n")
    (new / "logseq/tine-graph-id").unlink(missing_ok=True)
    app = boot(apps, new, home=app.home)
    w = app.main
    app.wait(lambda: len(backups(app)) == 2, "one of its own")
    command(w, "show the backups")
    app.wait(lambda: str(old) in dialog(w), "the old place is named")
    w.click("[role=dialog] summary")
    app.picture(os.environ.get("PICS", str(app.home.folder)) + "/restore-moved.png")
    w.click("[role=dialog] details li button", text="Restore…")
    app.wait(lambda: f"lay at {old}" in dialog(w), "it asks, and says from where")
    w.click("[role=dialog] button.yes")
    app.wait(lambda: app.read(JOURNAL) == "- one\n", "it is back", 20)
    command(w, "show the backups")
    app.wait(lambda: str(old) in dialog(w), "listed still")
    w.click("[role=dialog] summary")
    w.click("[role=dialog] details > button")
    app.wait(lambda: "can't be undone" in dialog(w), "it asks")
    w.click("[role=dialog] button.yes")
    app.wait(lambda: dialog(w) and str(old) not in dialog(w), "they are gone")
    assert len(backups(app)) == 2, "those of the open graph stay"
