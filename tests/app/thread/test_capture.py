"""The box for captures: over any program, what stands in it stays until it is filed, once (chapter 15; S055, S125; row 86)."""
import json, os, pathlib, subprocess, time

import pytest

from tinekit import *
from test_moving import cursor_is_painted
from test_settings import press as press_setting, show as show_settings

pytestmark = pytest.mark.needs("window")
CONFIG = "logseq/config.edn"


def capture_window(app):
    return next((w for w in app.windows() if "Quick capture" in w.title), None)


def run_capture(app, *extra, home=None, graph=None):
    """Runs `tine-next capture` in the app's home and X screen."""
    env = dict((home or app.home).env, **app.screen.env, TINE_NEXT_INSPECT="1")
    cmd = [TINE_BIN]
    if graph is not None:
        cmd += ["-g", str(graph)]
    cmd += ["capture", *extra]
    return subprocess.Popen(cmd, env=env, cwd=(home or app.home).folder,
                            stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)


def open_capture(app):
    """Opens the capture box via `tine-next capture` and waits until its editor is ready."""
    p = run_capture(app)
    box = app.wait(lambda: capture_window(app), "capture box appears", 15)
    box.page
    app.wait(lambda: box.js("document.querySelector('.capture .cm-content') !== null"), "capture editor is ready")
    assert p.wait(10) == 0, p.stderr.read()
    return box


def goes_to(app, box, page):
    """He names the page: Ctrl+K, as where he jumps to one."""
    box.press("ctrl+k")
    app.wait(lambda: box.js("document.activeElement.closest('.picker') !== null"), "the list of pages")
    box.type(page)
    box.press("Return")
    app.wait(lambda: page in box.text(".capture .to"), f"it goes to {page}")


def files(app, box, by="ctrl+Return"):
    box.press(by)
    app.wait(lambda: capture_window(app) is None, "it is filed, and the box has gone")


def test_the_box_holds_what_one_writes_and_nothing_of_a_page(apps):
    app = start(apps, {JOURNAL: "- morning\n"})
    box = open_capture(app)
    box.activate()
    app.wait(lambda: cursor_is_painted(app, box), "behind the bullet", 3)
    there = box.js("[...document.querySelector('.cm-content').children].filter((e) => e.getBoundingClientRect().height).map((e) => e.matches('.row'))")
    assert there == [True], "one block, and nothing under it"


def test_capture_files_to_today_without_moving_main(apps):
    """`tine-next capture` opens over the current program using last graph; nested outline lands on today; main window stays put; never-captured pays nothing."""
    app = start(apps, {JOURNAL: "- morning\n", "pages/Notes.md": "- keep open\n"})
    assert len(app.inspector.web_pages()) == 1, "who never captures pays nothing (no hidden capture webview)"
    app.main.press("ctrl+k")
    app.main.type("Notes")
    app.main.press("Return")
    shows(app, app.main, ["keep open"])

    box = open_capture(app)
    assert app.graph.name in box.text(".capture > header"), "box names the graph"
    box.type("call the plumber")
    box.press("Return", "Tab")
    box.type("ask about boiler")
    if shots := os.environ.get("PICTURES"):
        out = pathlib.Path(shots)
        out.mkdir(parents=True, exist_ok=True)
        box.settle()
        app.screen.picture(out / "capture-light.png")
    box.press("ctrl+Return")
    app.wait(lambda: capture_window(app) is None, "capture box hides after filing")
    has(app, ["morning", "call the plumber", "  ask about boiler"])
    shows(app, app.main, ["keep open"])  # main window did not move


def test_capture_named_page_empty_bullet_and_button(apps):
    """Naming a page in the box files there (creating it if absent); empty trailing bullet is filled; File button works."""
    app = start(apps, {JOURNAL: "- today\n", "pages/Inbox.md": "- existing\n- \n"})
    box = open_capture(app)
    goes_to(app, box, "Ideas")
    box.type("wind turbine")
    box.click(".capture footer .yes")
    app.wait(lambda: capture_window(app) is None, "box closed after filing to new page")
    has(app, ["wind turbine"], "pages/Ideas.md")

    box = open_capture(app)
    goes_to(app, box, "Inbox")
    box.type("filled bullet")
    box.press("ctrl+Return")
    app.wait(lambda: capture_window(app) is None, "box closed after filing to Inbox")
    app.wait(lambda: app.read("pages/Inbox.md") == "- existing\n- filled bullet\n", "empty bullet was filled, not left above")


