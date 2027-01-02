"""Several graphs (row 67) and the choice of one at the start (row 80): chapters 10, 12, 13, 19."""
import os, pathlib, shutil, subprocess, time

import pytest

from app import App
from test_capture import capture_window, files, open_capture
from test_files import comes, slow
from tinekit import *

pytestmark = pytest.mark.needs("window")


def theme(name):
    return {"GTK_THEME": "Adwaita:dark"} if name == "dark" else {}


def keep(app, name):
    if folder := os.environ.get("PICTURES"):
        app.main.settle()
        time.sleep(0.35)
        app.picture(pathlib.Path(folder, f"{name}.png"))


def keep_of(app, window, name):
    if folder := os.environ.get("PICTURES"):
        window.settle()
        time.sleep(0.35)
        app.picture(pathlib.Path(folder, f"{name}.png"))


def start_no_args(apps, home=None, ready_expr="document.querySelector('.choosing button')", **env):
    c = {"cmd": [TINE_BIN], "ready": ready_expr, "env": {"TINE_NEXT_INSPECT": "1", **env}}
    app = apps.start(c, home=home, ready=True)
    app.wait = lambda condition, what="the condition", limit=LIMIT: App.wait(app, condition, what, limit)
    return app


def make_graph(base, name, files):
    folder = base / name
    folder.mkdir(parents=True, exist_ok=True)
    for rel, text in files.items():
        p = folder / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text)
    return folder


def open_switcher(app, w, via="button"):
    if via == "button":
        w.click(".graph-switch")
    elif via == "shortcut":
        w.press("ctrl+alt+g")
    else:
        w.press("Escape", "g", "g")
    app.wait(lambda: w.js("document.querySelectorAll('.picker .graph').length > 0"), "graph switcher opens")


def set_input(w, selector, value):
    w.js(f"""(() => {{
      const el = document.querySelector({selector!r});
      el.focus();
      el.value = {value!r};
      el.dispatchEvent(new Event('input', {{ bubbles: true }}));
    }})()""")


def snapshot_tree(folder):
    out = {}
    for root, dirs, files in os.walk(folder):
        dirs.sort()
        for f in sorted(files):
            p = pathlib.Path(root, f)
            out[str(p.relative_to(folder))] = p.read_bytes()
    return out


def read_text_opt(path):
    return path.read_text() if path.is_file() else ""


def has_row(w, text):
    return text in "\n".join(rows(w))


def open_via_dialog(app, w, folder, new_window=False):
    open_switcher(app, w)
    w.click(".picker [role=option]", text="Open folder")
    app.wait(lambda: w.js("!!document.querySelector('.graph-form [name=folder]')"), "open dialog appears")
    set_input(w, ".graph-form [name=folder]", str(folder))
    if new_window:
        w.click(".graph-form [type=checkbox]")
    w.click(".dialog .yes")


