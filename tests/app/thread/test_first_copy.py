"""The copy of somebody's folder before Tine writes there for the first time (chapter 12; design/14, M7)."""
import os, pathlib, time

import pytest

from app import wait
from test_delete import command
from tinekit import *

PNG = bytes.fromhex("89504e470d0a1a0a0000000d4948445200000001000000010806000000" "1f15c4890000000d49444154789c6360f8cfc000000301010018dd8db00000000049454e44ae426082")
FILES = {JOURNAL: "- one\n", "pages/a.md": "- about a ![x](../assets/0.png)\n", "logseq/config.edn": "{:meta/version 1}\n", "logseq/custom.css": "/* his */\n"}
LEFT_OUT = {".git/config": "[core]\n", "logseq/bak/pages/a/old.md": "- old\n", "logseq/.recycle/gone.md": "- gone\n"}


def graph_of(apps, pictures=3, notes=0, size=0):
    graph = apps.graph({**FILES, **LEFT_OUT, **{f"pages/n{n}.md": f"- note {n}\n" for n in range(notes)}})
    (graph / "assets").mkdir()
    for n in range(pictures):
        (graph / f"assets/{n}.png").write_bytes(PNG + bytes(size))
    return graph


def open_it(apps, graph, home=None, **env):
    return boot(apps, graph, home=home, TINE_TEST_COPY="yes", **env)


def tree(folder):
    """all files and links there, without what Tine leaves out or makes itself"""
    out = {}
    for path in sorted(pathlib.Path(folder).rglob("*")):
        way = str(path.relative_to(folder))
        if way.startswith((".git/", "logseq/bak/", "logseq/.recycle/", "logseq/.tine-tmp", "logseq/tine-graph-id")):
            continue
        if path.is_symlink():
            out[way] = os.readlink(path)
        elif path.is_file():
            out[way] = path.read_bytes()
    return out


def copies(app, name="*-first-copy"):
    return sorted((app.home.folder / "data").rglob(name))


def said(w):
    return w.js("document.querySelector('.notices')?.innerText ?? ''")


def is_told(app, w=None):
    app.wait(lambda: "Tine copied your notes" in said(w or app.main), "it says where the copy is")


def picture(app, name):
    if folder := os.environ.get("PICTURES"):
        app.main.settle()
        time.sleep(0.35)
        app.picture(pathlib.Path(folder, f"{name}.png"))


def put_away(w):
    w.click(".notices button", text="OK")


@pytest.mark.parametrize("look", ["light", "dark"])
def test_the_first_time_and_never_again(apps, look):
    graph = graph_of(apps)
    before = tree(graph)
    app = open_it(apps, graph, **({"GTK_THEME": "Adwaita:dark"} if look == "dark" else {}))
    is_told(app)
    [copy] = copies(app)
    picture(app, f"first-copy-{look}")
    assert str(copy) in said(app.main), "where it is"
    assert tree(copy) == before, "all of it, byte for byte"
    assert not any((copy / out).exists() for out in (".git", "logseq/bak", "logseq/.recycle", "logseq/.tine-tmp", "logseq/tine-graph-id"))
    assert not copies(app, "*.unfinished") + copies(app, "*-first-copy.next")
    if look == "dark":
        return
    end_of(app.main, "one")
    app.type(" more")
    has(app, ["one more"])
    assert app.close() == 0

    app = open_it(apps, graph, home=app.home)  # he has not put the sentence away
    is_told(app)
    other = second_window(app)
    is_told(app, other)
    put_away(other)
    app.wait(lambda: not said(app.main) and not said(other), "it goes in every window")
    app.settle()
    other.close()
    assert app.close() == 0

    app = open_it(apps, graph, home=app.home)
    end_of(app.main, "one more")
    app.type("!")
    has(app, ["one more!"])
    assert not said(app.main)
    assert copies(app) == [copy] and tree(copy) == before, "the old one as it was, and no new one"


def test_without_room_he_goes_on_without(apps):
    graph = graph_of(apps)
    app = open_it(apps, graph, TINE_TEST_COPY_ROOM=0)
    app.wait(lambda: "can’t yet" in said(app.main), "it says that there is no room")
    assert "The drive is full" in said(app.main)
    end_of(app.main, "one")
    app.type(" more")
    app.wait(lambda: rows(app.main)[0] == "one more", "he writes")
    picture(app, "first-copy-no-room")
    time.sleep(2)
    assert app.read(JOURNAL) == "- one\n", "nothing is written before he has said so"
    assert not (graph / "logseq/tine-graph-id").exists() and not (graph / "logseq/.tine-tmp").exists()
    assert "OK" not in said(app.main).split(), "it can't be put away"
    app.main.click(".notices button", text="Go on without the copy")
    has(app, ["one more"])
    app.wait(lambda: not said(app.main), "it goes")
    assert app.close() == 0
    app = open_it(apps, graph, home=app.home)
    end_of(app.main, "one more")
    app.type("!")
    has(app, ["one more!"])
    assert not said(app.main) and not copies(app, "*-first-copy*"), "never asked again, and nothing of it takes room"


def test_without_room_for_the_attachments_the_notes_are_saved(apps):
    graph = graph_of(apps, size=1 << 20)
    app = open_it(apps, graph, TINE_TEST_COPY_ROOM=(200 << 20) + 100_000)
    app.wait(lambda: "can’t copy the attachments yet" in said(app.main), "it says so")
    [begun] = copies(app, "*.unfinished")
    assert (begun / JOURNAL).read_text() == "- one\n" and not copies(app)
    end_of(app.main, "one")
    app.type(" more")
    has(app, ["one more"])
    assert app.close() == 0
    app = open_it(apps, graph, home=app.home)  # there is room now
    is_told(app)
    [copy] = copies(app)
    assert tree(copy) == {**tree(graph), JOURNAL: b"- one\n"}


