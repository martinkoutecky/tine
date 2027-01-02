"""The looks of this device: themes, accent; at once in every window, after a start too, and from the first picture (chapter 17)."""
import subprocess
import time

import pytest

from tinekit import *
from test_pdf import make_pdf, open_graph, wait_pdf
from test_settings import press, show

pytestmark = pytest.mark.needs("window")

LONG = "".join(f"- {n} " + "words that go on and on until the line is full and then some more of them, " * (n % 5 + 1) + "\n" for n in range(120))
WORN = "(({ look, colours, accent }) => [look, colours, accent ?? null])(document.documentElement.dataset)"
GROUND = "getComputedStyle(document.body).backgroundColor"
NORD, SOFT = ("rgb(236, 239, 244)", "rgb(46, 52, 64)"), ("rgb(203, 201, 195)", "rgb(76, 78, 83)")


def test_a_theme_and_an_accent_hold_in_every_window_and_after_a_start(apps):
    graph, home = apps.graph({JOURNAL: "- one [[Oak]]\n"}), apps.home()
    app = boot(apps, graph, home)
    w = app.main
    app.wait(lambda: rows(w) == ["one Oak"], "today")
    other = second_window(app)
    w.click(".split .tabs")
    w.press("Escape", "t", "i")
    app.wait(lambda: w.js("document.activeElement.closest('.theme-cards') !== null"), "the themes, by their command")
    press(w, "Colours", "Nord")
    press_light = lambda what: (w.click(".settings aside button", text="Appearance"), press(w, "Light or dark", what))
    press_light("Light")
    for window in (w, other):
        expect(app, lambda: [window.js(WORN), window.js(GROUND)], [["Light", "Nord", None], NORD[0]], "Nord, light")
    link = "getComputedStyle(document.querySelector('.mark.PageLink')).color"
    before = other.js(link)
    w.click(".hues [title=Green]")
    for window in (w, other):
        expect(app, lambda: [window.js(WORN), window.js(link) != before], [["Light", "Nord", "145"], True], "green")
    w.click(".hues [title='As the theme has it']")
    expect(app, lambda: [other.js(WORN), other.js(link)], [["Light", "Nord", None], before], "as the theme has it")
    press_light("Dark")
    w.click(".hues [title=Pink]")
    app.wait(lambda: other.js(WORN) == ["Dark", "Nord", "355"], "pink, in the dark")
    w.js("(window.isOld = true, location.reload())")
    app.wait(lambda: w.js("!window.isOld") and rows(w), "its page is loaded anew, as after it has died")
    expect(app, lambda: [w.js(WORN), w.js(GROUND)], [["Dark", "Nord", "355"], NORD[1]], "not as the window was at its start")
    app.close()
    app = boot(apps, graph, home)
    app.wait(lambda: rows(app.main), "today again")
    assert [app.main.js(WORN), app.main.js(GROUND)] == [["Dark", "Nord", "355"], NORD[1]]


def test_any_colour_as_the_accent_is_taken_as_it_is(apps):
    """also one that can hardly be read; what is written on it can. Of the hues none is chosen then, and one of them takes its place"""
    graph, home = apps.graph({JOURNAL: "- one [[Oak]] and ==bright==\n- two\n", "pages/Oak.md": "- there\n"}), apps.home()
    app = boot(apps, graph, home)
    w = app.main
    app.wait(lambda: rows(w), "today")
    w.click(".split .tabs")
    w.press("Escape", "t", "i")
    app.wait(lambda: w.js("document.activeElement.closest('.theme-cards') !== null"), "the themes, by their command")
    press(w, "Colours", "Soft")
    mark = "(({ color, backgroundColor }) => [color, backgroundColor])(getComputedStyle(document.querySelector('.mark.Highlight')))"
    for look, colours in (("Light", ["rgb(38, 37, 28)", "rgb(214, 193, 129)"]), ("Dark", ["rgb(255, 240, 191)", "rgb(116, 96, 46)"])):
        set_by(w, "Appearance", Light_or_dark=look)
        expect(app, lambda: w.js(mark), colours, f"the highlight of Soft, {look}")
    w.js("""(() => { const own = document.querySelector('.hues > input'); own.value = '#ffee00'; own.dispatchEvent(new Event('change', { bubbles: true })); })()""")
    link, chosen = "getComputedStyle(document.querySelector('.mark.PageLink')).color", "[...document.querySelectorAll('.hues > [aria-checked=true]')].map((e) => e.localName)"
    expect(app, lambda: [w.js(link), w.js(chosen)], ["rgb(255, 238, 0)", ["input"]], "just that yellow")
    app.close()
    app = boot(apps, graph, home)
    w = app.main
    app.wait(lambda: len(rows(w)) == 2, "today again")
    expect(app, lambda: w.js(link), "rgb(255, 238, 0)", "after a start, too")
    w.click(".split .tabs")
    w.press("Escape", "t", "i")
    app.wait(lambda: w.js("document.activeElement.closest('.theme-cards') !== null"), "the themes again")
    w.click(".settings aside button", text="Appearance")
    w.click(".hues [title=Green]")
    expect(app, lambda: [w.js(WORN), w.js(chosen)], [["Dark", "Soft", "145"], ["button"]], "green")


