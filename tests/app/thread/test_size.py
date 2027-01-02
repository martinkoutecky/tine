"""Whole-interface size: keys, Ctrl+wheel, Settings, commands, persistence, all windows, PDF isolation,
scroll/cursor stability, pixel reckoning at 70/100/150%, and 200% and 300% in a narrow window (chapter 18, 10, row 104)."""
import json, os, pathlib, time

import pytest

from tinekit import *
from test_dragging import drags
from test_pdf import click_note_end, click_pdf, make_pdf, open_graph, wait_pdf, wait_pdf_text
from test_pictures import png
from test_settings import is_open as settings_open, look as settings_look, press as settings_press, show as show_settings
from test_windows import HANGS, answers_the_box

pytestmark = pytest.mark.needs("window")


def scale_of(w):
    """Real rendered zoom factor measured from X11 window width vs DOM CSS innerWidth."""
    _, _, width, _ = w.screen.geometry(w.xid)
    inner = w.js("innerWidth")
    return width / inner


def wait_scale(app, w, target, what=None, tol=0.04):
    app.wait(lambda: abs(scale_of(w) - target) < tol, what or f"scale reaches {target:.2f} (now {scale_of(w):.2f})")


def ctrl_wheel(w, notches, selector=".split .column"):
    w.app._sync_keys()
    w.activate()
    at = w._drawn_at(selector)
    w._reaches(at)
    before = w._count("mouse")
    w.screen.hold("ctrl", True)
    try:
        w.screen.wheel(*at, notches)
        w._given("mouse", before + 1)
    finally:
        w.screen.hold("ctrl", False)


def keep(app, name):
    if folder := os.environ.get("PICTURES"):
        app.main.settle()
        time.sleep(0.35)
        app.picture(pathlib.Path(folder, f"{name}.png"))


def run_palette(app, w, query):
    w.press("ctrl+shift+p")
    app.wait(lambda: w.js("!!document.querySelector('.picker input')"), "command palette opens")
    w.type(query)
    app.wait(lambda: query.lower() in (w.text(".picker") or "").lower(), f"{query!r} offered in palette")
    w.press("Return")


def visible_in_scroller(w, needle):
    return w.js(f"""(() => {{
      const sc = document.querySelector('.split .cm-scroller')?.getBoundingClientRect();
      if (!sc) return false;
      const line = [...document.querySelectorAll('.split .cm-line')].find(l => l.innerText.includes({json.dumps(needle)}));
      if (!line) return false;
      const r = line.getBoundingClientRect();
      return r.bottom > sc.top + 4 && r.top < sc.bottom - 4;
    }})()""")


def scroll_to_line(app, w, needle, frac):
    """Scrolls the editor so `needle` is rendered and centered inside `.split .cm-scroller`."""
    app.settle()
    time.sleep(0.3)  # after another size the row is brought to its place for some frames; a hand would end that, a script does not

    def step():
        return w.js(f"""(() => {{
          const sc = document.querySelector('.split .cm-scroller');
          if (!sc) return false;
          const line = [...sc.querySelectorAll('.cm-line')].find(l => l.innerText.includes({json.dumps(needle)}));
          if (!line) {{
            sc.scrollTop = Math.max(0, sc.scrollHeight - sc.clientHeight) * {frac};
            return false;
          }}
          const sr = sc.getBoundingClientRect(), lr = line.getBoundingClientRect();
          if (lr.bottom <= sr.top + 8 || lr.top >= sr.bottom - 8) {{
            sc.scrollTop += (lr.top + lr.bottom) / 2 - (sr.top + sr.bottom) / 2;
          }}
          const lr2 = line.getBoundingClientRect();
          return lr2.bottom > sr.top + 4 && lr2.top < sr.bottom - 4;
        }})()""")
    app.wait(step, f"{needle!r} scrolled into view")


