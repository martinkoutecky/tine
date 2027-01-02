"""Mathematics in the text (chapter 03): typeset wherever a text is shown, its text where one writes in it."""
import collections, os, pathlib, struct, zlib

import pytest

from tinekit import *

pytestmark = pytest.mark.needs("window")

# a fraction: typeset it has a long stroke across, which no line of letters has
FRACTION = r"\frac{a+b+c+d}{2}"
ID = "6a1f3c2e-1111-4222-8333-444455559999"
SENTENCE = f"the mean is ${FRACTION}$ of all"
BLOCK = "as lines of their own\n  $$\n  " + FRACTION + " = m\n  $$\n  and after"
TEXT = f"""- {SENTENCE}
- a list
  * one with ${FRACTION}$
- {BLOCK}
- | what | formula |
  |---|---|
  | mean | ${FRACTION}$ |
- {{{{embed (({ID}))}}}}
- price $5 and $10
- code `$x$`
- wrong $\\frac{{1}}$ and so on
- end
"""
FILES = {JOURNAL: TEXT, "pages/source.md": f"- from afar ${FRACTION}$\n  id:: {ID}\n"}

# for each formula on the screen: how it is shown, and whether in the large form; 'moving': its box has not its height yet,
# so what is under it may still move from under a press
SHOWN = """Array.from(document.querySelectorAll('.cm-content .slot.math'), s => { const f = s.querySelector('.formula');
  if (Math.abs(s.getBoundingClientRect().height - f.parentElement.getBoundingClientRect().height) > 1.5) return 'moving';
  return (f.classList.contains('bad') ? 'bad' : f.querySelector('.katex') ? 'set' : 'waiting') + (f.querySelector('.katex-display') ? ' large' : '') })"""
# the style sheet of the library is there only once it has been loaded
LOADED = """[...document.styleSheets].some(s => [...s.cssRules].some(r => r.cssText.includes('KaTeX_Main')))"""


def theme(name):
    return {"GTK_THEME": "Adwaita:dark"} if name == "dark" else {}


def screen(app):
    """the picture of the real screen: its width and its lines of red, green, blue"""
    path = pathlib.Path(app.graph).parent / "screen.png"
    app.picture(path)
    data = path.read_bytes()
    width, height = struct.unpack(">II", data[16:24])
    at, packed = 8, b""
    while at < len(data):
        length, kind = struct.unpack(">I4s", data[at:at + 8])
        packed += data[at + 8:at + 8 + length] if kind == b"IDAT" else b""
        at += length + 12
    raw, step = zlib.decompress(packed), width * 3 + 1
    return width, [raw[y * step + 1:(y + 1) * step] for y in range(height)]


def strokes(app, selector=".cm-content .katex"):
    """for each of these, on the real screen: the longest unbroken stroke across it, as a share of its width"""
    boxes = app.main.js(f"""Array.from(document.querySelectorAll({selector!r}), e => {{ const r = (e.querySelector('.mfrac') || e).getBoundingClientRect();
        return [r.left, r.top, r.width, r.height] }})""")
    left, top = app.main.locate("body", at=(0, 0))
    _, lines = screen(app)
    found = []
    for x, y, w, h in boxes:
        x0, y0 = round(left + x), round(top + y)
        crop = [[lines[j][i * 3:i * 3 + 3] for i in range(x0, x0 + int(w))] for j in range(max(y0, 0), min(y0 + int(h), len(lines)))]
        if not crop:
            found.append(0)
            continue
        ground = collections.Counter(p for line in crop for p in line).most_common(1)[0][0]
        longest = 0
        for line in crop:
            run = 0
            for p in line:
                run = run + 1 if sum(abs(a - b) for a, b in zip(p, ground)) > 90 else 0
                longest = max(longest, run)
        found.append(longest / int(w))
    return found


def shown(app, wanted):
    expect(app, lambda: app.main.js(SHOWN), wanted, "the formulas")


