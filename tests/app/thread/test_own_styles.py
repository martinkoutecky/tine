"""The styles one writes oneself, logseq/custom.css: in force, taken up, fetching nothing, and never in the way (chapter 17, row 97)."""
import http.server, json, os, pathlib, threading, time

import pytest
from PIL import Image
from tinekit import *
from test_capture import open_capture
from test_frame import begin, stands
from test_pdf import click_pdf, make_pdf, open_graph, wait_pdf

pytestmark = pytest.mark.needs("window")

CSS = "logseq/custom.css"
TEXT = "- one #[[Blue Sky]]\n- two [[Ferry]]\n"


def colour(w, selector, of="color"):
    """as the page has it, whatever says so"""
    return w.js(f"(() => {{ const it = document.querySelector({json.dumps(selector)}); return it && getComputedStyle(it)[{json.dumps(of)}] }})()")


RED, GREEN, BLUE = "rgb(255, 0, 0)", "rgb(0, 128, 0)", "rgb(0, 0, 255)"
LINE = ".cm-content .cm-line"


def test_they_hold_from_the_start_in_every_window_and_follow_the_file(apps):
    # so weak a selector loses against each of Tine's own, unless his have the last word
    app = begin(apps, TEXT, **{CSS: "span, a { color: red }\n"})
    assert colour(app.main, LINE + " .mark.Tag") == RED, "over Tine's own, at once"
    told = lambda w: any("Shift+F1 switches them off" in n for n in notices(w))
    app.wait(lambda: told(app.main), "the key is told before one needs it")
    w = second_window(app)
    expect(app, lambda: colour(w, LINE + " .mark.Tag"), RED, "a second window has them too")
    assert not told(w), "once"
    write(app.graph, CSS, "span, a { color: green }\n")
    for one in (app.main, w):
        expect(app, lambda: colour(one, LINE + " .mark.Tag"), GREEN, "saved elsewhere, in each window")
    end_of(app.main, "two")
    app.type(" more")
    expect(app, lambda: rows(app.main)[1], "two [[Ferry]] more", "one writes as ever")
    os.replace(pathlib.Path(app.graph, CSS), pathlib.Path(app.graph, "logseq/away.css"))
    expect(app, lambda: colour(w, LINE + " .mark.Tag") not in (RED, GREEN), True, "without the file all is Tine's own")
    assert not app.main.js("document.adoptedStyleSheets.some((s) => [...s.cssRules].some((r) => !(r instanceof CSSLayerBlockRule)))"), "and no sheet is left"


def test_what_is_half_there_changes_nothing_and_is_said(apps):
    app = begin(apps, TEXT, **{CSS: "span, a { color: red }\n"})
    write(app.graph, CSS, "span, a { color: green }\n.cm-content { display: none")
    app.wait(lambda: any("end in the middle" in n for n in notices(app.main)), "it is said")
    assert colour(app.main, LINE + " .mark.Tag") == RED, "the last good ones hold"
    w = second_window(app)
    assert colour(w, LINE + " .mark.Tag") == RED, "also in a new window"
    write(app.graph, CSS, "span, a { color: green }\n")
    expect(app, lambda: colour(app.main, LINE + " .mark.Tag"), GREEN, "the rest has come")
    expect(app, lambda: any("end in the middle" in n for n in notices(app.main)), False, "and nothing is wrong any more")
    pathlib.Path(app.graph, CSS).write_bytes("span, a { color: blue } /* größer */\n".encode("latin-1"))
    app.wait(lambda: any("not saved as UTF-8" in n for n in notices(app.main)), "other letters are said, too")
    assert colour(app.main, LINE + " .mark.Tag") == GREEN
    os.chmod(pathlib.Path(app.graph, CSS), 0)
    write(app.graph, "logseq/new.css", "b { color: blue }\n")
    os.chmod(pathlib.Path(app.graph, "logseq/new.css"), 0)
    os.replace(pathlib.Path(app.graph, "logseq/new.css"), pathlib.Path(app.graph, CSS))
    if os.geteuid():
        app.wait(lambda: any("be read" in n for n in notices(app.main)), "that it can't be read is said")
        assert colour(app.main, LINE + " .mark.Tag") == GREEN


