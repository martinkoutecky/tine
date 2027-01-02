"""What a text looks like away from the cursor: quotes, boxes, lists, code, tables; and what can be pressed in it (chapter 03)."""
import os, pathlib, time

import pytest

from tinekit import *

pytestmark = pytest.mark.needs("window")

TEXT = """- a quote
  > said **once**
  > and again
- a box
  #+BEGIN_WARNING
  don't do it
  #+END_WARNING
- > [!tip] Another way
  > to write a box
- a list
  * one
  * [ ] open
    and more of it
    * deep
  * [x] done
  1. first
- code
  ```rust
  let a = 1;
  ```
- above
  ---
  below, \\Delta x and a note[^1]
  [^1]: at the **foot**
- | plan | cost |
  |---|--:|
  | [[walls]] `a b` | 12 |
  | **roof** | |
- after
"""
TABLE = """(() => { const t = document.querySelector('.cm-content .row.table table');
  return t && Array.from(t.rows, r => Array.from(r.cells, c => c.innerText)) })()"""
CELLS = [["plan", "cost"], ["walls a b", "12"], ["roof", ""]]


def opened(apps, text=TEXT, **more):
    app = boot(apps, apps.graph({JOURNAL: text, **more}))
    # today opens with the cursor at its end (Q45) and goes there: only then does nothing move under a press
    at_end = """(() => { const c = document.querySelector('.cm-editor.cm-focused .cm-content'), s = getSelection();
      return !!c && c.lastElementChild.contains(s.anchorNode) })()"""
    app.wait(lambda: rows(app.main) and app.main.js(at_end), "today is shown, the cursor at its end")

    def stays_at_top():  # what comes in behind the first picture brings the cursor into view once more
        app.main.js("document.querySelector('.cm-scroller').scrollTop = 0")
        time.sleep(0.5)
        return app.main.js("document.querySelector('.cm-scroller').scrollTop") == 0

    app.wait(stays_at_top, "today is seen from its top")
    return app


def test_what_is_seen(apps):
    app = opened(apps)
    seen = rows(app.main)
    assert "said once" in seen and "WARNING" in seen and "Another way" in seen, seen
    assert "•one" in seen and "☐open" in seen and "☑done" in seen, seen
    assert "below, Δ x and a note1" in seen, seen
    expect(app, lambda: app.main.js(TABLE), CELLS, "the table")
    assert not [r for r in seen if "#+" in r or "```" in r or r.startswith(">")], seen
    still(app)  # looking changes no file
    if folder := os.environ.get("PICTURES"):
        app.picture(pathlib.Path(folder, "looks.png"))
    assert (pathlib.Path(app.graph) / JOURNAL).read_text() == TEXT


# what stands in each line of each cell, as it is broken on the screen
BROKEN = """(() => Array.from(document.querySelectorAll('.cm-content .row.table :is(td, th)'), cell => {
  const words = document.createTreeWalker(cell, NodeFilter.SHOW_TEXT), cut = [];
  for (let node; node = words.nextNode();) for (const { 0: word, index } of node.data.matchAll(/\\S+/g)) {
    const r = document.createRange(); r.setStart(node, index); r.setEnd(node, index + word.length);
    if (new Set(Array.from(r.getClientRects(), b => Math.round(b.top))).size > 1) cut.push(word); }
  return cut }).flat())()"""
MOVES = "(() => { const s = document.querySelector('.cm-content .row.table .sideways'); return s.scrollWidth - s.clientWidth })()"


def test_a_table_keeps_its_words_whole_and_scrolls_where_it_has_no_room(apps):
    """such as that of Logseq's own guide to queries; `[:br]` is a new line there"""
    long = "a description that goes on for so long that it wants all the room there is, and then some more of it"
    app = opened(apps, f"- before\n- | Name | Description | Default | Optional | Responsibility |\n  |---|---|---|---|---|\n  | **Local storage** | {long} | false | everywhere | nobody |\n  | one[:br]two | {long} | true | never | |\n- after\n")
    w = app.main
    app.wait(lambda: w.js(TABLE), "the table")
    assert w.js(BROKEN) == [] and w.js(MOVES) <= 0, "in a window of the usual width all of it is seen"
    expect(app, lambda: w.js("document.querySelector('.row.table tr:nth-child(3) td').innerText"), "one\ntwo", "two lines of a cell")
    if folder := os.environ.get("PICTURES"):
        app.picture(pathlib.Path(folder, "table.png"))
    app.screen.place(w.xid, 0, 0, 420, 800)
    app.wait(lambda: w.js("innerWidth") < 500, "the narrow window")
    app.settle()
    assert w.js(BROKEN) == [], "no word is cut"
    assert w.js(MOVES) > 0, "the rest is reached sideways"
    if folder := os.environ.get("PICTURES"):
        app.picture(pathlib.Path(folder, "table-narrow.png"))
    assert w.js("document.querySelector('.cm-scroller').scrollWidth <= document.querySelector('.cm-scroller').clientWidth"), "the page itself stays"