def fractions(app, count):
    """so many fractions are on the screen, each with its stroke"""
    app.wait(lambda: len(s := strokes(app, ".cm-content .katex")) >= count and sum(x > 0.7 for x in s) == count, f"{count} fraction strokes on the screen")


def keep(app, name):
    if folder := os.environ.get("PICTURES"):
        app.picture(pathlib.Path(folder, f"{name}.png"))


def opened(apps, files=FILES, **env):
    app = boot(apps, apps.graph(files), **env)
    app.wait(lambda: rows(app.main), "today is shown")
    app.main.js("document.querySelector('.cm-scroller').scrollTop = 0")
    return app


@pytest.mark.parametrize("look", ["light", "dark"])
def test_typeset_wherever_it_stands(apps, look):
    app = opened(apps, **theme(look))
    # sentence, list, lines of its own, a cell, an embed, a wrong one
    shown(app, ["set", "set", "set large", "set", "set", "bad"])
    fractions(app, 5)
    keep(app, f"formulas-{look}")
    seen = "\n".join(rows(app.main))
    assert "$5 and $10" in seen and "$x$" in seen and r"$\frac{1}$" in seen and "$$" not in seen, seen
    still(app)  # looking changes no file
    assert app.read(JOURNAL) == TEXT


def test_in_a_heading_it_is_as_large_as_the_words(apps):
    app = opened(apps, {JOURNAL: "- # one $x$ two\n- ## $y$ three\n- four $z$\n"})
    shown(app, ["set", "set", "set"])
    sizes = app.main.js("""Array.from(document.querySelectorAll('.cm-content .slot.math'), s => [parseFloat(getComputedStyle(s).fontSize),
        parseFloat(getComputedStyle(s.closest('.row').querySelector('.mark.Heading') ?? s.closest('.row')).fontSize)])""")
    assert all(abs(box - words) < 0.5 for box, words in sizes), sizes
    assert sizes[0][0] > sizes[1][0] > sizes[2][0], sizes


def test_under_a_page_among_what_refers_to_it(apps):
    app = opened(apps, {JOURNAL: f"- see [[Garden]]\n- there ${FRACTION}$ in the [[Garden]]\n", "pages/Garden.md": "- beds\n"})
    app.main.click(".mark.PageLink", text="Garden")
    app.wait(lambda: "beds" in rows(app.main) and app.main.js("!!document.querySelector('.references:not(.unlinked)')"), "the page and its references")
    shown(app, ["set"])
    fractions(app, 1)


@pytest.mark.parametrize("look", ["light", "dark"])
def test_its_text_where_one_writes(apps, look):
    app = opened(apps, {JOURNAL: f"- one ${FRACTION}$ two\n- last\n"}, **theme(look))
    shown(app, ["set"])
    # a press on it puts the cursor among its words, behind them in the right half
    app.main.click(".cm-content .katex", at=(0.9, 0.5))
    shown(app, [])
    app.wait(lambda: rows(app.main)[0] == f"one ${FRACTION}$ two", "its text")
    app.type("+e")
    has(app, [f"one ${FRACTION}+e$ two", "last"])
    end_of(app.main, "last")
    shown(app, ["set"])
    fractions(app, 1)
    app.press("ctrl+z")
    has(app, [f"one ${FRACTION}$ two", "last"])
    # by the arrows: up into the row, and left until the cursor comes to the formula
    end_of(app.main, "last")
    app.press("Up", "End")
    shown(app, ["set"])
    app.press(*["Left"] * 4)  # behind its closing sign
    shown(app, [])
    app.press("Left")
    app.type("x")
    has(app, [f"one ${FRACTION}x$ two", "last"])


