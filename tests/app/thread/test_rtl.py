"""Writing from right to left beside writing from left to right (chapter 18)."""
import os

import pytest

from test_languages import by_english, shot
from test_print import choose_pdf_path, render_pdf_pages
from test_settings import press, show
from tinekit import JOURNAL, end_of, expect, has, in_text, start

pytestmark = pytest.mark.needs("window")
LINE = "سلام دنیا"


def test_end_then_enter_on_a_persian_line(apps):
    app = start(apps, f"- {LINE}\n- next\n")
    w = app.main
    end_of(w, LINE)
    w.type("X")
    has(app, [LINE + "X", "next"])
    w.press("ctrl+z")
    has(app, [LINE, "next"])
    w.press("Return")
    w.type("word")
    has(app, [LINE, "word", "next"])


def test_words_in_logical_order_and_selection_in_visual_order(apps):
    mixed = "سلام abc دنیا"
    app = start(apps, f"- {mixed}\n- next\n")
    w = app.main
    in_text(w, mixed)
    w.press("Home", "alt+f", "alt+d")
    has(app, [LINE, "next"])
    w.press("ctrl+z")
    has(app, [mixed, "next"])
    w.press("shift+Left")
    w.type("X")
    has(app, ["سلامXabc دنیا", "next"])
    w.press("End", "ctrl+BackSpace")
    has(app, ["سلامXabc", "next"])


@pytest.mark.parametrize("text", ["hello سلام", "سلام hello", "TODO سلام", "سلام دنیا 12"])
def test_end_is_where_one_goes_on_writing(apps, text):
    """Not at the edge of the screen: there stands the last letter only if the last word is read as its row is."""
    app = start(apps, f"- {text}\n- next\n")
    w = app.main
    end_of(w, text.split()[-1])
    w.type("X")
    w.press("Home")
    w.type("Y")
    has(app, ["Y" + text + "X", "next"])


def test_words_of_a_persian_line_of_code(apps):
    """Code is read from the left whatever its words are: "on" is still on in the file, not to the right."""
    app = start(apps, f"- first\n- ```\n  {LINE}\n  ```\n- next\n")
    w = app.main
    in_text(w, LINE)
    w.press("Home", "alt+f")
    w.type("X")
    has(app, ["first", "```\nسلامX دنیا\n```", "next"])


def aligned_right(w):
    """Measure which edge the letters touch, also when the signs come into sight."""
    return w.js("""Array.from(document.querySelectorAll('.cm-content .cm-line')).filter(line => line.innerText.trim()).map(line => {
        const range = document.createRange();
        range.selectNodeContents(line);
        const box = line.getBoundingClientRect(), ink = range.getBoundingClientRect();
        return box.right - ink.right < ink.left - box.left;
    })""")


def test_the_first_real_word_of_the_block(apps):
    examples = [
        ("one", False), ("سلام دنیا", True), ("TODO שלום", True),
        ("[[Garden]] نور", True), ("#work سلام", True), ("`code` مرحبا", True),
        ("123 ... #باغ tree", False), ("\u200fhello", True), ("\u200eשלום", False),
        ("۳۲، **سلام**", True), ("[label](https://example.org) سلام", True),
        ("> שלום", True), ("پدر\n  child", True), ("end", False),
    ]
    app = start(apps, "".join(f"- {text}\n" for text, _ in examples))
    w = app.main
    expected = [side for text, side in examples for _ in text.splitlines()]
    expect(app, lambda: aligned_right(w), expected, "where each block starts")
    in_text(w, "نور")
    expect(app, lambda: aligned_right(w), expected, "the link's brackets change no direction")
    shot(app, "rtl-words")


def test_persian_table_and_code(apps):
    app = start(apps, "- first\n- | روز | time |\n  |---|---|\n  | فردا | noon |\n- سلام\n  ```js\n  const x = 'سلام'\n  ```\n- end\n")
    w = app.main
    app.wait(lambda: w.js("!!document.querySelector('.cm-content td')"), "a table")
    assert w.js("""(() => {
        const [first, last] = document.querySelectorAll('.cm-content td');
        return first.getBoundingClientRect().left > last.getBoundingClientRect().left;
    })()"""), "first column on the right"
    assert w.js("""(() => {
        const lines = [...document.querySelectorAll('.cm-content .cm-line')];
        const code = lines.filter(l => l.classList.contains('code'));
        return lines.find(l => l.textContent === 'سلام')?.dir === 'rtl'
            && code.some(l => l.textContent.includes('const x')) && code.every(l => getComputedStyle(l).direction === 'ltr');
    })()"""), "the code inside a Persian block reads from the left"
    shot(app, "rtl-table")