def test_capture_config_options_templates_and_org(apps):
    """Logseq :quick-capture-options (:default-page, :redirect-page?) and :quick-capture-templates (:text) work, and Org graphs write Org."""
    cfg = '{:quick-capture-options {:default-page "Inbox" :redirect-page? true}\n :quick-capture-templates {:text "**{time}** #inbox {text}"}}\n'
    app = start(apps, {CONFIG: cfg, JOURNAL: "- today\n"})
    box = open_capture(app)
    box.type("first block")
    box.press("Return")
    box.type("second block")
    box.press("ctrl+Return")
    app.wait(lambda: capture_window(app) is None, "box closed")
    app.wait(lambda: app.read("pages/Inbox.md") is not None and "#inbox first block" in app.read("pages/Inbox.md"), "filed to Inbox with template")
    lines = outline(app.read("pages/Inbox.md"))
    assert len(lines) == 2 and lines[0].endswith("#inbox first block") and lines[0].startswith("**") and lines[1] == "second block", lines
    app.wait(lambda: any("first block" in r for r in rows(app.main)), "redirect-page? opened Inbox in main window")

    # Org graph
    org = start(apps, {CONFIG: '{:preferred-format "Org"}\n', f"journals/{TODAY:%Y_%m_%d}.org": "* start\n"})
    obox = open_capture(org)
    obox.type("org parent")
    obox.press("Return", "Tab")
    obox.type("org child")
    obox.press("ctrl+Return")
    org.wait(lambda: "* org parent\n** org child\n" in (org.read(f"journals/{TODAY:%Y_%m_%d}.org") or ""), "written as Org outline")


def test_capture_draft_survives_escape_and_crash(apps):
    """Escape, quit, or crash keeps draft text and target page; Tine never files a draft by itself."""
    app = start(apps, {JOURNAL: "- start\n"})
    box = open_capture(app)
    goes_to(app, box, "Scratch")
    box.type("half a thought")
    box.press("Escape")
    app.wait(lambda: capture_window(app) is None, "Escape hides box")
    assert not (app.graph / "pages/Scratch.md").exists(), "draft not filed on Escape"

    box = open_capture(app)
    app.wait(lambda: "Scratch" in box.text(".capture .to"), "the page he named")
    app.wait(lambda: rows(box) == ["half a thought"], "what he had typed")
    box.type("more")
    app.wait(lambda: rows(box) == ["half a thought", "more"], "he writes on")
    kept = lambda: [p.read_text() for p in pathlib.Path(app.home.folder).rglob("kept/*.txt")]
    app.wait(lambda: any("more" in text for text in kept()), "the drive has it", 30)  # one with much to do takes seconds
    app.kill()

    again = boot(apps, app.graph, home=app.home)
    assert not (again.graph / "pages/Scratch.md").exists(), "draft not auto-filed on restart"
    box2 = open_capture(again)
    again.wait(lambda: "Scratch" in box2.text(".capture .to"), "the page he named")
    again.wait(lambda: rows(box2)[:2] == ["half a thought", "more"], "it is there again")


def test_s055_capture_filed_killed(apps):
    """S055: kill after filing; on restart, block is on today once (even if re-filed if still shown)."""
    app = start(apps, {JOURNAL: "- start\n"}, save_ms=1500)
    box = open_capture(app)
    box.type("idea: tide mill")
    box.press("ctrl+Return")
    time.sleep(0.6)  # accepted into WAL, file save still in flight
    app.kill()

    again = boot(apps, app.graph, home=app.home)
    again.wait(lambda: "idea: tide mill" in (again.read(JOURNAL) or ""), "WAL recovered the filed capture", 12)
    box2 = open_capture(again)
    if rows(box2):
        box2.press("ctrl+Return")
        again.wait(lambda: capture_window(again) is None, "re-filing settles")
    still(again)
    assert again.read(JOURNAL).count("idea: tide mill") == 1, again.read(JOURNAL)


