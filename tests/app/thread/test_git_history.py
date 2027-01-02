"""A history by itself with Git (chapter 14). Git itself reads what was made of it. These tests lie beneath a repository, so
each makes one of its own around the graph before anything is turned on."""
import json
import os
import pathlib
import re
import subprocess
import time

from test_frame import shows
from test_rename import DIALOG, command
from test_restore import FILES, begun
from test_settings import show
from tinekit import JOURNAL, boot, end_of, rows, still, write

NOTES = {JOURNAL: "- one [[Ferry]]\n- two\n", "pages/Ferry.md": "- ferry times\n- bus\n"}
# nothing of the settings of whoever runs the tests
ALONE = dict(os.environ, GIT_CONFIG_GLOBAL="/dev/null", GIT_CONFIG_NOSYSTEM="1", GIT_OPTIONAL_LOCKS="0")


def git(graph, *args):
    return subprocess.run(["git", *args], cwd=graph, env=ALONE, check=True, capture_output=True, text=True).stdout


def subjects(graph):
    return git(graph, "log", "--format=%s").splitlines()


def check(graph, but=""):
    """the last commit is what stands on the disk, the list agrees, and nothing is broken"""
    assert git(graph, "status", "--porcelain", "-uall") == but
    git(graph, "fsck", "--strict")


def own(graph):
    git(graph, "init", "-b", "main")
    assert pathlib.Path(git(graph, "rev-parse", "--show-toplevel").strip()) == graph.resolve()


def launch(apps, files=NOTES):
    graph = apps.graph(files)
    own(graph)
    app = boot(apps, graph)
    app.wait(lambda: rows(app.main), "today")
    return app


def dialog(w):
    return w.js("document.querySelector('.git-history')?.innerText ?? ''")


def has(app, words, limit=20):
    app.wait(lambda: words in dialog(app.main), words, limit)


def every(w, seconds):
    w.js(f"""(() => {{ const list = document.querySelector('.git-history select');
        list.value = {json.dumps(str(seconds))}; list.dispatchEvent(new Event('change', {{ bubbles: true }})); }})()""")


def turn_on(app, seconds=86400):
    w = app.main
    command(w, "git history")
    has(app, f"Repository {app.graph.resolve()}, branch ")
    every(w, seconds)
    w.click(".git-history button.yes")
    has(app, "The history takes")
    has(app, "Tine has added to .gitignore: .syncthing.*, logseq/.recycle, logseq/.tine-*")
    check(app.graph)
    w.press("Escape")
    app.wait(lambda: not dialog(w), "it closes")


def picture(app, name):
    if folder := os.environ.get("PICTURES"):
        time.sleep(0.5)
        app.picture(pathlib.Path(folder, f"{name}.png"))


def test_on_by_a_word_and_off_again(apps):
    app = launch(apps)
    graph, w = app.graph, app.main
    show(app, w, "Git history")
    w.click(".extra", text="Git history")  # found by the words, it leads to the page of its kind
    w.click(".acts button", text="Git history")
    has(app, f"Repository {graph.resolve()}, branch main.")
    has(app, "There is no commit yet.")
    picture(app, "off")
    assert not (graph / ".gitignore").exists() and git(graph, "status", "--porcelain", "-uno") == ""
    every(w, 10)
    has(app, "This makes very many commits.")
    w.click(".git-history button.yes")
    has(app, "Last commit: Tine: initial graph")
    has(app, "Tine has added to .gitignore")
    picture(app, "on")
    assert subjects(graph) == ["Tine: initial graph"], "one, with .gitignore in it"
    assert git(graph, "log", "-1", "--format=%an %ae") == "Tine user user@tine.invalid\n"
    check(graph)
    w.press("Escape", "Escape")
    end_of(w, "two")
    w.type("!")
    app.wait(lambda: "- two!" in git(graph, "show", "HEAD:" + JOURNAL), "after a pause", 30)
    check(graph)
    command(w, "git history")
    w.click(".git-history", text="Turn off")
    app.wait(lambda: "Turn off" not in dialog(w), "off")
    w.press("Escape")
    last = git(graph, "rev-parse", "HEAD")
    end_of(w, "two!")
    w.type(" text")
    app.close()
    assert git(graph, "rev-parse", "HEAD") == last
    assert "two! text" in graph.joinpath(JOURNAL).read_text()


