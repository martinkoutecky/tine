"""What only Wayland has (APP_SCREEN=wayland; tests/app/README.md, "On Wayland"): an input method that KWin stands between, the clipboard
and dragging between programs that see nothing of each other, windows that may not come forward by themselves, a screen with a scale."""
import random

import pytest

import app as driver
from test_cells import begin as table, column, select
from test_composition import EVENTS
from test_order import NOTES
from test_pdf import make_pdf, wait_pdf, wait_pdf_text
from tinekit import *

pytestmark = [pytest.mark.skipif(not driver.ON_WAYLAND, reason="APP_SCREEN is not wayland"), pytest.mark.needs("window")]

WORDS = {"việt": "vieejt", "đường": "dduwowngf", "nhà": "nhaf", "an": "an"}  # as one types them with fcitx5's unikey


def with_method(apps, files, method="unikey"):
    c = conf()
    c["screen"] = {"input_method": method}
    app = apps.start(c, apps.graph(files))
    app.wait = lambda condition, what="the condition", limit=LIMIT: type(app).wait(app, condition, what, limit)
    return app


# between the last letter and a click, and between it and the next letter, as the hand goes from the keyboard to the mouse and back.
# With less than some 0.1 s KWin itself mixes them up: letters go round by the input method, a click doesn't (notes/wayland.md)
HAND = float(os.environ.get("HAND", 0.25))
# on a page slower than the hand; goes when the fault is repaired
KNOWN = pytest.mark.xfail(reason="a word composed by an input method stands twice or in the wrong row (notes/wayland.md, 1)", strict=False)


@pytest.mark.parametrize("gap", [0.05, 0.02])
@pytest.mark.parametrize("busy, away", [(0, None), pytest.param(30, None, marks=KNOWN), pytest.param(200, None, marks=KNOWN), (0, "the PDF"), (30, "the PDF")])
def test_composed_words_and_clicks_by_turns(apps, busy, away, gap):
    """each word stands once, where the cursor was when it was typed: accepted by a blank, or left in the middle by a click"""
    app = with_method(apps, {JOURNAL: "- one\n- two\n- three\n- four\n" + ("- [the paper](../assets/paper.pdf)\n" if away else "")})
    w = app.main
    if away:
        (app.graph / "assets").mkdir(exist_ok=True)
        (app.graph / "assets/paper.pdf").write_bytes(make_pdf(["Words of the paper", "More of them"]))
        in_text(w, "the paper")
        wait_pdf_text(app, wait_pdf(app)[0], "Words of the paper")
        paper = w.locate(".pdf-stage-host", at=(0.5, 0.6))
    places = [w.locate(".cm-content", text=t, at=(1, 0.5)) for t in NOTES]
    right = 220 if away else 480
    end_of(w, "one")
    app.screen.engine("unikey")
    w.js(EVENTS)
    w.js("if (%d) setInterval(() => { const t = performance.now(); while (performance.now() - t < %d); }, %d); 0" % (busy, busy, busy + 20))
    chance, text, at = random.Random(f"{busy} {os.environ.get('SEED', '')}"), list(NOTES), 0
    for _ in range(6):
        did = []
        for _ in range(4):
            word = chance.choice(list(WORDS))
            for key in WORDS[word]:
                app.press(key)
                time.sleep(gap)
            text[at] += word
            did.append(word)
            if chance.random() < 0.5:
                app.press("space")
                text[at] += " "
                time.sleep(gap)
            else:
                time.sleep(HAND)
                if away:
                    app.screen.click(*paper)
                    time.sleep(HAND)
                at = chance.choice([i for i in range(4) if i != at])
                app.screen.click(places[at][0] + right + at * 12, places[at][1])
                did.append(at)
                time.sleep(HAND)
        try:
            expect(app, lambda: rows(w)[:4], [t.rstrip() for t in text], f"{gap} s apart, {did}", 30)
        except AssertionError:
            print("\n".join(map(str, w.js("window.__events"))))
            raise
        w.js("window.__events.length = 0")
        if text[at][-1:] != " ":
            app.press("space")
            text[at] += " "


