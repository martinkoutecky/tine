"""Code in a block (chapter 03): its colours and numbers, its language and copying, writing in the code alone, long lines."""
import collections, json, os, time

import pytest

from tinekit import *
from test_formulas import screen, theme
from test_calculator import keep, opened
from test_settings import press as set_to
from test_settings import show as show_settings

pytestmark = pytest.mark.needs("window")

RUST = 'fn main() {\n    // a note\n    let word = "text"; // 1\n    let n = 42;\n}'
PYTHON = "def f(x):\n\treturn 'a' + x"


def fenced(language, code, before="", behind=""):
    """a block of the page, its further lines indented as the file has them"""
    return "- " + f"{before}```{language}\n{code}\n```{behind}".replace("\n", "\n  ") + "\n"


# each line of code on the screen: its number, its text and what is coloured in it
LINES = """Array.from(document.querySelectorAll('.cm-content .cm-line.coded'), l => { const words = l.cloneNode(true);
  words.querySelectorAll('.slot').forEach(s => s.remove());
  return [l.dataset.line ?? '', words.textContent, Array.from(l.querySelectorAll('[class^=tok-]'), t => [t.textContent, getComputedStyle(t).color])] })"""
FENCES = "Array.from(document.querySelectorAll('.cm-content .cm-line.code'), l => l.textContent).filter(t => /```|~~~|#\\+/.test(t)).length"


def code(app):
    return [(number, text.rstrip()) for number, text, _ in app.main.js(LINES)]


def in_code(app, number, *keys):
    """the caret at the end of this line of the first code"""
    app.main.click(f'.cm-content .cm-line.coded[data-line="{number}"]', at=(0.1, 0.5))
    app.press("End", *keys)


def colour_of(app, word):
    return next((c for *_, found in app.main.js(LINES) for w, c in found if w.strip() == word), None)


def coloured(app, word):
    app.wait(lambda: colour_of(app, word), f"{word} is coloured")
    return colour_of(app, word)


def rgb(colour):
    return tuple(int(float(n)) for n in re.findall(r"[\d.]+", colour)[:3])


def contrast(a, b):
    def light(colour):
        parts = [(c / 255 / 12.92) if c / 255 <= 0.03928 else ((c / 255 + 0.055) / 1.055) ** 2.4 for c in colour]
        return 0.2126 * parts[0] + 0.7152 * parts[1] + 0.0722 * parts[2]
    high, low = sorted((light(a), light(b)), reverse=True)
    return (high + 0.05) / (low + 0.05)


def on_screen(app, word):
    """the ground under this coloured word on the real screen, and how near one of its points comes to the colour it is said to have"""
    box = app.main.js(f"""(() => {{ const t = [...document.querySelectorAll('.cm-content [class^=tok-]')].find(t => t.textContent.trim() === {json.dumps(word)});
        const r = t.getBoundingClientRect(); return [r.left, r.top, r.width, r.height] }})()""")
    left, top = app.main.locate("body", at=(0, 0))
    _, lines = screen(app)
    x, y, w, h = (round(n) for n in (left + box[0], top + box[1], box[2], box[3]))
    points = collections.Counter(tuple(lines[j][i * 3:i * 3 + 3]) for j in range(y, y + h) for i in range(x, x + w))
    wanted = rgb(colour_of(app, word))
    return points.most_common(1)[0][0], min(sum(abs(a - b) for a, b in zip(p, wanted)) for p in points)