def test_override_and_undo(apps):
    app = start(apps, "- hello\n- second\n")
    w = app.main
    end_of(w, "hello")
    for words, sign in [("right to left", "\u200f"), ("left to right", "\u200e")]:
        by_english(app, words)
        has(app, [sign + "hello", "second"])
        expect(app, lambda: aligned_right(w), [sign == "\u200f", False], words)
    w.press("ctrl+z")
    has(app, ["\u200fhello", "second"])
    w.press("ctrl+z")
    has(app, ["hello", "second"])
    w.type("x")
    has(app, ["hellox", "second"])


def test_outline_side_and_folding(apps):
    app = start(apps, "- parent\n\t- سلام\n- end\n")
    w = app.main
    show(app, w)
    press(w, "Bullets and indentation", "Right")
    w.press("Escape")
    shot(app, "rtl-outline")
    # The fold arrow stands a little outside the outer row, across the margin.
    w.click(".cm-line", at=(0.999, 0.5))
    expect(app, lambda: aligned_right(w), [False, False], "folded from the right")
    w.click(".cm-line", at=(0.999, 0.5))
    expect(app, lambda: aligned_right(w), [False, True, False], "the child returns")


@pytest.mark.parametrize("text, key, steps", [
    ("سلام abc دنیا", "ctrl+Right", ["سلام abc Xدنیا", "سلام Xabc دنیا", "Xسلام abc دنیا"]),
    ("hello سلام world", "ctrl+Left", ["hello سلام Xworld", "hello Xسلام world", "Xhello سلام world"]),
])
def test_back_by_words_passes_one_at_a_time(apps, text, key, steps):
    app = start(apps, f"- {text}\n- next\n")
    w = app.main
    for n, there in enumerate(steps, 1):
        end_of(w, text.split()[-1])
        w.press("End", *[key] * n)
        w.type("X")
        has(app, [there, "next"])
        w.press("ctrl+z")
        has(app, [text, "next"])


def test_a_block_without_words_goes_as_the_outline(apps):
    """Its cursor stands beside its bullet; so does the menu that opens there."""
    app = start(apps, f"- {LINE}\n- next\n", LC_ALL="fa_IR.UTF-8")
    w = app.main
    end_of(w, LINE)
    w.press("Return")
    beside = f"(() => {{ const r = [...document.querySelectorAll('.cm-content .cm-line')][1]; return r.textContent.trim() + getComputedStyle(r).direction; }})()"
    expect(app, lambda: w.js(beside), "rtl", "the new block")
    w.type("/")
    app.wait(lambda: w.js("!!document.querySelector('.completing')"), "the menu")
    assert w.js("(() => { const m = document.querySelector('.completing').getBoundingClientRect(), c = document.querySelector('.cm-content').getBoundingClientRect(); return m.right > (c.left + c.right) / 2; })()"), "the menu opens at the right"


def test_dates_keep_their_signs_in_a_persian_block(apps):
    app = start(apps, f"- first\n- TODO {LINE}\n  SCHEDULED: <2027-01-02 Sat>\n")
    w = app.main
    # by what stands left of what: the day after the date, also where one writes
    order = """(() => {
        const line = [...document.querySelectorAll('.cm-content .cm-line')].find((l) => l.textContent.includes('2027-01-02'));
        const chip = line.querySelector('.date-chip'), mark = line.querySelector('.mark.Date');
        const text = (chip ?? mark).firstChild.nodeType === 3 ? (chip ?? mark).firstChild : document.createTreeWalker(chip ?? mark, 4).nextNode();
        const x = (i) => { const r = document.createRange(); r.setStart(text, i); r.setEnd(text, i + 1); return r.getBoundingClientRect().left; };
        return [chip ? 'chip' : 'mark', x(text.data.indexOf('2027')) < x(text.data.indexOf('Sat'))];
    })()"""
    expect(app, lambda: w.js(order), ["chip", True], "away from the cursor")
    in_text(w, LINE)
    expect(app, lambda: w.js(order), ["mark", True], "where one writes")
    assert w.js("getComputedStyle(document.querySelector('.cm-content .mark.Date')).direction") == "ltr"


