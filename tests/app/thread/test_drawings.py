"""Editable drawings: draw.io and Excalidraw shown, edited in their program, created from `/` (chapter 03, row 23)."""
import datetime
import http.server
import json
import os
import pathlib
import stat
import sys
import threading
import time
import xml.etree.ElementTree as ET

import pytest

from test_files import assets, button, looks, says
from test_menu import offers
from test_picture_acts import SLOT, from_menu, large
from test_pictures import on_the_screen, pictures, png, with_pictures
from test_settings import press as set_choice, scheme, show as open_settings
from tinekit import *

pytestmark = pytest.mark.needs("window")

GREEN = (20, 140, 90)
BLUE = (40, 90, 210)
ORANGE = (220, 120, 30)


def svg(width, height, colour=GREEN, extra=""):
    r, g, b = colour
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}">'
        f'{extra}<rect width="{width}" height="{height}" fill="rgb({r},{g},{b})"/></svg>'
    ).encode()


def make_fake_editor(folder, name, log_file, mode, payload=None, delay=0.0):
    """A standalone executable script that records calls and writes either in place (draw.io) or via .crswap rename (browser)."""
    script = folder / name
    config = {
        "log": str(log_file),
        "mode": mode,
        "payload": payload.decode("utf-8") if payload is not None else None,
        "delay": delay,
    }
    code = f"""#!{sys.executable}
import json, os, pathlib, sys, time

cfg = json.loads({json.dumps(json.dumps(config))})
target = pathlib.Path(sys.argv[1])
before = target.read_text("utf-8", errors="replace") if target.exists() else None
with open(cfg["log"], "a", encoding="utf-8") as log:
    log.write(json.dumps({{"path": str(target), "is_abs": target.is_absolute(), "before": before}}) + "\\n")

payload = cfg["payload"]
if payload is None:
    sys.exit(0)

data = payload.encode("utf-8")
mode = cfg["mode"]
if mode == "in_place":
    fd = os.open(target, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o644)
    try:
        os.write(fd, data)
        os.fsync(fd)
    finally:
        os.close(fd)
elif mode == "half_then_full":
    fd = os.open(target, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o644)
    try:
        os.write(fd, b'<svg xmlns="http://www.w3.org/2000/svg"><rect')
        os.fsync(fd)
    finally:
        os.close(fd)
    time.sleep(cfg["delay"])
    fd = os.open(target, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o644)
    try:
        os.write(fd, data)
        os.fsync(fd)
    finally:
        os.close(fd)
elif mode == "atomic_rename":
    swap = target.with_name(target.name + ".crswap")
    fd = os.open(swap, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o644)
    try:
        os.write(fd, data)
        os.fsync(fd)
    finally:
        os.close(fd)
    os.replace(swap, target)
"""
    script.write_text(code, encoding="utf-8")
    script.chmod(script.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)
    return script


def make_opener_spy(folder, marker):
    """Fake xdg-open / gio / gnome-open / kde-open that records any accidental OS-viewer fallback."""
    bin_dir = folder / "spy-bin"
    bin_dir.mkdir(exist_ok=True)
    for name in ("xdg-open", "gio", "gnome-open", "kde-open", "kde-open5", "kde-open6"):
        script = bin_dir / name
        script.write_text(
            f"#!{sys.executable}\nimport json, sys\nwith open({json.dumps(str(marker))}, 'a') as f:\n    f.write(json.dumps([sys.argv[0], *sys.argv[1:]]) + '\\n')\n",
            encoding="utf-8",
        )
        script.chmod(0o755)
    return bin_dir


def calls_in(log_file):
    if not log_file.exists():
        return []
    return [json.loads(line) for line in log_file.read_text("utf-8").splitlines() if line.strip()]


def set_text_setting(app, search_words, setting_id, value):
    w = app.main
    open_settings(app, w, search_words)
    inp = f"document.querySelector('#setting-{setting_id}')?.closest('.setting')?.querySelector('input')"
    app.wait(lambda: w.js(f"!!({inp})"), f"setting {setting_id} is shown")
    w.js(f"(() => {{ const el = {inp}; el.focus(); el.select(); }})()")
    if value:
        w.type(value)
    else:
        w.press("BackSpace")
    w.press("Tab")
    w.settle()
    app.wait(lambda: w.js(f"({inp})?.value") == value, f"setting {setting_id} saved as {value!r}")
    w.press("Escape")
    if w.js("!!document.querySelector('.settings')"):
        w.press("Escape")
    app.wait(lambda: w.js("!document.querySelector('.settings')"), "settings closed")