@pytest.mark.parametrize("look", ["light", "dark"])
def test_coloured_and_numbered(apps, look):
    text = fenced("rust", RUST) + fenced("python", PYTHON) + fenced("nonsense", "let a = 1") + fenced("", "let b = 1") + "- end\n"
    app = opened(apps, {JOURNAL: text}, **theme(look))
    app.wait(lambda: len(code(app)) == 9, "the code")
    assert code(app) == [(str(n + 1), line) for of in (RUST, PYTHON, "let a = 1", "let b = 1") for n, line in enumerate(of.split("\n"))]
    kinds = {coloured(app, word) for word in ("fn", '"text"', "42", "// a note")}
    assert len(kinds) == 4, kinds
    assert coloured(app, "def") == colour_of(app, "fn")
    assert not [line for line in app.main.js(LINES)[-2:] if line[2]], "nobody knows that language, and one has none"
    for word in ("fn", '"text"', "42", "// a note"):
        app.wait(lambda: on_screen(app, word)[1] < 90, f"{word} is painted in its colour")
        ground, away = on_screen(app, word)
        # the colours of today's Tine, whose comments are faint (design/26-look.md)
        assert contrast(rgb(colour_of(app, word)), ground) >= 2.2, (word, colour_of(app, word), ground)
        assert away < 90, (word, away)
    # the numbers stand left of the text, on the height of their line
    keep(app, f"code-{look}")
    still(app)
    assert app.read(JOURNAL) == text


TRICKY = "\tone\t \n\n  x ```js\n  two  \n  x~~~\n[[no link]] #tag **b** -> \\n $x$ {{m}}\n\n"


def test_the_code_is_copied_letter_for_letter(apps):
    text = "- " + f"~~~js\n{TRICKY}\n~~~".replace("\n", "\n  ") + "\n- end\n"
    app = opened(apps, {JOURNAL: text})
    app.wait(lambda: len(code(app)) == 8, "the code")
    assert not app.main.js("document.querySelectorAll('.cm-content .mark.PageLink, .cm-content .mark.Tag, .cm-content .slot.math').length")
    end_of(app.main, "end")
    app.main.click(".code-tools [data-does=copy]")
    app.wait(lambda: app.clipboard() == TRICKY, "the code is on the clipboard")
    app.wait(lambda: app.main.js("!!document.querySelector('.code-tools [data-said]')"), "it says so")
    app.type("!")
    has(app, [outline(text)[0], "end!"])
    assert app.read(JOURNAL) == text.replace("- end", "- end!")


def test_a_file_with_the_line_ends_of_windows(apps):
    text = (fenced("js", "let a;\n\tlet b;  ") + "- end\n").replace("\n", "\r\n")
    app = opened(apps, {JOURNAL: text})
    app.wait(lambda: len(code(app)) == 2, "the code")
    coloured(app, "let")
    app.main.click(".code-tools [data-does=copy]")
    app.wait(lambda: app.clipboard().replace("\r\n", "\n") == "let a;\n\tlet b;  ", "the code is on the clipboard")
    still(app)
    assert app.read(JOURNAL) == text


def top_of(app, text):
    return app.main.js(f"[...document.querySelectorAll('.cm-content .cm-line')].find(l => l.textContent.includes({json.dumps(text)})).getBoundingClientRect().top")


def test_a_click_edits_only_the_code(apps):
    text = fenced("rust", RUST, before="words **bold**\n", behind="\nbelow") + "- end\n"
    app = opened(apps, {JOURNAL: text})
    coloured(app, "fn")
    places = [top_of(app, t) for t in ("words", "let n", "below", "end")]
    in_code(app, 4)
    app.type(" x")
    has(app, [outline(text)[0].replace("42;", "42; x"), "end"])
    assert app.main.js(FENCES) == 0, "the fences stay away"
    assert not any("**" in row for row in rows(app.main)), "and the signs of the rest"
    assert [top_of(app, t) for t in ("words", "let n", "below", "end")] == places, "nothing has moved"
    # moving within the code changes nothing; walking out of it shows the whole block, and going back in leaves it so
    app.press("Up", "Up", "Down")
    assert app.main.js(FENCES) == 0
    app.press("Down", "Down", "Down")
    app.wait(lambda: app.main.js(FENCES) == 2, "both fences")
    assert any("**" in row for row in rows(app.main))
    assert [top_of(app, t) for t in ("words", "let n", "below", "end")] == places, "nothing has moved"
    app.press("Up", "Up", "Up")
    assert app.main.js(FENCES) == 2, "it stays whole"
    in_code(app, 4)
    assert app.main.js(FENCES) == 2, "also by a click, until he leaves the block"
    end_of(app.main, "end")
    app.wait(lambda: app.main.js(FENCES) == 0, "he has left")
    in_code(app, 4)
    assert app.main.js(FENCES) == 0
    in_text(app.main, "words")
    app.wait(lambda: app.main.js(FENCES) == 2, "elsewhere in the block")
    # Undo brings the text back
    app.press("ctrl+z")
    has(app, outline(text))