def test_a_box_of_a_list_is_ticked(apps):
    app = opened(apps)
    app.main.click(".check")
    expect(app, lambda: (pathlib.Path(app.graph) / JOURNAL).read_text(), TEXT.replace("[ ] open", "[x] open"), "the file")


def test_a_table_is_written_in_as_text(apps):
    app = opened(apps, "- before\n- | a | b |\n  |---|---|\n  | 1 | 2 |\n- after\n")
    expect(app, lambda: app.main.js(TABLE), [["a", "b"], ["1", "2"]], "the table")
    app.main.click(".row.table td + td", at=(0.9, 0.5))
    app.type("3")
    app.press("Down")  # out of it
    expect(app, lambda: app.main.js(TABLE), [["a", "b"], ["1", "23"]], "the table")
    has(app, ["before", "| a | b |\n|---|---|\n| 1 | 23 |", "after"])
    app.press("Up")  # and in again from below, at its end
    app.type("4")
    has(app, ["before", "| a | b |\n|---|---|\n| 1 | 23 |4", "after"])


def test_colours_keys_and_hidden_words(apps):
    text = """- a <kbd>Ctrl</kbd> and <u>under</u>, <mark style="background-color: var(--ls-highlight-color-red, #f00)">red</mark> \\*
- [:span {:style "color: red"} "in brackets"]
- <b>x</i> <script>alert(1)</script>
- the answer is {{cloze forty two}}
- on red
  background-color:: red
- size by depth
  heading:: true
\t- one deeper
\t  heading:: true
"""
    app = opened(apps, text)
    seen = rows(app.main)
    assert seen[:4] == ["a Ctrl and under, red *", "in brackets", "<b>x</i> <script>alert(1)</script>", "the answer is forty two"], seen
    looks = lambda what, of: app.main.js(f"getComputedStyle(document.querySelector({what!r})).{of}")
    assert looks(".mark.Cloze", "color") == "rgba(0, 0, 0, 0)"
    app.main.click(".mark.Cloze")
    expect(app, lambda: looks(".mark.Cloze", "color") != "rgba(0, 0, 0, 0)", True, "the hidden words are seen")
    sizes = app.main.js("Array.from(document.querySelectorAll('.mark.Heading'), m => parseFloat(getComputedStyle(m).fontSize))")
    assert len(sizes) == 2 and sizes[0] > sizes[1], sizes
    assert looks(".row.ground", "backgroundImage") not in ("", "none")
    still(app)
    if folder := os.environ.get("PICTURES"):
        app.picture(pathlib.Path(folder, "colours.png"))
    assert (pathlib.Path(app.graph) / JOURNAL).read_text() == text


def test_a_macro_of_ones_own(apps):
    settings = """{:file/name-format :triple-lowbar :macros {"poem" "Roses are **$1**, [[$2]] $3" "me" "{{me}}"}}"""
    app = opened(apps, "- see {{poem red, blue}} and {{me}} and {{other}}\n- after\n", **{"logseq/config.edn": settings})
    expect(app, lambda: rows(app.main)[0], "see Roses are red, blue $3 and {{me}} and {{other}}", "the row")
    assert app.main.js("document.querySelector('.instead .mark.PageLink').innerText") == "blue"
    write(app.graph, "logseq/config.edn", settings.replace("Roses", "Tulips"))
    expect(app, lambda: rows(app.main)[0], "see Tulips are red, blue $3 and {{me}} and {{other}}", "the row with the other macro")


def test_a_macro_of_several_lines(apps):
    settings = """{:file/name-format :triple-lowbar :macros {"day" "## $1\\n- *one*\\n- two\\n\\t- three\\nend"}}"""
    app = opened(apps, "- {{day So}}\n- after\n", **{"logseq/config.edn": settings})
    lines = "[...document.querySelectorAll('.becomes .line')]"
    expect(app, lambda: app.main.js(f"{lines}.map((l) => l.innerText)"), ["So", "\u2022one", "\u2022two", "\u2022three", "end"], "the lines")
    left = app.main.js(f"{lines}.map((l) => {{ const r = document.createRange(); r.selectNodeContents(l); return Math.round(r.getBoundingClientRect().left) }})")
    box = app.main.js("Math.round(document.querySelector('.becomes').getBoundingClientRect().left)")
    assert left[0] == box and left[1] == left[2] >= box and left[3] > left[1], (box, left)
    assert app.main.js("getComputedStyle(document.querySelector('.becomes .mark.Heading')).fontWeight") == "600"


