"""The icon in the system tray (chapter 19), with a tray of the tests' own (`tests/app/tray.py`)."""
import json
import os
import pathlib
import signal
import subprocess
import time

import pytest

from app import App, ON_WAYLAND, wait
from tinekit import *
from test_windows import web_processes
from tray import TrayWatcher
from test_settings import look as settings_look, press as settings_press, show as settings_show

pytestmark = pytest.mark.needs("window")

ICON, MINIMIZED, HIDDEN_START = "Icon in the system tray", "Hide minimised windows in the tray", "Start hidden in the tray"


def launch_second(home, screen, *args):
    """as a menu of the desktop starts it: on Wayland with a token, without which no window may come to the front"""
    env = {**home.env, **screen.env, "TINE_NEXT_INSPECT": "1"}
    menu = screen.pressed() if ON_WAYLAND else None
    try:
        if menu:
            screen.button(False)
            env["XDG_ACTIVATION_TOKEN"] = menu.token()
        return subprocess.run([TINE_BIN, *map(str, args)], env=env, cwd=home.folder,
                              stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, timeout=20)
    finally:
        if menu:
            menu.link.close()


def minimize_window(app, window):
    """Minimises the window via the window manager (X11 ICCCM or KWin Wayland plasma-window-management)."""
    if hasattr(app.screen, "_now"):
        w = app.screen._now().get(window.xid)
        assert w is not None, f"window {window.xid} not found on Wayland"
        w.thing.set_state(2, 2)
        app.screen.link.sync()
    else:
        app.screen._ask_wm(window.xid, "WM_CHANGE_STATE", 3)


def device_settings_path(home):
    return pathlib.Path(home.folder, "data", "net.tine.next", "settings.jsonl")


def keep(app, window, name):
    if folder := os.environ.get("PICTURES"):
        pathlib.Path(folder).mkdir(parents=True, exist_ok=True)
        window.settle()
        time.sleep(0.25)
        app.picture(pathlib.Path(folder, f"{name}.png"))


# ---- Tests ----

def test_off_by_default_pays_nothing(apps):
    """All tray options default off: no D-Bus registration, no appindicator library loaded, last close exits."""
    home = apps.home()
    watcher = TrayWatcher(home.env["DBUS_SESSION_BUS_ADDRESS"])
    try:
        app = boot(apps, apps.graph({JOURNAL: "- fresh\n"}), home=home)
        app.wait(lambda: rows(app.main) == ["fresh"], "today is shown")
        time.sleep(0.3)
        assert watcher.items == [], f"tray should not register when off: {watcher.items}"
        maps = pathlib.Path(f"/proc/{app.pid}/maps").read_text(errors="replace")
        assert "appindicator" not in maps, "libappindicator must not be loaded when tray is off (or on Linux)"
        settings_show(app, app.main, "tray")
        app.wait(lambda: "Icon in the system tray" in settings_look(app.main), "tray settings listed")
        seen = settings_look(app.main)
        assert seen["Icon in the system tray"] == "false"
        assert MINIMIZED not in seen and HIDDEN_START not in seen, "what belongs to it comes with it"
        assert app.close() == 0
    finally:
        watcher.close()


def test_no_tray_host_shows_window_and_says_why(apps):
    """Without a tray host, enabling tray explains why and keeps dependent switches disabled; start-hidden still shows."""
    home = apps.home()
    graph = apps.graph({JOURNAL: "- visible\n"})
    app = boot(apps, graph, home=home)
    app.wait(lambda: rows(app.main) == ["visible"], "today is shown")
    settings_show(app, app.main, "tray")
    app.wait(lambda: "Icon in the system tray" in settings_look(app.main), "tray settings listed")
    settings_press(app.main, "Icon in the system tray")
    app.wait(lambda: any("no system tray now" in n for n in notices(app.main)), "explains why there is no tray")
    assert MINIMIZED not in settings_look(app.main)
    keep(app, app.main, "tray-no-host")
    assert app.close() == 0

    # Even if TrayStartHidden was saved on another desktop, starting without a tray host shows the window and says why.
    sf = device_settings_path(home)
    sf.write_text(sf.read_text() + '{"StartsInTray":true}\n')
    again = boot(apps, graph, home=home)
    again.wait(lambda: rows(again.main) == ["visible"], "window shows as usual without a tray")
    again.wait(lambda: any("no system tray now" in n for n in notices(again.main)), "says why at startup")
    assert again.close() == 0


