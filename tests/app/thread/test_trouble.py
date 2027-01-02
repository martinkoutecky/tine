"""Chapter 18. What one can safely hand somebody else after a failure."""
import json
from tinekit import *
from test_rename import command, DIALOG


def report(app):
    command(app.main, "diagnostic report")
    return app.wait(lambda: app.main.js("document.querySelector('[role=dialog] pre')?.innerText"), "the report to read before sharing")


def stored(home, name):
    return next(home.folder.rglob(f"{name}.remembered"), None)


# where a window's core has fallen: a line of our source, or what the browser calls the place
PLACE = r"[\w/.-]+\.rs:\d+|wasm-function\[[\w./:<>$\[\]-]*"


def allowed(text):
    """Match every line, including future fields and the previous run. No variable text."""
    lines = text.splitlines()
    assert re.fullmatch(r"Tine \d+\.\d+\.\d+(?:\+[0-9a-f]{8})?(?:, build \d+)? · linux · x86_64", lines[0])
    activities = ("Opening|Window opened|Search|References|Query|Edit|Notice|Action refused|File not saved|"
                  "Input method stalled|Drawing failed|Answer failed|Window lost|Key to frame|Typed [0-9]+|"
                  "Drive full|No write permission|Changed elsewhere|Cannot read file|File busy|Folder gone|"
                  "Cannot write log|Cannot back up|Read only|Template missing")
    for line in lines[1:]:
        assert re.fullmatch(r"(?:This run|Previous run) · \d+ ms|Closed normally|Didn’t finish closing|Still reading|"
                            r"Pages \d+ · Blocks \d+ · Unreadable \d+|Letters typed \d+ · Stalls over 100 ms \d+|"
                            r"Slowest key to frame \d+ ms at \d+ ms|"
                            rf"\d+ ms  (?:{activities})(?:  \d+ ms)?|\d+ ms  The window’s core fell at (?:{PLACE})|", line, re.ASCII), line


def choose_file(app, chosen):
    w = app.main
    w.click(".dialog button", text="Save report")
    app.wait(lambda: any(win.title == "Save report" and app.screen.active() == win.xid for win in app.windows()), "a file chooser")
    app.press("ctrl+a")
    app.type(str(chosen))
    app.press("Return")
    app.wait(lambda: all(win.title != "Save report" for win in app.windows()), "the file chooser is gone")


def test_no_words_in_either_file_or_on_the_clipboard(apps):
    home = apps.home()
    private = home.folder / "zqxhome"
    folder = private / "data/net.tine.next"
    folder.mkdir(parents=True)
    (folder / "settings.jsonl").write_text('{"Look":"zqxbroken"')  # error names the file
    graph = apps.graph({
        JOURNAL: "- zqxjournal [[zqxpage]]\n- {{query (and [[zqxquery]] [[zqxtag]])}}\n",
        "pages/zqxpage.md": "alias:: zqxalias\n\n- zqxtext #zqxtag https://zqxaddress.invalid/zqxlink\n"
                            "  zqxproperty:: zqxvalue\n  tine.author:: zqxauthor\n"
                            "- zqxsearch\n  template:: zqxtemplate\n\t- zqxbody\n- " + "zqxlong" * 8000 + "\n",
        "assets/zqxfile.txt": "zqxasset",
        "logseq/config.edn": '{:favorites ["zqxpage"] :custom "zqxsetting" :shortcuts {:ui/toggle-theme "zqxkey"}}',
    })
    app = boot(apps, graph, home, HOME=private, XDG_DATA_HOME=private / "data", TINE_DEBUG="1")
    w = app.main
    app.wait(lambda: "zqxhome" in w.js("document.querySelector('.notices').innerText"), "the actual path is in the local error")
    w.click(".notices button", text="OK")
    command(w, "recent errors")
    app.wait(lambda: "zqxhome" in w.js(DIALOG), "it can still be found")
    w.press("Escape")
    w.press("ctrl+k")
    w.type("zqxsearch")
    app.wait(lambda: "zqxpage" in w.js("document.querySelector('.picker')?.innerText ?? ''"), "a result of the marked search")
    w.press("Escape")
    end_of(w, "zqxjournal")
    w.type("zqxtyped")
    preview = report(app)
    if folder := os.environ.get("PICTURES"):
        w.settle()
        pathlib.Path(folder).mkdir(parents=True, exist_ok=True)
        app.picture(pathlib.Path(folder, "diagnostics.png"))
    w.click(".dialog button", text="Copy report")
    expect(app, app.clipboard, preview, "only the reviewed text was copied")
    chosen = home.folder / "zqxreport.txt"
    choose_file(app, chosen)
    app.wait(chosen.exists, "the reviewed file")
    assert chosen.read_text() == preview
    for data in (preview, stored(home, "debug").read_text(), stored(home, "diagnostics").read_text()):
        assert "zqx" not in data.lower() and str(home.folder) not in data and str(graph) not in data
        assert "Search" in data and ("Cannot read file" in data or "CannotRead" in data)
    allowed(preview)
    allowed(stored(home, "debug").read_text())
    run = json.loads(stored(home, "diagnostics").read_text())["run"]
    assert set(run) == {"finished", "elapsed_ms", "pages", "blocks", "reading", "unread", "recent",
                        "letters", "worst_at_ms", "worst_key_to_frame_ms", "stalls_over_100_ms", "falls"}
    assert all(isinstance(value, int) for key, value in run.items() if key not in ("recent", "falls"))
    assert all(isinstance(at, int) and re.fullmatch(PLACE, place, re.ASCII) for at, place in run["falls"])
    assert run["letters"] == len("zqxtyped")
    assert run["pages"] >= 2 and run["blocks"] >= 5
    assert run["worst_key_to_frame_ms"] > 0
    assert app.close() == 0
    # Even extra fields written by something else are not passed on.
    history = stored(home, "diagnostics")
    old = json.loads(history.read_text())
    old["run"]["message"] = "zqxforged"
    old["run"]["falls"] = [[1, "crates/near/src/rows.rs:12"], [2, "zqxforged words.rs:1"]]
    history.write_text(json.dumps(old))
    again = boot(apps, graph, home, HOME=private, XDG_DATA_HOME=private / "data")
    second = report(again)
    allowed(second)
    assert "zqx" not in second and "Closed normally" in second
    assert "1 ms  The window’s core fell at crates/near/src/rows.rs:12" in second
    assert "finish closing" not in again.main.js("document.querySelector('.notices').innerText")