def test_composed_in_a_cell_and_in_the_search_box(apps):
    app = with_method(apps, {JOURNAL: "- my work\n  tine.view:: table\n\t- paint\n\t  owner:: Ivo\n\t- mend\n\t  owner:: Ada\n- after\n"})
    w = app.main
    app.wait(lambda: w.js("document.querySelectorAll('.answer-table tbody tr').length") > 0, "the table")
    select(app, w, 1, column(w, "owner"))
    w.press("Return")
    app.wait(lambda: w.focus()["tag"] == "input", "the cell is written in")
    app.screen.engine("unikey")
    app.screen.hold("ctrl", True)
    time.sleep(HAND)  # the input method gives back a Ctrl and what comes within some milliseconds of it as if there were none
    w.press("a")
    time.sleep(HAND)
    app.screen.hold("ctrl", False)
    w.js(EVENTS)
    w.type("vieejt dduwowngf")
    w.press("Return")
    try:
        app.wait(lambda: "owner:: việt đường\n" in app.read(JOURNAL), "the value")
    except TimeoutError:
        print("\n".join(map(str, w.js("window.__events"))))
        raise
    app.screen.hold("ctrl", True)
    time.sleep(HAND)
    w.press("k")
    time.sleep(HAND)
    app.screen.hold("ctrl", False)
    app.wait(lambda: w.focus()["tag"] == "input", "the box")
    app.screen.engine("unikey")
    time.sleep(HAND)
    w.type("vieejt nhaf")
    expect(app, lambda: w.focus()["value"], "việt nhà", "what was typed")


# ---- other programs

@pytest.fixture
def others(tmp_path):
    """starts a real program with a file, and gives it the keyboard: (its window, its file)"""
    begun = []

    def start(app, name, text=""):
        file = tmp_path / f"{name}{len(begun)}.txt"
        file.write_text(text)
        before = app.screen.windows()
        begun.append(app.screen.other(name, file))
        new = lambda: [n for n in app.screen.windows() if n not in before and app.screen.geometry(n)[2] > 100]
        app.wait(new, name, 30)
        window = new()[0]
        app.screen.activate(window)
        app.wait(lambda: app.screen.active() == window, f"{name} has the keyboard")
        x, y, w, h = app.screen.geometry(window)
        app.screen.click(x + w / 2, y + h / 2)
        return window, file
    yield start
    for p in begun:
        p.terminate()
        p.wait(10)


def back(app):
    app.screen.activate(app.main.xid)
    app.wait(lambda: app.screen.active() == app.main.xid, "the app has the keyboard")


@pytest.mark.parametrize("name", ["featherpad", "mousepad"])  # of Qt, of GTK
def test_copied_there_and_back(apps, others, name):
    text = "Příliš žluťoučký kůň\núpěl 🙂 ďábelské ódy"
    app = apps.start(conf(), apps.graph({JOURNAL: "- one\n- two bold\n- three\n"}))
    w, screen = app.main, app.screen
    window, file = others(app, name, text)
    screen.press("ctrl+a")
    screen.press("ctrl+c")
    app.wait(lambda: app.clipboard() and app.clipboard().strip() == text, "the other has copied")
    back(app)
    end_of(w, "one")
    w.press("ctrl+shift+v")
    app.wait(lambda: "ódy" in "\n".join(rows(w)), "it is pasted")
    w.press("ctrl+z")
    expect(app, lambda: rows(w)[:3], ["one", "two bold", "three"], "as before")
    end_of(w, "two", ["shift+Home"])
    w.press("ctrl+x")
    expect(app, lambda: rows(w)[:3], ["one", "", "three"], "it is cut")
    screen.activate(window)
    app.wait(lambda: screen.active() == window, "the other has the keyboard")
    screen.press("ctrl+a")
    screen.press("ctrl+v")
    time.sleep(1)
    screen.press("ctrl+s")
    app.wait(lambda: file.read_text().strip() == "two bold", "the other has it")
    screen.close_window(window)
    app.wait(lambda: window not in screen.windows(), "the other is closed")
    back(app)
    w.press("ctrl+v")
    expect(app, lambda: rows(w)[:3], ["one", "two bold", "three"], "ours is still there")