def test_all_of_the_code_is_selected_not_its_fences(apps):
    app = opened(apps, {JOURNAL: fenced("js", "let a;\n\nlet b;", before="words\n") + "- end\n"})
    coloured(app, "let")
    in_code(app, 3)
    app.press("ctrl+a", "ctrl+c")
    app.wait(lambda: app.clipboard() == "let a;\n\nlet b;", "the code")
    app.type("x")
    has(app, ["words\n```js\nx\n```", "end"])
    app.press("ctrl+z", "ctrl+a", "ctrl+a", "ctrl+c")
    app.wait(lambda: app.clipboard() == "words\n```js\nlet a;\n\nlet b;\n```", "then the whole text")


def test_the_fences_are_not_eaten(apps):
    text = fenced("js", "a\nb", before="above\n", behind="\nbelow") + "- end\n"
    app = opened(apps, {JOURNAL: text})
    app.wait(lambda: len(code(app)) == 2, "the code")
    in_code(app, 1, "Home", "BackSpace", "ctrl+BackSpace")
    in_code(app, 2, "Delete", "ctrl+Delete")
    in_text(app.main, "below")
    app.press("Home", "BackSpace")
    in_text(app.main, "above")
    app.press("End", "Delete")
    still(app)
    assert app.read(JOURNAL) == text
    # letter by letter it goes, then the empty code block as a whole
    in_code(app, 2, "BackSpace", "BackSpace", "BackSpace", "BackSpace")
    has(app, ["above\nbelow", "end"])
    app.type("x")
    has(app, ["above\nx\nbelow", "end"])
    app.press("ctrl+z", "ctrl+z")
    app.wait(lambda: "```js" in app.read(JOURNAL), "Undo")


def reads(app, text):
    """the file, also the blanks with which its lines begin"""
    app.wait(lambda: app.read(JOURNAL).rstrip("\n") == text.rstrip("\n"), f"the file reads {text!r}")


def pick(app, *typed):
    app.wait(lambda: app.main.js("!!document.querySelector('.picker input')"), "the list of languages")
    for words in typed:
        app.type(words)
    app.press("Return")
    app.wait(lambda: not app.main.js("!!document.querySelector('.picker')"), "it is closed")


def test_the_language_is_changed_at_its_name(apps):
    text = fenced("js", "let a;", before="one\n") + fenced("", "def f(): pass")
    app = opened(apps, {JOURNAL: text})
    coloured(app, "let")
    in_code(app, 1)
    app.type(" ")
    app.main.click(".cm-content .mark.Language", text="js")
    pick(app, "rust")
    first = "one\n```rust\nlet a;\n```"
    has(app, [first, "```\ndef f(): pass\n```"])
    app.type("x")  # where he wrote he goes on
    has(app, [first.replace("a;", "a; x"), "```\ndef f(): pass\n```"])
    # one without a language has a button for it
    app.main.click(".code-tools [data-does=language]")
    pick(app, "pytho")
    has(app, [first.replace("a;", "a; x"), "```python\ndef f(): pass\n```"])
    coloured(app, "def")
    # any other word, and none
    app.main.click(".cm-content .mark.Language", text="python")
    pick(app, "nonsense")
    app.wait(lambda: colour_of(app, "def") is None, "plain again")
    has(app, [first.replace("a;", "a; x"), "```nonsense\ndef f(): pass\n```"])
    app.main.click(".cm-content .mark.Language", text="nonsense")
    pick(app)
    has(app, [first.replace("a;", "a; x"), "```\ndef f(): pass\n```"])
    app.press("ctrl+z")
    has(app, [first.replace("a;", "a; x"), "```nonsense\ndef f(): pass\n```"])