def test_closing_commits_and_another_device_does_not(apps):
    app = launch(apps)
    graph, home = app.graph, app.home
    turn_on(app)
    end_of(app.main, "two")
    app.type(" last")
    app.close()
    assert "two last" in git(graph, "show", "HEAD:" + JOURNAL)
    check(graph)
    last = git(graph, "rev-parse", "HEAD")
    other = boot(apps, graph)
    other.wait(lambda: "two last" in rows(other.main), "the other device")
    (graph / ".outside").write_bytes(b"other")
    other.close()
    assert git(graph, "rev-parse", "HEAD") == last
    back = boot(apps, graph, home=home)
    back.wait(lambda: "two last" in rows(back.main), "the first device")
    back.close()
    assert git(graph, "show", "HEAD:.outside") == "other"
    check(graph)


def test_what_is_prepared_otherwise_stops_it_with_a_word(apps):
    app = launch(apps)
    graph, w = app.graph, app.main
    turn_on(app)
    path = graph / "pages/Ferry.md"
    path.write_text("- prepared\n")
    git(graph, "add", "pages/Ferry.md")
    path.write_text("- later\n")
    command(w, "commit the notes now")
    app.wait(lambda: "You have prepared pages/Ferry.md" in w.js("document.body.innerText"), "why it waits")
    picture(app, "waits")
    assert git(graph, "show", ":pages/Ferry.md") == "- prepared\n" and path.read_text() == "- later\n"
    git(graph, "add", "pages/Ferry.md")
    command(w, "commit the notes now")
    app.wait(lambda: "You have prepared" not in w.js("document.body.innerText"), "the word goes")
    assert git(graph, "show", "HEAD:pages/Ferry.md") == "- later\n"
    check(graph)


def test_the_repository_around_is_named_and_keeps_what_is_prepared_in_it(apps):
    project = apps.graph({"code.c": "int one;\n", "other.c": "int two;\n", **{"notes/" + name: text for name, text in NOTES.items()}})
    own(project)
    git(project, "add", "code.c", "other.c")
    git(project, "-c", "user.name=Me", "-c", "user.email=me@example.org", "commit", "-m", "mine")
    (project / "code.c").write_text("int three;\n")
    git(project, "add", "code.c")
    (project / "other.c").write_text("int four;\n")
    before = git(project, "status", "--porcelain", "--", "*.c")
    app = boot(apps, project / "notes")
    assert not (project / "notes/logseq/tine-graph-id").exists(), "nothing for others' next commit"
    w = app.main
    app.wait(lambda: rows(w), "today")
    command(w, "git history")
    has(app, f"These notes lie inside another repository, {project.resolve()}, and the commits will go there, into its branch main.")
    picture(app, "inside-another")
    assert subjects(project) == ["mine"]
    w.click(".git-history button.yes")
    has(app, "Tine has added to .gitignore")
    assert all(name.startswith("notes/") for name in git(project, "diff", "--name-only", "HEAD~1", "HEAD").splitlines())
    assert "notes/.gitignore" in git(project, "ls-tree", "-r", "--name-only", "HEAD").split()
    check(project, before)
    assert git(project, "show", ":code.c") == "int three;\n"