def hover_slot(app, nth=0):
    x, y = app.main.js(
        f"(() => {{ const r = document.querySelectorAll('{SLOT}')[{nth}].getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; }})()"
    )
    app.screen.move(*app.main.on_screen(x, y))
    app.wait(
        lambda: app.main.js(
            f"(() => {{ const b = document.querySelectorAll('{SLOT}')[{nth}]?.querySelector('.edit-drawing'); return b ? getComputedStyle(b).opacity === '1' : false; }})()"
        ),
        "hover Edit button is visible",
    )


def set_look(app, look_name):
    w = app.main
    open_settings(app, w, "Light or dark")
    set_choice(w, "Light or dark", look_name)
    want = "dark" if look_name == "Dark" else "light"
    app.wait(lambda: scheme(w) == want, f"page is {want}")
    w.press("Escape")
    if w.js("!!document.querySelector('.settings')"):
        w.press("Escape")
    app.wait(lambda: w.js("!document.querySelector('.settings')"), "settings closed")


def test_slash_draw_creates_edits_in_place_and_undoes_safely(apps, tmp_path):
    """/draw writes empty drawing.drawio.svg, replaces /draw in one Undo, launches draw.io, redraws on in-place save, and Undo never deletes the edited file."""
    log = tmp_path / "drawio.log"
    drawn = svg(180, 100, GREEN)
    editor = make_fake_editor(tmp_path, "fake-drawio", log, "in_place", drawn)
    app = start(apps, "- start\n- last\n")
    set_text_setting(app, "draw.io", "drawioProgram", str(editor))

    end_of(app.main, "start")
    app.type(" /draw")
    offers(app, ["*Drawing"])
    app.press("Return")

    app.wait(lambda: len(calls_in(log)) == 1, "fake draw.io was launched")
    [call] = calls_in(log)
    expected_path = pathlib.Path(app.graph) / "assets" / "drawing.drawio.svg"
    assert call["is_abs"] and pathlib.Path(call["path"]) == expected_path, call
    mx = ET.fromstring(call["before"]).attrib.get("content", "")
    assert "<mxfile>" in mx and "<mxGraphModel>" in mx and '<mxCell id="0"/>' in mx, call

    has(app, ["start ![](../assets/drawing.drawio.svg)", "last"])
    end_of(app.main, "last")
    pictures(app, [[180, 100, 100]])
    on_the_screen(app, GREEN, 180 * 100)

    # Undo: one Undo restores /draw, second restores start; Undo never deletes the edited file
    end_of(app.main, "last")
    app.press("ctrl+z")
    has(app, ["start /draw", "last"])
    app.press("ctrl+z")
    has(app, ["start", "last"])
    assert expected_path.exists() and expected_path.read_bytes() == drawn, "Undo must never delete a file drawn in meanwhile"

    app.press("ctrl+shift+z", "ctrl+shift+z")
    has(app, ["start ![](../assets/drawing.drawio.svg)", "last"])
    end_of(app.main, "last")
    pictures(app, [[180, 100, 100]])


def test_slash_draw_in_org(apps, tmp_path):
    """/draw on an Org page inserts an Org link and edits the drawing cleanly."""
    log = tmp_path / "drawio-org.log"
    drawn = svg(140, 90, BLUE)
    editor = make_fake_editor(tmp_path, "fake-drawio-org", log, "in_place", drawn)
    org = JOURNAL.replace(".md", ".org")
    app = boot(apps, apps.graph({org: "* alpha\n* beta\n"}))
    app.wait(lambda: "alpha" in rows(app.main), "Org journal shown")
    set_text_setting(app, "draw.io", "drawioProgram", str(editor))

    end_of(app.main, "alpha")
    app.type(" /draw")
    offers(app, ["*Drawing"])
    app.press("Return")

    app.wait(lambda: len(calls_in(log)) == 1, "editor launched from Org")
    app.wait(lambda: "[[../assets/drawing.drawio.svg]]" in app.read(org), "Org link written")
    end_of(app.main, "beta")
    pictures(app, [[140, 90, 90]])
    on_the_screen(app, BLUE, 140 * 90)
    app.press("ctrl+z")
    app.wait(lambda: "alpha /draw" in app.read(org), "one Undo restores /draw in Org")
    assert (pathlib.Path(app.graph) / "assets" / "drawing.drawio.svg").read_bytes() == drawn