@pytest.mark.parametrize("stage", ["notes", "attachments"])
def test_broken_off_in_the_middle(apps, stage):
    graph = graph_of(apps, pictures=20, notes=20 if stage == "notes" else 0)
    before = tree(graph)
    app = open_it(apps, graph, TINE_TEST_COPY_MS=400)
    end_of(app.main, "one")
    app.type(" more")
    begun = lambda: [p for f in copies(app, "*.unfinished") for p in tree(f)]
    if stage == "notes":
        app.wait(lambda: len(begun()) > 5, "some notes are copied")
        time.sleep(1.5)  # what was typed is in the log
        assert app.read(JOURNAL) == "- one\n", "not before all notes are copied"
    else:
        app.wait(lambda: sum(p.endswith(".png") for p in begun()) > 3, "some pictures are copied")
        has(app, ["one more"])  # he doesn't wait for the pictures
    app.kill()
    assert not copies(app) and len(begun()) < len(before), "it isn't shown as a whole one"
    app = open_it(apps, graph, home=app.home)
    is_told(app)
    [copy] = copies(app)
    assert tree(copy) == before
    has(app, ["one more"])
    assert not copies(app, "*.unfinished")


def test_closed_in_the_middle(apps):
    """he doesn't wait for the copy, and what he typed is in its file the next time, after the copy"""
    graph = graph_of(apps, pictures=60)
    before = tree(graph)
    app = open_it(apps, graph, TINE_TEST_COPY_MS=400)
    end_of(app.main, "one")
    app.type(" more")
    app.wait(lambda: rows(app.main)[0] == "one more", "he has typed")
    assert app.close() == 0
    assert not copies(app) and copies(app, "*.unfinished"), "60 pictures are not waited for, nor is it shown as a whole one"
    app = open_it(apps, graph, home=app.home)
    is_told(app)
    has(app, ["one more"])
    [copy] = copies(app)
    assert tree(copy) == before


def test_links_and_what_cannot_be_read(apps, tmp_path):
    outside = tmp_path / "elsewhere"
    outside.mkdir()
    (outside / "b.png").write_bytes(PNG)
    graph = graph_of(apps)
    (graph / "assets/out").symlink_to(outside)
    (graph / "assets/within.png").symlink_to(graph / "assets/0.png")
    (graph / "assets/locked.png").write_bytes(PNG)
    (graph / "assets/locked.png").chmod(0)
    app = open_it(apps, graph)
    is_told(app)
    [copy] = copies(app)
    assert os.readlink(copy / "assets/out") == str(outside)
    assert (copy / "assets/within.png").resolve() == (copy / "assets/0.png").resolve(), "it stays within the copy"
    text = said(app.main)
    assert "assets/out" in text and "assets/locked.png" in text and "assets/within.png" not in text, text
    picture(app, "first-copy-links")


def test_none_of_an_empty_folder(apps):
    app = open_it(apps, apps.graph({}))
    app.type("first")
    has(app, ["first"])
    assert not said(app.main) and not copies(app)


def test_none_of_the_guide(apps):
    app = open_it(apps, graph_of(apps))
    is_told(app)
    put_away(app.main)
    guide = app.new_window(lambda: command(app.main, "open the guide"))
    app.wait(lambda: rows(guide), "the Guide is there")
    time.sleep(1)
    assert "Tine copied" not in said(guide) and len(copies(app)) == 1


def test_a_command_waits_for_it_too(apps, cli):
    """in a folder that no window has opened; the next window says where the copy is"""
    graph = graph_of(apps, notes=20)
    before = tree(graph)
    tine = cli(graph, TINE_TEST_COPY="yes", TINE_TEST_COPY_MS=50)
    code, _, err = tine("add", "from outside", "--page", "a")
    assert code == 0, err
    wait(lambda: "from outside" in (graph / "pages/a.md").read_text(), "it is saved")
    [copy] = [p for p in pathlib.Path(tine.env["XDG_DATA_HOME"]).rglob("*-first-copy*")]
    assert (copy / "pages/a.md").read_bytes() == before["pages/a.md"]
    said = [err]  # or a later one, if it wasn't whole yet when the first ended
    wait(lambda: said[-1] or said.append(tine("page", "show", "a")[2]), "it says where the copy is")
    [copy] = pathlib.Path(tine.env["XDG_DATA_HOME"]).rglob("*-first-copy")
    assert str(copy) in said[-1]
    assert tine("page", "show", "a")[2] == "", "once"


def test_a_command_says_why_nothing_is_saved(apps, cli):
    graph = graph_of(apps)
    code, _, err = cli(graph, TINE_TEST_COPY="yes", TINE_TEST_COPY_ROOM=0)("add", "from outside", "--page", "a", limit=40)
    assert code == 8 and "copies the folder before" in err and "The drive is full" in err, err
    assert (graph / "pages/a.md").read_text() == FILES["pages/a.md"]


def test_the_website_of_a_query_waits_for_it_too(apps, cli):
    """it goes into the graph past the store, and comes first in a folder that nobody has opened"""
    graph = graph_of(apps, notes=40)
    (graph / "pages/task.md").write_text("- TODO this\n")
    tine = cli(graph, TINE_TEST_COPY="yes", TINE_TEST_COPY_MS=50)
    tine.ok("export", "query", "--query", "(task TODO)", "--name", "q")
    assert (graph / "published-queries/q/index.html").is_file()
    [copy] = pathlib.Path(tine.env["XDG_DATA_HOME"]).rglob("*-first-copy*")
    assert (copy / "pages/n39.md").is_file() and not (copy / "published-queries").exists()