def test_its_own_repository_has_gone_and_then_a_rebase_is_open(apps):
    around = apps.graph({".keep": "", **{"notes/" + name: text for name, text in NOTES.items()}})
    graph = around / "notes"
    own(around)
    own(graph)
    app = boot(apps, graph)
    w = app.main
    app.wait(lambda: rows(w), "today")
    turn_on(app)
    (graph / ".git").rename(around / "away")
    command(w, "commit the notes now")
    notice = "document.querySelector('.notices')?.innerText ?? ''"
    app.wait(lambda: "in another repository than when" in w.js(notice), "why it waits")
    command(w, "git history")
    has(app, "in another repository than when")
    assert "the commits will go there" not in dialog(w) and f"Repository {around.resolve()}." in dialog(w)
    app.wait(lambda: "another repository" not in w.js(notice), "not said twice, over the dialog")
    picture(app, "gone")
    w.press("Escape")
    (around / "away").rename(graph / ".git")
    for name, text in [("one", "- 1\n"), ("two", "- 2\n")]:
        git(graph, "switch", "-c", name, "main")
        (graph / "pages/Ferry.md").write_text(text)
        git(graph, "-c", "user.name=Me", "-c", "user.email=me@example.org", "commit", "-am", name)
    subprocess.run(["git", "-c", "user.name=Me", "-c", "user.email=me@example.org", "rebase", "one"], cwd=graph, env=ALONE, capture_output=True)
    command(w, "git history")
    command_shown = "A merge, a rebase or the like is not finished."
    w.click(".git-history button.yes")
    has(app, command_shown)
    assert "branch ." not in dialog(w) and "no commit yet" not in dialog(w) and "Last commit: one" in dialog(w)
    picture(app, "rebase")


def test_a_repository_is_made_where_there_is_none(apps):
    # the repository around ignores the graph: so there is none for it, and a mistake would show
    around = apps.graph({".gitignore": "/notes/\n", **{"notes/" + name: text for name, text in NOTES.items()}})
    own(around)
    graph = around / "notes"
    app = boot(apps, graph)
    w = app.main
    app.wait(lambda: rows(w), "today")
    command(w, "git history")
    has(app, "These notes are in no Git repository yet.")
    picture(app, "none")
    assert not (graph / ".git").exists()
    w.click(".git-history button.yes")
    has(app, f"Repository {graph.resolve()}, branch ")
    has(app, "Tine has added to .gitignore")
    assert pathlib.Path(git(graph, "rev-parse", "--show-toplevel").strip()) == graph.resolve()
    check(graph)
    assert git(around, "status", "--porcelain", "-uall") == "?? .gitignore\n"


def test_an_act_has_a_commit_of_its_own(apps):
    app = launch(apps)
    graph, w = app.graph, app.main
    turn_on(app)
    w.click(".mark.PageLink")
    shows(app, w, ["ferry times", "bus"])
    (graph / ".unrelated").write_bytes(b"other")
    command(w, "rename this page")
    app.wait(lambda: "Rename Ferry" in w.js(DIALOG), "it asks")
    w.type("Boat")
    w.press("Return")
    app.wait(lambda: subjects(graph)[:2] == ['Rename page "Ferry" to "Boat"', "Tine: autosave"], "before and after", 20)
    check(graph)
    assert git(graph, "show", "HEAD^:.unrelated") == "other"
    assert git(graph, "show", "HEAD^:pages/Ferry.md") == (graph / "pages/Boat.md").read_text()
    assert git(graph, "show", "HEAD^:" + JOURNAL) == NOTES[JOURNAL]
    assert git(graph, "show", "HEAD:" + JOURNAL) == "- one [[Boat]]\n- two\n"
    assert set(git(graph, "diff", "--no-renames", "--name-only", "HEAD^", "HEAD").split()) == {JOURNAL, "pages/Ferry.md", "pages/Boat.md"}
    command(w, "delete this page")
    app.wait(lambda: "Delete Boat?" in w.js(DIALOG), "it asks")
    w.click("[role=dialog]", text="Delete the page")
    app.wait(lambda: subjects(graph)[0] == 'Delete page "Boat"', "deleted", 20)
    check(graph)
    assert git(graph, "diff", "--name-only", "HEAD^", "HEAD") == "pages/Boat.md\n"