def test_two_slash_draws_keep_double_ending(apps, tmp_path):
    """Two /draw calls never deduplicate, keep .drawio.svg on _2, and honour custom file_names patterns."""
    log = tmp_path / "two.log"
    editor = make_fake_editor(tmp_path, "noop-drawio", log, "in_place", None)
    app = start(apps, "- one\n- two\n- three\n")
    set_text_setting(app, "draw.io", "drawioProgram", str(editor))

    end_of(app.main, "one")
    app.type(" /draw")
    offers(app, ["*Drawing"])
    app.press("Return")
    app.wait(lambda: len(calls_in(log)) == 1, "first draw launched")

    end_of(app.main, "two")
    app.type(" /draw")
    offers(app, ["*Drawing"])
    app.press("Return")
    app.wait(lambda: len(calls_in(log)) == 2, "second draw launched")

    has(app, ["one ![](../assets/drawing.drawio.svg)", "two ![](../assets/drawing_2.drawio.svg)", "three"])
    assert set(assets(app)) == {"drawing.drawio.svg", "drawing_2.drawio.svg"}
    c1, c2 = calls_in(log)
    assert c1["before"] != c2["before"], "fresh diagram UUID avoids has_it deduplication"

    set_text_setting(app, "New files are called", "fileNames", "<date> <name>")
    end_of(app.main, "three")
    app.type(" /draw")
    offers(app, ["*Drawing"])
    app.press("Return")
    app.wait(lambda: len(calls_in(log)) == 3, "third draw launched with date pattern")
    today = f"{datetime.date.today():%Y-%m-%d}"
    want_name = f"{today} drawing.drawio.svg"
    assert want_name in assets(app)
    assert pathlib.Path(calls_in(log)[2]["path"]).name == want_name


