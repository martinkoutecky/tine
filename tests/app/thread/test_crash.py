"""Kills, the lock and its handing over, the next start (part 4 of the task; S032, S054, S197, S051 is with the compositions)."""
import os, random, stat, time

import pytest

from tinekit import *

pytestmark = pytest.mark.needs("window")
SEEDS = range(int(os.environ.get("KILL_SEEDS", 4 if FULL else 1)))


def restart(apps, app, **env):
    return boot(apps, app.graph, home=app.home, **env)


def test_s032_unsaved_text_meets_a_newer_file(apps):
    app = start(apps, "- v1\n")
    folder = app.graph / "journals"
    folder.chmod(0o500)  # the save cannot happen, as on a full disk
    try:
        end_of(app.main, "v1")
        app.press("BackSpace")
        app.type("2")
        shows(app, app.main, ["v2"])
        time.sleep(1.5)  # the log takes it within 0.3 s (D2)
        app.kill()
    finally:
        folder.chmod(0o700)
    write(app.graph, JOURNAL, "- v3\n")
    again = restart(apps, app)
    again.wait(lambda: sorted(outline(again.read(JOURNAL))) == ["v2", "v3"], "both stand on the page, neither over the other")
    shows(again, again.main, outline(again.read(JOURNAL)))


@pytest.mark.parametrize("before, erase, typed, theirs, wanted", [
    # another word than mine: theirs stands
    ("buy milk today", 0, " and eggs", "buy oat today and eggs", ["buy oat today and eggs"]),
    # the very word I had changed, just now: the file cannot say whether he had read mine, so both (Q20)
    ("buy milk", 4, "oats", "buy rice", ["buy oats", "buy rice"]),
    # I only added, and what I added is not in his: he had not read it, and both additions stand in the line (T6, T7)
    ("buy milk today", 0, " and eggs", "buy milk today and ham", None),
], ids=["another word", "the same word", "both add"])
def test_s054_a_crash_just_after_a_save(apps, before, erase, typed, theirs, wanted):
    app = start(apps, f"- {before}\n")
    end_of(app.main, before)
    if erase:
        app.press(*["BackSpace"] * erase)
    app.type(typed)
    has(app, [before[:len(before) - erase] + typed])
    app.kill()
    write(app.graph, JOURNAL, f"- {theirs}\n")
    again = restart(apps, app)
    if wanted is None:
        both = lambda: [("and eggs" in b, "ham" in b) for b in outline(again.read(JOURNAL))] == [(True, True)]
        again.wait(both, "one block with what each added")
        still(again)
        assert both(), again.read(JOURNAL)
        return
    has(again, wanted)
    assert outline(still(again)) == wanted
    if len(wanted) == 1:
        assert not any("eggs" in t for t in kept(app.home)), "no false unsaved entry"


@pytest.mark.parametrize("seed", SEEDS)
def test_kill_at_any_moment_also_in_recovery(apps, seed):
    chance = random.Random(seed)
    app = start(apps, "- start\n", save_ms=2000)
    typed = []
    for round_ in range(3 if FULL else 2):
        end_of(app.main, "start")
        for _ in range(chance.randrange(1, 6)):
            typed.append(word("q", len(typed)))
            app.type(" " + typed[-1])
            time.sleep(chance.random() * 0.3)
        time.sleep(1.0)  # what was typed before is in the log
        late = word("q", 9000 + round_)
        app.type(" " + late)
        time.sleep(chance.random() * 3)  # before the log, between log and swap, or after
        app.kill()
        for _ in range(chance.randrange(0, 3)):  # dies again while it goes on
            again = boot(apps, app.graph, home=app.home, ready=False, save_ms=2000)
            time.sleep(chance.random() * 2.5)
            again.kill()
        app = restart(apps, app, save_ms=2000)
        app.wait(lambda: all(w in app.read(JOURNAL) for w in typed), f"seed {seed}: every word is in the file: {typed}", 12)
        text = still(app)
        got = words_of(outline(text)[0])
        assert got[0] == "start" and len(outline(text)) == 1, text
        tail = [w for w in got[1:] if w not in typed]
        # of the last word, typed just before the kill, a beginning may be there and nothing else (ch12's first exception)
        assert all(late.startswith(t) for t in tail) and len(tail) <= 1, f"seed {seed}: {text!r}"
        assert [w for w in got[1:] if w in typed] == typed, f"seed {seed}: order or double: {text!r}"
        typed += tail  # whatever of the last word is there stays
        shows(app, app.main, outline(text))