@pytest.mark.parametrize("look", ["light", "dark"])
def test_sidebar_menu_shortcuts_filter_copy_and_remove(apps, tmp_path, look):
    alpha = make_graph(tmp_path, "Alpha", {JOURNAL: "- alpha day\n"})
    beta = make_graph(tmp_path, "Beta", {JOURNAL: "- beta day\n"})

    # Remember Beta first, then close it and open Alpha in the same Home
    b_app = boot(apps, beta)
    b_app.wait(lambda: "beta day" in rows(b_app.main), "beta loaded")
    home = b_app.home
    assert b_app.close() == 0

    app = boot(apps, alpha, home=home, **theme(look))
    w = app.main
    app.wait(lambda: "alpha day" in rows(w), "alpha loaded")
    assert w.js("document.querySelector('.graph-switch')?.textContent?.trim()") == "Alpha"

    # Open switcher via sidebar button and take screenshot
    open_switcher(app, w, via="button")
    app.wait(lambda: w.js("document.querySelectorAll('.picker .graph').length >= 2"), "both graphs listed")
    keep(app, f"graphs-switcher-{look}")
    at = w.js("""(() => { const [name, list] = ['.graph-switch', '.box:has(> .picker)'].map((s) => document.querySelector(s).getBoundingClientRect());
      return [Math.round(list.left - name.left), Math.round(list.top - name.bottom), list.width < 300]; })()""")
    assert at == [0, 0, True], "a small list at the name"

    # Filter: normal, absent, huge (>300 chars), empty
    set_input(w, ".picker input", "Beta")
    app.wait(lambda: w.js("document.querySelectorAll('.picker .graph').length === 1")
             and "Beta" in (w.text(".picker") or ""), "filter finds Beta")
    set_input(w, ".picker input", "zzzz-no-such-graph")
    app.wait(lambda: w.js("document.querySelectorAll('.picker .graph').length === 0"), "absent filter message")
    set_input(w, ".picker input", "x" * 1500)
    app.wait(lambda: w.js("document.querySelectorAll('.picker .graph').length === 0"), "huge filter handled cleanly")
    set_input(w, ".picker input", "")
    app.wait(lambda: w.js("document.querySelectorAll('.picker .graph').length === 2"), "empty filter restores all")
    w.press("Escape")
    app.wait(lambda: w.js("!document.querySelector('.picker')"), "Escape closes switcher")

    if look == "dark":
        return

    # Open switcher via Ctrl+Alt+G and via Escape, g g
    open_switcher(app, w, via="shortcut")
    w.press("Escape")
    app.wait(lambda: w.js("!document.querySelector('.picker')"), "Ctrl+Alt+G switcher closed")

    open_switcher(app, w, via="chord")
    app.wait(lambda: w.js("document.querySelectorAll('.picker .graph').length === 2"), "two rows ready via chord")
    # Row menu on Beta: Copy path, then Remove from list (files stay untouched)
    beta_before = snapshot_tree(beta)
    w.click(".picker button[aria-label='Actions for Beta']")
    app.wait(lambda: w.js("!!document.querySelector('[role=menu]')"), "Beta row menu opens")
    w.click("[role=menuitem]", text="Copy path")
    app.wait(lambda: app.clipboard() == str(beta), "Beta path copied")

    # Remove Beta from list -> disappears, files stay intact
    open_switcher(app, w)
    w.click(".picker button[aria-label='Actions for Beta']")
    app.wait(lambda: w.js("!!document.querySelector('[role=menu]')"), "Beta row menu opens again")
    w.click("[role=menuitem]", text="Remove from list")
    app.wait(lambda: "Removed Beta" in (w.text(".notices") or ""), "it is said")
    open_switcher(app, w)
    assert w.js("document.querySelectorAll('.picker .graph').length") == 1
    assert snapshot_tree(beta) == beta_before, "removing from list never touches the graph's files"
    w.press("Escape")

    # Command palette: Copy this graph's path
    w.press("ctrl+shift+p")
    app.wait(lambda: w.js("!!document.querySelector('.picker input')"), "palette open")
    w.type("Copy this graph")
    app.wait(lambda: "Copy this graph" in (w.text(".picker") or ""), "copy-path command offered")
    w.press("Return")
    app.wait(lambda: app.clipboard() == str(alpha), "current graph path copied by command")


def test_two_graphs_side_by_side_focus_and_isolation(apps, tmp_path):
    alpha = make_graph(tmp_path, "Alpha", {JOURNAL: "- alpha one\n"})
    beta = make_graph(tmp_path, "Beta", {JOURNAL: "- beta one\n"})
    gamma = make_graph(tmp_path, "Gamma", {JOURNAL: "- gamma one\n"})

    app = boot(apps, alpha)
    w_alpha = app.main
    app.wait(lambda: "alpha one" in rows(w_alpha), "alpha ready")

    # Open Beta in a new window of the same process
    w_beta = app.new_window(lambda: open_via_dialog(app, w_alpha, beta, new_window=True))
    app.wait(lambda: "beta one" in rows(w_beta), "beta ready in second window")
    assert len(app.windows()) == 2, "two windows open side by side"

    # Typing in each window stays strictly inside its own graph
    end_of(w_alpha, "alpha one")
    app.type(" ONLY_ALPHA")
    app.wait(lambda: "ONLY_ALPHA" in (alpha / JOURNAL).read_text(), "alpha edit saved to alpha")
    end_of(w_beta, "beta one")
    app.type(" ONLY_BETA")
    app.wait(lambda: "ONLY_BETA" in (beta / JOURNAL).read_text(), "beta edit saved to beta")
    assert "ONLY_BETA" not in (alpha / JOURNAL).read_text()
    assert "ONLY_ALPHA" not in (beta / JOURNAL).read_text()

    # Asking for already-open Beta from Alpha's switcher brings Beta's window to front without duplicating
    app.screen.activate(w_alpha.xid)
    app.wait(lambda: app.screen.active() == w_alpha.xid, "alpha active")
    open_switcher(app, w_alpha)
    app.wait(lambda: "Open in another window" in (w_alpha.text(".picker") or ""), "Beta marked open in another window")
    w_alpha.click(".picker .graph", text="Beta")
    app.wait(lambda: app.screen.active() == w_beta.xid, "existing Beta window brought to front")
    assert len(app.windows()) == 2, "no duplicate window opened for Beta"

    # Second CLI start on same display hands off to running app and opens Gamma without leaving another process
    w_gamma = app.new_window(lambda: subprocess.run(
        [TINE_BIN, str(gamma)], env=app.env, check=True, timeout=15,
        stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
    ))
    app.wait(lambda: "gamma one" in rows(w_gamma), "Gamma opened via CLI hand-off")
    assert len(app.windows()) == 3

    # Closing Beta and Gamma leaves Alpha running and editable
    w_gamma.close()
    app.wait(lambda: len(app.windows()) == 2, "Gamma closed")
    w_beta.close()
    app.wait(lambda: len(app.windows()) == 1, "Beta closed")
    assert app.proc.poll() is None, "process stays alive while Alpha is open"
    end_of(w_alpha, "ONLY_ALPHA")
    app.type(" STILL_ALIVE")
    app.wait(lambda: "STILL_ALIVE" in (alpha / JOURNAL).read_text(), "Alpha stays editable after closing others")