def test_size_keys_wheel_commands_setting_persistence_windows_and_untouched(apps):
    """Keys, Ctrl+wheel, Settings, commands, bounds 50..300%, broken-file truth, all windows, restart, untouched graph."""
    app = start(apps, {JOURNAL: "- alpha note\n- beta note\n", "pages/Other.md": "- other page\n"})
    w = app.main
    before_files = app.files()
    wait_scale(app, w, 1.0, "starts at 100%")

    # Keys: Ctrl+=, Ctrl+Shift+=, Ctrl+-, Ctrl+0
    w.press("ctrl+equal")
    wait_scale(app, w, 1.1, "Ctrl+= -> 110%")
    w.press("ctrl+plus")
    wait_scale(app, w, 1.2, "Ctrl++ -> 120%")
    w.press("ctrl+minus")
    wait_scale(app, w, 1.1, "Ctrl+- -> 110%")
    w.press("ctrl+0")
    wait_scale(app, w, 1.0, "Ctrl+0 -> 100%")

    # Lower clamp at 50%
    for _ in range(7):
        w.press("ctrl+minus")
    wait_scale(app, w, 0.5, "clamps at 50%")
    w.press("ctrl+minus")
    w.settle()
    assert abs(scale_of(w) - 0.5) < 0.04, f"stays at 50%, got {scale_of(w)}"

    # Upper clamp at 300%
    for _ in range(27):
        w.press("ctrl+equal")
    wait_scale(app, w, 3.0, "clamps at 300%", tol=0.06)
    w.press("ctrl+equal")
    w.settle()
    assert abs(scale_of(w) - 3.0) < 0.06, f"stays at 300%, got {scale_of(w)}"

    w.press("ctrl+0")
    wait_scale(app, w, 1.0, "resets to 100%")

    # Ctrl+wheel zooms in 10% steps; plain wheel leaves zoom alone
    ctrl_wheel(w, -1)
    wait_scale(app, w, 1.1, "Ctrl+wheel up -> 110%")
    ctrl_wheel(w, -1)
    wait_scale(app, w, 1.2, "Ctrl+wheel up -> 120%")
    ctrl_wheel(w, 1)
    wait_scale(app, w, 1.1, "Ctrl+wheel down -> 110%")
    w.wheel(2, ".split .column")
    w.settle()
    assert abs(scale_of(w) - 1.1) < 0.04, "plain wheel does not change zoom"

    # A scroll that still runs when the key goes down stays one; two fingers that move apart (a wheel with Ctrl, which nobody holds) do nothing
    w.js("""(() => { const at = document.querySelector('.split .column'), turn = (ctrlKey, deltaY) => at.dispatchEvent(new WheelEvent('wheel', { bubbles: true, cancelable: true, ctrlKey, deltaY }));
        turn(false, -100); for (let n = 0; n < 5; n++) turn(true, -100); })()""")
    time.sleep(0.4)
    w.js("""(() => { const at = document.querySelector('.split .column'); for (let n = 0; n < 30; n++) at.dispatchEvent(new WheelEvent('wheel', { bubbles: true, cancelable: true, ctrlKey: true, deltaY: -4 })); })()""")
    w.settle()
    time.sleep(0.3)
    assert abs(scale_of(w) - 1.1) < 0.04, f"neither changes zoom, got {scale_of(w)}"

    # Named commands in the command palette
    run_palette(app, w, "Make everything larger")
    wait_scale(app, w, 1.2, "palette larger -> 120%")
    run_palette(app, w, "Make everything smaller")
    wait_scale(app, w, 1.1, "palette smaller -> 110%")
    run_palette(app, w, "Normal size")
    wait_scale(app, w, 1.0, "palette normal -> 100%")

    # Settings control & live sync + broken settings.jsonl truth
    show_settings(app, w)
    app.wait(lambda: settings_look(w).get("Interface size") == "100%", "Settings shows 100%")
    settings_press(w, "Interface size", "150%")
    wait_scale(app, w, 1.5, "Settings -> 150%")
    app.wait(lambda: settings_look(w).get("Interface size") == "150%", "Settings reflects 150%")
    # Keys also work while Settings is open
    w.press("ctrl+equal")
    wait_scale(app, w, 1.6, "Ctrl+= over Settings -> 160%")
    app.wait(lambda: settings_look(w).get("Interface size") == "160%", "Settings updates live to 160%")
    w.press("ctrl+minus")
    wait_scale(app, w, 1.5, "Ctrl+- over Settings -> 150%")

    # Broken settings file: refuses truthfully, zoom & control stay 150%
    settings_file = app.home.folder / "data/net.tine.next/settings.jsonl"
    saved_settings = settings_file.read_text()
    settings_file.write_text('{"Size": ')
    try:
        settings_press(w, "Interface size", "120%")
        app.wait(lambda: any("settings.jsonl" in n for n in notices(w)), "broken settings notice shown")
        assert abs(scale_of(w) - 1.5) < 0.04, "zoom did not change on failed save"
        assert settings_look(w).get("Interface size") == "150%", "Settings control stays truthful"
    finally:
        settings_file.write_text(saved_settings)
    w.press("Escape")
    app.wait(lambda: not settings_open(w), "Settings closed")

    # Second window opened later inherits 150%; live changes sync to all windows and capture box
    other = second_window(app)
    wait_scale(app, other, 1.5, "second window opens at 150%")
    w.press("ctrl+minus")
    wait_scale(app, w, 1.4, "window 1 -> 140%")
    wait_scale(app, other, 1.4, "window 2 follows -> 140%")

    capture = app.new_window(lambda: w.press("ctrl+shift+n"))
    app.wait(lambda: capture.js("!!document.querySelector('.capture')"), "capture box opens")
    wait_scale(app, capture, 1.4, "capture box opens at 140%")
    capture.press("ctrl+equal")
    wait_scale(app, capture, 1.5, "capture box -> 150%")
    wait_scale(app, w, 1.5, "window 1 follows capture box -> 150%")
    wait_scale(app, other, 1.5, "window 2 follows capture box -> 150%")
    capture.press("Escape")
    app.wait(lambda: not capture.open or capture.xid != app.screen.active(), "capture box hides")

    # Graph files completely untouched
    assert app.files() == before_files, "zooming never changes graph files"

    # Restart keeps 150%
    assert app.close() == 0
    again = boot(apps, app.graph, home=app.home)
    wait_scale(again, again.main, 1.5, "persisted 150% after restart")
    assert again.files() == before_files, "graph files still untouched after restart"