def test_the_middle_button_from_and_to_another(apps, others):
    app = apps.start(conf(), apps.graph({JOURNAL: "- one\n- two\n"}))
    w, screen = app.main, app.screen
    window, file = others(app, "mousepad", "theirs")
    screen.press("ctrl+a")
    app.wait(lambda: app.clipboard(selection="PRIMARY") == "theirs", "selected there")
    back(app)
    end_of(w, "one")
    app.click(text="one", at=(1, 0.5), button=2)
    expect(app, lambda: rows(w)[:2], ["onetheirs", "two"], "what was selected there")
    end_of(w, "two", ["shift+Home"])
    app.wait(lambda: app.clipboard(selection="PRIMARY") == "two", "selected here")


def test_a_notch_of_the_wheel_and_two_fingers(apps):
    """as far as in every program of GTK"""
    app = apps.start(conf(), apps.graph({JOURNAL: "".join(f"- row {i}.\n" for i in range(200))}))
    w = app.main
    top = lambda: w.js("(() => { const [one, two] = [...document.querySelectorAll('.cm-line')].filter(l => /^row/.test(l.textContent)).map(l => [l.getBoundingClientRect().top, +l.textContent.slice(4, -1)]); return one[1] * (two[0] - one[0]) - one[0]; })()")
    w.press("ctrl+Home")
    w.settle()
    app.screen.move(*w.locate(".split .column", at=(0.5, 0.5)))
    went = []
    for does in [lambda: app.screen.notch(0, 1)] * 3 + [lambda: app.screen.notch(0, -1)] + [lambda: app.screen.smooth(0, 20)] * 3 + [lambda: app.screen.smooth(0, -20)]:
        before = top()
        does()
        time.sleep(0.6)
        w.settle()
        went.append(round(top() - before))
    step = w.js("innerHeight") ** (2 / 3)  # GTK's own way from what the fingers do to what it scrolls
    wanted = [1.5 * step] * 3 + [-1.5 * step] + [2 * step] * 3 + [-2 * step]
    assert all(abs(one - other) < 12 for one, other in zip(went, wanted)), (went, wanted)


# ---- which window has the keyboard