def test_switching_preserves_arrangements_and_keys_never_cross(apps, tmp_path):
    alpha = make_graph(tmp_path, "Alpha", {
        JOURNAL: "- alpha journal [[AlphaNote]] [[AlphaSide]]\n",
        "pages/AlphaNote.md": "- note in alpha\n",
        "pages/AlphaSide.md": "- side in alpha\n",
    })
    beta = make_graph(tmp_path, "Beta", {
        JOURNAL: "- beta journal [[BetaNote]]\n",
        "pages/BetaNote.md": "- note in beta\n",
    })

    app = boot(apps, alpha)
    w_a = app.main
    app.wait(lambda: has_row(w_a, "alpha journal"), "alpha loaded")

    # Build a distinct arrangement in Alpha: second tab (AlphaNote) + split (AlphaSide) + recent pages
    w_a.click(".mark.PageLink", text="AlphaNote", mods=("ctrl",))
    app.wait(lambda: w_a.js("document.querySelectorAll('[role=tab]').length === 2"), "second tab in Alpha")
    w_a.click(".mark.PageLink", text="AlphaSide", mods=("ctrl", "shift"))
    app.wait(lambda: w_a.js("document.querySelectorAll('.split').length === 2"), "split in Alpha")

    # Type right before switching (S125: must land in Alpha, never in Beta)
    end_of(w_a, "side in alpha")
    app.type(" BEFORE_SWITCH")

    # Switch current window to Beta
    w_b = app.new_window(lambda: open_via_dialog(app, w_a, beta, new_window=False))
    app.wait(lambda: len(app.windows()) == 1, "old Alpha window closed after Beta opened")
    app.wait(lambda: has_row(w_b, "beta journal"), "Beta loaded")
    app.wait(lambda: "BEFORE_SWITCH" in read_text_opt(alpha / "pages/AlphaSide.md"), "pre-switch edit saved to Alpha")
    assert "BEFORE_SWITCH" not in read_text_opt(beta / JOURNAL), "no pre-switch text leaked to Beta"
    assert w_b.js("document.querySelectorAll('.split').length === 1"), "Beta has its own single split"
    assert "AlphaNote" not in (w_b.text(".side.left") or ""), "Alpha's recent/tabs not in Beta"

    # Visit BetaNote and edit it, then switch back to Alpha via switcher
    w_b.click(".mark.PageLink", text="BetaNote")
    app.wait(lambda: has_row(w_b, "note in beta"), "BetaNote opened")
    end_of(w_b, "note in beta")
    app.type(" BETA_EDIT")
    app.wait(lambda: "BETA_EDIT" in read_text_opt(beta / "pages/BetaNote.md"), "Beta edit saved")

    def switch_back_to_alpha():
        open_switcher(app, w_b)
        app.wait(lambda: "Alpha" in (w_b.text(".picker") or ""), "Alpha listed")
        w_b.click(".picker .graph", text="Alpha")

    w_a2 = app.new_window(switch_back_to_alpha)
    app.wait(lambda: len(app.windows()) == 1, "Beta window closed")
    app.wait(lambda: w_a2.js("document.querySelectorAll('.split').length === 2"), "Alpha's split restored")
    app.wait(lambda: w_a2.js("document.querySelectorAll('[role=tab]').length >= 3"), "Alpha's tabs restored")
    assert "AlphaSide" in (w_a2.text(".side.left") or "") or "AlphaNote" in (w_a2.text(".side.left") or "")
    assert "BETA_EDIT" not in (alpha / "pages/AlphaSide.md").read_text()