def test_in_an_org_page(apps):
    page = "* one\n#+BEGIN_SRC python :results x\ndef f(): pass\n#+END_SRC\n* end\n"
    app = opened(apps, {JOURNAL: "- [[Garden]]\n", "pages/Garden.org": page})
    app.main.click(".mark.PageLink", text="Garden")
    coloured(app, "def")
    assert app.main.js(FENCES) == 0
    app.main.click(".code-tools [data-does=copy]")
    app.wait(lambda: app.clipboard().strip() == "def f(): pass", "the code")
    app.main.click(".cm-content .mark.Language", text="python")
    pick(app, "rust")
    app.wait(lambda: app.read("pages/Garden.org") == page.replace("python", "rust"), "the other language")


def test_lines_go_in_and_out(apps):
    """Tab and Enter as in a code editor; the block moves only when it is selected itself"""
    app = opened(apps, {JOURNAL: "- top\n" + fenced("python", "x = 1") + "- end\n"})
    coloured(app, "1")
    in_code(app, 1)
    app.press("Return")
    for words in ("def f(x):", "if x:", "return 1"):
        app.type(words)
        app.press("Return", *[] if words == "return 1" else ["Tab"])
    app.press("shift+Tab")
    app.type("return 2")
    typed = "x = 1\ndef f(x):\n    if x:\n        return 1\n    return 2"
    reads(app, "- top\n" + fenced("python", typed) + "- end")
    assert [line for _, line in code(app)] == typed.split("\n"), "it stands so on the screen"
    # some lines, twice, and they stay selected
    app.press("Up", "Home", "shift+Down", "shift+End", "Tab", "Tab")
    further = typed.replace("        return 1\n    return 2", " " * 16 + "return 1\n" + " " * 12 + "return 2")
    reads(app, "- top\n" + fenced("python", further) + "- end")
    app.press("shift+Tab")
    app.press("ctrl+z", "ctrl+z", "ctrl+z")
    reads(app, "- top\n" + fenced("python", typed) + "- end")
    app.press("shift+Tab", "ctrl+c")
    app.wait(lambda: (app.clipboard() or "").endswith("return 1\nreturn 2"), "the same lines are selected still")
    app.press("ctrl+z", "Escape", "Tab")
    reads(app, "- top\n" + "".join(f"\t{line}\n" for line in fenced("python", typed).splitlines()) + "- end")


def test_a_long_code_goes_in_and_out_without_a_wait(apps):
    """Each press went through the whole block for every line, or even every letter; then the window stood still for many seconds."""
    lines = [" " * (4 * (n % 3)) + f"v{n} = {n};" for n in range(3000)]  # longer code has no colours
    moved = lambda by: fenced("js", "\n".join(" " * (4 * by) + line for line in lines)) + "- end\n"
    app = opened(apps, {JOURNAL: moved(0)})
    coloured(app, "1")
    in_code(app, 1)
    app.press("ctrl+a")
    took = []
    for key, by in (("Tab", 1), ("Tab", 2), ("shift+Tab", 1), ("shift+Tab", 0), ("ctrl+z", 1), ("ctrl+shift+z", 0)):
        # the view may go to the end of what is selected: whatever lines are drawn
        is_so = lambda: (drawn := code(app)) and all(line == " " * (4 * by) + lines[int(number) - 1] for number, line in drawn)
        began = time.monotonic()
        app.press(key)
        app.wait(is_so, f"{key} is on the screen")
        took.append((key, round(time.monotonic() - began, 2)))
        app.wait(lambda: app.read(JOURNAL) == moved(by), f"{key} is in the file")
    print(took)
    # it is a few tenths of a second; this is for a busy computer
    assert all(seconds < 3 for _, seconds in took), took