def test_capture_slow_save_goes_on(apps):
    """The files take long: the box does not wait for them, and the next capture is another one."""
    app = start(apps, {JOURNAL: "- start\n"}, save_ms=2500)
    box = open_capture(app)
    box.type("first thought")
    files(app, box)
    box = open_capture(app)
    assert rows(box) == [""] or rows(box) == []
    box.type("next thought")
    app.wait(lambda: "first thought" in (app.read(JOURNAL) or ""), "the first is saved", 12)
    still(app)
    assert outline(app.read(JOURNAL)) == ["start", "first thought"]
    app.wait(lambda: rows(box) == ["next thought"], "the next one stays in the box")


def test_capture_is_taken_back_where_it_was_done(apps):
    """From the notice in a window with notes; Ctrl+Z there means what was typed there, and in the box what was done there."""
    app = start(apps, {JOURNAL: "- start\n"})
    box = open_capture(app)
    box.type("milk")
    files(app, box)
    has(app, ["start", "milk"])
    app.wait(lambda: "Your capture is at the end of" in (app.main.text(".notices") or ""), "he is told where it is")
    end_of(app.main, "start")
    app.main.type(" now")
    has(app, ["start now", "milk"])
    app.main.press("ctrl+z")
    has(app, ["start", "milk"])
    box = open_capture(app)
    box.press("ctrl+z")
    app.wait(lambda: rows(box) == ["milk"], "it stands in the box again")
    has(app, ["start"])


def test_capture_failure_keeps_text(apps):
    """Read-only / merge-marker page refuses capture; box keeps text and shows why."""
    merged = "<<<<<<< HEAD\n- mine\n=======\n- theirs\n>>>>>>> other\n"
    app = start(apps, {JOURNAL: merged})
    box = open_capture(app)
    box.type("precious thought")
    box.press("ctrl+Return")
    app.wait(lambda: box.js("document.querySelector('.notices p') !== null"), "error shown in capture box")
    assert capture_window(app) is not None, "box stays open on failure"
    assert rows(box) == ["precious thought"], "text is never lost on failure"


def test_capture_editor_undo_completion_settings_and_memory(apps):
    """Real editor inside capture box: [[ completion, Ctrl+Z undo, empty capture refused, Enter-to-file, pre-warmed vs low-memory, honest shortcut hint."""
    app = start(apps, {JOURNAL: "- start\n", "pages/Albatross.md": "- bird\n"})
    box = open_capture(app)
    box.press("ctrl+Return")  # empty capture does nothing
    time.sleep(0.3)
    assert capture_window(app) is not None and outline(app.read(JOURNAL)) == ["start"]

    box.type("see [[Alb")
    app.wait(lambda: "Albatross" in (box.text(".completing [aria-selected=true]") or ""), "[[ completion queries the graph")
    box.settle()  # Enter takes what he has seen, and the first frame of a new window is slow
    box.press("Return")
    app.wait(lambda: "Albatross" in "".join(rows(box)), "link completed")
    box.type(" extra")
    app.wait(lambda: "extra" in "".join(rows(box)), "extra typed")
    box.press("ctrl+z")
    app.wait(lambda: "Albatross" in "".join(rows(box)) and "extra" not in "".join(rows(box)), "undo reverted only extra and kept link")
    box.press("Escape")
    app.wait(lambda: capture_window(app) is None, "closed")

    # Enable Enter-to-file and verify honest shortcut command hint in Settings
    show_settings(app, app.main, "Editor")
    assert "tine-next capture" in (app.main.text(".settings") or ""), "settings shows command to bind"
    press_setting(app.main, "Enter in the box for captures", "File at once")
    app.main.press("Escape")

    box = open_capture(app)
    app.wait(lambda: any(k.strip() == "Enter" for k in box.js("[...document.querySelectorAll('kbd')].map(k => k.innerText)")), "the box has the new setting")
    box.press("Return")  # plain Enter now files immediately
    app.wait(lambda: capture_window(app) is None, "plain Enter filed the capture")
    app.wait(lambda: "Albatross" in (app.read(JOURNAL) or ""), "link landed on today")
    # First capture turned Keep the box for captures ready ON -> hidden webview stays warm
    app.wait(lambda: len(app.inspector.web_pages()) == 2, "pre-warmed capture box stays ready after first capture")

    # Turn Keep the box for captures ready OFF -> hidden capture webview is destroyed to save memory
    show_settings(app, app.main, "Keep the box for captures ready")
    press_setting(app.main, "Keep the box for captures ready")
    app.wait(lambda: len(app.inspector.web_pages()) == 1, "low-memory mode destroys hidden capture webview")
    app.main.press("Escape")

    # Dark mode screenshot if requested
    if shots := os.environ.get("PICTURES"):
        show_settings(app, app.main, "Light or dark")
        press_setting(app.main, "Light or dark", "Dark")
        app.main.press("Escape")
        dbox = open_capture(app)
        dbox.type("dark mode capture")
        dbox.settle()
        app.screen.picture(pathlib.Path(shots) / "capture-dark.png")
        dbox.press("Escape")


