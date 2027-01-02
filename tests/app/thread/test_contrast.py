"""What one is to read stands out from its ground, 4.5 to 1, in each theme, light and dark, with each accent. Weaker is only what the
look of the original has so (spec/22): each such thing is named here, and nothing of ours is to be added. In the other themes that,
too, has 3 to 1, and the chips of open tasks all of it. The chip of a finished one is at half strength everywhere: it says nothing that the
line through the words doesn't."""
import datetime
import json

import pytest

from tinekit import *

pytestmark = pytest.mark.needs("window")

AS_THE_ORIGINAL = {
    ".mark.State, .mark.Priority, .date-chip.Deadline": "chips of a task, in the colour of their state",
    ".finished": "what is done",
    "[class^=tok-], .mark.Language": "colours of code, and its language",
    ".box-name": "the name of a box, in its colour",
    ".number, .chip, .count, .answer .query-name *": "numbers beside a list",
    ".new-heading, .open-all, .side.right > header > strong": "quiet signs of the sides",
    ".under-page .way button, .hit > .note, .picker .part, .picker .part *": "where a found thing stands",
    "kbd, .picker footer > span": "keys",
    ".setting p": "what a setting says under its name",
}
PAGE = """- to begin with
- an ordinary line with **bold**, `code`, [[Oak]], #leaf and [an address](https://x.invalid)
\t- under it
- TODO [#A] one
  DEADLINE: <{day}>
- DOING [#B] two
- DONE three
- LATER four
- WAITING [#C] five
- CANCELED six
- > words of another
- ```python
  def f(n): return "text"  # all of them
  ```
- owner:: Anna
  cost:: 120
- #+BEGIN_NOTE
  a note
  #+END_NOTE
- #+BEGIN_WARNING
  a warning
  #+END_WARNING
- background-color:: yellow
  on yellow [[Oak]], [[Page0]] and #leaf
- background-color:: gray
  on gray [[Oak]], [[Page0]] and #leaf
- background-color:: #ffe0e0
  always light [[Oak]], [[Page0]] and #leaf
- behind words: ==[[Oak]] and #leaf== <mark style="background-color: var(--ls-highlight-color-blue, #bfdefc)">[[Oak]], [[Page0]] #leaf</mark>
- {{query (todo TODO)}}
- | a | b |
  |---|---|
  | 1 | 2 |
"""
# as it is painted: every ground under it, and how clear it is
WEAK = """((allowed, least) => {
  const paint = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
  const known = new Map();
  const colour = (css) => { if (!known.has(css)) { paint.clearRect(0, 0, 1, 1); paint.fillStyle = css; paint.fillRect(0, 0, 1, 1); const [r, g, b, a] = paint.getImageData(0, 0, 1, 1).data; known.set(css, [r, g, b, a / 255]); } return known.get(css); };
  const over = ([r, g, b, a], under) => [r, g, b].map((v, i) => v * a + under[i] * (1 - a));
  const light = (c) => { const [r, g, b] = c.map((v) => (v /= 255) <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
  const words = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  const [weak, seen] = [[], []];
  for (let n; (n = words.nextNode()); ) {
    const e = n.parentElement, range = document.createRange();
    range.selectNodeContents(n);
    const box = range.getBoundingClientRect(), style = getComputedStyle(e);
    if (!n.data.trim() || !box.width || style.visibility === 'hidden' || style.clipPath !== 'none' || box.top < 0 || box.bottom > innerHeight) continue;
    const top = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2);
    if (!top || !(e.contains(top) || top.contains(e))) continue;
    const chain = [];
    for (let a = e; a; a = a.parentElement) chain.push(...(a.matches('.row.ground') ? [getComputedStyle(a, '::after')] : []), getComputedStyle(a)); // a block's own ground is a box behind its letters
    const clear = chain.reduce((all, s) => all * s.opacity, 1);
    if (!clear || e.closest('.over')) continue; // seen only where one points; the chip of a finished task
    const ground = chain.reverse().reduce((under, s) => over(colour(s.backgroundColor), under), [255, 255, 255]);
    const [r, g, b, a] = colour(style.color);
    const [dark, bright] = [light(over([r, g, b, a * clear], ground)), light(ground)].sort((x, y) => x - y);
    seen.push(n.data.trim());
    if ((bright + 0.05) / (dark + 0.05) < (allowed.some((one) => e.closest(one)) ? least : 4.5)) weak.push([e.className || e.tagName, n.data.trim().slice(0, 40), ((bright + 0.05) / (dark + 0.05)).toFixed(2)]);
  }
  return { weak, seen };
})(%s, %s)"""
ACCENTS = [None, 255, 195, 145, 95, 60, 25, 355, 300]


@pytest.mark.parametrize("theme", ["Tine", "Nord", "Solarized", "Gruvbox", "Soft"])
def test_what_is_to_be_read_stands_out(apps, theme):
    day = datetime.date.today()
    page = PAGE.replace("{day}", f"{day} {day:%a}")
    app = start(apps, {JOURNAL: page, "pages/Oak.md": "- a tree\n\t- of [[Oak]]\n", "pages/Linked.md": "- with\n\t- a link to [[Oak]]\n"})
    w = app.main
    w.js("document.head.append(Object.assign(document.createElement('style'), { textContent: '*, ::before, ::after { transition: none !important }' }))")

    def found():
        return w.js(WEAK % (json.dumps(list(AS_THE_ORIGINAL)[0 if theme == "Tine" else 1:]), 0 if theme == "Tine" else 3))

    def reads(what, *there):
        expect(app, lambda: [one for one in there if not any(one in s for s in found()["seen"])], [], f"{what} is there")
        app.settle()
        weak = {}
        for look in ("Light", "Dark"):
            for accent in ACCENTS:
                w.js(f"wears({json.dumps({'look': look, 'colours': theme, 'accent': accent})})")
                weak |= {(look, accent): found()["weak"]} if found()["weak"] else {}
        assert weak == {}, what

    w.wheel(-4, ".split .column")
    reads("the end of today", "on gray")
    w.wheel(-30, ".split .column")
    reads("its begin", "ordinary line", "python")
    w.press("ctrl+k")
    reads("the search, empty", "All words must be there")
    w.type("oak")
    reads("what it finds", "Oak")
    w.press("Return")
    reads("a page with references", "a tree", "a link to")
    w.press("F1")
    reads("the help", "Commands")
    w.press("Escape", "ctrl+comma")
    for category in ("Appearance", "Themes", "Files", "Keyboard shortcuts", "About"):
        w.click(".settings aside button", text=category)
        reads(f"settings, {category}")