def test_what_was_selected_still_is_after_tab(apps):
    """the blanks that Tab had put in stayed when he typed over it, in one long line"""
    app = opened(apps, {JOURNAL: fenced("js", "let a;\n  let b;\nlet c;", before="words\n") + "- end\n"})
    coloured(app, "let")
    in_code(app, 3)
    app.press("ctrl+a", "Tab", "ctrl+c")
    app.wait(lambda: app.clipboard() == "  let a;\n    let b;\n  let c;", "the code with its new blanks")
    app.press("Tab")
    app.type("x")
    has(app, ["words\n```js\nx\n```", "end"])
    app.press("ctrl+z")
    reads(app, fenced("js", "    let a;\n      let b;\n    let c;", before="words\n") + "- end\n")


@pytest.mark.parametrize("keys", ["ctrl+v", "ctrl+shift+v"])
def test_pasted_fences_are_told(apps, keys):
    text = fenced("md", "a\nb") + "- end\n"
    app = opened(apps, {JOURNAL: text})
    app.wait(lambda: len(code(app)) == 2, "the code")
    told = "document.body.innerText.includes('ends the code')"
    in_code(app, 1)
    app.copy("\n- one\n\t- two ```")
    app.press(keys)
    reads(app, fenced("md", "a\n- one\n\t- two ```\nb") + "- end")
    assert not app.main.js(told), "nothing ends it"
    app.press("ctrl+z")
    reads(app, text)
    app.copy("\n```\n- one")
    app.press(keys)
    app.wait(lambda: app.main.js(told), "he is told at once")
    still(app)  # by then it is painted, too
    keep(app, "code-ends")
    app.press("ctrl+z")
    reads(app, text)
    assert app.read(JOURNAL) == text


LONG = "let long = " + " + ".join(f"word{n}" for n in range(40)) + ";"
BESIDE = """Array.from(document.querySelectorAll('.cm-content .cm-line.coded'), l => { const r = document.createRange(); r.selectNodeContents(l);
  const [a] = r.getClientRects(), box = l.closest('.code-box');
  return [l.getBoundingClientRect().height, a ? a.left : 0, getComputedStyle(l, '::before').position, box ? box.scrollLeft : 0, box ? box.scrollWidth - box.clientWidth : 0] })"""


def test_long_lines_wrap_or_scroll(apps):
    text = fenced("js", f"let a;\n{LONG}\nlet b;") + "- end\n"
    app = opened(apps, {JOURNAL: text})
    coloured(app, "let")
    high = [line[0] for line in app.main.js(BESIDE)]
    assert high[1] > 1.8 * high[0] and high[2] == high[0], high
    still(app)  # by then it is painted, too
    keep(app, "code-wraps")
    show_settings(app, app.main, "lines of code")
    set_to(app.main, "Break long lines of code")
    app.main.press("Escape", "Escape")
    app.wait(lambda: app.main.js(BESIDE)[1][0] == high[0], "it is one line")
    assert app.main.js("document.querySelector('.cm-scroller').scrollWidth <= document.querySelector('.cm-scroller').clientWidth"), "the page itself doesn't scroll"
    # the cursor is brought into sight in the box, and the numbers stay where they are
    in_code(app, 1)
    app.press("Down", "End")
    app.wait(lambda: app.main.js(BESIDE)[1][3] > 100, "it has scrolled")
    app.type("//x")
    has(app, [outline(text)[0].replace(";\nlet b", ";//x\nlet b"), "end"])
    caret = app.main.js("""(() => { const r = getSelection().getRangeAt(0).getClientRects()[0] ?? getSelection().focusNode.parentElement.getBoundingClientRect(), b = document.querySelector('.code-box').getBoundingClientRect();
        return [b.left, r.right, b.right] })()""")
    assert caret[0] < caret[1] < caret[2], caret
    keep(app, "code-scrolls")
    app.press("Home")
    app.wait(lambda: app.main.js(BESIDE)[1][3] == 0, "back at its begin")
    app.type("y")
    has(app, [outline(text)[0].replace(";\nlet b", ";//x\nlet b").replace("let long", "ylet long"), "end"])