def test_report_after_a_crash_and_after_clearing(apps):
    app = start(apps, "- one\n")
    first = report(app)
    assert "Previous run" not in first
    app.kill()
    again = boot(apps, app.graph, app.home)
    again.main.click(".notices button", text="Diagnostic report")
    again.wait(lambda: "Previous run" in again.main.js(DIALOG), "report offered after a crash")
    assert "Didn’t finish closing" in again.main.text("pre")
    again.main.click(".dialog button", text="Clear")
    again.wait(lambda: "Cleared the history" in again.main.js(DIALOG) and "Previous run" not in again.main.js(DIALOG), "history cleared")
    assert not stored(app.home, "debug").read_bytes()


def test_that_it_did_not_finish_closing_is_said_once_and_beside_the_button_for_help(apps):
    app = start(apps, "- one\n")
    app.kill()
    again = boot(apps, app.graph, app.home)
    w = again.main
    said = "document.querySelector('.notices').innerText.includes('finish closing')"
    again.wait(lambda: w.js(said), "it is said")
    apart = """(() => { const [n, h] = [".notices p", ".help-button"].map((s) => document.querySelector(s).getBoundingClientRect());
        return n.bottom <= h.top || n.top >= h.bottom || n.right <= h.left || n.left >= h.right; })()"""
    assert w.js(apart), "it lies over the button for help"
    end_of(w, "one")
    assert w.js(said), "gone before it could be read"
    time.sleep(10)
    w.type("x")
    assert w.js(said), "it goes with a press of the mouse, not under who writes"
    end_of(w, "onex")
    again.wait(lambda: not w.js(said), "once it was read, it goes")


def test_empty_and_oversized_history_start_fresh(apps):
    app = start(apps, "- first\n", TINE_DEBUG=1, TINE_DEBUG_LOG="zqxlog")
    app.wait(lambda: "debug.remembered" in app.main.js("document.querySelector('.notices').innerText"), "the actual destination")
    assert "zqxlog" not in report(app) and b"zqxlog" not in stored(app.home, "debug").read_bytes()
    assert app.close() == 0
    history = stored(app.home, "diagnostics")
    for damaged in (b"", history.read_bytes() + b" " * 65536):
        history.write_bytes(damaged)
        again = boot(apps, app.graph, app.home)
        assert "Previous run" not in report(again)
        assert again.close() == 0