def test_refusals_write_nothing_and_create_new_graph(apps, tmp_path):
    open_root = tmp_path / "open-area"
    alpha = make_graph(open_root, "Alpha", {JOURNAL: "- alpha\n", "pages/One.md": "- one\n"})
    empty_dir = tmp_path / "empty-dir"
    empty_dir.mkdir()
    junk_dir = tmp_path / "junk-dir"
    junk_dir.mkdir()
    (junk_dir / "readme.txt").write_text("plain text")
    (junk_dir / "photo.png").write_bytes(b"\x89PNG\r\n")
    db_dir = tmp_path / "logseq-db"
    (db_dir / "logseq").mkdir(parents=True)
    (db_dir / "db.sqlite").write_bytes(b"SQLite format 3\x00")
    db_before = snapshot_tree(db_dir)
    junk_before = snapshot_tree(junk_dir)

    app = boot(apps, alpha)
    w = app.main
    app.wait(lambda: "alpha" in rows(w), "alpha loaded")

    # Open existing graph dialog and verify every refusal stays inline and writes NOTHING
    open_switcher(app, w)
    w.click(".picker [role=option]", text="Open folder")
    app.wait(lambda: w.js("!!document.querySelector('.graph-form [name=folder]')"), "open dialog open")

    for target, phrase in [
        (alpha / "pages", "lies inside"),
        (open_root, "which is open, lies inside"),
        (db_dir, "database graph"),
        (junk_dir, "no notes in"),
        (tmp_path / "does-not-exist", "There is no folder"),
    ]:
        set_input(w, ".graph-form [name=folder]", str(target))
        w.click(".dialog .yes")
        app.wait(lambda p=phrase: p in (w.text(".graph-form .harm") or ""), f"refusal mentions {phrase!r}")

    assert snapshot_tree(empty_dir) == {}, "empty folder untouched"
    assert snapshot_tree(junk_dir) == junk_before, "non-graph folder untouched"
    assert snapshot_tree(db_dir) == db_before, "Logseq database graph untouched"
    w.press("Escape")
    app.wait(lambda: w.js("!document.querySelector('.dialog')"), "open dialog closed")

    # Create new graph dialog: refuse bad names without creating anything, then create valid graph
    parent = tmp_path / "workspace"
    parent.mkdir()
    existing = parent / "Taken"
    existing.mkdir()

    open_switcher(app, w)
    w.click(".picker [role=option]", text="Create new graph")
    app.wait(lambda: w.js("!!document.querySelector('.graph-form [name=name]')"), "new graph dialog open")
    set_input(w, ".graph-form [name=folder]", str(parent))

    for bad_name, phrase in [
        *((bad, "can't have this name") for bad in ("", ".hidden", "bad/name", "CON", "notes.", "a" * 256)),
        ("Taken", "There is something at"),
    ]:
        set_input(w, ".graph-form [name=name]", bad_name)
        w.click(".dialog .yes")
        app.wait(lambda p=phrase: p in (w.text(".graph-form .harm") or ""), f"bad name {bad_name!r} says {phrase!r}")

    assert sorted(p.name for p in parent.iterdir()) == ["Taken"], "no bad graph folder created"

    # Now create a valid new graph in a new window
    set_input(w, ".graph-form [name=name]", "Fresh Notes")
    w.click(".graph-form [type=checkbox]")
    w_new = app.new_window(lambda: w.click(".dialog .yes"))
    fresh = parent / "Fresh Notes"
    app.wait(lambda: (fresh / "logseq/config.edn").is_file(), "config.edn created")
    assert ":triple-lowbar" in (fresh / "logseq/config.edn").read_text()
    assert (fresh / "pages").is_dir() and (fresh / "journals").is_dir() and (fresh / "assets").is_dir()
    app.wait(lambda: w_new.js("!!document.querySelector('.cm-line')"), "new graph opens on today's journal")
    w_new.click(".cm-line")
    app.type("first fresh note")
    app.wait(lambda: "first fresh note" in read_text_opt(fresh / JOURNAL), "new graph saves edits", 15)