def bright(app):
    """how much of the screen is brighter than any of these grounds, of a hundred"""
    w, h, step, bgrx = app.screen._seen()
    some = range(0, len(bgrx) - 4, 4 * 97)
    return round(100 * sum(min(bgrx[i], bgrx[i + 1], bgrx[i + 2]) > 120 for i in some) / len(some))


@pytest.mark.parametrize("colours", ["Tine", "Soft"])
def test_a_window_is_never_bright_in_the_dark(apps, colours):
    """from its first moment on, before its page is there"""
    app = start(apps, "- one\n")
    w = app.main
    show(app, w)
    press(w, "Light or dark", "Dark")
    w.click(".settings aside button", text="Themes")
    press(w, "Colours", colours)
    app.wait(lambda: w.js(WORN)[:2] == ["Dark", colours], "it is dark")
    w.press("Escape")
    app.wait(lambda: bright(app) < 5, "all of it")
    film = []

    def opens():
        w.press("ctrl+n")
        end = time.monotonic() + 2.5
        while time.monotonic() < end:
            film.append(bright(app))

    other = app.new_window(opens)
    app.wait(lambda: rows(other) == ["one"], "the second window")
    assert len(film) > 40 and max(film) < 8, film  # under Plasma the title bars are bright


def system(app, dark):
    """says what the portal of a desktop says to every program when he switches it"""
    subprocess.run(["/usr/bin/gdbus", "emit", "--session", "--object-path", "/org/freedesktop/portal/desktop", "--signal",
                    "org.freedesktop.portal.Settings.SettingChanged", "'org.freedesktop.appearance'", "'color-scheme'", f"<uint32 {1 if dark else 2}>"],
                   env=app.env, check=True)


def test_the_system_turns_dark_while_he_writes(apps):
    """every window and reader at once, no letter is lost, and a window that grows then is dark at its new edge too"""
    app, _ = open_graph(apps, {JOURNAL: "- before\n- see ![a.pdf](../assets/a.pdf)\n"}, {"assets/a.pdf": make_pdf(["some words"])})
    w = app.main
    end_of(w, "before")
    film = []
    for at, letter in enumerate("abcdefghijklmnopqrst"):
        if at == 5:
            system(app, True)
        app.press(letter)
        film.append(bright(app))
    app.wait(lambda: bright(app) < 8, "all of it")
    first = next((at for at, one in enumerate(film) if one < 30), len(film))
    assert all(one < 30 for one in film[first:]), ("bright again", film)
    app.wait(lambda: rows(w)[0] == "beforeabcdefghijklmnopqrst", "every letter")
    window = app.screen.windows()[0]
    app.screen.place(window, 0, 0, 600, 550)
    app.settle()
    # the page is busy and has no picture yet for the new edge
    w.js("setTimeout(() => { const began = performance.now(); while (performance.now() - began < 1500); }, 200); 0")
    time.sleep(0.5)
    app.screen.place(window, 0, 0, 900, 800)
    time.sleep(0.5)
    assert bright(app) < 8, "the new edge"
    in_text(w, "a.pdf")
    reader = wait_pdf(app, 1)[0]
    other = app.new_window(lambda: w.press("ctrl+n"))
    dark = "matchMedia('(prefers-color-scheme: dark)').matches"
    grounds = lambda: [one("[%s, getComputedStyle(document.body).backgroundColor]" % dark) for one in (w.js, other.js, reader.evaluate)]
    seen = grounds()
    assert [one[0] for one in seen] == [True] * 3, seen
    system(app, False)
    app.wait(lambda: [one[0] for one in grounds()] == [False] * 3, "bright again")
    assert all(was[1] != now[1] for was, now in zip(seen, grounds())), (seen, grounds())