def test_show_hide_capture_quit_and_second_launch(apps):
    """Full tray lifecycle: Show, Hide, Quick capture while hidden, second-launch recovery, Activate toggle, last close exits."""
    home = apps.home()
    watcher = TrayWatcher(home.env["DBUS_SESSION_BUS_ADDRESS"])
    try:
        graph = apps.graph({JOURNAL: "- hello\n", "pages/Notes.md": "- second split\n"})
        app = boot(apps, graph, home=home)
        w = app.main
        app.wait(lambda: rows(w) == ["hello"], "today is shown")
        # Open a second split so we can verify arrangement survival across hide/show/second-launch.
        w.press("ctrl+backslash")
        app.wait(lambda: w.js("document.querySelectorAll('.split').length") == 2, "two splits open")

        settings_show(app, w, "tray")
        app.wait(lambda: "Icon in the system tray" in settings_look(w), "tray settings listed")
        settings_press(w, "Icon in the system tray")
        app.wait(lambda: len(watcher.items) == 1, "item registered with watcher")
        app.wait(lambda: HIDDEN_START in settings_look(w), "start-hidden switch is there")
        assert (MINIMIZED in settings_look(w)) != ON_WAYLAND, "only where the system tells that a window is minimised"
        keep(app, w, "tray-active-wayland" if ON_WAYLAND else "tray-active")
        w.press("Escape")

        # Inspect SNI properties and DBusMenu items.
        props = watcher.item_props()
        assert props["Status"] == "Active"
        assert props["WindowId"] == 0
        assert props["ItemIsMenu"] is False
        assert props["Menu"] == "/MenuBar"
        assert props["IconPixmap"] and len(props["IconPixmap"][0][2]) > 0
        items = watcher.menu_items()
        labels = [label for _, label, _, kind in items if kind != "separator"]
        assert labels == ["Show Tine", "Hide Tine", "Quick capture", "Quit Tine"], items

        # Hide from tray menu -> window withdraws, process stays alive, Hide becomes disabled.
        watcher.click_label("Hide Tine")
        app.wait(lambda: app.windows() == [], "window hidden to tray")
        assert app.proc.poll() is None

        # Quick capture from tray while notes window is hidden: dismiss keeps draft, return submits it.
        watcher.click_label("Quick capture")
        box = app.wait(lambda: next((win for win in app.windows() if "Quick capture" in win.title), None), "capture box opens")
        app.wait(lambda: app.screen.active() == box.xid, "capture box focused")
        app.screen.type("captured from tray")
        app.wait(lambda: "captured from tray" in (box.text(".capture") or ""), "typed in capture box")
        app.screen.press("Escape")
        app.wait(lambda: app.windows() == [], "dismissed capture box leaves notes hidden")
        watcher.click_label("Quick capture")
        box = app.wait(lambda: next((win for win in app.windows() if "Quick capture" in win.title), None), "capture box reopens")
        app.wait(lambda: "captured from tray" in (box.text(".capture") or ""), "draft preserved on return")
        app.screen.press("ctrl+Return")
        app.wait(lambda: "captured from tray" in (app.read(JOURNAL) or ""), "capture filed")
        app.wait(lambda: app.windows() == [], "capture box hides and notes window stays hidden")

        # Starting Tine again brings the hidden window back with splits intact and same process.
        second = launch_second(home, app.screen)
        assert second.returncode == 0, second.stderr
        restored = app.wait(lambda: app.windows()[0] if app.windows() else None, "second launch restores hidden window")
        app.wait(lambda: app.screen.active() == restored.xid, "restored window focused")
        assert restored.js("document.querySelectorAll('.split').length") == 2, "splits preserved"
        app.wait(lambda: "captured from tray" in "\n".join(rows(restored)), "captured line visible")

        # Left-click Activate toggles hide; an incoming error (bad tine:// link) unhides visibly and explains.
        watcher.activate()
        app.wait(lambda: app.windows() == [], "Activate hides visible window")
        bad_link = launch_second(home, app.screen, "tine://not-a-valid-link")
        assert bad_link.returncode != 0
        unhidden = app.wait(lambda: app.windows()[0] if app.windows() else None, "bad link unhides hidden window")
        app.wait(lambda: any("tine://" in n or "link" in n.lower() for n in notices(unhidden)), "error notice shown visibly")

        # Hide again, Show Tine restores.
        watcher.click_label("Hide Tine")
        app.wait(lambda: app.windows() == [], "hidden again")
        watcher.click_label("Show Tine")
        shown = app.wait(lambda: app.windows()[0] if app.windows() else None, "Show restores window")
        app.wait(lambda: app.screen.active() == shown.xid, "shown window focused")

        # Turning tray off unregisters cleanly from watcher.
        settings_show(app, shown, "tray")
        settings_press(shown, "Icon in the system tray")
        app.wait(lambda: watcher.items == [], "tray unregistered when switched off")
        shown.press("Escape")

        # Re-enable, then close the last window with X -> still ends the program.
        settings_show(app, shown, "tray")
        settings_press(shown, "Icon in the system tray")
        app.wait(lambda: len(watcher.items) == 1, "tray re-registered")
        shown.press("Escape")
        shown.close()
        assert app.exit(20) == 0
        wait(lambda: watcher.items == [], "tray unregistered on exit")
    finally:
        watcher.close()


