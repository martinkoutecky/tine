"""The calculator (chapter 03): what each line comes to stands beside it, while one types, and a press copies it."""
import os, pathlib

import pytest

from tinekit import *
from test_formulas import strokes

pytestmark = pytest.mark.needs("window")

ID = "6a1f3c2e-1111-4222-8333-444455559999"
CALC = "```calc\n  price = 120\n  price * 21%\n  # for the table\n  price +\n  last + price\n  ```"
TEXT = f"""- {CALC}
- a list
  - ```calc
    0.1 + 0.2
    ```
- {{{{embed (({ID}))}}}}
- code `1 + 1`
  ```js
  1 + 1
  ```
- end
"""
FILES = {JOURNAL: TEXT, "pages/source.md": f"- ```calc\n  2 ^ 10\n  ```\n  id:: {ID}\n"}

# for each line with something beside it: the line without it, what stands there, and whether it is on the line's height and
# right of its words
BESIDE = """Array.from(document.querySelectorAll('.cm-content .cm-line'), line => {
  const box = line.querySelector('.slot.calculated'); if (!box) return null;
  const words = document.createRange(); words.setStart(line, 0); words.setEndBefore(box);
  const w = words.getBoundingClientRect(), b = box.firstElementChild.getBoundingClientRect();
  const marked = box.firstElementChild.classList.contains('unmet');
  return [words.toString().trim(), box.textContent, b.left >= w.right && b.top < w.bottom && b.bottom > w.top] }).filter(x => x)"""


def theme(name):
    return {"GTK_THEME": "Adwaita:dark"} if name == "dark" else {}


def beside(app, wanted):
    expect(app, lambda: [(line, result) for line, result, _ in app.main.js(BESIDE)], wanted, "the results")
    assert all(placed for *_, placed in app.main.js(BESIDE)), app.main.js(BESIDE)


def seen(app, count):
    """so many results and marks are painted on the real screen"""
    app.wait(lambda: len(s := strokes(app, ".slot .result, .slot .unmet")) == count and all(x > 0 for x in s), f"{count} on the screen")


def keep(app, name):
    if folder := os.environ.get("PICTURES"):
        app.picture(pathlib.Path(folder, f"{name}.png"))


def opened(apps, files=FILES, **env):
    app = boot(apps, apps.graph(files), **env)
    app.wait(lambda: rows(app.main), "today is shown")
    app.main.js("document.querySelector('.cm-scroller').scrollTop = 0")
    return app


FIRST = [("price = 120", "120"), ("price * 21%", "25.2"), ("price +", "?"), ("last + price", "145.2")]


@pytest.mark.parametrize("look", ["light", "dark"])
def test_beside_each_line_wherever_the_block_stands(apps, look):
    app = opened(apps, **theme(look))
    # a block, one in a list, one that is embedded; no other code has any
    beside(app, FIRST + [("0.1 + 0.2", "0.3"), ("2 ^ 10", "1024")])
    seen(app, 6)
    keep(app, f"calculator-{look}")
    still(app)  # results are not written
    assert app.read(JOURNAL) == TEXT


def test_under_a_page_among_what_refers_to_it(apps):
    app = opened(apps, {JOURNAL: "- see [[Garden]]\n- ```calc\n  3 * 4 # [[Garden]]\n  ```\n- beds in the [[Garden]]\n  ```calc\n  5 * 5\n  ```\n", "pages/Garden.md": "- soil\n"})
    app.main.click(".mark.PageLink", text="Garden")
    app.wait(lambda: "soil" in rows(app.main) and app.main.js("!!document.querySelector('.references:not(.unlinked)')"), "the page and its references")
    beside(app, [("5 * 5", "25")])


def test_the_results_follow_as_one_types(apps):
    app = opened(apps, {JOURNAL: "- ```calc\n  a = 2\n  a * 10\n  ```\n- end\n"})
    beside(app, [("a = 2", "2"), ("a * 10", "20")])
    end_of(app.main, "a = 2")
    app.type("1")
    beside(app, [("a = 21", "21"), ("a * 10", "210")])
    app.type(" +")
    # not wrong yet, only not finished; what needs it says where to look
    beside(app, [("a * 10", "?")])
    app.main.click(".slot .unmet")
    app.wait(lambda: "a" in (app.main.js("document.querySelector('.slot .unmet[data-said]')?.dataset.said") or "") and app.main.js("document.querySelector('.slot .unmet').dataset.said").endswith("line 1"), "it says why")
    end_of(app.main, "end")
    beside(app, [("a = 21 +", "?"), ("a * 10", "?")])
    end_of(app.main, "a = 21 +")
    app.type(" 1")
    beside(app, [("a = 21 + 1", "22"), ("a * 10", "220")])
    # a new line in the middle, and one taken away: each result stays with its line
    app.press("Return")
    app.type("a - 2")
    beside(app, [("a = 21 + 1", "22"), ("a - 2", "20"), ("a * 10", "220")])
    has(app, ["```calc\na = 21 + 1\na - 2\na * 10\n```", "end"])
    app.press("shift+Home", "BackSpace", "BackSpace")
    beside(app, [("a = 21 + 1", "22"), ("a * 10", "220")])
    has(app, ["```calc\na = 21 + 1\na * 10\n```", "end"])


