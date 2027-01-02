"""The driver's own tests, against probe/."""
import os, pathlib, signal, subprocess, sys, textwrap

import pytest

from app import Session, drop_old, real_root, wait, webkit
from reaper import marked


@pytest.fixture
def app(apps, probe_conf):
    return apps.start(probe_conf, apps.graph({"note.md": "abc"}))


def last_log(app):
    lines = app.text("#log").strip().splitlines()
    return lines[-1] if lines else ""


def test_keys_are_real_and_text_reaches_the_file(app):
    app.click("#ta", at=(0.9, 0.9))
    app.press("End")
    app.type(" Hello, W! é ž 日 € {[(\"'\\`~^|)]}")
    text = "abc Hello, W! é ž 日 € {[(\"'\\`~^|)]}"
    app.wait(lambda: app.read("note.md") == text, "the text is in the file")
    assert app.value("#ta") == text
    assert "trusted=true" in app.text("#log") and "trusted=false" not in app.text("#log")


def test_more_unusual_letters_than_the_keyboard_has_free_keys(app):
    """a key gets another meaning only after the app has read what it meant before"""
    app.click("#ta", at=(0.9, 0.9))
    app.press("End")
    text = "éžřščďťňůĂăĄąĆćĈĉĊċČĎĐđĒēĔĕĖėĘęĚěĜĝĞğĠġĢģĤĥĦħĨĩĪīĬĭ" * 2
    app.type(text)
    app.wait(lambda: app.read("note.md") == "abc" + text, "the text is in the file")


def test_it_runs_with_the_webkit_that_the_result_names(app):
    """that of tests/app/webkit, or this computer's own where APP_WEBKIT=system asks for it"""
    which, before = webkit()
    library = next(line.split()[-1] for line in pathlib.Path(f"/proc/{app.pid}/maps").read_text().splitlines() if "libwebkit2gtk-4.1.so" in line)
    used = pathlib.Path(f"/proc/{app.pid}/root{library}")
    newer = [f for f in real_root().glob(".toolchain/debian13-*/usr/lib/x86_64-linux-gnu/libwebkit2gtk-4.1.so.0.*") if used.samefile(f)]
    assert bool(newer) == bool(before), which
    assert app.processes()[0] == app.pid


def test_named_keys_and_combinations(app):
    app.click("#ta")
    for combo, seen in [("Enter", "keydown Enter Enter"), ("ctrl+shift+k", "keydown K KeyK ctrl shift"), ("alt+Up", "keydown ArrowUp ArrowUp alt"),
                        ("Tab", "keydown Tab Tab"), ("Escape", "keydown Escape Escape"), ("ctrl++", "keydown + Equal ctrl shift")]:
        app.press(combo)
        app.wait(lambda: last_log(app) == seen + " trusted=true", f"{combo} arrives as {seen}")


def test_caret_and_selection_in_a_field(app):
    app.click("#ta", at=(0.9, 0.9))
    app.press("Home", "Right", "shift+Right", "shift+Right")
    app.wait(lambda: app.focus().get("selected") == "bc", "two letters selected")
    f = app.focus()
    assert (f["tag"], f["id"], f["start"], f["end"], f["backward"], f["window"]) == ("textarea", "ta", 1, 3, False, True)


def test_caret_in_editable_html(app):
    app.click("#ce")
    app.type("one two")
    app.press("shift+Left", "shift+Left", "shift+Left")
    app.wait(lambda: app.focus().get("selected") == "two", "the word selected")
    f = app.focus()
    assert (f["id"], f["value"], f["start"], f["end"], f["backward"]) == ("ce", "one two", 4, 7, True)


def test_single_double_and_triple_clicks_stay_apart(app):
    app.js("(window.details = [], addEventListener('mousedown', e => details.push(e.detail), true), 0)")
    for count in (1, 1, 2, 1, 3, 1):
        app.click("#ce", count=count)
    app.wait(lambda: len(app.js("details")) == 9, "nine presses")
    assert app.js("details") == [1, 1, 1, 2, 1, 1, 2, 3, 1]


def test_click_on_text_and_with_a_modifier(app):
    app.js("(window.got = null, document.getElementById('box').addEventListener('click', e => got = [e.altKey, e.ctrlKey]), 0)")
    app.click(text="drag", mods=("alt",))
    app.wait(lambda: app.js("got") == [True, False], "alt+click on the word")


def test_click_waits_until_nothing_covers_the_target(app):
    app.js("(function () { const c = document.createElement('div'); c.style = 'position:fixed;inset:0'; document.body.append(c);"
           " setTimeout(() => c.remove(), 300); })()")
    app.click("#ce")
    app.wait(lambda: app.focus()["id"] == "ce", "the click got through")