@pytest.mark.parametrize("how", ["watcher_dies", "host_unregisters"])
def test_host_disappears_while_hidden_restores_window(apps, how):
    """When the tray host goes away while Tine is hidden, hidden windows immediately come back and say why."""
    home = apps.home()
    watcher = TrayWatcher(home.env["DBUS_SESSION_BUS_ADDRESS"])
    try:
        app = boot(apps, apps.graph({JOURNAL: "- never lost\n"}), home=home)
        w = app.main
        app.wait(lambda: rows(w) == ["never lost"], "today is shown")
        settings_show(app, w, "tray")
        settings_press(w, "Icon in the system tray")
        app.wait(lambda: len(watcher.items) == 1, "registered")
        w.press("Escape")

        watcher.click_label("Hide Tine")
        app.wait(lambda: app.windows() == [], "hidden")

        if how == "watcher_dies":
            watcher.close()
        else:
            watcher.drop_host()

        back = app.wait(lambda: app.windows()[0] if app.windows() else None, "window restored when tray host goes away")
        app.wait(lambda: any("no system tray now" in n for n in notices(back)), "explains why window came back")

        if how == "host_unregisters":
            watcher.restore_host()
            app.wait(lambda: all("no system tray now" not in n for n in notices(back)), "notice clears when host returns")
        assert app.close() == 0
    finally:
        watcher.close()