def test_repeat_is_one_message_and_can_be_copied_afterwards(apps):
    app = start(apps, "- first\n")
    w = app.main
    end_of(w, "first")
    visible = lambda: w.js("document.querySelector('.notices').innerText")
    w.press("ctrl+v")
    app.wait(lambda: "clipboard" in visible(), "an empty clipboard")
    w.press("ctrl+v")
    app.wait(lambda: "×2" in visible(), "a repeat")
    assert visible().count("clipboard") == 1
    w.click(".notices button", text="OK")
    command(w, "recent errors")
    w.click(".recent-errors button", text="Copy")
    expect(app, app.clipboard, "The clipboard is empty.", "the message alone")


def test_from_settings_before_any_errors(apps):
    app = start(apps, "- first\n")
    w = app.main
    w.press("ctrl+comma")
    w.type("diagnostic")
    w.click(".settings .extra", text="Help & diagnostics")
    w.click(".settings footer button", text="Recent errors")
    app.wait(lambda: "No recent errors" in w.js("document.body.innerText"), "the empty list")
    w.press("Escape")
    w.click(".settings footer button", text="Diagnostic report")
    preview = app.wait(lambda: w.js("document.querySelector('.diagnostics pre')?.innerText"), "report above settings")
    allowed(preview)


def test_log_only_when_wanted(apps):
    app = start(apps, "- first\n", TINE_DEBUG="", TINE_DEBUG_LOG="")
    report(app)
    assert stored(app.home, "debug") is None
    app.main.click(".dialog button", text="Start detailed log")
    app.wait(lambda: "Stop detailed log" in app.main.js(DIALOG), "turned on")
    app.press("Escape")
    end_of(app.main, "first")
    app.type("again")
    report(app)
    app.main.click(".dialog button", text="Stop detailed log")
    app.wait(lambda: "Start detailed log" in app.main.js(DIALOG), "turned off")
    before = stored(app.home, "debug").read_bytes()
    assert b"Typed" in before and b"again" not in before
    app.press("Escape")
    app.type("later")
    assert app.close() == 0
    assert stored(app.home, "debug").read_bytes() == before


def test_failed_answer_does_not_name_the_query_or_prevent_the_next_one(apps):
    app = start(apps, "- lighthouse\n", TINE_TEST_FAULT_ASKED="zqxfault", TINE_DEBUG=1)
    w = app.main
    w.press("ctrl+k")
    w.type("zqxfault")
    w.click(".picker button", text="Try again")
    w.press("ctrl+a")
    w.type("lightho")
    app.wait(lambda: "lighthouse" in w.js("document.querySelector('.picker')?.innerText ?? ''"), "the next search works")
    w.press("Escape")
    for data in (report(app), stored(app.home, "debug").read_text()):
        assert "Answer failed" in data and "zqxfault" not in data and "lightho" not in data


def test_failed_pane_draws_again_and_the_window_keeps_working(apps):
    graph = apps.graph({JOURNAL: "- see [[Shed]]\n", "pages/Shed.md": "- spade\n"})
    launch = conf()
    launch["cmd"].insert(1, "--debug")
    app = apps.start(launch, graph)
    w = app.main
    w.click(".mark.PageLink", mods=("shift",))
    app.wait(lambda: "spade" in own_rows(w, ".parked"), "page beside it")
    w.js("""(() => {
        const get = URLSearchParams.prototype.getAll;
        URLSearchParams.prototype.getAll = function(key) {
            if (key !== "page folded") return get.call(this, key);
            URLSearchParams.prototype.getAll = get;
            throw new Error("zqxthrow");
        };
    })()""")
    with w.expect_drawing_failure():
        command(w, "go to the list of all pages")
        app.wait(lambda: "Draw again" in w.js("document.body.innerText"), "the failed pane offers another try")
        w.click(".parked .cm-line", text="spade")
        w.press("End")
        w.type("s")
        app.wait(lambda: "spades" in app.read("pages/Shed.md"), "the other pane still saves")
        w.click("button", text="Draw again")
        app.wait(lambda: "Shed" in w.js("document.querySelector('.all-pages')?.innerText ?? ''"), "pages drawn")
    command(w, "recent errors")
    app.wait(lambda: "couldn’t draw" in (w.text(".recent-errors") or ""), "the drawing error is remembered")
    assert "zqxthrow" not in w.text(".recent-errors")
    w.press("Escape")
    preview = report(app)
    for data in (preview, stored(app.home, "debug").read_text()):
        assert "Drawing failed" in data and "zqxthrow" not in data