def test_lines_of_its_own_are_written_in(apps):
    text = "- before\n- $$\n  " + FRACTION + "\n  $$\n- last\n"
    app = opened(apps, {JOURNAL: text})
    shown(app, ["set large"])
    # in the middle of the row, and what follows is under it
    place = """(() => { const f = document.querySelector('.cm-content .katex-html').getBoundingClientRect(), c = document.querySelector('.cm-content').getBoundingClientRect(),
        next = [...document.querySelectorAll('.cm-content .cm-line')].find(l => l.textContent === 'last').getBoundingClientRect();
        return [Math.abs((f.left + f.right) / 2 - (c.left + c.right) / 2) < 40, document.querySelector('.cm-content .slot.math').getBoundingClientRect().bottom <= next.top + 1] })()"""
    expect(app, lambda: app.main.js(place), [True, True], "in the middle, over the next row")
    # by the arrows, from the row under it
    end_of(app.main, "last")
    app.press("Home", "Up")
    shown(app, [])
    app.wait(lambda: "$$" in rows(app.main), "its lines")
    app.press("Down")
    shown(app, ["set large"])
    # by a press
    app.main.click(".cm-content .katex")
    shown(app, [])
    app.type("+e")
    has(app, ["before", "$$\n" + FRACTION + "+e\n$$", "last"])
    end_of(app.main, "before")
    shown(app, ["set large"])
    app.press("ctrl+z")
    has(app, ["before", "$$\n" + FRACTION + "\n$$", "last"])
    # from above
    end_of(app.main, "before")
    app.press("Down")
    shown(app, [])


def test_an_org_page(apps):
    text = "* sum $" + FRACTION + "$ here\n* \\begin{align}\na &= b \\\\\nc &= d\n\\end{align}\n* #+BEGIN_EXPORT latex\n" + FRACTION + "\n#+END_EXPORT\n"
    app = opened(apps, {JOURNAL: "- see [[maths]]\n", "pages/maths.org": text})
    app.main.click(".mark.PageLink", text="maths")
    shown(app, ["set", "set large", "set large"])
    fractions(app, 2)
    keep(app, "formulas-org")
    assert app.read("pages/maths.org") == text


def test_a_number_that_the_writer_gives_shows(apps):
    app = opened(apps, {JOURNAL: "- $$\\begin{align} x &= 1 \\tag{3} \\end{align}$$\n- end\n"})
    app.wait(lambda: app.main.js("""[...document.querySelectorAll('.katex-html *')].some((t) => !t.children.length && t.innerText.trim() === '3' && t.getBoundingClientRect().width > 0 && getComputedStyle(t).visibility === 'visible')"""), "the number stands there")


def test_a_press_in_the_left_half_goes_before_the_words(apps):
    """also of one that has lines of its own, and in a table"""
    text = "- $$\n  x + y\n  $$\n- | a | b |\n  |---|---|\n  | see $u + v$ | c |\n- end\n"
    app = opened(apps, {JOURNAL: text})
    app.wait(lambda: app.main.js("document.querySelectorAll('.katex').length") == 2, "both are typeset")
    for selector in [".row.typeset", ".row.table .slot"]:
        app.main.click(selector, at=(0.1, 0.5))
        app.type("q")
        app.press("Escape")
        end_of(app.main, "end")
    expect(app, lambda: app.read(JOURNAL), text.replace("x + y", "qx + y").replace("u + v", "qu + v"), "the letters stand before the words, and all else as it was")