@pytest.mark.parametrize("way", ["../assets/a%20b.svg", "assets/a%20b.svg"])
def test_a_picture_of_the_graphs_own_is_drawn(apps, way):
    drawn = "<svg xmlns='http://www.w3.org/2000/svg' width='40' height='40'><rect width='40' height='40' fill='#00ff00'/></svg>"
    app = begin(apps, TEXT, **{"assets/a b.svg": drawn, CSS: f".title {{ background: url('{way}') !important }}\n"})
    def is_green():
        x, y = app.main.on_screen(*app.main.js("(() => { const b = document.querySelector('.column .title').getBoundingClientRect(); return [b.x + b.width / 2, b.y + 3] })()"))
        folder = pathlib.Path(app.home.folder, "green.png")
        app.picture(folder)
        return Image.open(folder).convert("RGB").getpixel((int(x), int(y)))
    expect(app, is_green, (0, 255, 0), "it is drawn")


class Web(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.server.asked.append(self.path)
        self.send_response(200)
        self.send_header("Content-Type", "text/css")
        self.send_header("Access-Control-Allow-Origin", "*")
        self.end_headers()

    def log_message(self, *_):
        pass


def test_they_fetch_nothing_from_the_web_and_the_rest_works(apps):
    web = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Web)
    web.asked = []
    threading.Thread(target=web.serve_forever, daemon=True).start()
    at = f"http://127.0.0.1:{web.server_port}"
    css = f"""@import url("{at}/import.css");
@font-face {{ font-family: Far; src: url({at}/font.woff2) }}
:root {{ --far: url("{at}/variable.png") }}
body {{ background: url("{at}/back.png"); font-family: Far }}
.cm-line {{ background-image: image-set("{at}/set.png" 1x); list-style-image: url(\\68 ttp://127.0.0.1:{web.server_port}/escaped.png); display: list-item }}
.cm-content::before {{ content: url({at}/content.png); background: var(--far) }}
.cm-editor {{ mask-image: url({at}/mask.svg#m); cursor: url({at}/cursor.png), auto; filter: url({at}/filter.svg#f) }}
span, a {{ color: red }}
"""
    try:
        app = begin(apps, TEXT, **{CSS: css})
        assert colour(app.main, LINE + " .mark.Tag") == RED, "the rule after them works"
        app.wait(lambda: any("from the web" in n for n in notices(app.main)), "it is said")
        w = second_window(app)
        assert not any("from the web" in n for n in notices(w)), "once"
        app.main.js("document.fonts.load('1em Far').then(() => {}, () => {}), 0")
        time.sleep(1)
        assert not web.asked, " ".join(sorted(set(web.asked)))
    finally:
        web.shutdown()


HIDDEN = "* { display: none !important }\n"


def is_hidden(w):
    return w.js("document.body.getBoundingClientRect().height === 0")


@pytest.mark.parametrize("where", ["text", "settings", "menu"])
def test_a_key_switches_them_off_wherever_one_is(apps, where):
    # a graph can't take the key away either
    app = begin(apps, TEXT, **{CSS: "b { color: red }\n", "logseq/config.edn": '{:shortcuts {:ui/toggle-own-styles false :ui/toggle-theme "shift+f1"}}\n'})
    w = second_window(app)
    if where == "settings":
        app.main.activate()
        app.main.press("ctrl+comma")
        app.wait(lambda: app.main.js("document.querySelector('.settings') !== null"), "the settings")
    if where == "menu":
        app.main.click(LINE, text="one", button=3)
    app.main.activate()
    write(app.graph, CSS, HIDDEN)
    expect(app, lambda: (is_hidden(app.main), is_hidden(w)), (True, True), "nothing is seen")
    app.main.press("shift+F1")
    expect(app, lambda: (is_hidden(app.main), is_hidden(w)), (False, False), "all is seen, in every window")
    assert app.read(CSS) == HIDDEN, "nothing is deleted"
    third = app.new_window(lambda: w.press("ctrl+n"))
    app.wait(lambda: rows(third), "a new window shows its page")
    write(app.graph, CSS, HIDDEN + "b { color: red }")
    time.sleep(1)
    assert not is_hidden(app.main) and not is_hidden(third), "they stay off"
    w.press("shift+F1")
    expect(app, lambda: is_hidden(app.main), True, "on again")


def test_the_key_in_the_box_for_captures_and_in_a_pdf(apps):
    app, _ = open_graph(apps, {JOURNAL: "- [read](../assets/a.pdf)\n- end\n", CSS: "b { color: red }\n"}, {"assets/a.pdf": make_pdf(["words"])})
    box = open_capture(app)
    write(app.graph, CSS, HIDDEN)
    expect(app, lambda: (is_hidden(app.main), is_hidden(box)), (True, True), "nothing is seen")
    box.press("shift+F1")
    expect(app, lambda: (is_hidden(app.main), is_hidden(box)), (False, False), "the box has heard it")
    box.press("Escape")
    app.wait(lambda: len(app.windows()) == 1, "the box has gone")
    in_text(app.main, "read")
    wait_pdf(app)
    click_pdf(app)
    app.screen.press("shift+F1")
    expect(app, lambda: is_hidden(app.main), True, "on again, with the keyboard in the PDF")
    app.screen.press("shift+F1")
    expect(app, lambda: is_hidden(app.main), False, "and off")