def test_a_merge_has_both_pages_before_it(apps):
    app = launch(apps, {**NOTES, "pages/Boat.md": "- earlier\n"})
    graph, w = app.graph, app.main
    turn_on(app)
    w.click(".mark.PageLink")
    shows(app, w, ["ferry times", "bus"])
    command(w, "rename this page")
    app.wait(lambda: "Rename Ferry" in w.js(DIALOG), "it asks")
    w.type("Boat")
    w.press("Return")
    app.wait(lambda: "Merge the two?" in w.js(DIALOG), "a merge")
    w.click("[role=dialog] button.yes", text="Merge")
    app.wait(lambda: subjects(graph)[0] == 'Merge page "Ferry" into "Boat"', "merged", 20)
    check(graph)
    assert git(graph, "show", "HEAD^:pages/Ferry.md") == NOTES["pages/Ferry.md"]
    assert git(graph, "show", "HEAD^:pages/Boat.md") == "- earlier\n"
    assert "ferry times" in git(graph, "show", "HEAD:pages/Boat.md")


def test_a_restored_backup_has_its_own_with_the_styles(apps):
    app = begun(apps)
    graph, w = app.graph, app.main
    own(graph)
    turn_on(app)
    (graph / ".outside").write_bytes(b"other")
    command(w, "show the backups")
    app.wait(lambda: "Restore…" in w.js(DIALOG), "the backup")
    w.click("[role=dialog] li button", text="Restore…")
    app.wait(lambda: "Restore the backup of" in w.js(DIALOG), "it asks")
    w.click("[role=dialog] button.yes")
    app.wait(lambda: subjects(graph)[0].startswith("Restore backup "), "restored", 25)
    check(graph)
    for path, text in FILES.items():
        assert git(graph, "show", "HEAD:" + path) == text
    assert git(graph, "show", "HEAD^:logseq/custom.css") == "/* now */\n"
    assert git(graph, "show", "HEAD^:.outside") == "other"


def test_s019_twice_back_to_the_committed_page(apps):
    app = launch(apps)
    graph, w = app.graph, app.main
    turn_on(app)
    old = git(graph, "show", "HEAD:" + JOURNAL)
    end_of(w, "two", ["Return"])
    w.type("tonight: ferment")
    app.wait(lambda: "tonight: ferment" in app.read(JOURNAL), "on the disk")
    write(graph, JOURNAL, old)
    app.wait(lambda: app.read(JOURNAL).count("tonight: ferment") == 1, "kept once", 25)
    still(app)
    write(graph, JOURNAL, old)
    app.wait(lambda: len(rows(w, but_held=True)) == 2, "the second time stands", 25)
    assert still(app) == old
    (graph / ".outside").write_bytes(b"joined")
    command(w, "commit the notes now")
    app.wait(lambda: ".outside" in git(graph, "ls-tree", "--name-only", "HEAD"), "committed")
    assert git(graph, "show", "HEAD:" + JOURNAL) == old
    check(graph)


def test_s169_another_branch_while_one_types(apps):
    graph = apps.graph({JOURNAL: "- two\n"})
    own(graph)
    (graph / "pages").mkdir(exist_ok=True)
    for count, text in [(2000, "before"), (1600, "after")]:
        if text == "after":
            git(graph, "switch", "-c", "second")
        for i in range(count):
            (graph / f"pages/P{i}.md").write_text(f"- {text}\n")
        git(graph, "add", ".")
        git(graph, "-c", "user.name=Me", "-c", "user.email=me@example.org", "commit", "-m", text)
    git(graph, "switch", "main")
    app = boot(apps, graph)
    w = app.main
    app.wait(lambda: "two" in rows(w), "today", 45)
    turn_on(app, 10)
    old = git(graph, "rev-parse", "main")
    end_of(w, "two")
    w.type(" written")
    switching = subprocess.Popen(["git", "switch", "second"], cwd=graph, env=ALONE, stderr=subprocess.PIPE, text=True)
    w.type(" once")
    app.wait(lambda: "two written once" in rows(w), "typing while Git switches")
    said = switching.communicate()[1]
    assert switching.returncode == 0 or re.search("index.lock|would be overwritten", said), said
    branch = git(graph, "branch", "--show-current").strip()
    app.wait(lambda: "two written once" in git(graph, "show", "HEAD:" + JOURNAL), "one history after it", 60)
    assert git(graph, "show", "HEAD:" + JOURNAL).count("written") == 1
    if branch == "second":
        assert git(graph, "rev-parse", "main") == old
        assert git(graph, "show", "HEAD:pages/P1.md") == "- after\n"
    check(graph)