def test_pdf_isolated_and_aligned_at_70_100_150(apps):
    """With cursor in a PDF, zoom keys and Ctrl+wheel act on the PDF only; interface zoom scales PDF host box cleanly."""
    app, _graph = open_graph(
        apps,
        {JOURNAL: "- [Paper](../assets/Paper.pdf)\n- note beside pdf\n"},
        {"assets/Paper.pdf": make_pdf(["alpha one", "beta two"])},
    )
    w = app.main
    before_files = app.files()
    # Open PDF in the other split so notes and PDF are side by side
    w.click(".mark.Address", mods=("ctrl", "shift"))
    reader = wait_pdf(app, 1)[0]
    wait_pdf_text(app, reader, "alpha one")

    pdf_zoom = lambda: int(reader.evaluate("document.querySelector('.pdf-zoom-readout').textContent").rstrip("%"))
    click_pdf(app)
    app.wait(lambda: reader.evaluate("document.hasFocus()"), "PDF has focus")
    start_pdf = pdf_zoom()

    # Keys in PDF zoom only PDF
    app.press("ctrl+equal")
    app.wait(lambda: pdf_zoom() > start_pdf, "Ctrl+= zooms PDF")
    assert abs(scale_of(w) - 1.0) < 0.04, "interface stayed at 100%"
    larger_pdf = pdf_zoom()
    app.press("ctrl+minus")
    app.wait(lambda: pdf_zoom() < larger_pdf, "Ctrl+- zooms PDF out")
    assert abs(scale_of(w) - 1.0) < 0.04, "interface still 100%"
    app.press("ctrl+0")
    app.wait(lambda: pdf_zoom() == start_pdf or abs(pdf_zoom() - 100) <= 2, "Ctrl+0 resets PDF")
    assert abs(scale_of(w) - 1.0) < 0.04, "interface still 100% after Ctrl+0 in PDF"

    # Ctrl+wheel over PDF zooms only PDF
    host_box = w.js("(() => { const r = document.querySelector('.pdf-stage-host').getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()")
    px, py = w.on_screen(*host_box)
    before_wheel_pdf = pdf_zoom()
    app.screen.hold("ctrl", True)
    try:
        app.screen.wheel(px, py, -2)
    finally:
        app.screen.hold("ctrl", False)
    app.wait(lambda: pdf_zoom() > before_wheel_pdf, "Ctrl+wheel over PDF zooms PDF")
    assert abs(scale_of(w) - 1.0) < 0.04, "Ctrl+wheel over PDF leaves interface at 100%"

    # Focus notes split and zoom interface to 150%, then 70%; PDF keeps its own zoom and stays aligned & clickable
    click_note_end(app, "note beside pdf")
    pdf_fixed = pdf_zoom()
    bar = lambda: reader.evaluate("document.querySelector('.pdf-body').getBoundingClientRect().top")
    small = bar()
    for target, steps, key, spot in ((1.5, 5, "ctrl+equal", 0.75), (0.7, 8, "ctrl+minus", 0.25)):
        for _ in range(steps):
            w.press(key)
        wait_scale(app, w, target, f"interface -> {int(target * 100)}%")
        w.settle()
        assert pdf_zoom() == pdf_fixed, f"PDF zoom unchanged at interface {int(target * 100)}%"
        app.wait(lambda: bar() > small * 1.2 if target > 1 else bar() < small, "the buttons over it grow and shrink with all others")
        # Verify PDF child webview physical width matches scaled CSS host box and clicking inside hits PDF
        app.wait(
            lambda: abs(reader.evaluate("innerWidth") - w.js("document.querySelector('.pdf-stage-host').getBoundingClientRect().width") * target) < 12,
            f"PDF child webview width matches host box at {int(target * 100)}%",
        )
        point = w.js(f"(() => {{ const r = document.querySelector('.pdf-stage-host').getBoundingClientRect(); return [r.left + r.width * {spot}, r.top + r.height / 2]; }})()")
        sx, sy = w.on_screen(*point)
        app.screen.click(sx, sy)
        app.wait(lambda: reader.evaluate("document.hasFocus()"), f"PDF child webview aligned & clickable at {int(target * 100)}%")
        click_note_end(app, "note beside pdf")

    assert app.files() == before_files, "PDF + interface zoom leaves graph untouched"