def test_what_he_looks_at_stays_while_they_change(apps):
    app = begin(apps, "".join(f"- row {i}\n" for i in range(200)), **{CSS: "b { color: red }\n"})
    w = app.main
    first = lambda: w.js("""(() => { const top = document.querySelector('.cm-scroller').getBoundingClientRect().top;
        return [...document.querySelectorAll('.cm-line')].find((l) => l.getBoundingClientRect().top >= top)?.textContent })()""")
    w.wheel(1, ".split .column")  # only a hand ends the way to the cursor, which is at the end
    stands(app, w)
    w.js("document.querySelector('.cm-scroller').scrollTop = 1500")
    stands(app, w)
    row = int(first().split()[1])
    assert 0 < row < 150, "further down, and the cursor is not to be seen"
    write(app.graph, CSS, ".cm-line { font-size: 30px; line-height: 2 }\n")
    expect(app, lambda: colour(w, ".cm-line", "fontSize"), "30px", "larger letters")
    stands(app, w)
    assert abs(int(first().split()[1]) - row) <= 1, f"{first()}, not row {row}"


@pytest.mark.parametrize("answer", ["Without my styles", "Keep my styles"])
def test_started_again_soon_it_offers_to_go_on_without_them(apps, answer):
    graph, home = apps.graph({JOURNAL: TEXT, CSS: "span, a { color: red }\n"}), apps.home()
    app = boot(apps, graph, home)
    assert len(app.windows()) == 1, "the first time nothing is asked"
    write(graph, CSS, HIDDEN)
    expect(app, lambda: is_hidden(app.main), True, "nothing is seen")
    app.close()
    app = apps.start({**conf(), "ready": "document.querySelector('.cm-content, footer button')"}, graph, home=home, ready=False)  # either may have the keyboard
    app.wait(lambda: len(app.windows()) == 2, "the window and the question", 20)
    app.ready()
    asks = app.wait(lambda: next((w for w in app.windows() if w.js("document.querySelector('footer button') !== null")), None), "the question", 20)
    page = next(w for w in app.windows() if w is not asks)
    assert asks.js("document.querySelector('h1').getBoundingClientRect().height") > 0, "no style of his reaches it"
    app.wait(lambda: page.js("!!document.querySelector('.cm-content')"), "the window")
    asks.click("footer button", text=answer)
    app.wait(lambda: len(app.windows()) == 1, "it is answered")
    expect(app, lambda: is_hidden(page), answer == "Keep my styles", "as he has said")


@pytest.mark.parametrize("text", ["", "/* nothing { yet */\n"])
def test_a_file_that_says_nothing_is_not_asked_about(apps, text):
    graph, home = apps.graph({JOURNAL: TEXT, CSS: text}), apps.home()
    boot(apps, graph, home).close()
    app = boot(apps, graph, home)
    time.sleep(1)
    assert len(app.windows()) == 1


def test_who_has_none_is_not_asked_and_has_no_sheet(apps):
    graph, home = apps.graph({JOURNAL: TEXT}), apps.home()
    boot(apps, graph, home).close()
    app = boot(apps, graph, home)
    time.sleep(1)
    assert len(app.windows()) == 1
    assert not app.main.js("document.adoptedStyleSheets.some((s) => [...s.cssRules].some((r) => !(r instanceof CSSLayerBlockRule)))")
    app.main.press("shift+F1")
    app.wait(lambda: any("no styles of your own" in n for n in notices(app.main)), "it says so")


@pytest.mark.parametrize("says", ["body { font-family: Georgia, serif }", ".ls-block { font: 15px Georgia }", ":root { --ls-font-family: Georgia }", ":root { --tine-content-font: Georgia !important }"])
def test_emoji_stay_whatever_font_a_sheet_names(apps, says):
    app = begin(apps, TEXT, **{CSS: says + "\n"})
    fonts = lambda: app.main.js(f"getComputedStyle(document.querySelector({json.dumps("body" if says.startswith("body") else ".cm-content .row.ls-block")})).fontFamily")
    expect(app, lambda: (fonts().startswith("Twemoji"), "Georgia" in fonts()), (True, True), "both")