@pytest.mark.parametrize("seed", SEEDS)
@pytest.mark.needs("serve")
def test_the_app_takes_the_lock_over_from_serve_during_work(apps, cli, seed):
    chance = random.Random(seed)
    graph = apps.graph({JOURNAL: "- start\n"})
    home = apps.home()
    tine = cli(graph)
    tine.env = dict(home.env)
    server = tine.serve()
    done, unsure, running = [], [], []

    def add():
        w = word("z", len(done) + len(unsure) + len(running))
        running.append((w, tine.start("add", w, "--journal")))

    for _ in range(3):
        add()
    app = boot(apps, graph, home=home)
    for _ in range(3):
        add()
    end_of(app.main, "start")
    typed = word("q", 1)
    app.type(" " + typed)
    for _ in range(3):
        add()
    for w, p in running:
        code = p.wait(15)
        assert code in (0, 4, 5, 8), (w, code, p.stderr.read())
        (done if code == 0 else unsure if code == 8 else []).append(w)
    assert server.wait(8) is not None, "serve ends once the app has the graph"
    assert '"app"' in tine.ok("--json", "status")
    add_late = word("z", 500)
    tine.ok("add", add_late, "--journal")
    done.append(add_late)
    time.sleep(chance.random() * 2)
    app.kill()
    after = word("z", 600)
    tine.ok("add", after, "--journal")  # nobody holds the graph now: the command line starts its own
    done.append(after)
    app = boot(apps, graph, home=home)
    app.wait(lambda: all(w in app.read(JOURNAL) for w in done + [typed]), "every word is there", 12)
    text = still(app)
    assert all(words_of(text).count(w) == 1 for w in done + [typed]) and all(words_of(text).count(w) <= 1 for w in unsure), text
    assert rows(app.main)[0].startswith("start " + typed)


@pytest.mark.needs("command line")
def test_s197_commands_while_the_app_starts_and_closes(apps, cli):
    graph = apps.graph({JOURNAL: "- start\n"})
    home = apps.home()
    tine = cli(graph)
    tine.env = dict(home.env)
    yes, no, maybe, running, said = [], [], [], [], {}

    def some(n):
        for _ in range(n):
            w = word("z", len(running))
            running.append((w, tine.start("add", w, "--journal")))
            time.sleep(0.03)

    some(5)
    app = boot(apps, graph, home=home, ready=False)
    some(5)
    app.ready()
    end_of(app.main, "start")
    typed = word("q", 1)
    app.type(" " + typed)
    some(5)
    app.main.close()
    some(5)
    assert app.exit(10) == 0
    for w, p in running:
        code = p.wait(15)
        said[w] = (code, p.stderr.read())
        (yes if code == 0 else maybe if code == 8 else no).append(w)
        assert code in (0, 4, 5, 6, 7, 8), said[w]
    tine.ok("add", "last", "--journal")
    text = (graph / JOURNAL).read_text()
    got = words_of(text)
    assert got.count(typed) == 1 and all(got.count(w) == 1 for w in yes), text
    wrong = [w for w in no if got.count(w)] + [w for w in maybe if got.count(w) > 1]
    assert not wrong, ({w: (got.count(w), *said[w]) for w in wrong}, text)


BROKEN = "Tine has broken down"


def test_the_core_breaks_down_under_a_window(apps, cli):
    """the window says so, keeps showing everything, takes nothing more, and all but the last wish is there at the next start"""
    app = start(apps, "- first\n- second\n", fault="%")
    end_of(app.main, "second")
    app.type(" and all this")
    shows(app, app.main, ["first", "second and all this"])
    time.sleep(0.5)  # the log takes it within 0.3 s (D2), from the letter's acceptance on and not from the key
    app.type("%")
    app.wait(lambda: BROKEN in str(notices(app.main)), "the window says it")
    seen = rows(app.main)
    assert seen[0] == "first" and seen[1].startswith("second and all this"), seen
    app.type("nobody saves this")
    time.sleep(0.5)
    assert rows(app.main) == seen
    code, _, err = cli(app.graph, app)("add", "from a command", "--journal")
    assert code != 0 and err, "the command must not say that it is done"
    app.kill()
    again = restart(apps, app)
    shows(again, again.main, ["first", "second and all this"])
    has(again, ["first", "second and all this"])


def test_a_page_breaks_serve(apps, cli):
    """T16: that page may only be read from then on, what was accepted is in its file, and the other pages go on"""
    graph = apps.graph({JOURNAL: "- first\n", "pages/a.md": "- one\n"})
    debug_only()
    tine = cli(graph)
    tine.env["TINE_TEST_FAULT_OVER"] = "%"
    p = tine.serve()
    tine.ok("add", "hundred %", "--journal")
    assert outline((graph / JOURNAL).read_text()) == ["first", "hundred %"]
    code, _, err = tine("add", "next", "--journal")
    assert code == 6 and "breaks down" in err, (code, err)
    tine.ok("add", "two", "--page", "a")
    assert outline((graph / "pages/a.md").read_text()) == ["one", "two"]
    assert p.poll() is None


def test_serve_breaks_down(apps, cli):
    """it ends, says no command is done that is not, and the next command starts another one"""
    graph = apps.graph({JOURNAL: "- first\n"})
    debug_only()
    tine = cli(graph)
    tine.env["TINE_TEST_FAULT"] = "%"
    p = tine.serve()
    code, _, err = tine("add", "hundred %", "--journal")
    assert code == 8 and err, (code, err)  # it was sent, so nobody can say that nothing was changed
    p.wait(LIMIT)
    del tine.env["TINE_TEST_FAULT"]
    tine.ok("add", "next", "--journal")
    assert outline((graph / JOURNAL).read_text()) == ["first", "next"]