def test_missing_graph_reasons_locate_and_moved_graph(apps):
    # Use `apps.folder` (real filesystem with a drive UUID, unlike tmpfs `/tmp`) so moving a folder keeps `(drive, inode)`.
    base = apps.folder / "missing-cases"
    base.mkdir()
    alpha = make_graph(base, "Alpha", {JOURNAL: "- alpha\n"})
    movable = make_graph(base, "Movable", {JOURNAL: "- movable [[MovedPage]]\n", "pages/MovedPage.md": "- kept page\n"})
    replaced = make_graph(base, "Replaced", {JOURNAL: "- replaced\n"})
    unreadable = make_graph(base, "Unreadable", {JOURNAL: "- unreadable\n"})

    # Open each briefly so all share one Home and have drawers + tine-graph-id
    m_app = boot(apps, movable)
    home = m_app.home
    m_app.wait(lambda: has_row(m_app.main, "movable"), "movable loaded")
    m_app.main.click(".mark.PageLink", text="MovedPage", mods=("ctrl",))
    m_app.wait(lambda: m_app.main.js("document.querySelectorAll('[role=tab]').length === 2"), "tab opened in Movable")
    assert m_app.close() == 0

    for g, word in ((replaced, "replaced"), (unreadable, "unreadable")):
        tmp_app = boot(apps, g, home=home)
        tmp_app.wait(lambda w=word, a=tmp_app: w in rows(a.main), f"{word} loaded")
        assert tmp_app.close() == 0

    # Now create all three missing states on disk
    moved_here = base / "MovableRelocated"
    shutil.move(str(movable), str(moved_here))
    shutil.move(str(replaced), str(base / "Before"))
    make_graph(base, "Replaced", {JOURNAL: "- another\n"})
    unreadable.chmod(0o000)

    try:
        app = boot(apps, alpha, home=home)
        w = app.main
        app.wait(lambda: "alpha" in rows(w), "alpha loaded")
        open_switcher(app, w)
        app.wait(lambda: w.js("document.querySelectorAll('.picker .graph').length === 4"), "all four rows shown")
        menu_text = w.text(".picker") or ""
        assert "The folder is gone or has another name" in menu_text, menu_text
        assert "Another graph stands here now" in menu_text, menu_text
        assert "You may not read this folder" in menu_text, menu_text

        # Click Movable -> Locate folder … -> point to moved_here -> restores its 2 tabs!
        w.click(".picker .graph", text="Movable")
        app.wait(lambda: w.js("!!document.querySelector('[role=menu]')"), "missing graph menu opens")
        w.click("[role=menuitem]", text="Locate folder")
        app.wait(lambda: w.js("!!document.querySelector('.graph-form [name=folder]')"), "locate dialog opens")
        set_input(w, ".graph-form [name=folder]", str(moved_here))
        w_moved = app.new_window(lambda: w.click(".dialog .yes"))
        app.wait(lambda: len(app.windows()) == 1, "Alpha window closed")
        app.wait(lambda: w_moved.js("document.querySelectorAll('[role=tab]').length === 2"), "moved graph restored its 2 tabs")
        open_switcher(app, w_moved)
        app.wait(lambda: "MovableRelocated" in (w_moved.text(".picker") or "")
                 and "The folder is gone or has another name" not in (w_moved.text(".picker") or ""),
                 "stale missing entry replaced by relocated graph")
    finally:
        unreadable.chmod(0o755)


