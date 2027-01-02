"""17, H13: whatever one opens from the middle of a word, Escape brings one back there, and the next word stands where one was.
Nobody adds anything here for a new box, list or command: all commands are taken from where they are written."""
import pathlib
import re
import time

import pytest

from tinekit import *

pytestmark = pytest.mark.needs("window")

UI = pathlib.Path(__file__).resolve().parents[3]
NAMES = sorted({name for file in (UI / "ui/src/shell/commands").glob("*.ts") for name in re.findall(r'name: "([^"]+)"', file.read_text())})
WORDS = dict(re.findall(r"^command\.(\S+) = (.*)$", "\n".join(file.read_text() for file in (UI / "words/en").glob("*.txt")), re.M))
WORKS = "- {{query (task TODO)}}\n- TODO [[Shed]] gar\n  owner:: Ada\n- last\n"
#: these leave the window, or show something else in its place: nothing was opened that Escape could close
LEAVES = re.compile(r"^(window|tab|split)/|^go/(all-pages|kept-search|journals|home|tomorrow|backward|forward|(next|prev)-journal)$|^ui/quick-capture$|outside|show-(file|folder)|^graph/reread$|^page/(carry|fetch)|^editor/(zoom|follow|open)|^sidebar/|^command-palette/|^query/as-search$|^editor/insert-file$")
#: where he is, what lies over the window, and what of it is open
STATE = """(() => { const at = document.activeElement;
  return { text: !!at?.closest('.split .column') && at.isContentEditable, layers: document.querySelectorAll('.layer').length, bar: !!document.querySelector('.find-bar'),
    at: at?.tagName + '.' + at?.className, rows: [...document.querySelectorAll('.split .cm-line.row')].map((e) => e.textContent).join('|') }; })()"""


def begin(apps):
    app = boot(apps, apps.graph({JOURNAL: WORKS, "pages/Shed.md": "- a shed\n"}))
    app.wait(lambda: any("gar" in row for row in rows(app.main)), "the page")
    return app


def in_the_word(app):
    w = app.main
    end_of(w, "gar")
    w.press("Left")
    w.settle()
    return w.js(STATE)


def goes_through(apps, names):
    app, wrong, opened = None, [], []
    for name in names:
        print(name, end=' ', flush=True)
        if app is None:
            app = begin(apps)
        w = app.main
        before = in_the_word(app)
        w.press("ctrl+shift+p")
        app.wait(lambda: w.js("!!document.querySelector('.layer .picker input')"), "the list of commands")
        w.type(WORDS[name])
        time.sleep(0.25)
        if w.js("document.querySelector('.layer .picker [aria-selected=true]')?.textContent ?? ''").find(WORDS[name].rstrip("…")) < 0:
            w.press("Escape")  # it is not here
        else:
            w.js("void (window.theList = document.querySelector('.layer .picker'))")
            w.press("Return")
            app.wait(lambda: not w.js("window.theList.isConnected"), "the list of commands is gone")  # else the Escape below is one for the text
            time.sleep(0.35)
            now = w.js(STATE)
            if now["text"] and not now["layers"] and now["bar"] == before["bar"]:
                if now["rows"] == before["rows"]:
                    continue
                app = app.kill()  # it did something to the text: from the beginning again
                continue
            opened.append(name)
            for _ in range(4):
                w.press("Escape")
                time.sleep(0.12)
                now = w.js(STATE)
                if not now["layers"] and not now["bar"]:
                    break
        w.type("zyx")
        w.settle()
        time.sleep(0.15)
        if "gazyxr" not in w.js(STATE)["rows"]:
            wrong.append((name, w.js(STATE)))
            app = app.kill()
            continue
        w.press("BackSpace", "BackSpace", "BackSpace")
        w.settle()
    print("opened:", opened)
    return wrong, opened


PARTS = 6
LISTED = [name for name in NAMES if name in WORDS and not LEAVES.search(name)]


@pytest.mark.many()  # who changes how boxes open and close: VARIANTS=all
@pytest.mark.parametrize("part", range(PARTS))
def test_escape_leads_back_from_all_that_a_command_opens(apps, part):
    wrong, opened = goes_through(apps, LISTED[part::PARTS])
    assert not wrong, wrong
    assert opened, "some of them open something"