@pytest.fixture
def unsaved_at_the_end(apps):
    """the last window is closed while a page can't be saved, so Tine asks (chapter 12)"""
    app = start(apps, "- one\n")
    folder = app.graph / "journals"
    folder.chmod(0o500)
    end_of(app.main, "one")
    app.type(" mine")
    shows(app, app.main, ["one mine"])
    app.main.close()
    app.wait(lambda: asks(app), "it asks before it ends")
    app.wait(lambda: asks(app)[0].js("document.activeElement?.localName") == "button", "one sees the question and can answer")
    app.wait(lambda: app.screen.active() == asks(app)[0].xid, "and it has the keyboard")  # the system gives it a moment after the window is there
    yield app, folder
    folder.chmod(0o700)


def asks(app):
    """the windows with a question; one that is just going has no title any more"""
    return [w for w in app.windows() if (title := w.title) and not title.endswith("Tine Next")]


def test_it_goes_back_when_a_page_is_not_saved(unsaved_at_the_end):
    app, folder = unsaved_at_the_end
    app.press("Return")
    app.wait(lambda: len(app.windows()) == 1 and not asks(app), "the window is there again")
    shows(app, app.main, ["one mine"])
    folder.chmod(0o700)
    has(app, ["one mine"])
    assert app.close() == 0


def test_the_question_whose_page_does_not_come(apps):
    """then a box of the system asks: Tine can be ended, and the window comes back"""
    debug_only()
    app = start(apps, "- one\n", TINE_TEST_QUESTION_HANGS="1")
    folder = app.graph / "journals"
    folder.chmod(0o500)
    try:
        end_of(app.main, "one")
        app.type(" mine")
        shows(app, app.main, ["one mine"])
        app.main.close()
        app.wait(lambda: asks(app), "it asks all the same")
        app.press("Escape")
        app.wait(lambda: len(app.windows()) == 1 and not asks(app), "the window is there again")
        shows(app, app.main, ["one mine"])
        app.main.close()
        app.wait(lambda: asks(app), "it asks again")
        app.press("Left", "Return")
        assert app.exit(20) == 0
    finally:
        folder.chmod(0o700)
    has(restart(apps, app), ["one mine"])


def test_it_ends_by_itself_once_all_is_saved(unsaved_at_the_end):
    app, folder = unsaved_at_the_end
    folder.chmod(0o700)
    assert app.exit(20) == 0
    assert outline(app.read(JOURNAL)) == ["one mine"]


def test_it_ends_all_the_same_and_saves_at_the_next_start(apps, unsaved_at_the_end):
    app, folder = unsaved_at_the_end
    app.press("Left", "Left", "Left", "Return")
    assert app.exit(20) == 0
    assert outline(app.read(JOURNAL)) == ["one"]
    folder.chmod(0o700)
    again = restart(apps, app)
    has(again, ["one mine"])


def test_what_was_copied_there_is_there_when_tine_has_ended(apps, unsaved_at_the_end):
    app, folder = unsaved_at_the_end
    app.press("Left", "Left", "Return")
    app.press("Left", "Return")
    app.wait(lambda: not app.windows(), "it has ended for the user")
    time.sleep(3)
    assert "- one mine" in app.clipboard()
    folder.chmod(0o700)
    again = restart(apps, app)  # the graph is free
    has(again, ["one mine"])
    assert "- one mine" in app.clipboard()
    app.copy("something else")
    assert app.exit(20) == 0


def test_long_runtime_path(apps, cli):
    graph = apps.graph({JOURNAL: "- hello\n"})
    runtime = graph.parent / ("x" * 110)
    runtime.mkdir(mode=0o700)
    code, _, error = cli(graph, XDG_RUNTIME_DIR=runtime)("pages")
    assert code == 5
    assert error.count("tine: internal:") == 1 and "shorter" in error and "XDG_RUNTIME_DIR" in error, error


def test_a_window_needs_no_socket(apps, cli):
    """other programs can't speak to it then, which it says; its lock still holds the graph, and what lies within it"""
    graph = apps.graph({JOURNAL: "- hello\n", "inner/pages/a.md": "- a\n"})
    runtime = graph.parent / ("y" * 110)
    runtime.mkdir(mode=0o700)
    app = boot(apps, graph, XDG_RUNTIME_DIR=str(runtime))
    app.wait(lambda: any("command line" in n for n in notices(app.main)), "it is said")
    end_of(app.main, "hello")
    app.main.type(" there")
    has(app, ["hello there"])
    assert cli(graph, app)("pages")[0] != 0, "nobody else has the graph"
    inner = apps.start(conf(), graph / "inner", home=app.home, ready=False)
    assert inner.exit(30) != 0, "two would write the same files"
    assert app.close() == 0
