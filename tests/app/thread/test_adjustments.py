"""Small adjustments of the looks without writing a style, and the path of the block one is in (chapter 17)."""
import pytest

from tinekit import *
from test_settings import press, show

pytestmark = pytest.mark.needs("window")

TEXT = """- top
\t- first
\t\t- deep
\t\t- deeper
\t\t\t- deepest [web](https://x.invalid) and [[Nowhere]] and [[Oak]]
\t\t- behind
\t- second
- {{embed ((6561f3aa-0000-4000-8000-000000000001))}}
- by another
  tine.author:: Anna
"""
OAK = "- a tree\n\t- with leaves\n\t  id:: 6561f3aa-0000-4000-8000-000000000001\n"
OF = """((text, pseudo) => { const e = [...document.querySelectorAll('.cm-content .row')].find((r) => r.innerText.includes(text)); return getComputedStyle(e, pseudo) })(%r, %s)"""


def set_(app, w, name, choice=None):
    show(app, w, name)
    app.wait(lambda: w.js("document.querySelectorAll('.setting').length") > 0, "found")
    press(w, name, choice)
    w.press("Escape", "Escape")


def opened(apps):
    app = start(apps, {JOURNAL: TEXT, "pages/Oak.md": OAK})
    app.wait(lambda: "with leaves" in "".join(rows(app.main)), "the embed")
    return app, app.main


PATH = "[...document.querySelectorAll('.cm-content .row.path')].map((r) => [r.innerText.trim().split(' ')[0], r.style.getPropertyValue('--path'), r.matches('.turns')])"


def test_the_path_up_to_the_top(apps):
    app, w = opened(apps)
    assert w.js(PATH) == [], "only who wants it has it"
    set_(app, w, "Follow the lines", "Path")
    end_of(w, "deepest")
    expect(app, lambda: w.js(PATH), [["first", "0", True], ["deep", "1", False], ["deeper", "1", True], ["deepest", "2", True]], "each piece on the line of the row over it")
    w.press("Down", "Down")
    expect(app, lambda: w.js(PATH), [["first", "0", False], ["deep", "0", False], ["deeper", "0", False], ["deepest", "0", False], ["behind", "0", False], ["second", "0", True]], "it follows the cursor")
    w.press("ctrl+Home")
    expect(app, lambda: w.js(PATH), [], "nothing over the outermost")
    assert w.js((OF % ("second", "null")) + ".backgroundImage").count("linear-gradient") < 3
    set_(app, w, "Follow the lines", "Every")
    app.wait(lambda: w.js((OF % ("second", "null")) + ".getPropertyValue('--way-across')") != "", "a turn at each row")
    assert w.js((OF % ("top", "null")) + ".getPropertyValue('--way-across')") == "", "but not at the outermost"


def test_the_path_goes_past_a_table_and_is_only_where_one_writes(apps):
    app = boot(apps, apps.graph({JOURNAL: "- top\n\t- first\n\t- | a | b |\n\t  |---|---|\n\t  | 1 | 2 |\n\t- last\n"}))
    w = app.main
    set_(app, w, "Follow the lines", "Path")
    end_of(w, "last")
    drawn = lambda: w.js("[...document.querySelectorAll('.cm-content .row')].map((r) => [r.classList.contains('table'), getComputedStyle(r).getPropertyValue('--way-down') !== ''])")
    expect(app, drawn, [[False, False], [False, True], [True, True], [False, True]], "also on the table")
    w.press("ctrl+f")
    app.wait(lambda: not any(has for _, has in drawn()), "nowhere, while one writes elsewhere")
    w.press("Escape")
    end_of(w, "top")
    expect(app, drawn, [[False, False], [False, False], [True, False], [False, False]], "nor on the table any more")


def test_the_path_passes_the_answer_of_a_query_and_goes_on_in_it(apps):
    app = boot(apps, apps.graph({JOURNAL: "- top\n\t- {{query (task done)}}\n\t- last\n", "pages/Oak.md": "- oak\n\t- DONE leaf\n\t\t- vein\n"}))
    w = app.main
    set_(app, w, "Follow the lines", "Path")
    # for each thing that stands in the column: how far in the line goes down, and whether it turns there
    drawn = lambda: w.js("""[...document.querySelectorAll('.cm-content > :is(.row, .edge)')].map((r) => { const s = getComputedStyle(r);
        return s.backgroundImage.startsWith('none') ? null : [Math.round(parseFloat(s.backgroundPosition.match(/[\\d.]+/)[0])), r.matches('.turns')]; })""")
    end_of(w, "last")
    app.wait(lambda: any(drawn()), "the path")
    top, *between, last = drawn()
    assert top is None and last[1] and len(between) == 7 and {(at, turns) for at, turns in between} == {(last[0], False)}, drawn()
    end_of(w, "vein")
    app.wait(lambda: drawn()[-1] is None, "up from the leaf")
    top, edge, query, page, over, leaf, vein, *below = drawn()
    assert (edge, query) == ([last[0], False], [last[0], True]), "as on any block"
    assert page == over and not page[1] and leaf == [page[0], True] and last[0] < page[0] < vein[0] and vein[1], drawn()
    assert below == [None, None]


def test_small_adjustments_and_back(apps):
    app, w = opened(apps)
    other = second_window(app)
    css = lambda text, what, pseudo="null": other.js((OF % (text, pseudo)) + what)
    link = lambda text, what: other.js(f"getComputedStyle([...document.querySelectorAll('.mark')].find((m) => m.innerText === {text!r})).{what}")
    root = lambda name: other.js(f"getComputedStyle(document.documentElement).getPropertyValue({name!r})")
    app.wait(lambda: link("Nowhere", "color") != link("Oak", "color"), "it is known which pages there are")
    usual = [root("--guide-1"), link("Nowhere", "color"), link("web", "textDecorationLine"), css("by another", ".content", "'::after'")]
    assert usual[0] != root("--guide-2") and usual[1] != link("Oak", "color") and usual[2:] == ["underline", '"Anna"'], usual

    set_(app, w, "Each level its own colour")
    app.wait(lambda: root("--guide-1") == root("--guide-2"), "all lines alike")
    set_(app, w, "Links to pages that don’t exist yet", "Like others")
    app.wait(lambda: link("Nowhere", "color") == link("Oak", "color"), "as other links")
    set_(app, w, "Links to the web", "Only")
    app.wait(lambda: link("web", "textDecorationLine") == "none", "no line")
    set_(app, w, "Blocks that others wrote", "Not")
    app.wait(lambda: css("by another", ".content", "'::after'") == "none", "no name")
    assert css("with leaves", ".content", "'::after'") in ("none", "normal")
    set_(app, w, "Say where an embedded block is from")
    app.wait(lambda: css("with leaves", ".content", "'::after'") == '"Oak"', "from that page")
    set_(app, w, "Shade what is embedded")
    app.wait(lambda: css("with leaves", ".getPropertyValue('--embed-shade')") not in ("", "transparent"), "shaded")

    for name in ("Each level its own colour", "Links to pages that don’t exist yet", "Links to the web", "Blocks that others wrote"):
        show(app, w, name)
        w.click("[aria-label='Put back as it was at first']")
        app.wait(lambda: w.js("document.querySelector('[aria-label=\"Put back as it was at first\"]') === null"), "nothing left to put back")
        w.press("Escape", "Escape")
    now = [root("--guide-1"), link("Nowhere", "color"), link("web", "textDecorationLine"), css("by another", ".content", "'::after'")]
    assert now == usual
    still(app)  # nothing of it is in a file
    assert app.read(JOURNAL) == TEXT