def test_view_and_cursor_stay_still_and_typing_loses_nothing(apps):
    """What you look at stays in view, cursor stays in place, and typing while zooming loses zero letters."""
    lines = "\n".join(f"- Block {i:02d}: the quick brown fox jumps over the lazy dog again and again {i:02d}" for i in range(1, 71)) + "\n"
    app = start(apps, lines)
    w = app.main

    # Scroll down to Block 40 and place cursor there
    scroll_to_line(app, w, "Block 40:", 0.55)
    in_text(w, "Block 40:")

    assert visible_in_scroller(w, "Block 40:"), "Block 40 visible before zoom"
    for steps, key, target in ((5, "ctrl+equal", 1.5), (8, "ctrl+minus", 0.7), (1, "ctrl+0", 1.0)):
        for _ in range(steps):
            w.press(key)
        wait_scale(app, w, target, f"zoom -> {int(target * 100)}%")
        app.wait(lambda: visible_in_scroller(w, "Block 40:"), f"Block 40 stays in view at {int(target * 100)}%")
        assert "Block 40:" in w.js("(() => { const s = getSelection(); const n = s.focusNode; return (n instanceof Element ? n : n?.parentElement)?.closest('.cm-line')?.innerText ?? ''; })()"), f"cursor stays in Block 40 at {int(target * 100)}%"

    # Continuous typing interleaved with zoom changes loses zero letters
    w.press("ctrl+0")
    wait_scale(app, w, 1.0, "back to 100%")
    w.settle()
    scroll_to_line(app, w, "Block 01:", 0.0)
    end_of(w, "Block 01:")
    w.type(" ")
    parts = [("alpha", "ctrl+equal"), ("beta", "ctrl+equal"), ("gamma", "ctrl+minus"), ("delta", "ctrl+0")]
    for word, key in parts:
        w.type(word)
        w.press(key)
    w.type("omega")
    app.wait(lambda: "alphabetagammadeltaomega" in "\n".join(rows(w)), "zero letters lost while zooming")
    wait_scale(app, w, 1.0, "ended at 100%")


PLACE = """(() => {
    const box = document.querySelector('.split .cm-scroller'), edge = box.getBoundingClientRect().top;
    const lines = [...box.querySelectorAll('.cm-line')].map((l) => [l, l.getBoundingClientRect()]);
    const at = getSelection().focusNode, own = (at instanceof Element ? at : at?.parentElement)?.closest('.cm-line');
    const its = own && lines.find(([l]) => l === own)[1];
    const [top, r] = lines.find(([, r]) => r.bottom > edge + 1);
    return { top: top.innerText.slice(0, 9), hidden: Math.round(100 * (edge - r.top) / r.height), cursor: its && its.top < innerHeight && its.bottom > edge ? Math.round(100 * (its.top - edge) / box.clientHeight) : null };
})()"""


def test_what_he_looks_at_stays_where_it_is(apps):
    """the row with the cursor at its height in the window, or else the topmost row at the upper edge: there and back"""
    many = "".join(f"- Row {i:03d} " + "with words that go on until the line is full and some more, " * (i % 4) + "\n" for i in range(200))
    app = start(apps, many)
    w = app.main
    w.js("document.querySelector('.split .cm-scroller').scrollTop = 4000")
    app.wait(lambda: w.js(PLACE)["top"] > "Row 030", "further down")
    app.settle()

    def resized(key, scale):
        w.press(key)
        wait_scale(app, w, scale)
        app.settle()
        time.sleep(0.3)
        return w.js(PLACE)

    before = w.js(PLACE)
    assert before["cursor"] is None, before
    for key, scale in [("ctrl+equal", 1.1), ("ctrl+equal", 1.2), ("ctrl+equal", 1.3), ("ctrl+minus", 1.2), ("ctrl+0", 1), ("ctrl+minus", 0.9), ("ctrl+minus", 0.8), ("ctrl+0", 1)]:
        now = resized(key, scale)
        assert now["top"] == before["top"] and abs(now["hidden"] - before["hidden"]) <= 12, (key, scale, before, now)

    for _ in range(5):  # one after the other, without waiting
        w.press("ctrl+equal")
    wait_scale(app, w, 1.5)
    assert resized("ctrl+minus", 1.4)["top"] == before["top"]
    resized("ctrl+0", 1)

    w.click(".cm-line", text=f"Row {int(before['top'][4:7]) + 6:03d}", at=(0.1, 0.5))
    app.settle()
    before = w.js(PLACE)
    assert before["cursor"] is not None, before
    for key, scale in [("ctrl+equal", 1.1), ("ctrl+equal", 1.2), ("ctrl+0", 1), ("ctrl+minus", 0.9), ("ctrl+0", 1)]:
        now = resized(key, scale)
        assert abs(now["cursor"] - before["cursor"]) <= 1, (key, scale, before, now)
    for _ in range(10):
        w.press("ctrl+equal")
    wait_scale(app, w, 2)
    app.settle()
    time.sleep(0.3)
    assert abs(w.js(PLACE)["cursor"] - before["cursor"]) <= 2, (before, w.js(PLACE))


