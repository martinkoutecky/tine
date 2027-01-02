"""Backups that nobody asks for (chapter 12): one at each opening of a graph in which something changed."""
import json, random, time, zipfile

import pytest

from tinekit import *

pytestmark = pytest.mark.needs("window")


def backups(app):
    """the finished ones, the oldest first"""
    return sorted(p for p in app.home.folder.rglob("*.zip") if "backups" in p.parts)


def files_in(zip):
    """each compared with the checksums of the archive, and with what the backup says that it holds"""
    with zipfile.ZipFile(zip) as archive:
        assert archive.testzip() is None
        texts = {name: archive.read(name).decode() for name in archive.namelist()}
    said = json.loads(texts.pop("tine-backup.json"))
    assert sorted(f["path"] for f in said["files"]) == sorted(texts) and not said["missing"], said
    return texts


def test_one_at_each_opening(apps):
    app = start(apps, {JOURNAL: "- one\n", "pages/a.md": "- a page\n"})
    app.wait(lambda: len(backups(app)) == 1, "a backup after the opening")
    held = files_in(backups(app)[0])
    assert held[JOURNAL] == "- one\n" and held["pages/a.md"] == "- a page\n", held
    end_of(app.main, "one")
    app.type(" more")
    has(app, ["one more"])
    app.close()
    again = boot(apps, app.graph, home=app.home)
    again.wait(lambda: len(backups(again)) == 2, "another one, as something was typed")
    assert files_in(backups(again)[1])[JOURNAL] == "- one more\n"
    again.close()
    third = boot(apps, app.graph, home=app.home)
    third.settle()
    time.sleep(3)  # nothing shows that none is made
    assert len(backups(third)) == 2


def large():
    """100 MB that can't be packed much: a backup of it takes seconds"""
    words = random.Random(1)
    page = lambda: "".join(f"- {words.getrandbits(4000):x}\n" for _ in range(100))
    return {JOURNAL: "- one\n", **{f"pages/p{i}.md": page() for i in range(1000)}}


def half(app):
    return list(app.home.folder.rglob("*.zip.part"))


def test_nobody_waits_for_it(apps):
    files = large()
    app = start(apps, files)
    app.wait(lambda: half(app), "a backup is being made", 20)
    end_of(app.main, "one")
    app.type(" typed")
    has(app, ["one typed"])
    assert half(app) and not backups(app), "the backup was over too soon: make the graph larger"
    begun = time.time()
    app.close()
    assert time.time() - begun < 2, "it closes at once"
    for zip in backups(app):  # it may have been over just before the end; what has the name of a whole one is whole
        held = files_in(zip)
        assert held == {**held, **files, JOURNAL: held[JOURNAL]} and held[JOURNAL] in ("- one\n", "- one typed\n")


def test_killed_in_the_middle(apps):
    files = large()
    app = start(apps, files)
    app.wait(lambda: half(app), "a backup is being made", 20)
    app.kill()
    assert half(app) and not backups(app), "the kill came too late: make the graph larger"
    again = boot(apps, app.graph, home=app.home)
    again.wait(lambda: backups(again), "a whole one after the next opening", 40)
    held = files_in(backups(again)[0])
    assert held == {**held, **files} and not half(again)


def listed(w):
    return w.js("[...document.querySelectorAll('.backups li')].map((l) => l.innerText.replace(/\\s+/g, ' ').trim())")


def test_they_are_listed_with_what_is_wrong_with_them(apps, tmp_path):
    took = tmp_path / "took"
    (tmp_path / "xdg-open").write_text(f'#!/bin/sh\nprintf "%s\\n" "$@" >> {took}\n')
    (tmp_path / "xdg-open").chmod(0o755)
    app = start(apps, {JOURNAL: "- one\n", "pages/a.md": "- a page\n"})
    app.wait(lambda: len(backups(app)) == 1, "a backup after the opening")
    app.close()
    (whole,) = backups(app)
    (whole.parent / ("2020-01-01" + whole.name[10:])).write_bytes(whole.read_bytes()[:-40])
    again = boot(apps, app.graph, home=app.home, PATH=f"{tmp_path}:{os.environ['PATH']}")
    w = again.main
    w.press("ctrl+shift+p")
    w.type("show the backups")
    w.press("Return")
    again.wait(lambda: len(listed(w)) == 2, "both are listed")
    newest, broken = listed(w)
    held = len(files_in(whole))
    assert f" {held} file" + "s" * (held > 1) in newest and "Damaged" in broken and "2020-01-01" in broken, (newest, broken)
    assert w.js("(() => { const d = document.querySelector('.backups').closest('[role=dialog]'); return d.scrollWidth <= d.clientWidth })()"), "nothing sticks out"
    again.picture(os.environ.get("PICS", str(again.home.folder)) + "/backups.png")
    w.click(text="Show their folder")
    again.wait(lambda: took.exists() and took.read_text() == f"{whole.parent}\n", "the program for folders is asked")
    w.press("Escape")
    again.wait(lambda: not listed(w), "closed")


def test_so_many_are_kept_as_one_says(apps):
    from test_settings import press, show
    app = start(apps, {JOURNAL: "- one\n"})
    w = app.main
    app.wait(lambda: len(backups(app)) == 1, "the first")
    show(app, w, "backups")
    press(w, "So many backups are kept", "5")
    w.press("Escape")
    app.settle()
    for n in range(6):
        end_of(w, "one" if not n else f"w{n - 1}")
        app.type(f" w{n}")
        app.wait(lambda: f"w{n}" in app.read(JOURNAL), "saved")
        app.close()
        app = boot(apps, app.graph, home=app.home)
        w = app.main
        app.wait(lambda: rows(w) and f"w{n}" in files_in(backups(app)[-1])[JOURNAL], "another one")
    app.wait(lambda: len(backups(app)) == 5, "the oldest have gone")