def test_a_thousand_accents_on_one_letter(apps):
    """such a text hung the window for good, and one synced note is enough"""
    text = "- first\n- a" + "\u0301" * 5000 + "\n- last\n"
    app = start(apps, text)
    end_of(app.main, "first", ["x"])
    has(app, outline(text.replace("first", "firstx")))


@pytest.mark.parametrize("text", ["> said", "| a | b |\n  |---|---|\n  | cell | d |"])
def test_what_can_be_no_heading_says_so(apps, text):
    app = boot(apps, apps.graph({JOURNAL: f"- plain\n- {text}\n"}))
    before = app.read(JOURNAL)
    w = app.main
    in_text(w, "said" if "said" in text else "cell")
    w.press("ctrl+shift+p")
    w.type("heading 2")
    w.press("Return")
    app.wait(lambda: "can't be a heading" in str(notices(w)), "it says why")
    assert app.read(JOURNAL) == before
    app.wait(lambda: "can't be a heading" not in str(notices(w)), "nothing was changed: it goes away by itself", 8)
    end_of(w, "plain")
    w.press("ctrl+shift+p")
    w.type("heading 2")
    w.press("Return")
    app.wait(lambda: app.read(JOURNAL).startswith("- ## plain\n"), "words become one")


def test_a_block_that_is_selected_keeps_its_own_ground(apps):
    """so one sees at once what colour several selected ones get"""
    app = opened(apps, "- background-color:: red\n  one\n- two\n- three\n")
    w = app.main
    ground = lambda text: w.js(f"(() => {{ const row = [...document.querySelectorAll('.row')].find((r) => r.innerText.trim() === '{text}'); return [row.matches('.selected'), getComputedStyle(row, '::after').backgroundColor] }})()")
    _, colour = ground("one")
    end_of(w, "one")
    w.press("Escape", "shift+Down")
    expect(app, lambda: [ground("one"), ground("two")[0]], [[True, colour], True], "both are selected, and the first is red")


def test_a_date_in_a_narrow_split_is_broken_between_its_words(apps):
    app = opened(apps, "- a\n")
    w = app.main
    w.press("ctrl+backslash")
    expect(app, lambda: w.js("document.querySelectorAll('.split .title').length"), 2, "two splits")
    w.press("ctrl+backslash")
    high = lambda: w.js("""[...document.querySelectorAll('.split .title')].map((t) => { const words = t.querySelector('.words'), line = parseFloat(getComputedStyle(words).lineHeight);
      return Math.round(words.offsetHeight / line) })""")
    expect(app, high, [1, 2, 2], "its lines")


def test_a_box_of_code_has_no_gap(apps):
    """its last line is that which ends it, also if nothing of it is seen"""
    app = opened(apps, "- before\n- ```python\n  one\n  two\n  ```\n- after\n")
    w = app.main
    app.wait(lambda: w.js("!!document.querySelector('.row.code.ends')"), "the box")
    lines = w.js("[...document.querySelectorAll('.row.code')].map((r) => [r.matches('.coded'), r.matches('.end'), r.offsetHeight])")
    assert [line[:2] for line in lines] == [[False, False], [True, False], [True, False], [False, True]] and lines[1] == lines[2], lines  # only under the last there is room


def test_what_is_drawn_from_an_attribute_follows_it(apps):
    """also after a new style sheet, as comes whenever it is known how a link looks: WebKit forgets then what `attr()` reads"""
    app = start(apps, "- one\n")
    old = app.main.js("""(() => {
        const rules = (list) => [...list].flatMap((rule) => [rule.cssText, ...rules(rule.cssRules ?? [])]);
        const names = new Set([...document.styleSheets].flatMap((sheet) => rules(sheet.cssRules)).flatMap((rule) => [...rule.matchAll(/attr\\(([\\w-]+)/g)].map((found) => found[1])));
        const put = (text) => { const sheet = new CSSStyleSheet(); sheet.replaceSync(text); document.adoptedStyleSheets.push(sheet); };
        return [names.size, [...names].filter((name) => {
            const e = document.body.appendChild(document.createElement("span"));
            e.className = `reads-${name}`;
            e.setAttribute(name, "before");
            put(`.reads-${name}::before { content: attr(${name}); }`);
            const says = () => getComputedStyle(e, "::before").content;
            says();
            put(".nobody { color: red; }");
            says();
            e.setAttribute(name, "after");
            const is = says();
            e.remove();
            return is !== '"after"';
        })];
    })()""")
    assert old[0] >= 8 and old[1] == [], "these stay as they were: each needs a `:host()` of its own in its style sheet"
