"""Chapter 12. Two observations of disk, neither an edit."""
import json
from tinekit import *
from test_rename import DIALOG


def choose(w, title):
    w.press("ctrl+shift+p")
    w.type(title)
    w.settle()
    assert title in w.js("document.querySelector('.picker')?.innerText ?? ''")


def test_reread_missed_same_stat_during_composition(apps):
    from test_composition import keyboard, compose, accept
    files = {JOURNAL: "- before\n- trip to\n"}
    ime = "IME_ROOT" in os.environ
    app = keyboard(apps, files) if ime else start(apps, files)
    a, b = app.main, second_window(app)
    end_of(a, "trip to")
    a.type("!")
    has(app, ["before", "trip to!"])
    choose(b, "Read all files again")
    end_of(a, "trip to!")
    # Write through a name outside the watched tree, preserving inode, length and mtime.
    path = app.graph / JOURNAL
    alias = apps.folder / "outside"
    os.link(path, alias)
    if ime:
        compose(app, "ja", a)
    else:
        # Same events as test_kept_place on machines without a keyboard service.
        a.js("document.activeElement.dispatchEvent(new CompositionEvent('compositionstart',{bubbles:true}))")
        a.type("x")
        shows(app, a, ["before", "trip to!x"])
    stamp = path.stat()
    alias.write_bytes(path.read_bytes().replace(b"before", b"beyond"))
    os.utime(alias, ns=(stamp.st_atime_ns, stamp.st_mtime_ns))
    b.js("""document.querySelector('.picker input').dispatchEvent(new KeyboardEvent('keydown',
        {key:'Enter',code:'Enter',bubbles:true,cancelable:true}))""")
    app.wait(lambda: "beyond" in rows(a), "the foreign change")
    if ime:
        assert "にほん" in "".join(rows(a))
        accept(app, "ja")
        has(app, ["beyond", "trip to!日本"])
    else:
        shows(app, a, ["beyond", "trip to!x"])
        a.js("document.activeElement.dispatchEvent(new CompositionEvent('compositionend',{data:'x',bubbles:true}))")
        has(app, ["beyond", "trip to!x"])
    a.press("ctrl+z")
    has(app, ["beyond", "trip to!"])


def notices(app):
    return app.main.js("document.querySelector('.notices')?.innerText ?? ''")


def test_it_is_said_when_all_are_read(apps):
    app = start(apps, {JOURNAL: "- hello\n", **{f"pages/p{n}.md": f"- page {n}\n" for n in range(100)}})
    closed, typed = app.graph / "pages/p7.md", "hello"
    end_of(app.main, typed)
    for sentence in ["All files have been read again.", "but for these, which can't be read: p7"]:
        choose(app.main, "Read all files again")
        app.press("Return")
        app.wait(lambda: sentence in notices(app), sentence)
        app.type("x")  # the cursor is at the end of today
        typed += "x"
        shows(app, app.main, [typed])
        assert sentence in notices(app), "a letter typed just then does not take it away"
        closed.chmod(0)
    closed.chmod(0o600)


def test_closed_folder_is_not_deletion(apps):
    app = start(apps, "- still here\n")
    folder = (app.graph / JOURNAL).parent
    folder.chmod(0)
    try:
        choose(app.main, "Read all files again")
        app.press("Return")
        time.sleep(6)
        shows(app, app.main, ["still here"])
    finally:
        folder.chmod(0o700)


def dialog(app):
    choose(app.main, "Compare two devices")
    app.press("Return")
    app.wait(lambda: "Copy report" in app.main.js(DIALOG), "report controls")


def test_the_dialog_by_keys_alone(apps):
    app = start(apps, {JOURNAL: "- hello\n", "assets/film": ""})
    os.truncate(app.graph / "assets/film", 400 << 20)  # so that reading takes a moment; no room on the drive
    dialog(app)
    app.press("shift+Tab", "Return")
    app.wait(lambda: "Copied" in app.main.js(DIALOG), "the report is copied")
    assert app.main.js("document.activeElement.innerText") == "Copy report"
    app.press("Tab", "ctrl+v", "Tab", "Tab", "Return")
    app.wait(lambda: "All files match" in app.main.js(DIALOG), "the answer")
    app.press("shift+Tab", "Return")  # from "Compare files", where he still is, to "Close"
    app.wait(lambda: not app.main.js("!!document.querySelector('.dialog')"), "it is closed")


def copy_report(app):
    dialog(app)
    app.copy("waiting for report")
    app.main.click(".dialog button", text="Copy report")
    text = app.wait(lambda: (s := app.clipboard()) and s.startswith("{") and s, "report copied")
    return json.loads(text)