def test_edit_from_hover_menu_and_large_with_atomic_rename(apps, tmp_path):
    """Hover Edit, menu Edit, and Large Edit launch the editor and redraw on both in-place and atomic-rename saves; ordinary pictures have no Edit controls."""
    drawio_log = tmp_path / "drawio.log"
    excal_log = tmp_path / "excal.log"
    drawio_ed = make_fake_editor(tmp_path, "ed-drawio", drawio_log, "in_place", svg(160, 90, BLUE))
    excal_ed = make_fake_editor(tmp_path, "ed-excal", excal_log, "atomic_rename", svg(150, 100, ORANGE))

    app = with_pictures(
        apps,
        "- ![photo](../assets/photo.png)\n- ![plan](../assets/plan.drawio.svg)\n- ![sketch](../assets/sketch.excalidraw.svg)\n- last\n",
        {
            "assets/photo.png": png(100, 80, (180, 60, 60)),
            "assets/plan.drawio.svg": svg(120, 80, GREEN),
            "assets/sketch.excalidraw.svg": svg(120, 80, GREEN),
        },
    )
    pictures(app, [[100, 80, 80], [120, 80, 80], [120, 80, 80]])
    set_text_setting(app, "draw.io", "drawioProgram", str(drawio_ed))
    set_text_setting(app, "Excalidraw", "excalidrawProgram", str(excal_ed))
    end_of(app.main, "last")

    # Ordinary picture has NO .edit-drawing button; drawings DO
    edit_counts = app.main.js(f"[...document.querySelectorAll('{SLOT}')].map(s => s.querySelectorAll('.edit-drawing').length)")
    assert edit_counts == [0, 1, 1], edit_counts

    # Context menu on ordinary picture has NO Edit item
    app.main.click(f"{SLOT} img", button=3)
    app.wait(lambda: app.main.js("!!document.querySelector('[role^=menuitem]')"), "ordinary picture menu")
    ordinary_items = app.main.js("[...document.querySelectorAll('[role^=menuitem]')].map(e => e.innerText.trim())")
    assert not any("Edit" in item for item in ordinary_items), ordinary_items
    app.press("Escape")
    app.wait(lambda: app.main.js("!document.querySelector('[role^=menuitem]')"), "menu closed")

    # Hover Edit on draw.io drawing (light & dark screenshots)
    hover_slot(app, 1)
    looks(app, "drawing-hover-light")
    app.main.click(f"{SLOT}:has(.edit-drawing) .edit-drawing")
    app.wait(lambda: len(calls_in(drawio_log)) == 1, "hover Edit launched draw.io")
    assert app.main.js("!document.querySelector('.large')"), "hover Edit does not open Large"
    pictures(app, [[100, 80, 80], [160, 90, 90], [120, 80, 80]])
    app.screen.move(*app.main.on_screen(10, 10))
    on_the_screen(app, BLUE, 160 * 90)
    app.type("!")  # cursor stayed on last row
    has(app, ["![photo](../assets/photo.png)", "![plan](../assets/plan.drawio.svg)", "![sketch](../assets/sketch.excalidraw.svg)", "last!"])

    # Context menu Edit on Excalidraw drawing with atomic rename (.crswap -> target)
    excal_img = f"document.querySelectorAll('{SLOT} img')[2]"
    x, y = app.main.js(f"(() => {{ const r = {excal_img}.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; }})()")
    app.screen.click(*app.main.on_screen(x, y), button=3)
    app.wait(lambda: app.main.js("!!document.querySelector('[role^=menuitem]')"), "drawing context menu")
    looks(app, "drawing-menu-light")
    app.main.click("[role^=menuitem]", text="Edit the drawing")
    app.wait(lambda: len(calls_in(excal_log)) == 1, "menu Edit launched Excalidraw editor")
    pictures(app, [[100, 80, 80], [160, 90, 90], [150, 100, 100]])
    app.screen.move(*app.main.on_screen(10, 10))
    on_the_screen(app, ORANGE, 150 * 100)

    # Plain click still opens Large; Large shows Edit only for drawings, and redraws on atomic rename
    # Swap fake Excalidraw editor payload to blue 200x110 so we observe Large redrawing
    make_fake_editor(tmp_path, "ed-excal", excal_log, "atomic_rename", svg(200, 110, BLUE))
    x, y = app.main.js(f"(() => {{ const r = {excal_img}.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; }})()")
    app.screen.click(*app.main.on_screen(x, y), button=1)
    large(app, "sketch.excalidraw.svg", "3 of 3", 150)
    assert app.main.js("[...document.querySelectorAll('.large .about button')].some(b => b.innerText.trim() === 'Edit')")
    looks(app, "drawing-large-light")

    # Step to photo.png: no Edit button in Large
    app.press("Home")
    large(app, "photo.png", "1 of 3", 100)
    assert not app.main.js("[...document.querySelectorAll('.large .about button')].some(b => b.innerText.trim() === 'Edit')")

    # Step back to sketch.excalidraw.svg and click Edit in Large
    app.press("End")
    large(app, "sketch.excalidraw.svg", "3 of 3", 150)
    app.main.click(".large .about button", text="Edit")
    app.wait(lambda: len(calls_in(excal_log)) == 2, "Large Edit launched Excalidraw editor")
    large(app, "sketch.excalidraw.svg", "3 of 3", 200)
    app.press("Escape")
    large(app)

    # Dark mode screenshots of hover, menu, and Large
    if os.environ.get("PICTURES"):
        set_look(app, "Dark")
        end_of(app.main, "last")
        hover_slot(app, 1)
        looks(app, "drawing-hover-dark")
        x, y = app.main.js(f"(() => {{ const r = document.querySelectorAll('{SLOT} img')[1].getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; }})()")
        app.screen.click(*app.main.on_screen(x, y), button=3)
        app.wait(lambda: app.main.js("!!document.querySelector('[role^=menuitem]')"), "dark drawing menu")
        looks(app, "drawing-menu-dark")
        app.press("Escape")
        app.wait(lambda: app.main.js("!document.querySelector('[role^=menuitem]')"), "dark drawing menu closed")
        app.screen.click(*app.main.on_screen(x, y), button=1)
        large(app, "plan.drawio.svg", "2 of 3", 160)
        looks(app, "drawing-large-dark")
        app.press("Escape")