def test_capture_goes_to_the_graph_used_last_before_that_is_written(apps, tmp_path):
    """The file still names Work while he is in Private: the box is Private's, and his words never go to Work."""
    home, written = apps.home(), tmp_path / "written"
    work, private = apps.graph({JOURNAL: "- work day\n"}), apps.graph({JOURNAL: "- private day\n"})
    before = boot(apps, work, home=home)
    settings = home.folder / "data/net.tine.next/settings.jsonl"

    def listed():
        lines = settings.read_text().splitlines() if settings.exists() else []
        return next((graphs for line in lines if (graphs := json.loads(line).get("Graphs"))), [])

    before.wait(lambda: len(listed()) == 1, "Work is written as the graph used last")
    works = listed()
    assert before.close() == 0

    app = boot(apps, private, home=home, TINE_TEST_LAST_GRAPH_HELD=written)
    box = open_capture(app)
    assert listed() == works, "the file is behind"
    box.type("for private")
    written.touch()  # to hide the box, the app waits for what is still to be written into the settings
    app.wait(lambda: listed()[1:] == works, "the next start knows it")
    files(app, box)
    has(app, ["private day", "for private"])
    assert (work / JOURNAL).read_text() == "- work day\n"


def test_capture_never_crosses_graphs_and_cold_start(apps):
    """S125 isolation: Work draft never leaks into Private; `tine-next capture` works when Tine is closed."""
    home = apps.home()
    work = apps.graph({JOURNAL: "- work day\n"})
    private = apps.graph({JOURNAL: "- private day\n"})

    app_w = boot(apps, work, home=home)
    box_w = open_capture(app_w)
    box_w.type("work secret")
    box_w.press("Escape")
    app_w.wait(lambda: capture_window(app_w) is None, "work box hidden")
    assert app_w.close() == 0

    app_p = boot(apps, private, home=home)
    box_p = open_capture(app_p)
    assert rows(box_p) == [], f"Work draft leaked into Private: {rows(box_p)}"
    box_p.type("private note")
    box_p.press("ctrl+Return")
    app_p.wait(lambda: capture_window(app_p) is None, "private box closed")
    has(app_p, ["private day", "private note"])
    assert "work secret" not in (private / JOURNAL).read_text()
    assert app_p.close() == 0

    # Cold start: no Tine running; `tine-next capture` opens ONLY the capture box on last_graph (Private) and exits after filing
    cold = apps.start({"cmd": [TINE_BIN, "capture"], "ready": "document.querySelector('.capture .cm-content')",
                       "env": {"TINE_NEXT_INSPECT": "1"}}, private, home=home)
    assert len(cold.windows()) == 1 and "Quick capture" in cold.main.title
    cold.main.type("cold start note")
    cold.main.press("ctrl+Return")
    assert cold.exit(20) == 0
    assert "cold start note" in (private / JOURNAL).read_text()
