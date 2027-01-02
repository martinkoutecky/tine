"""Arrows and dashes in plain signs (chapter 02): drawn as the real ones also where one writes, but for the one that the cursor is at"""
import pytest
from tinekit import *

X = """((text) => { const walk = document.createTreeWalker(document.querySelector('.cm-content'), NodeFilter.SHOW_TEXT);
 while (walk.nextNode()) { const at = walk.currentNode.data.indexOf(text); if (at < 0) continue;
  const r = document.createRange(); r.setStart(walk.currentNode, at); r.setEnd(walk.currentNode, at + text.length); const b = r.getBoundingClientRect(); return [b.left, b.top]; } return null; })"""


def opened(apps, files):
    """`start` would wait for the first row as the file has it, and its signs are drawn"""
    app = boot(apps, apps.graph(files if isinstance(files, dict) else {JOURNAL: files}))
    app.wait(lambda: rows(app.main), "today is shown")
    return app


def stands(w, text):
    return w.js(f"{X}({text!r})")


def shows(app, row, words, what="the signs"):
    expect(app, lambda: rows(app.main)[row], words, what)


def test_only_the_sign_at_the_cursor_is_plain(apps):
    app = opened(apps, "- one -> two -- six\n- beta\n")
    w = app.main
    shows(app, 0, "one → two – six")
    places = [stands(w, word) for word in ("one", "two", "six")]
    in_text(w, "six", at=(1, 0.5))
    w.press("End")
    w.settle()
    shows(app, 0, "one → two – six", "where one writes, as where one reads")
    assert [stands(w, word) for word in ("one", "two", "six")] == places, "nothing has moved"
    seen = []
    for _ in range(17):
        seen.append(rows(w)[0])
        w.press("Left")
        w.settle()
    seen.append(rows(w)[0])
    dash, arrow, none = "one → two -- six", "one -> two – six", "one → two – six"
    assert seen == [none] * 4 + [dash] * 3 + [none] * 4 + [arrow] * 3 + [none] * 4, seen
    back = [(w.press("Right"), w.settle(), rows(w)[0])[2] for _ in range(17)]
    assert back == seen[-2::-1], back
    app.type("x")
    has(app, ["one -> two -- sixx", "beta"])


def test_the_font_draws_no_arrow_of_its_own(apps):
    app = opened(apps, "- one -> two --> six\n")
    w = app.main
    in_text(w, "one", at=(1, 0.5))
    w.press("Right")
    w.settle()
    shows(app, 0, "one -> two ⟶ six")
    wide = w.js("""(() => { const span = document.querySelector('.cm-content .row').appendChild(document.createElement('span'));
     const wide = (text, calt) => { span.textContent = text; span.style.fontFeatureSettings = calt; return span.getBoundingClientRect().width; };
     const all = ['<-', '<->', '=>'].map((text) => [wide(text, 'normal'), wide(text, '"calt" 0'), wide(text, '"calt" 1')]); span.remove(); return all; })()""")
    for plain, without, drawn in wide:
        assert plain == without != drawn, wide


def test_written_and_erased_at_a_sign(apps):
    app = opened(apps, "- one\n- beta\n")
    w = app.main
    end_of(w, "one")
    app.type(" -")
    shows(app, 0, "one -")
    app.type("-")
    shows(app, 0, "one --", "not yet, under his fingers")
    app.type(" ")
    w.settle()
    assert rows(w)[0].startswith("one –"), rows(w)
    app.type("two")
    shows(app, 0, "one – two")
    w.press("Left", "Left", "Left", "Left")
    shows(app, 0, "one -- two", "at it again")
    w.press("BackSpace")
    shows(app, 0, "one - two")
    app.type(">")
    shows(app, 0, "one -> two")
    w.press("Delete", "End")
    shows(app, 0, "one →two")
    has(app, ["one ->two", "beta"])


def test_clicked_and_selected(apps):
    app = opened(apps, "- one -> two -- six\n- beta\n")
    w = app.main
    shows(app, 0, "one → two – six")
    w.click(".cm-content [data-source='->']", at=(0.9, 0.5))
    shows(app, 0, "one -> two – six", "the one that was clicked")
    app.type("x")
    has(app, ["one ->x two -- six", "beta"])
    w.press("ctrl+z")
    has(app, ["one -> two -- six", "beta"])
    w.press("Home")
    shows(app, 0, "one → two – six")
    for _ in range(4):
        w.press("shift+Right")
    shows(app, 0, "one -> two – six", "an end of what is selected is at it")
    for _ in range(4):
        w.press("shift+Right")
    shows(app, 0, "one → two – six", "it is in the midst of it")
    app.type("y")
    has(app, ["ywo -- six", "beta"])


def test_the_longer_arrows(apps):
    app = opened(apps, "- a -> b <- c <-> d => e <=> f\n- a --> b <-- c <--> d\n- -- and ---\n- g\n")
    expect(app, lambda: rows(app.main)[:3], ["a → b ← c ⟷ d ⇒ e ⇔ f", "a ⟶ b ⟵ c ⟺ d", "– and —"], "the signs")
    in_text(app.main, "g")
    app.main.press("Up", "Up", "End")
    shows(app, 1, "a ⟶ b ⟵ c ⟺ d")


@pytest.mark.parametrize("where", ["table", "embed"])
def test_wherever_one_writes(apps, where):
    text = {"table": "- | a -> b | c |\n  |---|---|\n  | d -- e | fgh |\n- beta\n", "embed": "- {{embed [[Else]]}}\n- beta\n"}[where]
    app = opened(apps, {JOURNAL: text, "pages/Else.md": "- see -> there -- fgh\n"} if where == "embed" else text)
    w = app.main
    app.wait(lambda: stands(w, "fgh"), "the words")
    in_text(w, "fgh")
    w.press("End")
    for words in ("a → b", "d – e") if where == "table" else ("see → there – fgh",):
        app.wait(lambda: words in "\n".join(rows(w)), f"{words}, where one writes")


def test_a_sign_that_is_found_is_marked(apps):
    app = opened(apps, "- one -> two\n- | a -> b | c |\n  |---|---|\n  | d | e |\n- last --> here\n")
    w = app.main
    in_text(w, "one")
    app.press("ctrl+f")
    app.wait(lambda: w.js("document.activeElement?.closest('.find-bar') !== null"), "the bar has the keys")
    marked = lambda: w.js("[...document.querySelectorAll('.cm-content .found')].map(e => [e.textContent, e.classList.contains('now')])")
    app.type("->")
    expect(app, marked, [["→", True], ["a → b", False], ["⟶", False]], "the signs, for the letters they stand for; of a table the cell")
    app.press("Return")
    expect(app, marked, [["→", False], ["a → b", True], ["⟶", False]], "one on")
    app.press("Escape")
    expect(app, marked, [], "no mark is left")


def test_a_plain_sign_is_not_torn_where_a_line_ends(apps):
    app = opened(apps, "".join(f"- {'i' * n} " + " ".join(f"word{i} -> m{i}" for i in range(14)) + "\n" for n in range(1, 13)))
    w = app.main
    w.press("ctrl+Home")
    seen = []
    for _ in range(24):
        w.press("End")
        w.settle()
        seen += w.js("[...document.querySelectorAll('.cm-content .mark.Typed')].map(e => new Set([...e.getClientRects()].map(r => Math.round(r.top))).size)")
        w.press("Down")
    assert len(seen) > 1 and set(seen) == {1}, seen