def test_hide_on_minimise_and_start_hidden(apps):
    """Minimising hides to tray on X11 (honestly unavailable on Wayland); start-hidden hides until Show/Activate or second start."""
    home = apps.home()
    watcher = TrayWatcher(home.env["DBUS_SESSION_BUS_ADDRESS"])
    try:
        graph = apps.graph({JOURNAL: "- keep me\n"})
        app = boot(apps, graph, home=home)
        w = app.main
        app.wait(lambda: rows(w) == ["keep me"], "today is shown")
        settings_show(app, w, "tray")
        settings_press(w, "Icon in the system tray")
        app.wait(lambda: len(watcher.items) == 1, "registered")
        app.wait(lambda: HIDDEN_START in settings_look(w), "start hidden is there")
        if not ON_WAYLAND:
            settings_press(w, MINIMIZED)
        settings_press(w, "Start hidden in the tray")
        app.wait(lambda: settings_look(w)["Start hidden in the tray"] == "true", "start hidden saved")
        w.press("Escape")

        if not ON_WAYLAND:
            # Minimising hides the window to the tray (withdrawn from _NET_CLIENT_LIST), and Show restores cleanly without re-hiding.
            minimize_window(app, w)
            app.wait(lambda: app.windows() == [], "minimise hides window to tray")
            assert app.proc.poll() is None

            watcher.click_label("Show Tine")
            back = app.wait(lambda: app.windows()[0] if app.windows() else None, "Show restores minimised window")
            app.wait(lambda: rows(back) == ["keep me"], "notes intact")
            time.sleep(0.4)
            assert len(app.windows()) == 1, "restored window stays visible and does not re-iconify"

        watcher.click_label("Quit Tine")
        assert app.exit(20) == 0
        wait(lambda: watcher.items == [], "tray unregistered on quit")

        # Restart with Start hidden enabled and watcher present: starts hidden with no visible window.
        hidden_app = boot(apps, graph, home=home, ready=False)
        wait(lambda: len(watcher.items) == 1, "tray registered during hidden start")
        time.sleep(0.8)
        assert hidden_app.windows() == [], f"expected hidden start, saw {hidden_app.windows()}"
        assert hidden_app.proc.poll() is None

        if ON_WAYLAND:
            # ProvideXdgActivationToken + Activate brings the hidden window forward and focuses it over another app on Wayland.
            other = hidden_app.screen.pressed()
            try:
                hidden_app.screen.button(False)
                watcher.activate(token=other.token())
                wait(lambda: hidden_app.windows() and hidden_app.screen.active() == hidden_app.main.xid, "Wayland activation token focuses restored window")
                hidden_app.ready()
                hidden_app.wait(lambda: rows(hidden_app.main) == ["keep me"], "hidden start window revealed with notes")
            finally:
                other.link.close()
        else:
            # Second launch reveals the hidden window.
            second = launch_second(home, hidden_app.screen)
            assert second.returncode == 0, second.stderr
            hidden_app.ready()
            hidden_app.wait(lambda: rows(hidden_app.main) == ["keep me"], "hidden start window revealed with notes")
        assert hidden_app.close() == 0
    finally:
        watcher.close()


def test_pending_keys_kept_when_hiding(apps):
    """Letters typed right before hiding on a slow page are flushed before hide and never lost."""
    home = apps.home()
    watcher = TrayWatcher(home.env["DBUS_SESSION_BUS_ADDRESS"])
    try:
        app = boot(apps, apps.graph({JOURNAL: "- first\n" + "".join(f"- row {i}\n" for i in range(400))}), home=home)
        w = app.main
        app.wait(lambda: rows(w) and "row 399" in rows(w)[-1], "today is shown")
        settings_show(app, w, "tray")
        settings_press(w, "Icon in the system tray")
        app.wait(lambda: len(watcher.items) == 1, "registered")
        w.press("Escape")

        end_of(w, "row 399")
        w.js("setInterval(() => { const t = performance.now(); while (performance.now() - t < 50); }, 55)")
        app.type(" keptacrosshide")
        watcher.click_label("Hide Tine")
        app.wait(lambda: app.windows() == [], "hidden after flushing keys", 20)
        app.wait(lambda: "- row 399 keptacrosshide" in (app.read(JOURNAL) or ""), "all typed letters saved", 20)

        watcher.click_label("Show Tine")
        back = app.wait(lambda: app.windows()[0] if app.windows() else None, "restored")
        app.wait(lambda: rows(back) and "row 399 keptacrosshide" in rows(back)[-1], "text intact on restore")
        assert app.close() == 0
    finally:
        watcher.close()


