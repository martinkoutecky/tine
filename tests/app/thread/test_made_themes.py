"""Themes made by others, `theme.json` (chapter 17): loaded in Settings, and seen as they were written."""
import json, pathlib

import pytest
from tinekit import *
from test_frame import begin
from test_own_names import TEXT, seen, one
from test_settings import press

pytestmark = pytest.mark.needs("window")

FOLDER = pathlib.Path(__file__).parent / "themes"
# what one sees, and by which name the file says it
SEEN = {
    "--ls-primary-background-color": (one("body"), "backgroundColor"),
    "--ls-primary-text-color": (one(".cm-content .row"), "color"),
    "--ls-link-text-color": (one(".cm-content .mark.PageLink[data-to=Ferry]"), "color"),
    "--ls-tag-text-color": (one(".cm-content .mark.Tag"), "color"),
    "--ls-page-mark-color": (one(".cm-content .mark.Highlight"), "color"),
    "--ls-page-mark-bg-color": (one(".cm-content .mark.Highlight"), "backgroundColor"),
    "--ls-page-inline-code-bg-color": (one(".cm-content .mark.Code"), "backgroundColor"),
    "--ls-page-inline-code-color": (one(".cm-content .mark.Code"), "color"),
    "--ls-selection-background-color": (one(".cm-content .row"), "backgroundColor", "::selection"),
}


def load(w, text):
    """as who chooses the file; the system's own window for it can't be pressed here"""
    w.js(f"""(() => {{ const field = document.querySelector('.theme-cards input[type=file]'), files = new DataTransfer();
        files.items.add(new File([{json.dumps(text)}], 'theme.json')); field.files = files.files; field.dispatchEvent(new Event('change', {{ bubbles: true }})) }})(), 0""")


def as_css(w, colour):
    return w.js(f"(() => {{ const e = document.createElement('i'); e.style.color = {json.dumps(colour)}; document.body.append(e); const c = getComputedStyle(e).color; e.remove(); return c }})()")


def at_the_themes(app, w, look):
    w.press("ctrl+comma")
    w.click(".settings aside button", text="Appearance")
    press(w, "Light or dark", look)
    w.press("Escape")
    w.press("Escape")
    w.press("t", "i")
    app.wait(lambda: w.js("!!document.querySelector('.theme-cards input[type=file]')"), "the themes")


def themes():
    return sorted(FOLDER.glob("*.json"))


@pytest.mark.parametrize("look", ["Light", "Dark"])
def test_each_is_seen_as_it_was_written(apps, look):
    assert len(themes()) == 34
    app = begin(apps, TEXT)
    w = app.main
    usual = {name: seen(w, where) for name, where in SEEN.items()}
    at_the_themes(app, w, look)
    wrong = []
    for file in themes():
        theme = json.loads(file.read_text())
        load(w, file.read_text())
        app.wait(lambda: w.js("document.querySelector('.theme-cards .made [aria-checked=true]')?.innerText.trim()") == theme["name"], f"{theme['name']} is worn", 30)  # each is flushed to the drive
        for name, where in SEEN.items():
            wanted, is_ = as_css(w, theme["modes"][look.lower()][name]), seen(w, where)
            if wanted != is_:
                wrong.append((theme["name"], name, wanted, is_))
    assert not wrong, wrong
    assert usual


def test_it_stays_gives_way_and_goes(apps):
    text = json.dumps({"schemaVersion": 1, "apiVersion": "0.3", "id": "a.b", "name": "Small", "modes": {"light": {"--ls-tag-text-color": "rgb(1, 2, 3)"}}, "presentation": {"journalHeader": "editorial"}, "typography": {"blockLineHeight": 40}})
    graph, home = apps.graph({JOURNAL: TEXT}), apps.home()
    app = boot(apps, graph, home)
    w = app.main
    app.wait(lambda: w.js("!!document.querySelector('.cm-content .mark.Tag')"), "the page")
    tag, text_ = SEEN["--ls-tag-text-color"], SEEN["--ls-primary-text-color"]
    day = (one(".column .title"), "fontSize")
    at_the_themes(app, w, "Light")
    before, small = seen(w, text_), seen(w, day)
    load(w, text)
    expect(app, lambda: seen(w, tag), "rgb(1, 2, 3)", "its one colour")
    assert seen(w, text_) == before, "the rest is Tine's own"
    assert seen(w, day) != small and seen(w, (one(".cm-content .row"), "lineHeight")) != "normal", "larger days"
    press(w, "Style", "Dense")
    expect(app, lambda: seen(w, day) != small, True, "what he has chosen himself")
    press(w, "Style", "As the theme has it")
    app.close()
    app = boot(apps, graph, home)
    w = app.main
    app.wait(lambda: w.js("!!document.querySelector('.cm-content .mark.Tag')"), "the page")
    expect(app, lambda: seen(w, tag), "rgb(1, 2, 3)", "after a start, too")
    write(graph, "logseq/custom.css", ":root { --ls-tag-text-color: rgb(9, 9, 9) }\n")
    expect(app, lambda: seen(w, tag), "rgb(9, 9, 9)", "his own sheet is stronger")
    write(graph, "logseq/custom.css", "")
    w.press("Escape", "t", "i")
    w.click(".theme-cards .made .picture")
    expect(app, lambda: (seen(w, tag) != "rgb(1, 2, 3)", w.js("document.querySelectorAll('.theme-cards .made').length")), (True, 0), "gone")


@pytest.mark.parametrize("text,says", [("no", "no theme of Tine"), ('{"schemaVersion": 2}', "a newer Tine"), (json.dumps({"schemaVersion": 1, "apiVersion": "0.1", "id": "a", "name": "B", "modes": {"light": {"--ls-tag-text-color": "url(https://a.b)"}}}), "https://a.b")])
def test_what_is_no_theme_is_refused_with_the_reason(apps, text, says):
    app = begin(apps, TEXT)
    w = app.main
    at_the_themes(app, w, "Light")
    load(w, text)
    app.wait(lambda: any(says in n for n in notices(w)), "why not")
    assert w.js("document.querySelectorAll('.theme-cards .made').length") == 0