def test_a_reader_of_pdfs_wears_it_too(apps):
    app, _ = open_graph(apps, {JOURNAL: "- before\n- see ![a.pdf](../assets/a.pdf)\n"}, {"assets/a.pdf": make_pdf(["some words"])})
    w = app.main
    show(app, w)
    press(w, "Light or dark", "Light")
    w.click(".settings aside button", text="Themes")
    press(w, "Colours", "Soft")
    app.wait(lambda: w.js(WORN) == ["Light", "Soft", None], "soft")
    w.press("Escape")
    in_text(w, "a.pdf")
    reader = wait_pdf(app, 1)[0]
    app.wait(lambda: reader.evaluate(WORN) == ["Light", "Soft", None], "from the first")
    in_text(w, "before")
    w.press("Escape", "t", "t")
    app.wait(lambda: reader.evaluate(WORN) == ["Dark", "Soft", None], "and at once")


def set_by(w, category, **settings):
    """by its controls, with the settings open"""
    w.click(".settings aside button", text=category)
    for name, choice in settings.items():
        press(w, name.replace("_", " "), choice)


def eye(w):
    """the row at the upper edge, and how much of it is above"""
    return w.js("""(() => { const edge = document.querySelector('.cm-scroller').getBoundingClientRect().top;
        const row = [...document.querySelectorAll('.cm-content .row')].find((r) => r.getBoundingClientRect().bottom > edge + 2);
        return row ? [parseInt(row.innerText), Math.round(row.getBoundingClientRect().top - edge)] : [0, 0]; })()""")


def wide(w):
    return w.js("Math.round(document.querySelector('.cm-content').getBoundingClientRect().width)")


def test_the_width_of_the_text_and_wide_mode(apps):
    """in every window at once; what one looks at stays where it is"""
    app = start(apps, LONG)
    w = app.main
    other = second_window(app, like=False)
    app.wait(lambda: wide(w) == 714, "as it comes")
    w.js("document.querySelector('.cm-scroller').scrollTop = 3000")
    app.wait(lambda: eye(w)[0] > 10, "further down")
    app.settle()
    before = eye(w)
    w.click(".split .tabs")
    w.press("Escape", "t", "w")
    full = w.js("document.querySelector('.cm-scroller').clientWidth - 96")
    for window in (w, other):
        app.wait(lambda: wide(window) == full > 800, "all the room")
    expect(app, lambda: eye(w)[0], before[0], "what he looked at")
    w.press("t", "w")
    app.wait(lambda: wide(other) == 714 == wide(w), "and back")
    expect(app, lambda: eye(w)[0], before[0], "what he looked at")
    show(app, w)
    set_by(w, "Appearance", Width_of_the_text="560")
    app.wait(lambda: wide(other) == 560 == wide(w), "narrower")
    for window in (other, w):
        app.screen.place(window.xid, 0, 0, 1280, 860)
    app.wait(lambda: [v.js("innerWidth") for v in (w, other)] == [1280, 1280], "with room for more")
    set_by(w, "Appearance", Width_in_wide_mode="900", Wide_mode=None)
    app.wait(lambda: wide(other) == 900 == wide(w), "the other width")