def test_a_graph_that_was_renamed_comes_with_its_unsaved_text(apps):  # chapter 12
    app, alpha, beta = two(apps, apps.folder)
    assert app.close() == 0
    (beta / "journals").chmod(0o500)
    before = boot(apps, beta, home=app.home)
    before.wait(lambda: has_row(before.main, "beta start"), "Beta is shown")
    end_of(before.main, "beta start")
    before.type(" UNSAVED")
    before.wait(lambda: "UNSAVED" in "\n".join(rows(before.main)), "it is on the screen")
    time.sleep(1.5)  # it is in the log
    before.kill()
    (beta / "journals").chmod(0o700)
    there = beta.rename(beta.parent / "Renamed")
    app = boot(apps, alpha, home=app.home)
    open_switcher(app, app.main)
    app.main.click(".picker .graph", text="Beta")
    app.main.click("[role=menuitem]", text="Locate folder")
    set_input(app.main, ".graph-form [name=folder]", str(alpha.parent))
    app.main.click(".dialog .yes")
    app.wait(lambda: app.main.text(".graph-form .harm"), "another folder is refused")
    set_input(app.main, ".graph-form [name=folder]", str(there))
    new = app.new_window(lambda: app.main.click(".dialog .yes"))
    app.wait(lambda: "UNSAVED" in (there / JOURNAL).read_text(), "what was not saved is in its file")
    app.wait(lambda: "UNSAVED" in "\n".join(rows(new)), "and on the screen")


def test_an_empty_folder_becomes_a_graph(apps, tmp_path):
    app, alpha, beta = two(apps, tmp_path)
    empty = tmp_path / "Empty"
    empty.mkdir()
    new = app.new_window(lambda: open_via_dialog(app, app.main, empty))
    new.click(".cm-line")
    app.type("first")
    app.wait(lambda: "first" in read_text_opt(empty / JOURNAL), "it is saved there")


def test_a_graph_that_was_left_unsaved_is_kept_until_it_is_saved(apps):
    app, alpha, beta = two(apps, apps.folder)
    (alpha / "journals").chmod(0o500)
    try:
        end_of(app.main, "alpha start")
        app.type(" UNSAVED")
        app.wait(lambda: "UNSAVED" in "\n".join(rows(app.main)), "it is on the screen")
        new = to_beta(app)
        app.wait(lambda: app.windows() == [new], "only Beta has a window")
        app.wait(lambda: "Not saved yet in Alpha" in (new.text(".notices") or ""), "he is told in Beta")
        keep_of(app, new, "graphs-unsaved")
        assert "UNSAVED" not in (alpha / JOURNAL).read_text()
    finally:
        (alpha / "journals").chmod(0o700)
    app.wait(lambda: "UNSAVED" in (alpha / JOURNAL).read_text(), "it comes into its file", 60)
    assert (beta / JOURNAL).read_text() == "- beta start\n"
    assert app.close() == 0