BULLETS = """[...document.querySelectorAll('.cm-content .row:not(.further)')].map((r) => { const b = getComputedStyle(r, '::before');
    return ['left', 'width'].map((n) => Math.round(parseFloat(b[n]))).join(' ') + ' ' + Math.round(parseFloat(b.backgroundImage.split('circle at ')[1])) })"""


def test_bullets_stand_one_under_the_other_at_each_size(apps):
    """also of a code box, a quotation and a heading, whose letters have another size"""
    app = start(apps, "- begins\n- # large\n- ```rust\n  fn main() {}\n  ```\n- > said\n- #+BEGIN_NOTE\n  noted\n  #+END_NOTE\n- | a | b |\n  |---|---|\n  | 1 | 2 |\n- `code`\n- ends\n")
    w = app.main
    for key, scale in [("ctrl+0", 1), ("ctrl+equal", 1.1), ("ctrl+equal", 1.2), ("ctrl+minus", 1.1), ("ctrl+0", 1), ("ctrl+minus", 0.9)]:
        w.press(key)
        wait_scale(app, w, scale)
        app.settle()
        seen = w.js(BULLETS)
        assert len(seen) >= 8 and len(set(seen)) == 1, (scale, seen)


def caret_at(app):
    """where the caret is drawn, by its middle and its height: what is gone when it has no colour"""
    w = app.main
    x, y, width, height = app.screen.geometry(w.xid)
    seen = app.screen.bytes(x, y, width, height)
    w.js("document.activeElement.style.caretColor = 'transparent'; 1")
    app.settle(); time.sleep(0.3)
    without = app.screen.bytes(x, y, width, height)
    w.js("document.activeElement.style.caretColor = ''; 1")
    rows = [n for n in range(height) if seen[4 * width * n:4 * width * (n + 1)] != without[4 * width * n:4 * width * (n + 1)]]
    assert rows, "no caret is drawn"
    there = [n // 4 for row in rows for n in range(4 * width) if seen[4 * width * row + n] != without[4 * width * row + n]]
    return (min(there) + max(there)) / 2, (rows[0] + rows[-1]) / 2, len(rows)


@pytest.mark.parametrize("where", ["a block", "a field"])
def test_the_caret_grows_with_the_words(apps, where):
    app = start(apps, "- begins\n- next row\n"); w = app.main
    if where == "a field":
        w.press("ctrl+f"); w.type("sought"); app.wait(lambda: w.js("document.activeElement.value === 'sought'"), "the field has it")
    else:
        end_of(w, "next row")
    app.settle(); time.sleep(0.5)
    high = caret_at(app)[2]
    w.press(*["ctrl+equal"] * 5); wait_scale(app, w, 1.5)
    app.settle(); time.sleep(0.3)
    now = caret_at(app)
    w.press("BackSpace"); w.press("w" if where == "a block" else "t")  # it is drawn anew where it belongs
    app.settle(); time.sleep(0.5)
    wanted = caret_at(app)
    assert all(abs(a - b) <= 1.5 for a, b in zip(now, wanted)), (now, wanted)
    assert now[2] > 1.3 * high


def test_what_lies_over_the_window_ends_in_it(apps):
    """the calendar is higher than this window: it scrolls, and its last button is reached"""
    app = start(apps, "- begins\n"); w = app.main
    w.press(*["ctrl+equal"] * 10); wait_scale(app, w, 2.0)
    app.screen.place(w.xid, 40, 40, 900, 600)
    app.wait(lambda: w.js("innerHeight <= 300"), "a low window")
    run_palette(app, w, "Go to a day")
    app.wait(lambda: w.js("!!document.querySelector('.calendar')"), "the calendar")
    top, bottom, high = w.js("(() => { const r = document.querySelector('.layer > .box').getBoundingClientRect(); return [r.top, r.bottom, innerHeight]; })()")
    assert top >= 0 and bottom <= high, (top, bottom, high)
    last = w.js("(() => { const b = [...document.querySelectorAll('.calendar button')].at(-1); b.scrollIntoView(); const r = b.getBoundingClientRect(); return [r.bottom, document.querySelector('.layer > .box').getBoundingClientRect().bottom]; })()")
    assert last[0] <= last[1], last


def test_a_pdf_goes_with_the_split_that_is_not_seen(apps):
    """too narrow for two, the window shows the one he is in: the PDF of the other doesn't lie over his notes"""
    app, _graph = open_graph(apps, {JOURNAL: "- [Paper](../assets/Paper.pdf)\n- note beside\n"}, {"assets/Paper.pdf": make_pdf(["alpha one"])})
    w = app.main
    w.click(".mark.Address", mods=("ctrl", "shift"))
    reader = wait_pdf(app, 1)[0]
    wait_pdf_text(app, reader, "alpha one")
    shown = lambda: reader.evaluate("document.visibilityState")
    in_text(w, "note beside")
    assert shown() == "visible"
    w.press(*["ctrl+equal"] * 10); wait_scale(app, w, 2.0)
    app.wait(lambda: shown() == "hidden", "only the notes are seen")
    w.press("ctrl+0"); wait_scale(app, w, 1.0)
    app.wait(lambda: shown() == "visible", "both are seen again")


def test_the_question_at_closing_is_as_large(apps):
    app = start(apps, "- begins\n"); w = app.main
    w.press(*["ctrl+equal"] * 10); wait_scale(app, w, 2.0)
    w.js(HANGS)
    time.sleep(0.5)  # it does now
    w.close()
    time.sleep(1)
    box = answers_the_box(app)
    app.wait(lambda: app.screen.geometry(box)[2:] == (1120, 640), "twice as large as at 100 %")
    app.screen.press("shift+Tab")
    app.screen.press("Return")
    assert app.exit(20) == 0


def test_pixel_reckoning_at_70_100_and_150(apps):
    """Menus, completions, splits, block drag, pointer hit-testing, scroll-to-cursor, and file drop at 70, 100, and 150%."""
    long_lines = "\n".join(f"- Line {i:02d}" for i in range(1, 55))
    app = start(
        apps,
        {
            JOURNAL: f"- first [[Target]]\n- drag me\n- land here\n{long_lines}\n",
            "pages/Target.md": "- target page\n",
        },
    )
    w = app.main
    scroll_to_line(app, w, "land here", 0.0)
    in_text(w, "land here")

    for pct in (70, 100, 150):
        # Set exact zoom via Settings so each pass starts cleanly
        show_settings(app, w)
        settings_press(w, "Interface size", f"{pct}%")
        wait_scale(app, w, pct / 100.0, f"set {pct}%")
        w.press("Escape")
        app.wait(lambda: not settings_open(w), "Settings closed")
        w.settle()

        # 1. Pointer hit-testing: clicking a row puts cursor in that exact row
        scroll_to_line(app, w, "land here", 0.0)
        in_text(w, "land here")
        assert "land here" in w.js("(() => { const n = getSelection().focusNode; return (n instanceof Element ? n : n?.parentElement)?.closest('.cm-line')?.innerText ?? ''; })()"), f"row under pointer at {pct}%"

        # 2. Context menu opens inside viewport near pointer
        w.click(".cm-line", text="land here", button=3)
        app.wait(lambda: w.js("!!document.querySelector('.layer.menu > .box')"), f"context menu opens at {pct}%")
        menu_box = w.js("(() => { const r = document.querySelector('.layer.menu > .box').getBoundingClientRect(); return [r.left, r.top, r.right, r.bottom, innerWidth, innerHeight]; })()")
        assert menu_box[0] >= 0 and menu_box[1] >= 0 and menu_box[2] <= menu_box[4] + 1 and menu_box[3] <= menu_box[5] + 1, f"menu in viewport at {pct}%: {menu_box}"
        w.press("Escape")
        app.wait(lambda: w.js("!document.querySelector('.layer.menu')"), "menu closed")

        # 3. Completion menu opens inside viewport near cursor
        end_of(w, "land here")
        w.type(" [[Tar")
        app.wait(lambda: w.js("!!document.querySelector('.completing')"), f"completion opens at {pct}%")
        comp_box = w.js("(() => { const r = document.querySelector('.completing').getBoundingClientRect(); return [r.left, r.top, r.right, r.bottom, innerWidth, innerHeight]; })()")
        assert comp_box[0] >= 0 and comp_box[1] >= 0 and comp_box[2] <= comp_box[4] + 1 and comp_box[3] <= comp_box[5] + 1, f"completion in viewport at {pct}%: {comp_box}"
        w.press("Escape")
        for _ in range(6):
            w.press("BackSpace")

        # 4. Splits fit side by side (1200x800 @ 150% = 800x533 > 720 narrow threshold)
        w.press("ctrl+backslash")
        app.wait(lambda: w.js("document.querySelectorAll('.split').length === 2"), f"split opens at {pct}%")
        splits = w.js("[...document.querySelectorAll('.split')].map(s => { const r = s.getBoundingClientRect(); return [r.left, r.right, innerWidth]; })")
        assert len(splits) == 2 and splits[0][1] <= splits[1][0] + 2 and splits[1][1] <= splits[1][2] + 2, f"splits fit at {pct}%: {splits}"
        # Close extra split via palette
        run_palette(app, w, "Close split")
        app.wait(lambda: w.js("document.querySelectorAll('.split').length === 1 && !document.querySelector('.picker')"), f"split closes at {pct}%")
        w.settle()
        scroll_to_line(app, w, "drag me", 0.0)

        # 5. Dragging a block lands at the right row
        drags(w, "drag me", "land here", 0.85, 0, shows=[0, False])
        app.wait(lambda: rows(w)[1] == "land here" and rows(w)[2] == "drag me", f"drag landed after land here at {pct}%")
        # Drag it back so next zoom level starts identically
        drags(w, "drag me", "land here", 0.15, 0, shows=[0, False])
        app.wait(lambda: rows(w)[1] == "drag me" and rows(w)[2] == "land here", f"drag landed back at {pct}%")

        # 6. Scrolling to cursor brings an off-screen cursor back into view
        scroll_to_line(app, w, "Line 50", 1.0)
        end_of(w, "Line 50")
        scroll_to_line(app, w, "land here", 0.0)
        w.type("!")
        app.wait(lambda: visible_in_scroller(w, "Line 50!"), f"cursor scrolled into view at {pct}%")
        w.press("BackSpace")
        app.wait(lambda: all("Line 50!" not in r for r in rows(w)), f"BackSpace applied at {pct}%")
        w.settle()

        if pct == 150:
            # 7. External file drop lands on the exact row under pointer (widget coords divided by zoom)
            sample = app.home.folder / "note-drop.txt"
            sample.write_text("dropped at 150")
            scroll_to_line(app, w, "land here", 0.0)
            dx, dy = w.locate(".cm-line", text="land here")
            assert app.screen.drop(dx, dy, {"text/uri-list": sample.as_uri() + "\r\n"}), "file drop accepted at 150%"
            app.wait(lambda: any("land" in r and "here" in r and "note-drop.txt" in r for r in rows(w)), "file landed on exact target row at 150%")
            w.press("ctrl+z")
            app.wait(lambda: all("note-drop.txt" not in r for r in rows(w)), "drop undone")

            # 8. Consumed wheel in large picture viewer does NOT change interface zoom
            (app.graph / "assets").mkdir(exist_ok=True)
            (app.graph / "assets/pic.png").write_bytes(png(120, 80))
            end_of(w, "land here")
            w.press("Return")
            w.type("![](../assets/pic.png)")
            w.press("Return")
            app.wait(lambda: w.js("!!document.querySelector('.slot img')?.complete && document.querySelector('.slot img')?.naturalWidth > 0"), "picture loaded at 150%")
            w.click(".slot img")
            app.wait(lambda: w.js("!!document.querySelector('.large .stage')"), "large picture opens")
            ctrl_wheel(w, -2, ".large .stage")
            w.settle()
            assert abs(scale_of(w) - 1.5) < 0.04, "Ctrl+wheel in large picture viewer leaves interface zoom at 150%"
            w.press("Escape")
            app.wait(lambda: w.js("!document.querySelector('.large')"), "large picture closes")


@pytest.mark.parametrize("look, percent, wide, high", [("light", 200, 640, 600), ("dark", 200, 640, 600), ("light", 300, 1240, 800)])
def test_large_in_a_narrow_window_every_button_reachable_and_pictures(apps, look, percent, wide, high):
    """Large, or in a narrow window, every button of dialogs, Settings, and both sidebars is reachable; light & dark shots."""
    env = {"GTK_THEME": "Adwaita:dark"} if look == "dark" else {}
    app = start(
        apps,
        {
            JOURNAL: "- Morning plan\n- [[Project]]\n- Meeting notes\n",
            "pages/Project.md": "- milestone one\n- milestone two\n",
        },
        **env,
    )
    w = app.main

    # Capture a 150% desktop picture in light & dark first
    for _ in range(5):
        w.press("ctrl+equal")
    wait_scale(app, w, 1.5, "150% desktop")
    keep(app, f"size-150-{look}")

    # 320x300 CSS px at 200%, 413x267 at 300%
    app.screen.place(w.xid, 0, 0, wide, high)
    for _ in range((percent - 150) // 10):
        w.press("ctrl+equal")
    wait_scale(app, w, percent / 100, "narrow", tol=0.06)
    app.wait(lambda: w.js("innerWidth") <= wide * 100 / percent + 10, "so little room")

    # Toolbar buttons fit horizontally inside viewport
    bad_head = w.js("""[...document.querySelectorAll('.split:not(.away) .head button')].filter(b => {
      const r = b.getBoundingClientRect();
      return r.width > 0 && (r.left < -1 || r.right > innerWidth + 1);
    }).map(b => b.getAttribute('aria-label') || b.innerText)""")
    assert not bad_head, f"toolbar buttons clipped: {bad_head}"

    # Left sidebar: open, check every button fits horizontally and + New page & close are clickable
    w.click("button[aria-label='Show or hide the left sidebar']")
    app.wait(lambda: w.js("!!document.querySelector('.side.left')"), "left sidebar opens")
    keep(app, f"size-{percent}-narrow-left-{look}")
    bad_left = w.js("""[...document.querySelectorAll('.side.left button')].filter(b => {
      const r = b.getBoundingClientRect();
      return r.width > 0 && (r.left < -1 || r.right > innerWidth + 1);
    }).map(b => b.getAttribute('aria-label') || b.innerText)""")
    assert not bad_left, f"left sidebar buttons clipped: {bad_left}"
    # Footer button (+ New page) is reachable and opens the picker inside viewport; close it and left sidebar
    w.click(".side.left footer button")
    app.wait(lambda: w.js("!!document.querySelector('.picker input')"), "New page picker opens")
    picker_box = w.js("(() => { const r = document.querySelector('.picker').getBoundingClientRect(); return [r.left, r.top, r.right, r.bottom, innerWidth, innerHeight]; })()")
    assert picker_box[0] >= -1 and picker_box[2] <= picker_box[4] + 1, f"picker clipped horizontally: {picker_box}"
    w.press("Escape")
    app.wait(lambda: w.js("!document.querySelector('.picker')"), "picker closed")
    w.click(".side.left header button[aria-label='Show or hide the left sidebar']")
    app.wait(lambda: w.js("!document.querySelector('.side.left')"), "left sidebar closed")

    # Multi-button dialog (Diagnostics, opened via toolbar More menu): every button fits & Close works
    w.click("button[aria-label='More']")
    app.wait(lambda: w.js("!!document.querySelector('.layer.menu > .box')"), "More menu opens")
    w.js("[...document.querySelectorAll('.layer.menu button')].find(b => b.innerText.includes('Diagnostic report')).scrollIntoView({ block: 'nearest' })")
    w.click(".layer.menu button", text="Diagnostic report")
    app.wait(lambda: w.js("!!document.querySelector('.layer.dialog .diagnostics .buttons button')"), "Diagnostics dialog opens")
    keep(app, f"size-{percent}-narrow-dialog-{look}")
    bad_dialog = w.js("""[...document.querySelectorAll('.layer.dialog .buttons button')].filter(b => {
      const r = b.getBoundingClientRect();
      return r.left < -1 || r.right > innerWidth + 1;
    }).map(b => b.innerText)""")
    assert not bad_dialog, f"dialog buttons clipped horizontally: {bad_dialog}"
    w.js("[...document.querySelectorAll('.layer.dialog .buttons button')].find(b => b.innerText.trim() === 'Close').scrollIntoView({ block: 'nearest' })")
    w.click(".layer.dialog .buttons button", text="Close")
    app.wait(lambda: w.js("!document.querySelector('.layer.dialog')"), "dialog closed by clicking Close")

    # Right sidebar: park Project via Shift+click, verify every button is reachable
    w.click(".mark.PageLink", text="Project", mods=("shift",))
    app.wait(lambda: w.js("!!document.querySelector('.side.right:not(.shut) .parked')"), "right sidebar opens with Project")
    bad_right = w.js("""[...document.querySelectorAll('.side.right button')].filter(b => {
      const r = b.getBoundingClientRect();
      return r.width > 0 && (r.left < -1 || r.right > innerWidth + 1);
    }).map(b => b.getAttribute('aria-label') || b.innerText)""")
    assert not bad_right, f"right sidebar buttons clipped: {bad_right}"
    # Click parked close button and right sidebar close button
    w.click(".side.right .parked header button[aria-label='Close']")
    app.wait(lambda: w.js("!document.querySelector('.side.right .parked')"), "parked item removed")
    w.click(".side.right > header button[aria-label='Close the right sidebar']")
    app.wait(lambda: w.js("!!document.querySelector('.side.right.shut')"), "right sidebar closed")

    # Settings: every tab, header button, and setting control reachable
    show_settings(app, w)
    keep(app, f"size-{percent}-narrow-settings-{look}")
    bad_settings_head = w.js("""[...document.querySelectorAll('.settings > header button')].filter(b => {
      const r = b.getBoundingClientRect();
      return r.left < -1 || r.right > innerWidth + 1 || r.top < -1 || r.bottom > innerHeight + 1;
    }).map(b => b.getAttribute('aria-label'))""")
    assert not bad_settings_head, f"Settings header buttons unreachable: {bad_settings_head}"
    tab_count = w.js("document.querySelectorAll('.settings [role=tab]').length")
    for idx in range(tab_count):
        w.js(f"document.querySelectorAll('.settings [role=tab]')[{idx}].scrollIntoView({{ block: 'nearest' }})")
        w.click(".settings [role=tab]", nth=idx)
        bad_panel = w.js("""[...document.querySelectorAll('.settings .groups button')].filter(b => {
          const r = b.getBoundingClientRect();
          return r.width > 0 && (r.left < -1 || r.right > innerWidth + 1);
        }).map(b => b.getAttribute('aria-label') || b.innerText)""")
        assert not bad_panel, f"Settings tab {idx} buttons clipped horizontally: {bad_panel}"
    # Close Settings via its Close button
    w.click("button[aria-label='Close the settings']")
    app.wait(lambda: not settings_open(w), "Settings closed by button")