def test_half_written_file_never_stays_broken(apps, tmp_path):
    """A drawing truncated and half-written longer than QUIET recovers automatically in both the inline slot and Large."""
    log = tmp_path / "half.log"
    editor = make_fake_editor(tmp_path, "half-drawio", log, "half_then_full", svg(160, 100, BLUE), delay=0.4)
    app = with_pictures(apps, "- ![plan](../assets/plan.drawio.svg)\n- last\n", {"assets/plan.drawio.svg": svg(120, 80, GREEN)})
    pictures(app, [[120, 80, 80]])
    set_text_setting(app, "draw.io", "drawioProgram", str(editor))
    end_of(app.main, "last")

    # Inline slot recovery across half-written state
    hover_slot(app, 0)
    app.main.click(f"{SLOT} .edit-drawing")
    app.wait(lambda: len(calls_in(log)) == 1, "half-write editor ran for slot")
    pictures(app, [[160, 100, 100]])
    app.screen.move(*app.main.on_screen(10, 10))
    on_the_screen(app, BLUE, 160 * 100)

    # Large viewer recovery across half-written state
    make_fake_editor(tmp_path, "half-drawio", log, "half_then_full", svg(200, 120, ORANGE), delay=0.4)
    app.main.click(f"{SLOT} img")
    large(app, "plan.drawio.svg", "", 160)
    app.main.click(".large .about button", text="Edit")
    app.wait(lambda: len(calls_in(log)) == 2, "half-write editor ran for Large")
    large(app, "plan.drawio.svg", "", 200)
    app.press("Escape")
    pictures(app, [[200, 120, 120]])


def choose_in_the_box(app, path):
    """the system's box for a file: its way is typed, as GTK takes it"""
    before = app.screen.windows(app.pid)
    button(app, "Choose the program…")
    [box] = app.wait(lambda: [w for w in app.screen.windows(app.pid) if w not in before], "the box")
    app.wait(lambda: app.screen.active() == box, "the box has the keyboard")
    app.screen.press("ctrl+l")  # its line for a path
    app.screen.press("ctrl+a")
    app.screen.type(str(path))
    app.wait(lambda: app.screen.press("Return") or box not in app.screen.windows(app.pid), "the box is answered")


def test_without_a_program_he_chooses_one(apps, tmp_path):
    """Where none is found or set, or the chosen one does not start, a sentence says so and the program can be chosen there; no viewer opens instead."""
    spy_marker = tmp_path / "opener-spy.log"
    spy_bin = make_opener_spy(tmp_path, spy_marker)
    log = tmp_path / "chosen.log"
    editor = make_fake_editor(tmp_path, "chosen editor", log, "in_place", svg(160, 90, BLUE))
    graph = pathlib.Path(
        apps.graph({JOURNAL: "- ![plan](../assets/plan.drawio.svg)\n- ![sketch](../assets/sketch.excalidraw.svg)\n- last\n"})
    )
    (graph / "assets").mkdir(exist_ok=True)
    (graph / "assets/plan.drawio.svg").write_bytes(svg(120, 80, GREEN))
    (graph / "assets/sketch.excalidraw.svg").write_bytes(svg(120, 80, BLUE))

    app = boot(apps, graph, PATH=f"{spy_bin}:{os.environ['PATH']}")
    app.wait(lambda: rows(app.main), "today shown")
    pictures(app, [[120, 80, 80], [120, 80, 80]])
    end_of(app.main, "last")

    hover_slot(app, 1)
    app.main.js(f"document.querySelectorAll('{SLOT} .edit-drawing')[1].click()")
    says(app, "Excalidraw", "excalidraw.com")
    assert "Show in folder" in app.main.js("[...document.querySelectorAll('.notices button')].map(b => b.innerText.trim())")
    looks(app, "drawing-notice-light")
    button(app, "OK")

    missing_bin = str(tmp_path / "no-such-drawio")
    set_text_setting(app, "draw.io", "drawioProgram", missing_bin)
    hover_slot(app, 0)
    app.main.click(f"{SLOT} .edit-drawing")
    says(app, missing_bin)

    choose_in_the_box(app, editor)
    app.wait(lambda: len(calls_in(log)) == 1, "the chosen program has the drawing at once")
    pictures(app, [[160, 90, 90], [120, 80, 80]])
    app.wait(lambda: app.main.js("!document.querySelector('.notices p')"), "the sentence is gone")
    hover_slot(app, 0)
    app.main.click(f"{SLOT} .edit-drawing")
    app.wait(lambda: len(calls_in(log)) == 2, "it is remembered")
    assert not spy_marker.exists(), f"a viewer was called: {spy_marker.read_text()}"