def test_fonts_and_styles(apps):
    """apart from the colours and from each other; what one looks at stays where it is; a font that is gone is named"""
    graph, home = apps.graph({JOURNAL: LONG + "- # A heading\n- `code`\n"}), apps.home()
    app = boot(apps, graph, home)
    w = app.main
    app.wait(lambda: rows(w), "today")
    other = second_window(app, like=False)
    w.js("document.querySelector('.cm-scroller').scrollTop = 3000")
    app.wait(lambda: eye(w)[0] > 10, "further down")
    show(app, w)
    font = lambda window, of: window.js(f"getComputedStyle(document.querySelector({of!r})).fontFamily.replace(/^(\"?Twemoji\"?, )+/, '').split(',')[0]")  # emoji have theirs before any
    before = eye(w)
    w.click(".settings aside button", text="Themes")
    app.wait(lambda: w.js("document.querySelectorAll('.setting select')[0].options.length") > 2, "the fonts of this device")
    set_by(w, "Themes", Text="DejaVu Serif", Code="DejaVu Sans Mono")
    for window in (w, other):
        app.wait(lambda: "DejaVu Serif" in font(window, ".cm-content .row"), "the text")
    expect(app, lambda: eye(w)[0], before[0], "what he looked at")
    assert "DejaVu" not in font(w, ".side.left") and "DejaVu" not in font(w, ".settings"), "the frame keeps its own"
    # a row is held for a moment after each change, which a wheel would end, and this doesn't: so again until the title is there
    title = lambda of="fontFamily": other.js(f"document.querySelector('.cm-scroller').scrollTop = 0, (e => e && getComputedStyle(e).{of}.replace(/^(\"?Twemoji\"?, )+/, '').split(',')[0])(document.querySelector('.title.day'))") or ""
    app.wait(lambda: "DejaVu Serif" in title(), "titles follow the text")
    set_by(w, "Themes", Style="Book", Titles_and_headings="DejaVu Sans")
    app.wait(lambda: "DejaVu Sans" in title(), "but need not")
    app.wait(lambda: title("fontSize") == "34px", "a day in the style of a book")
    set_by(w, "Themes", Titles_and_headings="As the style has it")
    app.wait(lambda: title() and "DejaVu" not in title(), "as the style has it")
    app.close()
    settings = next(home.folder.rglob("settings.jsonl"))
    settings.write_text(settings.read_text().replace("DejaVu Serif", "Gone Serif").replace("DejaVu Sans Mono", "Gone Mono"))
    app = boot(apps, graph, home)
    app.wait(lambda: any("Gone Serif" in n and "Gone Mono" in n for n in notices(app.main)), "each that is gone is named")
    w = app.main
    show(app, w, "what you write")
    app.wait(lambda: "Not on this device" in w.text(".settings"), "and in the settings")


@pytest.mark.parametrize("colours", ["Tine", "Nord"])
def test_who_scrolls_right_after_the_start_stays_there(apps, colours):
    """a long today is seen where its cursor is, at the end; that the window puts on its looks holds nobody there"""
    graph, home = apps.graph({JOURNAL: "- first\n" + "".join(f"- row {i} with a [[link]]\n" for i in range(3000))}), apps.home()
    if colours != "Tine":
        app = boot(apps, graph, home)
        app.wait(lambda: rows(app.main), "today")
        app.main.click(".split .tabs")
        app.main.press("Escape", "t", "i")
        app.wait(lambda: app.main.js("document.activeElement.closest('.theme-cards') !== null"), "the themes, by their command")
        set_by(app.main, "Themes", Colours=colours)
        app.wait(lambda: app.main.js(WORN)[1] == colours, "its colours")
        app.close()
    app = boot(apps, graph, home)
    w, top = app.main, "document.querySelector('.cm-scroller').scrollTop"
    app.wait(lambda: w.js(f"{top} > 1000"), "the end of today")
    w.js(f"{top} = 0")
    places = []
    end = time.monotonic() + 1
    while time.monotonic() < end:
        places.append(w.js(top))
    assert set(places) == {0}, f"{w.js(WORN)}: {places}"


def test_a_look_is_worn_before_it_is_written(apps, tmp_path):
    """the drive may be as slow as it likes: nobody waits for it to see what he has chosen"""
    written = tmp_path / "written"
    graph, home = apps.graph({JOURNAL: "- one\n"}), apps.home()
    app = boot(apps, graph, home, TINE_TEST_LAST_GRAPH_HELD=written)
    w = app.main
    app.wait(lambda: rows(w) == ["one"], "today")
    other = second_window(app)
    w.click(".split .tabs")
    w.press("Escape", "t", "i")
    app.wait(lambda: w.js("document.activeElement.closest('.theme-cards') !== null"), "the themes, by their command")
    set_by(w, "Themes", Colours="Soft")
    set_by(w, "Appearance", Light_or_dark="Dark")
    for window in (w, other):
        expect(app, lambda: window.js(WORN), ["Dark", "Soft", None], "both, in every window")
    w.press("Escape")
    app.wait(lambda: w.js("document.querySelector('.settings') === null"), "the settings are closed")
    third = second_window(app)
    assert third.js(WORN) == ["Dark", "Soft", None], "and in one that is opened now"
    assert "Soft" not in "".join(p.read_text() for p in home.folder.rglob("settings.jsonl")), "nothing is written yet"
    written.touch()
    app.wait(lambda: all(one in "".join(p.read_text() for p in home.folder.rglob("settings.jsonl")) for one in ("Soft", "Dark")), "it is written")