def test_drag(app):
    app.drag("#box", "#drop")
    app.wait(lambda: last_log(app) == "dropped", "the box was dropped on the target")


def test_drag_selects_text(app):
    app.click("#ce")
    app.type("select me")
    app.wait(lambda: app.text("#ce") == "select me")
    app.drag({"selector": "#ce", "text": "select", "at": (0, 0.5)}, {"selector": "#ce", "text": "select", "at": (1, 0.5)})
    app.wait(lambda: app.focus().get("selected") == "select", "the drag selected the word")


def test_paste_from_another_program(app):
    app.click("#ta", at=(0.9, 0.9))
    app.press("End")
    app.paste(" pasted\n- líst", html="<ul><li>x</li></ul>")
    app.wait(lambda: app.read("note.md") == "abc pasted\n- líst", "the pasted text is saved")
    assert 'paste " pasted\\n- líst" trusted=true' in app.text("#log")


def test_copy_from_the_app(app):
    app.click("#ta")
    app.press("ctrl+a", "ctrl+c")
    app.wait(lambda: app.clipboard() == "abc", "the app's copy can be read")


def test_middle_button_pastes_the_primary_selection(app):
    app.copy("primary ", selection="PRIMARY")
    app.click("#ce", button=2)
    app.wait(lambda: app.text("#ce").strip() == "primary")


def test_two_windows(app):
    second = app.new_window(lambda: app.click("#new"))
    first = app.main
    assert [w.title for w in app.windows()] == ["probe", "probe 2"]
    assert first.page.key != second.page.key
    second.click("#ce")
    second.type("in the second")
    first.click("#ce")
    first.type("in the first")
    app.wait(lambda: second.text("#ce") == "in the second" and first.text("#ce") == "in the first", "each got its own")
    assert first.focus()["window"] and not second.focus()["window"]
    second.press("x")
    assert second.focus()["window"]
    app.wait(lambda: second.text("#ce") == "in the secondx", "keys follow the window")
    second.close()
    app.wait(lambda: len(app.windows()) == 1, "the second window is gone")
    app.wait(lambda: "close w2" in app.read("events.log"), "the app was asked politely")


def test_settle_lets_a_test_say_that_nothing_happened(app):
    app.click("#ta")
    app.press("F5")
    app.settle()
    assert app.read("note.md") == "abc" and app.value("#ta") == "abc"


def test_close_politely(app):
    assert app.close() == 0
    assert "close main" in app.read("events.log")
    wait(lambda: not app.processes(), "nothing of the app is left")


def test_kill_hard_and_start_again(apps, probe_conf, app):
    app.click("#ta", at=(0.9, 0.9))
    app.press("End", "d")
    app.wait(lambda: app.read("note.md") == "abcd")
    app.kill()
    assert app.proc.returncode == -signal.SIGKILL and not app.processes()
    assert "close" not in app.read("events.log")
    again = apps.start(probe_conf, app.graph, home=app.home)
    assert again.value("#ta") == "abcd"


def test_two_processes_on_one_graph(apps, probe_conf):
    graph, home = apps.graph({"note.md": "start"}), apps.home()
    a = apps.start(probe_conf, graph, home=home)
    b = apps.start(probe_conf, graph, home=home)
    assert a.pid != b.pid and a.screen.name != b.screen.name
    for x, text in ((a, "A"), (b, "B")):
        x.click("#ta", at=(0.9, 0.9))
        x.press("End")
        x.type(text)
        x.wait(lambda: graph.joinpath("note.md").read_text() == "start" + text)
    assert a.focus()["window"] and b.focus()["window"]  # neither took the other's focus
    a.kill()
    b.type("!")
    b.wait(lambda: b.read("note.md") == "startB!", "the other one goes on")


def test_freeze_and_files_at_a_moment(app):
    app.click("#ta", at=(0.9, 0.9))
    app.press("End")
    with app.frozen():
        app.type("late")  # waits in the X server
        assert app.files()["note.md"] == b"abc"
    app.wait(lambda: app.read("note.md") == "abclate", "the keys arrive after the thaw")