def test_first_start_chooser_guide_and_failed_last_graph(apps, tmp_path):
    # 1. Fresh start with no graph arg shows Start screen
    first = start_no_args(apps)
    home = first.home
    first.wait(lambda: "Welcome to Tine Next" in (first.main.text(".choosing") or ""), "welcome start screen shown")
    keep(first, "start-screen-first")

    # 2. Try the Guide opens Guide graph without touching any user folder and closes chooser
    w_guide = first.new_window(lambda: first.main.click(".choosing button", text="Try the Guide"))
    first.wait(lambda: len(first.windows()) == 1, "chooser closed")
    first.wait(lambda: "Welcome to Tine" in "\n".join(rows(w_guide)), "Guide opened on Guide page", 15)
    assert first.close() == 0

    # 3. Restarting with no args still shows chooser (Guide is not remembered as user's last graph)
    second = start_no_args(apps, home=home)
    second.wait(lambda: "Welcome to Tine Next" in (second.main.text(".choosing") or ""), "chooser shown again")

    # 4. Create a new graph from the chooser
    second.main.click(".choosing button", text="Create a new graph")
    second.wait(lambda: second.main.js("!!document.querySelector('.graph-form [name=name]')"), "new graph form open")
    set_input(second.main, ".graph-form [name=name]", "Starter")
    set_input(second.main, ".graph-form [name=folder]", str(tmp_path))
    w_starter = second.new_window(lambda: second.main.click(".dialog .yes"))
    starter = tmp_path / "Starter"
    second.wait(lambda: len(second.windows()) == 1, "chooser closed after creating Starter")
    second.wait(lambda: w_starter.js("!!document.querySelector('.cm-line')"), "Starter journal loaded")
    w_starter.click(".cm-line")
    second.type("starter hello")
    second.wait(lambda: "starter hello" in read_text_opt(starter / JOURNAL), "Starter saved")
    assert second.close() == 0

    # 5. Restarting with no args auto-opens Starter directly (no chooser!)
    third = start_no_args(apps, home=home, ready_expr="document.querySelector('.cm-content')")
    third.wait(lambda: "starter hello" in rows(third.main), "last graph reopened automatically")
    assert third.close() == 0

    # 6. Delete Starter folder and restart with no args -> failed-last-graph screen with Try again & Copy details
    shutil.rmtree(starter)
    fourth = start_no_args(apps, home=home)
    fourth.wait(lambda: fourth.main.js("!!document.querySelector('.choosing .harm')"), "failed start screen shown")
    failed_text = fourth.main.text(".choosing") or ""
    assert str(starter) in failed_text and "folder is gone" in failed_text, failed_text
    keep(fourth, "start-screen-failed")
    # it has the colours of every window: the menu of a line lies over the list and is read
    fourth.main.click(".graph-line .picture")
    fourth.wait(lambda: fourth.main.js("!!document.querySelector('.layer.menu .entries')"), "the menu of a graph")
    keep(fourth, "start-screen-menu")
    page, letters, menu, line = fourth.main.js("(() => { const of = (e, what) => getComputedStyle(document.querySelector(e))[what]; return [of('body', 'backgroundColor'), of('body', 'color'), of('.layer.menu > .box', 'backgroundColor'), of('.layer.menu > .box', 'borderTopColor')]; })()")
    assert "rgba(0, 0, 0, 0)" not in (page, menu) and letters not in (page, menu, "rgb(0, 0, 0)") and line != letters, (page, letters, menu, line)
    fourth.main.press("Escape")
    fourth.main.click(".choosing button", text="Copy details")
    fourth.wait(lambda: str(starter) in fourth.clipboard(), "failure details copied")

    # Can still open another graph from the failed-start screen
    backup_graph = make_graph(tmp_path, "Other", {JOURNAL: "- other graph\n"})
    fourth.main.click(".choosing button", text="Open an existing graph")
    fourth.wait(lambda: fourth.main.js("!!document.querySelector('.graph-form [name=folder]')"), "open dialog open")
    set_input(fourth.main, ".graph-form [name=folder]", str(backup_graph))
    w_other = fourth.new_window(lambda: fourth.main.click(".dialog .yes"))
    fourth.wait(lambda: len(fourth.windows()) == 1, "failed chooser closed")
    fourth.wait(lambda: "other graph" in rows(w_other), "Other graph opened")
    assert fourth.close() == 0


def two(apps, tmp_path, there="- beta start\n", **env):
    """Alpha is open, Beta is known by its folder"""
    alpha = make_graph(tmp_path, "Alpha", {JOURNAL: "- alpha start\n"})
    beta = make_graph(tmp_path, "Beta", {JOURNAL: there})
    before = boot(apps, beta, **env)
    before.wait(lambda: has_row(before.main, there[2:].strip()), "Beta was opened once")
    assert before.close() == 0
    app = boot(apps, alpha, home=before.home, **env)
    app.wait(lambda: has_row(app.main, "alpha start"), "Alpha is shown")
    return app, alpha, beta


def to_beta(app, times=1):
    """by a click on its row, or more in the same moment"""
    open_switcher(app, app.main)
    app.wait(lambda: app.main.js("document.querySelectorAll('.picker .graph').length === 2"), "both are listed")
    pick = "[...document.querySelectorAll('.picker .graph')].find((b) => b.innerText.includes('Beta'))"
    return app.new_window(lambda: app.main.js(f"(() => {{ const b = {pick}; for (let n = 0; n < {times}; n++) b.dispatchEvent(new MouseEvent('mouseup', {{ bubbles: true }})); }})()"))


@pytest.mark.parametrize("times", [1, 2])
def test_what_is_on_its_way_comes_into_the_graph_it_was_begun_in(apps, tmp_path, times):  # chapter 10, "Exactly"
    app, alpha, beta = two(apps, tmp_path)
    old = app.main
    end_of(old, "alpha start")
    slow(app, tmp_path / "a.mp4")
    app.type(" since")
    app.wait(lambda: " since" in (alpha / JOURNAL).read_text(), "what was typed is in the file")
    new = to_beta(app, times)
    app.wait(lambda: has_row(new, "beta start"), "Beta is shown")
    time.sleep(1)
    assert old in app.windows(), "the old window waits for its file"
    comes(tmp_path / "a.mp4")
    app.wait(lambda: app.windows() == [new], "then it goes by itself")
    app.wait(lambda: "![](../assets/a.mp4) since" in (alpha / JOURNAL).read_text(), "its place is in the file")
    assert (beta / JOURNAL).read_text() == "- beta start\n" and not (beta / "assets").exists()


