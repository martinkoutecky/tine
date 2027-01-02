"""The user's own styles written inside Tine (chapter 17, row 97): for the graph and for the device, kept with each pause, never over another program's."""
import os, pathlib, stat

import pytest
from tinekit import *
from test_frame import begin
from test_own_names import seen, one
from test_own_styles import CSS, notices

pytestmark = pytest.mark.needs("window")

TEXT = "- one #Ferry\n- two\n"
TAG = (one(".cm-content .mark.Tag"), "color")
FIELD = ".styles-editor textarea"


def rule(n):
    return f".tag {{ color: rgb({n}, 2, 3) }}"


def opens(app, w, of="In this graph"):
    w.press("Escape")
    w.press("ctrl+comma")
    w.type("css")
    w.click(".settings .extra")
    w.click(".settings .acts button", text="custom.css")
    app.wait(lambda: w.js(f"!!document.querySelector('{FIELD}:not([readonly])')"), "the editor")
    if of != "In this graph":
        w.click(".styles-editor button", text=of)
        app.wait(lambda: w.js(f"!!document.querySelector('{FIELD}:not([readonly])') && [...document.querySelectorAll('.styles-editor [role=radio]')].find((b) => b.innerText === {json.dumps(of)}).ariaChecked") == "true", of)
    w.click(FIELD)
    w.press("ctrl+End")


def holds(graph):
    file = pathlib.Path(graph) / CSS
    return file.read_text() if file.exists() else None


def status(w):
    return w.js("document.querySelector('.styles-editor .status')?.innerText ?? ''")


def written(w):
    return w.js(f"document.querySelector('{FIELD}').value")


def test_what_is_written_holds_at_once_and_stands_in_the_file(apps):
    app = begin(apps, TEXT)
    w = app.main
    opens(app, w)
    w.type(rule(1))
    expect(app, lambda: holds(app.graph), rule(1), "the file is made by it")
    expect(app, lambda: seen(w, TAG), "rgb(1, 2, 3)", "and holds")
    expect(app, lambda: status(w), "Saved.", "and it is said")
    w.press("End")
    w.type(" em {")
    expect(app, lambda: "still open" in status(w), True, "half a rule")
    assert holds(app.graph) == rule(1) and seen(w, TAG) == "rgb(1, 2, 3)"
    w.press("Escape")
    opens(app, w)
    assert written(w) == rule(1) + " em {", "half a rule is kept, too"
    w.type(" }")
    expect(app, lambda: holds(app.graph), rule(1) + " em { }", "now it is whole")
    w.click(".styles-editor .examples button", text="One tag")
    expect(app, lambda: '[data-ref="important"]' in holds(app.graph), True, "an example")
    write(app.graph, CSS, rule(5))
    expect(app, lambda: written(w), rule(5), "what comes from elsewhere is shown, as he has written nothing else")


@pytest.mark.parametrize("chosen", ["Keep mine", "Take the others"])
def test_another_program_was_first(apps, chosen):
    app = begin(apps, TEXT, **{CSS: rule(1)})
    w = app.main
    opens(app, w)
    w.type(" em {")  # his own isn't in the file while it is open
    expect(app, lambda: "still open" in status(w), True, "half a rule")
    write(app.graph, CSS, rule(7))
    w.type(" }")
    app.wait(lambda: w.js("!!document.querySelector('.styles-editor .other')"), "he is asked")
    assert holds(app.graph) == rule(7) and written(w) == rule(1) + " em { }"
    w.click(".styles-editor button", text="See the others")
    expect(app, lambda: w.js("document.querySelector('.styles-editor .theirs')?.textContent"), rule(7), "to look at")
    w.click(".styles-editor button", text=chosen)
    mine = chosen == "Keep mine"
    expect(app, lambda: (holds(app.graph), written(w)), (rule(1) + " em { }",) * 2 if mine else (rule(7),) * 2, chosen)
    expect(app, lambda: seen(w, TAG), "rgb(1, 2, 3)" if mine else "rgb(7, 2, 3)", "it holds")
    assert not w.js("!!document.querySelector('.styles-editor .other')")


def test_those_of_the_device_hold_everywhere_and_give_way_to_the_graphs(apps):
    home = apps.home()
    app = boot(apps, apps.graph({JOURNAL: TEXT}), home)
    w = app.main
    opens(app, w, "On this device")
    w.type(rule(3) + " .cm-content { opacity: 0.9 }")
    expect(app, lambda: seen(w, TAG), "rgb(3, 2, 3)", "here")
    assert holds(app.graph) is None, "not in the graph"
    write(app.graph, CSS, rule(4))
    expect(app, lambda: (seen(w, TAG), seen(w, (one(".cm-content"), "opacity"))), ("rgb(4, 2, 3)", "0.9"), "the graph's are stronger")
    app.close()
    app = boot(apps, apps.graph({JOURNAL: TEXT}), home)
    app.wait(lambda: app.main.js("!!document.querySelector('.cm-content .mark.Tag')"), "the page")
    expect(app, lambda: seen(app.main, TAG), "rgb(3, 2, 3)", "in another graph, from the start")
    app.main.press("shift+F1")
    expect(app, lambda: seen(app.main, TAG) != "rgb(3, 2, 3)", True, "they are switched off like the others")


def test_what_could_not_be_saved_is_there_after_a_start(apps):
    graph, home = apps.graph({JOURNAL: TEXT, CSS: rule(1)}), apps.home()
    app = boot(apps, graph, home)
    folder = pathlib.Path(graph) / "logseq"
    opens(app, app.main)
    os.chmod(folder, stat.S_IRUSR | stat.S_IXUSR)
    try:
        app.main.type(" em { }")
        expect(app, lambda: "Not saved yet" in status(app.main), True, "why not")
        app.kill()
    finally:
        os.chmod(folder, 0o755)
    assert holds(graph) == rule(1)
    app = apps.start({**conf(), "ready": "document.querySelector('.cm-content, footer button')"}, graph, home=home, ready=False)
    app.wait(lambda: len(app.windows()) == 2, "the window, and the question whether to go on with one's styles", 20)
    app.ready()
    w = app.wait(lambda: next((w for w in app.windows() if w.js("document.querySelector('.cm-content') !== null")), None), "the window", 20)
    next(x for x in app.windows() if x is not w).click("button", text="Keep my styles")
    app.wait(lambda: len(app.windows()) == 1, "the question is answered")
    app.wait(lambda: any("in their file yet" in n for n in notices(w)), "he is told")
    opens(app, w)
    assert written(w) == rule(1) + " em { }"
    expect(app, lambda: holds(graph), rule(1) + " em { }", "and now it is saved")