def test_a_long_one_breaks_and_what_can_not_break_scrolls(apps):
    long = " + ".join(f"x_{{{n}}}" for n in range(80))
    matrix = r"\begin{matrix}" + " & ".join(f"y_{{{n}}}" for n in range(60)) + r"\end{matrix}"
    app = opened(apps, {JOURNAL: f"- ${long}$\n- ${matrix}$\n- $$\n  {long}\n  $$\n- $$\n  \\begin{{align}}\n  a &= b \\\\\n  c &= d\n  \\end{{align}}\n  $$\n- end\n"})
    shown(app, ["set", "set", "set large", "set large"])
    sizes = """Array.from(document.querySelectorAll('.cm-content .formula'), f => [f.getBoundingClientRect().height > 45,
        f.getBoundingClientRect().right <= document.querySelector('.cm-content').getBoundingClientRect().right + 1,
        f.scrollWidth > f.clientWidth + 3])"""  # more than the pixels by which struts of the library stick out
    expect(app, lambda: app.main.js(sizes), [[True, True, False], [False, True, True], [True, True, False], [True, True, False]], "two broken, one that scrolls")
    app.wait(lambda: all(s > 0 for s in strokes(app, ".cm-content .formula")), "they are on the screen")
    keep(app, "formulas-long")
    # the rows under them stand under them
    tops = app.main.js("Array.from(document.querySelectorAll('.cm-content > .row'), l => [l.getBoundingClientRect().top, l.getBoundingClientRect().bottom])")
    assert all(a[1] <= b[0] + 1 for a, b in zip(tops, tops[1:])), tops
    assert app.main.js("""Array.from(document.querySelectorAll('.cm-content .slot.math'), s =>
        s.getBoundingClientRect().height + 2 >= s.firstElementChild.getBoundingClientRect().height)""") == [True] * 4


def test_nothing_in_one_runs_or_is_fetched(apps):
    text = "- $\\href{javascript:alert(1)}{x}$ $\\url{https://example.org}$\n- $\\includegraphics{https://example.org/a.png}$ $\\htmlData{a=b}{x}$\n- $\\rule{9999em}{9999em}$\n- $\\def\\a{\\a\\a}\\a$\n- end\n"
    app = opened(apps, {JOURNAL: text})
    app.wait(lambda: len(s := app.main.js(SHOWN)) == 6 and "waiting" not in s, "all are typeset or marked")
    assert app.main.js("document.querySelectorAll('.cm-content .formula a, .cm-content .formula img, .cm-content .formula [data-a]').length") == 0
    assert app.main.js("Math.max(...Array.from(document.querySelectorAll('.cm-content .formula'), f => f.getBoundingClientRect().height))") < 2500


def test_the_library_is_read_with_the_first_formula(apps):
    app = opened(apps, {JOURNAL: "- plain $5\n- end\n"})
    assert not app.main.js(LOADED)
    end_of(app.main, "end")
    app.type(" $y$ z")
    app.press("shift+Return")
    app.wait(lambda: app.main.js(LOADED), "the library is there")
    shown(app, ["set"])


@pytest.mark.skipif("IME_ROOT" not in os.environ, reason="not under perf/composition/input-methods.sh")
@pytest.mark.needs("composing")
def test_a_word_composed_in_a_row_with_one(apps):
    from test_composition import LANGS, accept, compose, engine, keyboard

    text = f"- one ${FRACTION}$ two\n- last\n"
    app = keyboard(apps, {JOURNAL: text})
    app.wait(lambda: rows(app.main), "today is shown")
    shown(app, ["set"])
    end_of(app.main, "two")
    compose(app, "ja", app.main)
    shown(app, ["set"])
    fractions(app, 1)
    accept(app, "ja")
    shown(app, ["set"])
    has(app, [f"one ${FRACTION}$ two" + LANGS["ja"]["word"], "last"])
    engine(app, "xkb:us::eng")
    app.type(" on")
    has(app, [f"one ${FRACTION}$ two" + LANGS["ja"]["word"] + " on", "last"])


def test_enter_right_behind_two_dollars_and_on_without_a_pause(apps):
    app = opened(apps, {JOURNAL: "- start\n- end\n"})
    end_of(app.main, "start")
    app.press("Return")
    app.type("$$")
    app.press("Return")
    app.type("x^2")
    has(app, ["start", "$$\nx^2\n$$", "end"])


def test_enter_right_behind_a_fence_and_on_without_a_pause(apps):
    app = opened(apps, {JOURNAL: "- start\n- end\n"})
    end_of(app.main, "start")
    app.press("Return")
    app.type("```")
    app.press("Return")
    app.type("x2")
    has(app, ["start", "```\nx2\n```", "end"])
