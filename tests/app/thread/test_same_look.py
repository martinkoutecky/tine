"""A page as one reads it (chapter 22, part 2): what of its look comes by itself, without a touch."""
import pytest

from tinekit import *

pytestmark = pytest.mark.needs("window")

GARDEN = """icon:: 🌱
tags:: hobby

- # Heading one
\t- ## Heading two
\t\t- text under it
- ```python
  def plant(n):
      return ["tulip"] * n  # all of them
  ```
- $$E = mc^2$$
- {{embed [[Reading]]}}
"""
FILES = {"logseq/config.edn": '{:favorites ["Garden" "Reading"]}\n', "pages/Garden.md": GARDEN, "pages/Reading.md": "- A book\n\t- with a note\n"}
STAR = "(() => { const b = document.querySelector('.column .title .star'); return b && [b.title, b.ariaPressed, getComputedStyle(b).opacity] })()"


def opened(apps, name="Garden"):
    app = boot(apps, apps.graph({JOURNAL: "- today\n", **FILES}))
    app.main.click(f".side.left [data-page='{name}']")
    app.wait(lambda: app.main.js("document.querySelector('.column .title')?.dataset.title") == name, f"{name} is shown")
    app.wait(lambda: app.main.js("document.querySelectorAll('.column .cm-content .row').length") > 1, "and its rows")
    return app


def test_code_and_formula_are_drawn_without_a_touch(apps):
    app = opened(apps)
    w = app.main
    app.wait(lambda: "def" in w.js("Array.from(document.querySelectorAll('.cm-content .coded [class^=tok-]'), t => t.textContent)"), "the code has its colours", limit=5)
    app.wait(lambda: w.js("document.querySelector('.cm-content .slot.math .katex') !== null"), "the formula is typeset", limit=5)


def test_the_star_beside_the_title(apps):
    app = opened(apps)
    w = app.main
    assert w.js(STAR) == ["Remove from favorites", "true", "1"]
    w.click(".column .title .star")
    app.wait(lambda: w.js(STAR)[:2] == ["Add to favorites", "false"], "it is none any more")
    app.wait(lambda: app.read("logseq/config.edn") == '{:favorites ["Reading"]}\n', "nor in the settings")
    w.click(".column .title .star")
    app.wait(lambda: w.js(STAR)[:2] == ["Remove from favorites", "true"], "it is one again")
    w.click(".column .title .more")
    app.wait(lambda: w.js("document.querySelector('[role=menu]')?.ariaLabel") == "Garden", "the menu of the page")
    app.press("Escape")
    assert app.read("pages/Garden.md") == GARDEN


def test_the_lines_of_the_levels_have_their_colours(apps):
    app = opened(apps)
    w = app.main
    line = "(text, n) => { const row = [...document.querySelectorAll('.cm-content .row')].find(r => r.textContent.includes(text)); return getComputedStyle(row).getPropertyValue(n).trim() }"
    # drawn as rows of an outline, which is later than that their text is there
    app.wait(lambda: w.js("(t => ['text under it', 'with a note'].every(one => t.some(said => said.includes(one))))([...document.querySelectorAll('.cm-content .row')].map(r => r.textContent))"), "the levels")
    first, second = (w.js(f"({line})('text under it', '--guide-{n}')") for n in (1, 2))
    assert first and second and first != second
    app.wait(lambda: w.js(f"({line})('with a note', '--wide-1')") == "2px", "that of an embed is wider")
