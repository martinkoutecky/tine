"""What is typed right behind a click goes to what the click opens (W6): the box of a title, a menu, a small window."""
import pytest

from test_dates import stamp
from tinekit import *
from test_frame import shows

pytestmark = pytest.mark.needs("window")

# the page is at work nearly all the time, as on a computer with too much to do
BUSY = "window.__busy = setInterval(() => { const end = performance.now() + 120; while (performance.now() < end); }, 125)"
ROUNDS = 12


@pytest.mark.many("300-busy")
@pytest.mark.parametrize("busy", [False, True], ids=["quiet", "busy"])
@pytest.mark.parametrize("ms", [0, 300])
def test_a_name_typed_right_behind_the_click_on_the_title(apps, ms, busy):
    app = start(apps, {JOURNAL: "- one [[Oak]]\n", "pages/Oak.md": "- wood\n- bark\n"}, answer_ms=ms)
    w = app.main
    w.click(".mark.PageLink")
    shows(app, w, ["wood", "bark"])
    if busy:
        w.js(BUSY)
    for n in range(ROUNDS):
        w.click(".title")
        app.press("ctrl+a")
        app.type(f"perf renamed {n}")
        app.press("Return")
        name = lambda: w.js("document.querySelector('.title')?.dataset.title ?? null")
        try:
            app.wait(lambda: name() == f"perf renamed {n}", "renamed", limit=20)
        except TimeoutError:
            raise AssertionError(f"round {n}: {name()!r}, {rows(w)}") from None
    assert outline(app.read(f"pages/perf renamed {ROUNDS - 1}.md")) == ["wood", "bark"]


@pytest.mark.parametrize("box", ["query", "date", "icon"])
@pytest.mark.parametrize("ms", [0, 300])
def test_what_is_typed_behind_the_click_goes_into_the_box_and_never_into_the_page(apps, box, ms):
    notes = f'- top\n- {{{{query (task TODO) {{:title "Work"}}}}}}\n- pay\n  SCHEDULED: {stamp(TODAY)}\n- after\n'
    app = start(apps, notes, answer_ms=ms)
    w = app.main
    end_of(w, "top")
    w.js(BUSY)
    if box == "query":
        w.click(".query button.query-name", text="Work")
        app.press("ctrl+a")
        app.type("Home")
        app.press("Return")
        app.wait(lambda: ':title "Home"' in app.read(JOURNAL), "its new title", limit=20)
    elif box == "date":
        w.click(".date-chip")
        app.press("Right", "Return")
        app.wait(lambda: stamp(TODAY) not in app.read(JOURNAL) and "SCHEDULED: <" in app.read(JOURNAL), "the next day", limit=20)
    else:
        w.click(".title", button=3)
        w.click("[role=menu]", text="Set page icon…")
        app.type("xyz")
        expect(app, lambda: w.js("document.activeElement.value ?? document.activeElement.className"), "xyz", "in the field", SLOWLY)
    assert [line for line in outline(still(app)) if line in ("top", "after")] == ["top", "after"], "and nothing in the page"