def started(app, *words, token=None):
    """`tine-next WORDS`, as another program starts it: with what Plasma hands to it, or without, as from a script"""
    env = {**app.home.env, **app.screen.env, "TINE_NEXT_INSPECT": "1", **({"XDG_ACTIVATION_TOKEN": token} if token else {})}
    return subprocess.Popen([TINE_BIN, *map(str, words)], env=env, cwd=app.home.folder, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def behind_another(apps, files):
    """the app, and a window of another program that has been pressed just now"""
    app = apps.start(conf(), apps.graph(files))
    app.main.page  # so that the driver knows which one it is when there are two
    other = app.screen.pressed()
    app.screen.button(False)
    app.wait(lambda: app.screen.active() != app.main.xid, "the other program has the keyboard")
    return app, other


@pytest.mark.parametrize("names_it", [False, True])
def test_a_second_start_comes_to_the_front(apps, names_it):
    """the window that is there; with the name of a graph another one on it"""
    app, other = behind_another(apps, {JOURNAL: "- one\n"})
    second = started(app, *[app.graph] * names_it, token=other.token())
    ours = lambda: [n for n in app.screen.windows() if "Tine Next" in app.screen.title(n)]
    app.wait(lambda: len(ours()) == 1 + names_it and app.screen.active() in ours(), "it comes to the front")
    assert second.wait(20) == 0
    other.link.close()


def test_a_link_pressed_in_another_program_brings_the_window_forward(apps):
    app, other = behind_another(apps, {JOURNAL: "- one\n", "pages/There.md": "- here\n"})
    second = started(app, "tine://page/There", token=other.token())
    assert second.wait(20) == 0
    app.wait(lambda: "here" in "\n".join(rows(app.main)), "it is followed")
    app.wait(lambda: app.screen.active() == app.main.xid, "it comes to the front")
    app.wait(lambda: app.main.js("document.hasFocus()"), "and has the keyboard")
    assert len(app.windows()) == 1
    other.link.close()


@pytest.mark.parametrize("has_token", [True, False])
def test_the_box_for_captures_has_the_keyboard_at_once(apps, has_token):
    app, other = behind_another(apps, {JOURNAL: "- one\n"})
    for text in ("first", "second"):  # it is made, and then it is there already: another window for the compositor, the same page
        second = started(app, "capture", token=other.token() if has_token else None)
        box = app.wait(lambda: next((w for w in app.windows() if "Quick capture" in w.title), None), "the box")
        app.wait(lambda: app.screen.active() == box.xid, "the box has the keyboard")
        app.screen.type(text)
        app.wait(lambda: text in (box.text(".capture") or ""), "it is written there")
        app.screen.press("ctrl+Return")
        app.wait(lambda: f"- {text}\n" in app.read(JOURNAL), "it is filed")
        assert second.wait(20) == 0
        app.screen.move(*[v + 20 for v in app.screen.geometry(next(n for n in app.screen.windows() if app.screen.title(n) == "another program"))[:2]])
        app.screen.button(True), app.screen.button(False)
        app.wait(lambda: app.screen.title(app.screen.active()) == "another program", "the other program again")
    other.link.close()


@pytest.mark.parametrize("scale", [1.25, 1.5])
def test_what_one_points_at_on_a_screen_with_a_scale(apps, scale):
    """clicks, a menu at the edge, a block dragged, the PDF where its place is"""
    c = conf()
    c["screen"] = {"scale": scale, "width": 1920, "height": 1200}
    app = apps.start(c, apps.graph({JOURNAL: "- one\n- two\n- three\n- [the paper](../assets/paper.pdf)\n"}))
    w = app.main
    (app.graph / "assets").mkdir(exist_ok=True)
    (app.graph / "assets/paper.pdf").write_bytes(make_pdf(["Words of the paper", "More of them"]))
    assert w.js("devicePixelRatio") == 2  # GTK 3 knows whole ones only: it draws twice as large, and KWin makes it smaller
    for n, text in enumerate(NOTES[:3]):
        end_of(w, text)
        w.type(str(n))
    expect(app, lambda: rows(w)[:3], ["one0", "two1", "three2"], "each where it was clicked")
    w.click(text="three2", button=3)
    app.wait(lambda: w.js("!!document.querySelector('[role=menu]')"), "the menu")
    assert w.js("(() => { const b = document.querySelector('[role=menu]').getBoundingClientRect(); return b.left >= 0 && b.top >= 0 && b.right <= innerWidth && b.bottom <= innerHeight })()")
    w.press("Escape")
    in_text(w, "the paper")
    reader = wait_pdf(app)[0]
    wait_pdf_text(app, reader, "Words of the paper")
    app.settle()
    if shots := os.environ.get("PICTURES"):
        app.screen.picture(pathlib.Path(shots) / f"wayland-{scale}.png")
    place = lambda: w.js("(() => { const b = document.querySelector('.pdf-stage-host').getBoundingClientRect(); return [b.width, b.height] })()")
    size = lambda: reader.evaluate("[innerWidth, innerHeight]")
    app.wait(lambda: all(abs(a - b) < 2 for a, b in zip(place(), size())), "the PDF fills its place")