@pytest.mark.skipif("IME_ROOT" not in os.environ, reason="needs real input method under input-methods.sh")
def test_composed_word_kept_across_hide_and_minimise(apps):
    """An uncommitted IME composition is flushed and kept when hiding via tray or hide-on-minimise."""
    from test_composition import compose, engine

    home = apps.home()
    watcher = TrayWatcher(home.env["DBUS_SESSION_BUS_ADDRESS"])
    try:
        passed = ("LD_LIBRARY_PATH", "GI_TYPELIB_PATH", "PYTHONPATH", "GTK_IM_MODULE_FILE", "GSETTINGS_BACKEND",
                  "GSETTINGS_SCHEMA_DIR", "IME_ROOT", "PATH")
        work = apps.folder / "ime-tray"
        work.mkdir(exist_ok=True)
        c = conf(GTK_IM_MODULE="ibus", WORK=work, **{k: os.environ[k] for k in passed if k in os.environ})
        c["before"] = ["sh", "-c",
                       'ibus-daemon -d --panel disable --config disable --emoji-extension disable; '
                       'for i in $(seq 100); do ibus list-engine >/dev/null 2>&1 && break; sleep 0.05; done; exec "$0" "$@"']
        app = apps.start(c, apps.graph({JOURNAL: "- start\n- second\n"}), home=home)
        app.wait = lambda condition, what="the condition", limit=LIMIT: App.wait(app, condition, what, limit)
        engine(app, "xkb:us::eng")
        w = app.main
        app.wait(lambda: rows(w) == ["start", "second"], "today is shown")
        settings_show(app, w, "tray")
        settings_press(w, "Icon in the system tray")
        app.wait(lambda: len(watcher.items) == 1, "registered")
        if not ON_WAYLAND:
            app.wait(lambda: MINIMIZED in settings_look(w), "it is there")
            settings_press(w, MINIMIZED)
        w.press("Escape")

        # Explicit tray Hide while composing Japanese.
        end_of(w, "start")
        app.type(" ")
        compose(app, "ja", w)
        watcher.click_label("Hide Tine")
        app.wait(lambda: app.windows() == [], "hidden while composing")
        app.wait(lambda: "start にほん" in (app.read(JOURNAL) or ""), "composed word kept on explicit hide", 15)

        watcher.click_label("Show Tine")
        back = app.wait(lambda: app.windows()[0] if app.windows() else None, "restored")
        app.wait(lambda: any("start にほん" in r for r in rows(back)), "composed word visible after restore")

        if ON_WAYLAND:
            assert app.close() == 0
            return
        # Hide-on-minimise while composing Japanese.
        engine(app, "xkb:us::eng")
        end_of(back, "second")
        app.type(" ")
        compose(app, "ja", back)
        minimize_window(app, back)
        app.wait(lambda: app.windows() == [], "minimise hides while composing")
        app.wait(lambda: "second にほん" in (app.read(JOURNAL) or ""), "composed word kept on minimise", 15)

        watcher.click_label("Show Tine")
        back2 = app.wait(lambda: app.windows()[0] if app.windows() else None, "restored after minimise")
        app.wait(lambda: any("second にほん" in r for r in rows(back2)), "both composed words intact")
        assert app.close() == 0
    finally:
        watcher.close()


def test_never_hides_question_and_tray_quit_shows_unsaved_q72(apps):
    """A blocking dialog prevents hiding; quitting from tray with an unsaved page shows Q72 visibly."""
    home = apps.home()
    watcher = TrayWatcher(home.env["DBUS_SESSION_BUS_ADDRESS"])
    try:
        graph = apps.graph({JOURNAL: "- note\n", "pages/Draft.md": "- keep\n"})
        app = boot(apps, graph, home=home, save_ms="8000")
        w = app.main
        app.wait(lambda: rows(w) == ["note"], "today is shown")
        settings_show(app, w, "tray")
        settings_press(w, "Icon in the system tray")
        app.wait(lambda: len(watcher.items) == 1, "registered")
        w.press("Escape")

        # Open a blocking confirmation dialog ("Delete page?") on Draft.
        w.press("ctrl+k")
        app.wait(lambda: w.focus()["tag"] == "input", "search open")
        w.type("Draft")
        app.wait(lambda: "Draft" in (w.text(".box") or ""), "Draft found")
        w.press("Return")
        app.wait(lambda: rows(w) == ["keep"], "Draft opened")
        w.click(".title", button=3)
        app.wait(lambda: w.js("!!document.querySelector('[role=menu]')"), "page menu open")
        w.click("[role=menu]", text="Delete page…")
        app.wait(lambda: w.js("!!document.querySelector('.layer.dialog')"), "delete question open")

        # Tray Hide must refuse while the question is unanswered.
        watcher.click_label("Hide Tine")
        app.wait(lambda: any("something in it waits for you" in n for n in notices(w)), "explains why it stayed open")
        assert len(app.windows()) == 1, "window with unanswered question must not hide"

        # Dismiss dialog, type an unsaved word (save_ms=8000 holds disk write), hide, then Quit from tray.
        w.press("Escape")
        app.wait(lambda: w.js("!document.querySelector('.layer.dialog')"), "dialog closed")
        end_of(w, "keep")
        app.type(" unsaved")
        app.wait(lambda: rows(w) == ["keep unsaved"], "typed")
        watcher.click_label("Hide Tine")
        app.wait(lambda: app.windows() == [], "hidden after dialog closed")

        # Quitting from tray with unsaved page must show Q72 question visibly.
        watcher.click_label("Quit Tine")
        q72 = app.wait(lambda: next((win for win in app.windows() if win.title == "Tine"), None),
                       "Q72 unsaved question appears visibly", 20)
        app.wait(lambda: app.screen.active() == q72.xid, "Q72 dialog is focused", 15)

        # Choose "Go back" (Escape) -> notes window returns visibly with unsaved words and finishes saving.
        app.screen.press("Escape")
        back = app.wait(lambda: next((win for win in app.windows() if "Tine Next" in win.title), None),
                        "notes window returns on Go back", 20)
        app.wait(lambda: any("keep unsaved" in r for r in rows(back)), "unsaved text still there")
        app.wait(lambda: "keep unsaved" in (app.read("pages/Draft.md") or ""), "unsaved text finishes saving", 20)
        assert app.proc.poll() is None
        assert app.close() == 0
    finally:
        watcher.close()