def test_failure_survives_typing_and_successful_searches_even_after_kill(apps):
    app = start(apps, "- lighthouse\n", TINE_TEST_FAULT_ASKED="zqxfault")
    w = app.main
    w.press("ctrl+k")
    w.type("zqxfault")
    w.click(".picker button", text="Try again")
    w.press("Escape")
    end_of(w, "lighthouse")
    w.type(" writing more than seven whole words after a failure")
    for _ in range(34):
        w.press("ctrl+k")
        w.type("light")
        app.wait(lambda: "lighthouse" in (w.text(".picker") or ""), "a successful search")
        w.press("Escape")
    preview = report(app)
    assert "Answer failed" in preview and "Search" in preview
    assert "Key to frame" not in preview and "  Typed " not in preview and "zqxfault" not in preview
    app.kill()
    assert "Answer failed" in report(boot(apps, app.graph, app.home))


def test_drive_refuses_write(apps):
    # The core waits a minute before showing either notice. Try both in that same minute.
    denied = start(apps, "- one\n")
    folder = denied.graph / "journals"
    folder.chmod(0o500)
    full = mounted = None
    try:
        end_of(denied.main, "one")
        denied.type(" two")
        if os.environ.get("IN_NS") == "1":  # thread/run has a private mount namespace
            graph = apps.graph()
            subprocess.run(["mount", "-t", "tmpfs", "-o", "size=2M", "tmpfs", graph], check=True)
            mounted = graph
            (graph / "journals").mkdir()
            (graph / JOURNAL).write_text("- first\n")
            full = boot(apps, graph)
            end_of(full.main, "first")
            with pytest.raises(OSError) as exc:
                (graph / "padding").write_bytes(b"x" * (3 << 20))
            assert exc.value.errno == 28
            full.type(" second")
        denied.wait(lambda: "Not saved yet" in denied.text(".notices"), "a page still unsaved", 100)
        if full:
            full.wait(lambda: "Not saved yet" in full.text(".notices"), "drive full", 100)
            assert "Free some space" in full.text(".notices") and "os error" not in full.text(".notices")
            full.type(" and I keep on writing after the drive filled up")
            full.wait(lambda: "DriveFull" in stored(full.home, "diagnostics").read_text(), "failure kept without a preview")
            full.kill()
            again = boot(apps, graph, full.home)
            previous = report(again).split("Previous run")[1]
            assert "Drive full" in previous and "No write permission" not in previous
        assert "No write permission" in report(denied)
        assert "os error" not in denied.text(".notices")
    finally:
        folder.chmod(0o700)
        if mounted:
            for app in apps.apps:
                if app.graph == mounted and app.proc.poll() is None:
                    app.kill()
            subprocess.run(["umount", mounted], check=True)


def test_recent_omits_template_words(apps):
    app = start(apps, {"logseq/config.edn": '{:default-templates {:journals "zqxweekly"}}\n'})
    app.wait(lambda: "zqxweekly" in app.text(".notices"), "template named in the live notice")
    command(app.main, "recent errors")
    app.wait(lambda: "template" in (app.text(".recent-errors") or ""), "recent error")
    assert "zqxweekly" not in app.js(DIALOG)
    app.click(".recent-errors button", text="Copy")
    app.wait(lambda: "template" in (app.clipboard() or ""), "copied the error")
    assert "zqxweekly" not in app.clipboard()


def test_size_kept_without_opening_a_report(apps):
    app = start(apps, {JOURNAL: "- start\n", **{f"pages/Item{i}.md": "- one\n- two\n" for i in range(500)}})
    app.press("ctrl+k")
    app.type("Item499")
    app.wait(lambda: "Item499" in (app.text(".picker") or ""), "last page indexed")
    path = stored(app.home, "diagnostics")
    app.wait(lambda: "Search" in path.read_text(), "search recorded")
    app.kill()
    before = json.loads(path.read_text())["run"]
    assert before["reading"] is False and before["pages"] >= 501 and before["blocks"] >= 1001
    previous = report(boot(apps, app.graph, app.home)).split("Previous run")[1]
    assert f"Pages {before['pages']} · Blocks {before['blocks']}" in previous