def test_a_long_report_is_copied(apps):
    app = start(apps, {JOURNAL: "- hello\n", **{f"assets/a picture of the garden {n}.png": "" for n in range(10000)}})
    dialog(app)
    app.main.click(".dialog button", text="Copy report")
    app.wait(lambda: "Copied" in app.main.js(DIALOG), "it is copied")


def compare(app, report, expected):
    w = app.main
    w.click(".dialog textarea")
    w.press("ctrl+a")
    w.paste(json.dumps(report, ensure_ascii=False))
    w.click(".dialog button", text="Compare files")
    app.wait(lambda: expected in w.js(DIALOG), expected)
    return w.js(DIALOG)


def test_report_unicode_binary_and_three_differences(apps):
    app = start(apps, {JOURNAL: "- neverInReport\n", "assets/中文/100% “a” 'b' \"c\".pdf": "old", "assets/there": "there"})
    report = copy_report(app)
    assert report["stable"] and set(report) == {"version", "stable", "files"}
    assert "neverInReport" not in str(report) and str(app.graph) not in str(report)
    compare(app, dict(report, files=report["files"][::-1]), "All files match")
    (app.graph / "assets/there").rename(app.graph / "assets/here")
    (app.graph / "assets/中文/100% “a” 'b' \"c\".pdf").write_bytes(bytes(range(256)) * 4096)
    result = compare(app, report, "Different")
    for title, path in [("Only here", "assets/here"), ("Only there", "assets/there"), ("Different", "assets/中文/100% “a” 'b' \"c\".pdf")]:
        assert re.search(title + r" \(1\)\s+" + re.escape(path), result), result
    if folder := os.environ.get("PICTURES"):
        app.settle()
        app.picture(pathlib.Path(folder, "reread.png"))


def test_equal_but_changed_or_unread_never_matches(apps):
    app = start(apps, "- hello\n", save_ms=12000)
    report = copy_report(app)
    assert "All files match" not in compare(app, dict(report, stable=False), "on the other device")
    app.press("Escape")
    end_of(app.main, "hello")
    app.type("!")
    pending = copy_report(app)
    assert not pending["stable"]
    assert "All files match" not in compare(app, report, "this device")


def test_pasted_duplicate_and_traversal_are_data(apps):
    app = start(apps, "- private\n")
    report = copy_report(app)
    row = report["files"][0]
    for bad in [[row, row], [["../outside", row[1]]], [["/etc/passwd", row[1]]], [[JOURNAL, "bad"]]]:
        compare(app, dict(report, files=bad), "Invalid report")
    for bad in [dict(report, version=2), dict(report, surprise="x"), [1, True, []]]:
        compare(app, bad, "Invalid report")
    assert app.read(JOURNAL) == "- private\n"


def test_unreadable_or_linked_file_is_not_equal(apps):
    app = start(apps, {JOURNAL: "- hello\n", "assets/photo": "not a note"})
    report = copy_report(app)
    photo = app.graph / "assets/photo"
    photo.chmod(0)
    try:
        assert "All files match" not in compare(app, report, "on this device")
    finally:
        photo.chmod(0o600)
    app.press("Escape")
    outside = apps.folder / "outside"
    outside.mkdir()
    (outside / "never-disclose").write_text("private")
    (app.graph / "assets/linked").symlink_to(outside)
    linked = copy_report(app)
    assert not linked["stable"]
    assert linked["files"] == report["files"]
    assert "never-disclose" not in str(linked)


def test_a_page_whose_file_cannot_be_read_says_so_and_takes_no_letters(apps):
    """S174: never shown as empty, never written"""
    graph = apps.graph({JOURNAL: "- see [[Shut]]\n", "pages/Shut.md": "- old words\n"})
    shut = graph / "pages/Shut.md"
    shut.chmod(0)
    app = boot(apps, graph)
    w = app.main
    shows(app, w, ["see Shut"])
    w.click(".mark.PageLink")
    said = "document.querySelector('.only-read')?.innerText ?? ''"
    app.wait(lambda: "can't be read" in w.js(said), "why nothing stands there")
    w.click(".cm-content")
    w.type("lost")
    still(app)
    assert "lost" not in "".join(rows(w))
    shut.chmod(0o600)
    shows(app, w, ["old words"])
    assert w.js(said) == ""
    end_of(w, "old words")
    w.type("!")
    app.wait(lambda: shut.read_text() == "- old words!\n", "now it is written")