def test_s125_keys_typed_through_a_switch(apps, tmp_path):
    app, alpha, beta = two(apps, tmp_path)
    end_of(app.main, "alpha start")
    app.type(" before")
    app.press("ctrl+alt+g")
    app.type("Beta")
    app.wait(lambda: app.main.js("document.querySelectorAll('.picker .graph').length === 1"), "Beta is found")

    def goes_on():
        app.screen.press("Return")
        for _ in range(40):
            app.screen.type("xq ")
            time.sleep(0.03)
    new = app.new_window(goes_on)
    app.wait(lambda: app.windows() == [new] and has_row(new, "beta start"), "only Beta is there")
    new.settle()
    assert (beta / JOURNAL).read_text() == "- beta start\n"
    assert (alpha / JOURNAL).read_text().startswith("- alpha start before")


def test_each_graph_has_its_own_box_for_captures(apps, tmp_path):  # chapters 10 and 15, S125
    """It opens on the graph in which he was last; what stands in it and what is filed never comes into the other one."""
    app, alpha, beta = two(apps, tmp_path)
    a = app.main
    b = app.new_window(lambda: open_via_dialog(app, a, beta, new_window=True))
    app.wait(lambda: has_row(b, "beta start"), "Beta stands beside Alpha")

    def goes_into(window):
        app.screen.activate(window.xid)
        app.wait(lambda: app.screen.active() == window.xid, "he is in the other window")

    goes_into(b)
    box = open_capture(app)
    assert "Beta" in box.text(".capture > header"), "he was in Beta last"
    box.type("for beta")
    box.press("Escape")
    app.wait(lambda: capture_window(app) is None, "the box has gone")

    goes_into(a)
    box = open_capture(app)
    assert "Alpha" in box.text(".capture > header"), "now he was in Alpha last"
    assert rows(box) in ([], [""]), rows(box)
    box.type("for alpha")
    files(app, box)
    app.wait(lambda: "for alpha" in (alpha / JOURNAL).read_text(), "it is in Alpha")

    goes_into(b)
    box = open_capture(app)
    app.wait(lambda: rows(box) == ["for beta"], "what stood in the box of Beta")
    files(app, box)
    app.wait(lambda: "for beta" in (beta / JOURNAL).read_text(), "it is in Beta")
    assert "for beta" not in (alpha / JOURNAL).read_text() and "for alpha" not in (beta / JOURNAL).read_text()

    goes_into(a)  # the start without a graph, and a capture then, take the one used last, not the one opened last
    assert app.close() == 0, "a box that nobody sees holds nothing open"
    cold = apps.start({"cmd": [TINE_BIN, "capture"], "ready": "document.querySelector('.capture .cm-content')",
                       "env": {"TINE_NEXT_INSPECT": "1"}}, alpha, home=app.home)
    assert "Alpha" in cold.main.text(".capture > header")
    cold.main.type("cold")
    cold.main.press("ctrl+Return")
    assert cold.exit(20) == 0
    assert "cold" in (alpha / JOURNAL).read_text()


def test_folder_already_open_does_not_prevent_the_next_switch(apps, tmp_path):
    alpha, beta = [make_graph(tmp_path, name, {JOURNAL: f"- {name} one\n"}) for name in ("Alpha", "Beta")]
    app = boot(apps, alpha)
    w = app.main
    other = app.new_window(lambda: open_via_dialog(app, w, beta, new_window=True))
    app.wait(lambda: "Beta one" in rows(other), "second window ready")
    app.screen.activate(w.xid)
    app.wait(lambda: app.screen.active() == w.xid, "Alpha active")
    open_via_dialog(app, w, beta)
    app.wait(lambda: app.screen.active() == other.xid, "brings Beta forward")
    app.screen.activate(w.xid)
    app.wait(lambda: app.screen.active() == w.xid, "Alpha active")
    open_via_dialog(app, w, tmp_path / "absent")
    app.wait(lambda: w.js("!!document.querySelector('.graph-form .harm')?.innerText"), "tries the next folder")