def test_svg_with_remote_import_makes_zero_http_requests(apps):
    """An SVG drawing referencing a local HTTP font/image renders offline and makes 0 HTTP requests (CSP)."""
    seen = []

    class Handler(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            seen.append(self.path)
            self.send_response(200)
            self.end_headers()
            self.wfile.write(b"/* leaked */")

        def log_message(self, *args):
            pass

    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    port = server.server_address[1]
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    try:
        extra = (
            f'<style>@import url("http://127.0.0.1:{port}/font.css");</style>'
            f'<image href="http://127.0.0.1:{port}/leak.png" width="10" height="10"/>'
        )
        app = with_pictures(
            apps,
            "- ![plan](../assets/plan.drawio.svg)\n- last\n",
            {"assets/plan.drawio.svg": svg(120, 80, GREEN, extra=extra)},
        )
        pictures(app, [[120, 80, 80]])
        on_the_screen(app, GREEN, 120 * 80)
        assert app.main.js(f"document.querySelectorAll('{SLOT} .edit-drawing').length") == 1
        time.sleep(0.5)
        assert seen == [], f"SVG leaked HTTP requests: {seen}"
    finally:
        server.shutdown()
        server.server_close()


def test_symlinked_assets_drawing_redraws_on_focus(apps, tmp_path):
    """A drawing in an approved symlinked assets/ folder redraws when the Tine window regains focus."""
    outside = tmp_path / "external-assets"
    outside.mkdir()
    (outside / "plan.drawio.svg").write_bytes(svg(120, 80, GREEN))
    graph = pathlib.Path(apps.graph({JOURNAL: "- ![plan](../assets/plan.drawio.svg)\n- last\n"}))
    if (graph / "assets").exists():
        (graph / "assets").rmdir()
    (graph / "assets").symlink_to(outside)

    app = boot(apps, graph)
    app.wait(lambda: rows(app.main), "today shown")
    allow = "[...document.querySelectorAll('.notices button')].find(b => b.innerText.startsWith('Allow'))"
    app.wait(lambda: app.main.js(f"!!{allow}"), "asks approval for symlinked assets")
    app.main.js(f"{allow}.click()")
    pictures(app, [[120, 80, 80]])
    on_the_screen(app, GREEN, 120 * 80)

    # Focus a second window, update the drawing in the symlinked folder, then focus the main window again
    other = second_window(app)
    other.activate()
    app.wait(lambda: app.screen.active() == other.xid, "second window has focus")
    (outside / "plan.drawio.svg").write_bytes(svg(160, 100, BLUE))
    app.main.activate()
    app.wait(lambda: app.screen.active() == app.main.xid, "main window regained focus")
    pictures(app, [[160, 100, 100]])
    on_the_screen(app, BLUE, 160 * 100)


def test_a_small_drawing_opens_large_as_a_picture_does(apps):
    """Edit would cover it: the click on it is the click on a picture, and Edit is there when it is large."""
    app = with_pictures(apps, "- ![dot](../assets/dot.drawio.svg)\n- last\n", {"assets/dot.drawio.svg": svg(60, 30, GREEN)})
    pictures(app, [[60, 30, 30]])
    app.main.click(f"{SLOT} img")
    large(app, "dot.drawio.svg", "", 60)
    assert app.main.js("[...document.querySelectorAll('.large .about button')].some(b => b.innerText.trim() === 'Edit')")