@pytest.mark.parametrize("wraps", [True, False])
def test_home_and_the_room_for_the_bar(apps, wraps):
    app = opened(apps, {JOURNAL: fenced("js", f"{LONG}\n    let b;") + "- end\n"})
    coloured(app, "let")
    if not wraps:
        show_settings(app, app.main, "lines of code")
        set_to(app.main, "Break long lines of code")
        app.main.press("Escape", "Escape")
        app.wait(lambda: app.main.js("!!document.querySelector('.code-box')"), "it scrolls")
        room = app.main.js("document.querySelector('.code-box').getBoundingClientRect().bottom - [...document.querySelectorAll('.coded')].at(-1).getBoundingClientRect().bottom")
        assert room > 6, "the bar doesn't lie over the last line"
    in_code(app, 2, "Home")
    app.type("a")
    reads(app, fenced("js", f"{LONG}\n    alet b;") + "- end")
    app.press("BackSpace", "Home")
    app.type("b")
    reads(app, fenced("js", f"{LONG}\nb    let b;") + "- end")


def test_a_letter_in_long_code_draws_little(apps):
    lines = [f'let a{n} = "x"; // {n}' for n in range(4000)]
    app = opened(apps, {JOURNAL: fenced("js", "\n".join(lines)) + "- end\n"})
    coloured(app, "let")
    in_code(app, 6)
    app.main.js("""(() => { window.touched = new Set(); const page = document.querySelector('.cm-content'); window.watch = new MutationObserver((all) => all.filter((m) => m.target !== page || m.type !== 'attributes').forEach((m) => {
        const at = m.target instanceof Element ? m.target : m.target.parentElement, line = at.closest('.cm-line'); touched.add(line ? line.dataset.line : `${at.className} ${m.type} ${m.attributeName} ${[...m.addedNodes, ...m.removedNodes].map((n) => n.className ?? n.data)}`); }));
        watch.observe(document.querySelector('.cm-content'), { subtree: true, childList: true, characterData: true, attributes: true }); })()""")
    app.press("End")
    app.type("ab")
    has_text = lines[5] + "ab"
    app.wait(lambda: has_text in app.read(JOURNAL), "it is written")
    assert app.main.js("[...touched]") == ["6"], app.main.js("[...touched]")
    keep(app, "code-long")


@pytest.mark.skipif("IME_ROOT" not in os.environ, reason="not under perf/composition/input-methods.sh")
@pytest.mark.needs("composing")
@pytest.mark.parametrize("wraps", [True, False])
def test_a_word_composed_in_code(apps, wraps):
    from test_composition import LANGS, accept, compose, engine, keyboard

    app = keyboard(apps, {JOURNAL: fenced("js", "let a = 2;\nlet b = 3;") + "- end\n"})
    app.wait(lambda: rows(app.main), "today is shown")
    if not wraps:
        show_settings(app, app.main, "lines of code")
        set_to(app.main, "Break long lines of code")
        app.main.press("Escape", "Escape")
        app.wait(lambda: app.main.js("!!document.querySelector('.code-box')"), "it scrolls")
    in_code(app, 1)
    for before in (" // ", ' "'):
        app.type(before)
        compose(app, "ja", app.main)
        accept(app, "ja")
        engine(app, "xkb:us::eng")
    word = LANGS["ja"]["word"]
    app.type("; on")
    app.wait(lambda: f'let a = 2; // {word} "{word}' in app.read(JOURNAL), "both words")
    has(app, [f'```js\nlet a = 2; // {word} "{word}; on\nlet b = 3;\n```', "end"])
    assert coloured(app, f'// {word} "{word}; on')