def test_two_graphs_several_windows_hide_and_second_start(apps):
    """Two graphs, several windows, hide all, then start again -> same process, right graph, cursor and splits."""
    home = apps.home()
    watcher = TrayWatcher(home.env["DBUS_SESSION_BUS_ADDRESS"])
    try:
        alpha = apps.graph({JOURNAL: "- alpha line\n", "pages/Side.md": "- side note\n"})
        beta = apps.graph({JOURNAL: "- beta line\n"})
        app = boot(apps, alpha, home=home)
        w_alpha = app.main
        app.wait(lambda: rows(w_alpha) == ["alpha line"], "alpha ready")
        w_alpha.press("ctrl+backslash")
        app.wait(lambda: w_alpha.js("document.querySelectorAll('.split').length") == 2, "two splits in alpha")
        settings_show(app, w_alpha, "tray")
        settings_press(w_alpha, "Icon in the system tray")
        app.wait(lambda: len(watcher.items) == 1, "tray active")
        w_alpha.press("Escape")

        # Open Beta in the same process via a second launch naming Beta.
        open_beta = launch_second(home, app.screen, beta)
        assert open_beta.returncode == 0, open_beta.stderr
        app.wait(lambda: len(app.windows()) == 2, "beta window opened in same process")
        w_beta = next(win for win in app.windows() if win.xid != w_alpha.xid)
        app.wait(lambda: rows(w_beta) == ["beta line"], "beta ready")

        # Focus Alpha again and place cursor at end of "alpha line", then hide all windows.
        w_alpha.activate()
        end_of(w_alpha, "alpha line")
        watcher.click_label("Hide Tine")
        app.wait(lambda: app.windows() == [], "both graphs hidden")

        # Launching Tine again with no args restores Alpha (last focused), with splits and cursor intact.
        again = launch_second(home, app.screen)
        assert again.returncode == 0, again.stderr
        app.wait(lambda: len(app.windows()) == 2, "both come back")
        time.sleep(0.5)  # until the last of them has come
        restored = app.wait(lambda: next((win for win in app.windows() if win.xid == app.screen.active()), None), "one has the keyboard")
        assert rows(restored)[:1] == ["alpha line"], "the one he was in last"
        assert restored.js("document.querySelectorAll('.split').length") == 2, "Alpha splits preserved"
        app.type(" back")
        app.wait(lambda: "alpha line back" in (alpha / JOURNAL).read_text(), "cursor preserved in Alpha")

        # Hidden once more, a start that names Beta brings them back, and makes no new window.
        watcher.click_label("Hide Tine")
        app.wait(lambda: app.windows() == [], "hidden once more")
        only_beta = launch_second(home, app.screen, beta)
        assert only_beta.returncode == 0, only_beta.stderr
        app.wait(lambda: len(app.windows()) == 2, "Beta restored alongside Alpha without duplicating")
        time.sleep(0.5)
        named = app.wait(lambda: next((win for win in app.windows() if win.xid == app.screen.active()), None), "one has the keyboard")
        assert rows(named)[:1] == ["beta line"], "the one that was named"

        # Hide all again and verify Show restores both windows.
        watcher.click_label("Hide Tine")
        app.wait(lambda: app.windows() == [], "both graphs hidden again")
        watcher.click_label("Show Tine")
        app.wait(lambda: len(app.windows()) == 2, "Show restores both graphs")
        watcher.click_label("Quit Tine")
        assert app.exit(20) == 0
    finally:
        watcher.close()