def test_each_cell_of_an_answer_by_its_own_words(apps):
    app = start(apps, "- first\n- {{query (task TODO)}}\n  tine.view:: table\n  tine.columns:: title; cost\n- TODO Fix it #کار\n- TODO کار دوم #work\n", LC_ALL="fa_IR.UTF-8")
    w = app.main
    ways = "[...document.querySelectorAll('.answer-table td')].filter((d) => /\\p{L}/u.test(d.textContent)).map((d) => getComputedStyle(d).direction).sort()"
    expect(app, lambda: w.js(ways), ["ltr", "rtl"], "the cells")


@pytest.mark.parametrize("locale, words", [("en_US.UTF-8", "Read the block from right to left"), ("fa_IR.UTF-8", "خواندن بلوک از راست به چپ")])
def test_a_command_is_found_by_its_whole_name(apps, locale, words):
    app = start(apps, "- hello\n- second\n", LC_ALL=locale)
    end_of(app.main, "hello")
    by_english(app, words)
    has(app, ["\u200fhello", "second"])


def test_english_words_sought_in_persian_settings_are_seen_whole(apps):
    app = start(apps, "- hello\n", LC_ALL="fa_IR.UTF-8")
    w = app.main
    show(app, w, "Bullets")
    assert w.js("getComputedStyle(document.activeElement).textAlign") == "right", "away from the sign that empties the field"


def test_a_page_on_paper_stands_as_on_the_screen(apps):
    """The task word beside the bullet at the right, code from the left whatever its comment says, an English block at the left."""
    fitz = pytest.importorskip("fitz")
    page = f"- TODO {LINE}\n\t- English inside\n- ```\n  # {LINE}\n  code = 1\n  ```\n- {{{{query (task TODO)}}}}\n  tine.view:: table\n"
    app = start(apps, page, LC_ALL="fa_IR.UTF-8")
    w, pdf = app.main, app.home.folder / "page.pdf"
    w.press("ctrl+p")
    app.wait(lambda: w.js("!!document.querySelector('[role=dialog]')"), "the choices of printing")
    choose_pdf_path(app, pdf, "ذخیرهٔ PDF")
    app.wait(lambda: pdf.exists() and pdf.stat().st_size > 1000, "the file", limit=30)
    app.wait(lambda: w.js("!document.querySelector('[role=dialog]')"), "done")
    if folder := os.environ.get("PICTURES"):
        render_pdf_pages(pdf, folder, "fa-page")
    sheet = fitz.open(pdf)[0]
    middle = sheet.rect.width / 2
    assert [sheet.search_for(word)[0].x0 > middle for word in ("TODO", "code", "English")] == [True, False, False]
    assert sheet.search_for("2027")[0].x0 > middle, "the title at the side of the bullets"
    assert not sheet.search_for("title"), "the columns have the names they have on the screen"


def test_the_tab_in_front_is_seen_whole(apps):
    """also as the last of more than fit, and its English name from its beginning"""
    name = "A page with a name that is a good deal longer than a tab can be"
    app = start(apps, {JOURNAL: f"- one [[{name}]]\n", f"pages/{name}.md": "- x\n"}, LC_ALL="fa_IR.UTF-8")
    w = app.main
    w.click(".split .tab [role=tab]", count=2)
    app.wait(lambda: w.js("!!document.querySelector('.split .tab.pinned')"), "the first is pinned")
    for _ in range(9):
        w.click(".split .tabs + .picture")
    w.press("ctrl+k"); w.type(name[:12]); app.wait(lambda: name in (w.text(".picker") or ""), "it is offered"); w.press("Return")
    front = """(() => { const tab = document.querySelector('.split .tab.front'), its = tab.querySelector('[role=tab]'), t = tab.getBoundingClientRect(), row = tab.parentElement.getBoundingClientRect();
      const first = document.createRange(); first.setStart(its.firstChild, 0); first.setEnd(its.firstChild, 1); const at = first.getBoundingClientRect(), i = its.getBoundingClientRect();
      return [tab.parentElement.scrollWidth > row.width, t.left >= row.left - 1 && t.right <= row.right + 1, tab.contains(document.elementFromPoint(t.left + t.width / 2, t.top + t.height / 2)), its.textContent.slice(0, 6), at.left >= i.left && at.right <= i.right]; })()"""
    expect(app, lambda: w.js(front), [True, True, True, "A page", True], "the tab in front")