def test_copy_calculator_result_by_key(apps):
    from test_links import command

    app = opened(apps, {JOURNAL: "- ```calc\n  6 * 7\n  last + 1\n  ```\n"})
    beside(app, [("6 * 7", "42"), ("last + 1", "43")])
    end_of(app.main, "last + 1")
    command(app, app.main, "Copy calculator result")
    app.wait(lambda: app.clipboard() == "43", "the result of the second line")
    app.type("0")
    beside(app, [("6 * 7", "42"), ("last + 10", "52")])
    end_of(app.main, "6 * 7")
    app.press("shift+F10")
    app.main.click(".menu button", text="Copy calculator result")
    app.wait(lambda: app.clipboard() == "42", "the result of the first line")


def test_a_press_on_a_result_copies_it_and_the_cursor_stays(apps):
    app = opened(apps, {JOURNAL: "- ```calc\n  6 * 7\n  ```\n- end\n"})
    beside(app, [("6 * 7", "42")])
    end_of(app.main, "end")
    app.main.click(".slot .result")
    app.wait(lambda: app.clipboard() == "42", "the result is on the clipboard")
    app.wait(lambda: app.main.js("!!document.querySelector('.slot .result[data-said]')"), "it says so")
    app.type(" here")
    has(app, ["```calc\n6 * 7\n```", "end here"])
    # a marked line says why
    end_of(app.main, "6 * 7")
    app.type(" + x")
    end_of(app.main, "end here")
    app.wait(lambda: app.main.js("document.querySelector('.slot .unmet')?.title") == "A name here has no value from a line above", "why")


def test_a_long_result_does_not_cover_the_line(apps):
    app = opened(apps, {JOURNAL: "- ```calc\n  123456789 ^ 2 # " + "a long remark " * 6 + "\n  1 + 1\n  ```\n- end\n"})
    app.wait(lambda: len(app.main.js(BESIDE)) == 2, "both")
    boxes = app.main.js("""Array.from(document.querySelectorAll('.cm-content .cm-line'), l => [l.getBoundingClientRect().top, l.getBoundingClientRect().bottom,
        l.querySelector('.slot.calculated')?.getBoundingClientRect().bottom ?? 0])""")
    assert all(inside <= bottom + 1 for _, bottom, inside in boxes), boxes
    assert all(a[1] <= b[0] + 1 for a, b in zip(boxes, boxes[1:])), boxes
    seen(app, 2)
    keep(app, "calculator-long")


@pytest.mark.skipif("IME_ROOT" not in os.environ, reason="not under perf/composition/input-methods.sh")
@pytest.mark.needs("composing")
def test_a_word_composed_in_a_line(apps):
    from test_composition import LANGS, accept, compose, engine, keyboard

    app = keyboard(apps, {JOURNAL: "- ```calc\n  a = 2\n  a * 10\n  ```\n- end\n"})
    app.wait(lambda: rows(app.main), "today is shown")
    end_of(app.main, "a = 2")
    app.type(" # ")
    word = LANGS["ja"]["word"]
    compose(app, "ja", app.main)
    accept(app, "ja")
    has(app, [f"```calc\na = 2 # {word}\na * 10\n```", "end"])
    engine(app, "xkb:us::eng")
    app.type(" on")
    has(app, [f"```calc\na = 2 # {word} on\na * 10\n```", "end"])
    beside(app, [(f"a = 2 # {word} on", "2"), ("a * 10", "20")])


def test_a_decimal_comma_says_what_to_write_instead(apps):
    app = opened(apps, {JOURNAL: "- ```calc\n  a = 3,5\n  a * 2\n  1,000 + 1\n  ```\n- end\n"})
    beside(app, [("a = 3,5", "?"), ("a * 2", "?"), ("1,000 + 1", "1001")])
    said = app.main.js("document.querySelector('.cm-content .slot .unmet').title")
    assert said == "3.5; a comma only parts thousands"