def test_no_recurring_diagnostic_writes_while_typing(apps):
    import ctypes, struct
    app = start(apps, "- one\n", TINE_DEBUG=1)
    report(app)
    app.press("Escape")
    end_of(app.main, "one")
    # Count completed file exchanges (IN_MOVED_TO) in the drawer, independently of other writers.
    libc = ctypes.CDLL(None)
    fd = libc.inotify_init1(os.O_NONBLOCK)
    try:
        drawer = stored(app.home, "diagnostics").parent
        assert libc.inotify_add_watch(fd, os.fsencode(drawer), 0x80) >= 0
        for _ in range(30):
            app.type(" abc")
            time.sleep(.12)
        app.wait(lambda: app.read(JOURNAL).count("abc") == 30, "the page's own save")
        report(app)
        events = os.read(fd, 65536)
        writes = collections.Counter()
        while events:
            length = struct.unpack_from("iIII", events)[3]
            writes[events[16:16+length].rstrip(b"\0")] += 1
            events = events[16+length:]
        for name in (b"diagnostics.remembered", b"debug.remembered"):
            assert 1 <= writes[name] <= 2, writes
    finally:
        os.close(fd)


def test_driver_catches_an_unexpected_failure(apps):
    app = start(apps, "- one\n")
    w = app.main
    w.js("document.body.insertAdjacentHTML('beforeend', '<p class=drawing-failed>Draw again</p>')")
    with pytest.raises(RuntimeError, match="Draw again"):
        w.text()
    with pytest.raises(RuntimeError, match="Draw again"):
        app.check_drawings()
    w.page.evaluate("document.querySelector('.drawing-failed').remove()")


def test_save_at_a_chosen_place(apps):
    app = start(apps, "- one\n")
    w = app.main
    preview = report(app)
    choose_file(app, app.graph / "no.txt")
    app.wait(lambda: "outside your graphs" in w.js(DIALOG), "choose another place")
    assert not (app.graph / "no.txt").exists()
    chosen = app.home.folder / "zqxchosen.txt"
    choose_file(app, chosen)
    app.wait(lambda: chosen.exists(), "saved where asked")
    assert chosen.read_text() == preview


def test_readable_report(apps):
    app = start(apps, "- one\n")
    preview = report(app)
    assert re.search(r"^\d+ ms  Opening  \d+ ms$", preview, re.M), preview


def test_property_conflict_names_the_key_only_in_the_live_notice(apps):
    app = boot(apps, apps.graph({JOURNAL: "- alpha\n  zqxkey:: first\n- beta\n  zqxkey:: second\n"}))
    w = app.main
    w.click(".cm-line", text="beta")
    w.press("Home", "BackSpace")
    app.wait(lambda: "zqxkey" in w.text(".notices"), "cannot join these blocks")
    command(w, "recent errors")
    app.wait(lambda: "Both blocks" in (w.text(".recent-errors") or ""), "join refused")
    assert "zqx" not in w.text(".recent-errors")


def test_when_another_program_changed_the_same_word(apps):
    app = start(apps, "- DOING write zqxreport\n", save_ms=2000)
    end_of(app.main, "write zqxreport")
    app.press("ctrl+Return")
    shows(app, app.main, ["DONE write zqxreport"])
    write(app.graph, JOURNAL, "- CANCELED write zqxreport\n")
    app.wait(lambda: "CANCELED" in app.text(".cm-content"), "both versions came")
    preview = report(app)
    assert "Changed elsewhere" in preview and "zqx" not in preview


def test_unread_page_in_the_report(apps):
    graph = apps.graph({JOURNAL: "- hello\n", "pages/zqxfile.md": "- zqxtext\n"})
    file = graph / "pages/zqxfile.md"
    file.chmod(0)
    try:
        app = boot(apps, graph)
        app.wait(lambda: "could not be read" in app.text(), "unread page counted")
        preview = report(app)
        assert "Cannot read file" in preview and "Unreadable 1" in preview and "zqx" not in preview
    finally:
        file.chmod(0o600)


def test_warn_before_drawing_a_dialog_again(apps):
    app = start(apps, "- hello\n")
    w = app.main
    command(w, "rename page")
    app.wait(lambda: "A day keeps its date" in w.js(DIALOG), "move the notes")
    w.js("""Object.defineProperty(document.querySelector('.dialog .yes'), 'disabled', {
        set() { throw new Error("zqxinput"); }
    }); true""")
    with w.expect_drawing_failure():
        w.type("x")
        app.wait(lambda: "Draw again" in w.js(DIALOG), "drawing failed with an unsent name")
        assert "unsent" in w.js(DIALOG) and "zqxinput" not in w.js(DIALOG)
        w.click(".drawing-failed button")
        app.wait(lambda: "A day keeps its date" in w.js(DIALOG), "the dialog is usable again")
    expect(app, lambda: w.value(".dialog input"), "x", "what was typed is there again")
    assert not w.js("document.querySelector('.dialog .yes').disabled"), "and the dialog knows of it"
    w.press("Escape")
    assert app.read(JOURNAL) == "- hello\n"
