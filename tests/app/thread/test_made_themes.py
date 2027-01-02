"""Themes made by others, `theme.json` (chapter 17): loaded in Settings, and seen as they were written."""
import json, pathlib, time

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


def chooses(app, path):
    """as he does it, in the system's own window for files"""
    before = app.screen.windows()
    app.main.click(".theme-cards .takes")
    window = app.wait(lambda: next((one for one in app.screen.windows() if one not in before), None), "the window for files", 10)
    app.screen.activate(window)
    app.wait(lambda: app.screen.active() == window, "it has the keys", 5)
    app.screen.set_clipboard({"text/plain": str(path)}, "CLIPBOARD")
    time.sleep(0.5)  # nothing says when it listens
    for keys in ("ctrl+l", "ctrl+a", "ctrl+v", "Return"):
        app.screen.press(keys)
        time.sleep(0.3)
    if window in app.screen.windows():
        app.screen.press("Return")
    app.wait(lambda: window not in app.screen.windows(), "it is closed", 10)


# how much what is written stands out from what is behind it
STANDS_OUT = """(() => { const paint = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
  const light = (css) => { paint.fillStyle = css; paint.fillRect(0, 0, 1, 1); const [r, g, b] = [...paint.getImageData(0, 0, 1, 1).data].map((v) => (v /= 255) <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
  return ['.setting .choices > button[aria-checked=true]', '.theme-cards > .takes'].map((one) => { const e = document.querySelector(one); const own = getComputedStyle(e).backgroundColor, behind = own === 'rgba(0, 0, 0, 0)' ? e.closest('[role=dialog]') : e;
    const [a, b] = [light(getComputedStyle(e).color), light(getComputedStyle(behind).backgroundColor)].sort((x, y) => x - y); return (b + 0.05) / (a + 0.05); }); })()"""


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
        on_accent, button = w.js(STANDS_OUT)
        if on_accent < 4.5 or button < 4.5:
            wrong.append((theme["name"], "Tine's own buttons", on_accent, button))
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


@pytest.mark.parametrize("text,says", [("no", "no theme of Tine"), ('{"schemaVersion": 2}', "a newer Tine"), (json.dumps({"schemaVersion": 1, "apiVersion": "0.1", "id": "a", "name": "B", "modes": {"light": {"--ls-tag-text-color": "url(https://a.b)"}}}), "https://a.b"), (json.dumps({"schemaVersion": 1, "apiVersion": "0.2", "id": "a", "name": "B", "modes": {"light": {}}, "presentation": {"journalHeader": "huge"}}), "have this in it: journalHeader: huge"), ('{\n"a": }', "line 2")])
def test_what_is_no_theme_is_refused_with_the_reason(apps, text, says):
    app = begin(apps, TEXT)
    w = app.main
    at_the_themes(app, w, "Light")
    load(w, text)
    app.wait(lambda: any(says in n for n in notices(w)), "why not")
    assert w.js("document.querySelectorAll('.theme-cards .made').length") == 0


def small(**more):
    return json.dumps({"schemaVersion": 1, "apiVersion": "0.3", "id": "a.b", "name": "Small", "modes": {"light": {"--ls-tag-text-color": "rgb(1, 2, 3)", "--ls-guideline-color": "#ff0000"}}, **more})


def test_a_file_that_was_changed_is_loaded_again(apps, tmp_path):
    app = begin(apps, TEXT)
    w = app.main
    at_the_themes(app, w, "Light")
    file, tag = tmp_path / "small.json", SEEN["--ls-tag-text-color"]
    card = "document.querySelector('.theme-cards .made button')?.style.getPropertyValue('--given-light-tag-text-color')"
    file.write_text(small())
    chooses(app, file)
    expect(app, lambda: (seen(w, tag), w.js(card)), ("rgb(1, 2, 3)", "rgb(1, 2, 3)"), "as it was")
    file.write_text(small().replace("rgb(1, 2, 3)", "rgb(4, 5, 6)").replace('"Small"', '"Smaller"'))
    chooses(app, file)
    expect(app, lambda: (seen(w, tag), w.js(card)), ("rgb(4, 5, 6)", "rgb(4, 5, 6)"), "as it is now")
    assert w.js("document.querySelector('.theme-cards .made').innerText.trim()") == "Smaller"


def test_what_a_theme_decides_and_what_it_lacks_is_said(apps):
    app = begin(apps, TEXT)
    w = app.main
    at_the_themes(app, w, "Light")
    load(w, small(typography={"bodyFont": "No Such Font, serif"}))
    expect(app, lambda: w.js("document.querySelector('.theme-cards .missing')?.innerText"), "This theme asks for fonts that are not on this device, so others are used: No Such Font", "the font")
    assert "this theme" not in w.js("document.querySelector('#setting-guideColours-about').innerText").lower()
    assert "The theme you have chosen gives these lines a colour" in w.js("document.querySelector('#setting-guideColours-about').innerText")
    press(w, "Colours", "Tine")
    expect(app, lambda: "same quiet grey" in w.js("document.querySelector('#setting-guideColours-about').innerText"), True, "what it does, again")


def test_today_stands_in_the_middle_and_says_its_tasks(apps):
    app = begin(apps, "- TODO one\n- LATER two\n- DOING three\n- DONE four\n- some #Ferry\n")
    w = app.main
    middle = """(() => { const middle = (e) => { const { left, right } = e.getBoundingClientRect(); return (left + right) / 2 }; const title = document.querySelector('.column .title'); return Math.round(Math.abs(middle(title) - middle(title.querySelector('.words')))) })()"""
    assert w.js(middle) > 50
    line = "document.querySelector('.today-tasks')?.innerText"
    assert w.js(line) is None
    at_the_themes(app, w, "Light")
    load(w, small(presentation={"journalHeader": "editorial", "todayTaskSummary": "compact", "contentTypography": "editorial-serif"}))
    expect(app, lambda: w.js(line), "3 open tasks · 1 in progress", "the line")
    assert w.js(middle) <= 2
    assert all(seen(w, (one(where), "fontFamily")).startswith("Twemoji") for where in (".cm-content .row", ".column .title"))
    w.press("Escape")
    w.press("Escape")
    w.click(".tick", nth=0)
    expect(app, lambda: w.js(line), "2 open tasks · 1 in progress", "one is done")