def test_picture_and_evidence(app, tmp_path):
    app.picture(tmp_path / "p.png")
    assert (tmp_path / "p.png").read_bytes().startswith(b"\x89PNG")
    app.js("(console.warn('from the page'), 0)")
    app.wait(lambda: app.js("1") and any("from the page" in text for _, text in app.main.page.console), "the console is heard")
    app.evidence(tmp_path / "e")
    e = tmp_path / "e"
    assert {"screen.png", "app.log", "actions.txt", "notes.txt", "page0.txt", "page0.html", "console0.txt"} <= {p.name for p in e.iterdir()}
    assert "new window" in (e / "page0.txt").read_text() and "from the page" in (e / "console0.txt").read_text()
    assert (e / "graph/note.md").read_text() == "abc"


def test_an_app_that_ends_is_noticed_at_once(apps, probe_conf):
    bad = dict(probe_conf, cmd=[probe_conf["cmd"][0]])  # without a graph it panics
    broken = apps.start(bad, ready=False)
    assert broken.exit() != 0
    with pytest.raises(Exception, match="the app ended"):
        broken.ready()


def test_nothing_is_left_behind(apps, probe_conf):
    session = Session()
    session.start(probe_conf)
    folder, mark = session.folder, str(session.folder)
    assert len(marked("APPTEST_SESSION", mark)) >= 5  # screen, window manager, bus, app, web view
    session.close()
    assert not folder.exists() and not marked("APPTEST_SESSION", mark)


def test_nothing_is_left_behind_when_the_test_run_is_killed(probe_conf, tmp_path, monkeypatch):
    mark = f"nobody:{tmp_path.name}"
    monkeypatch.setenv("BUILD_RUN_ID", mark)
    script = tmp_path / "victim.py"
    script.write_text(textwrap.dedent(f"""
        import sys, time
        sys.dont_write_bytecode = True
        sys.path.insert(0, {str(pathlib.Path(__file__).parent)!r})
        from app import Session
        s = Session()
        s.start({probe_conf!r})
        print(s.folder, flush=True)
        time.sleep(600)
    """))
    victim = subprocess.Popen([sys.executable, str(script)], stdout=subprocess.PIPE, text=True)
    try:
        folder = victim.stdout.readline().strip()
        assert folder and marked("APPTEST_SESSION", folder)
    finally:
        for pid in marked("BUILD_RUN_ID", mark):  # so does bin/build when a run is ended
            os.kill(pid, signal.SIGTERM)
        victim.wait()
    wait(lambda: not os.path.exists(folder) and not marked("APPTEST_SESSION", folder), "the watcher cleans up")


def test_a_failing_test_keeps_its_evidence(tmp_path, probe_conf):
    here = pathlib.Path(__file__).parent
    inner = tmp_path / "test_fails.py"
    inner.write_text("def test_fails(apps, probe_conf):\n    apps.start(probe_conf)\n    assert False\n")
    (tmp_path / "conftest.py").write_text((here / "conftest.py").read_text().replace("pathlib.Path(__file__).resolve().parent", f"pathlib.Path({str(here)!r})"))
    run = subprocess.run([sys.executable, "-m", "pytest", "-q", "-p", "no:cacheprovider", str(inner)], capture_output=True, text=True, timeout=120)
    assert run.returncode == 1, run.stdout
    folder = pathlib.Path(run.stdout.split("picture, page text and logs: ")[1].split()[0])
    assert folder.parent == real_root() / "scratch/app-failures"
    assert (folder / "app0/screen.png").exists() and "new window" in (folder / "app0/page0.txt").read_text()


def test_what_failed_more_than_a_day_ago_goes_thirty_at_a_time(tmp_path):
    for n in range(40):
        (tmp_path / f"{n:02}/app0").mkdir(parents=True)
        if n > 2:
            os.utime(tmp_path / f"{n:02}", (1, 1))
    drop_old(tmp_path)
    assert sorted(os.listdir(tmp_path)) == ["00", "01", "02"] + [str(n) for n in range(33, 40)]


def test_a_start_without_a_window_keeps_where_it_waits(apps, tmp_path, monkeypatch):
    monkeypatch.setattr("app.LIMIT", 0.3)
    monkeypatch.setattr("app.LONGER", 0.3)
    with pytest.raises(TimeoutError, match="nor within 0.3 s more"):
        apps.start({"cmd": ["sleep", "60"]})
    apps.apps[0].evidence(tmp_path / "e")
    assert " sleep: S, hrtimer_nanosleep" in (tmp_path / "e/whereabouts.txt").read_text()


def test_a_run_has_four_apps_open_at_most(apps):
    begin = lambda: apps.start({"cmd": ["sleep", "60"]}, ready=False)
    first = [begin() for _ in range(4)][0]
    with pytest.raises(RuntimeError, match="it may have 4.*Close one"):
        begin()
    first.kill()
    begin()