def test_unsaved_write_failure_unhides_and_blocks_hiding(apps):
    """A failed disk save must unhide a hidden window visibly (once authority's 60 s retry reports it) and block hiding."""
    home = apps.home()
    watcher = TrayWatcher(home.env["DBUS_SESSION_BUS_ADDRESS"])
    graph = apps.graph({JOURNAL: "- important\n"})
    journals = graph / "journals"
    jfile = graph / JOURNAL
    try:
        app = boot(apps, graph, home=home)
        w = app.main
        app.wait(lambda: rows(w) == ["important"], "today is shown")
        settings_show(app, w, "tray")
        settings_press(w, "Icon in the system tray")
        app.wait(lambda: len(watcher.items) == 1, "tray active")
        w.press("Escape")

        # Make journals read-only, type a word, and hide while authority retries the write.
        journals.chmod(0o500)
        jfile.chmod(0o400)
        end_of(w, "important")
        app.type(" unsaved")
        app.wait(lambda: rows(w) == ["important unsaved"], "typed")
        watcher.click_label("Hide Tine")
        app.wait(lambda: app.windows() == [], "hidden while save retries")

        # Authority reports News::Unsaved after 60 s of failed retries -> hidden window must unhide visibly.
        shown = app.wait(
            lambda: next((win for win in app.windows() if any("Not saved yet" in n for n in notices(win))), None),
            "hidden window unhides visibly when unsaved error arrives",
            90,
        )
        # Asking to hide while the unsaved warning stands must be refused.
        watcher.click_label("Hide Tine")
        app.wait(lambda: any("something in it waits for you" in n for n in notices(shown)), "refuses hide while unsaved")
        assert len(app.windows()) == 1

        # Restore write permissions -> page saves and clears the unsaved error.
        journals.chmod(0o700)
        jfile.chmod(0o644)
        app.wait(lambda: "important unsaved" in (app.read(JOURNAL) or ""), "saves once writable", 30)
        app.wait(lambda: all("Not saved yet" not in n for n in notices(shown)), "unsaved notice clears", 30)
        assert app.close() == 0
    finally:
        journals.chmod(0o700)
        jfile.chmod(0o644)
        watcher.close()


def test_a_page_that_dies_or_hangs_is_to_be_seen(apps):
    """One that dies while it is hidden comes back and says so; one that hangs can't say that it may be hidden, and stays."""
    home = apps.home()
    watcher = TrayWatcher(home.env["DBUS_SESSION_BUS_ADDRESS"])
    try:
        app = boot(apps, apps.graph({JOURNAL: "- here\n"}), home=home)
        w = app.main
        app.wait(lambda: rows(w) == ["here"], "today is shown")
        settings_show(app, w, "tray")
        settings_press(w, ICON)
        app.wait(lambda: len(watcher.items) == 1, "the icon")
        w.press("Escape")
        watcher.click_label("Hide Tine")
        app.wait(lambda: app.windows() == [], "hidden")
        page = w.page
        for p in web_processes(app):
            os.kill(p, signal.SIGKILL)
        app.wait(lambda: len(app.windows()) == 1, "it comes back", 20)
        back = app.windows()[0]
        page.again()
        back._page = page  # on Wayland it is another window
        app.wait(lambda: any("was loaded again" in n for n in notices(back)), "and says why")

        back.click(".notices button", text="OK")
        app.wait(lambda: all("was loaded again" not in n for n in notices(back)), "read")
        back.js("setTimeout(() => { const end = performance.now() + 4000; while (performance.now() < end); }, 50)")
        time.sleep(0.3)
        watcher.click_label("Hide Tine")
        time.sleep(1)
        assert len(app.windows()) == 1, "nobody has said that it may go"
        app.wait(lambda: app.windows() == [], "when it can answer, it goes")
        watcher.click_label("Quit Tine")
        assert app.exit(20) == 0
    finally:
        watcher.close()
