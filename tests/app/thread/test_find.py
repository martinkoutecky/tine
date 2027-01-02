"""Find on the page, and replace (chapter 07): it counts all that is open, opens folds only to show a match, and puts other
words only where they can be seen to stand in the page it began on. S075, S166."""
import os, pathlib, time

import pytest

from tinekit import *

pytestmark = pytest.mark.needs("window")

BAR = ".find-bar"
ID = "6a1f3c2e-1111-4222-8333-444455558888"
OTHER = "6a1f3c2e-1111-4222-8333-444455559999"
# what is marked as found, as it is seen: its letters, and whether its ground differs from that of the row
MARKED = """[...document.querySelectorAll('.cm-content .found')].map(e => [e.innerText, e.classList.contains('now'),
  getComputedStyle(e).backgroundColor !== getComputedStyle(e.closest('.cm-line')).backgroundColor])"""


def marked(w):
    return [(text, now) for text, now, seen in w.js(MARKED) if seen]


def says(w):
    return w.text(f"{BAR} output")


def find(app, words, count):
    app.press("ctrl+f")
    app.wait(lambda: app.main.js(f"document.activeElement?.closest('{BAR}') !== null"), "the bar has the keys")
    app.press("ctrl+a")
    app.type(words)
    expect(app, lambda: says(app.main), count, f"how often {words} is found")


def closed(app):
    app.press("Escape")
    app.wait(lambda: not app.main.js(f"!!document.querySelector('{BAR}')"), "the bar is gone")


def test_it_counts_steps_and_marks(apps):
    app = start(apps, "- a pier\n- **Pier** and a pier\n- none\n")
    w = app.main
    in_text(w, "a pier")
    width = "document.querySelector('.split').offsetWidth"
    before = w.js(width)
    find(app, "pier", "1 of 3")
    assert w.js(width) == before, "the page stays as wide as it was"
    expect(app, lambda: marked(w), [("pier", True), ("Pier", False), ("pier", False)], "the marks")
    if folder := os.environ.get("PICTURES"):
        app.picture(pathlib.Path(folder, "find.png"))
    app.press("Return", "Return")
    expect(app, lambda: says(w), "3 of 3", "two on")
    app.press("Return")
    expect(app, lambda: says(w), "1 of 3", "round to the first")
    app.press("shift+Return")
    expect(app, lambda: marked(w)[-1:], [("pier", True)], "and back to the last")
    find(app, "nowhere", "Not found")
    closed(app)
    assert marked(w) == []
    still(app)
    assert app.read(JOURNAL) == "- a pier\n- **Pier** and a pier\n- none\n", "looking writes nothing"


def test_it_begins_with_what_is_selected(apps):
    app = start(apps, "- a pier\n- the old pier here\n- pier\n")
    w = app.main
    w.click(".cm-content", text="old pier", at=(0.75, 0.5), count=2)
    app.press("ctrl+f")
    expect(app, lambda: says(w), "2 of 3", "the words are taken, and one stands where they are")
    assert w.value(f"{BAR} input") == "pier"


def test_a_fold_opens_for_its_match_only(apps):
    text = "- top\n- one\n  collapsed:: true\n\t- a boat\n- two\n  collapsed:: true\n\t- a boat too\n- end\n"
    app = start(apps, text)
    w = app.main
    in_text(w, "top")
    find(app, "boat", "1 of 2")
    expect(app, lambda: own_rows(w), ["top", "one", "a boat", "two", "end"], "the first fold is open")
    app.press("Return")
    expect(app, lambda: "a boat too" in own_rows(w), True, "the second too")
    closed(app)
    expect(app, lambda: own_rows(w), ["top", "one", "two", "a boat too", "end"], "only the one where the user stopped")
    still(app)
    assert app.read(JOURNAL) == text


def test_what_is_far_off_the_screen(apps):
    app = start(apps, "".join(f"- line {n}\n" for n in range(900)) + "- a lighthouse\n")
    w = app.main
    in_text(w, "line 1")
    find(app, "lighthouse", "1 of 1")
    app.wait(lambda: marked(w) == [("lighthouse", True)], "it is brought")
    box = w.js("(() => { const r = document.querySelector('.found.now').getBoundingClientRect(); return [r.top, r.bottom, innerHeight] })()")
    assert 0 < box[0] < box[1] < box[2], box


def test_replace_all_leaves_what_is_not_the_pages(apps):  # S075
    pages = {
        JOURNAL: f"- gray wall\n  id:: {ID}\n- {{{{embed (({ID}))}}}}\n- {{{{embed (({OTHER}))}}}}\n- [gray](http://gray.example)\n- Gray\n",
        "pages/other.md": f"- a gray sea\n  id:: {OTHER}\n",
    }
    app = boot(apps, apps.graph(pages))
    w = app.main
    app.wait(lambda: "a gray sea" in rows(w), "the embeds are shown")
    in_text(w, "gray wall")
    before = app.read(JOURNAL)
    app.press("ctrl+h")
    app.wait(lambda: w.js(f"document.querySelectorAll('{BAR} input[type=text]').length") == 2, "both fields")
    app.press("ctrl+a")
    app.type("gray")
    app.wait(lambda: "of" in (says(w) or ""), "they are counted")
    app.press("Tab")
    expect(app, lambda: w.js("document.activeElement.placeholder"), "Replace with", "Tab goes to the replacement")
    app.type("grey")
    w.click(f"{BAR} .line + .line button:last-child")
    after = before.replace("- gray wall", "- grey wall").replace("[gray]", "[grey]")
    expect(app, lambda: app.read(JOURNAL), after, "once in each block, and not in the address", SLOWLY)
    still(app)
    assert app.read("pages/other.md") == pages["pages/other.md"]
    closed(app)
    app.press("ctrl+z")
    expect(app, lambda: app.read(JOURNAL), before, "one Undo takes all back", SLOWLY)


def test_what_cannot_be_placed_is_left_and_told(apps):
    app = start(apps, "- a rose\n- red **ro**se\n")
    w = app.main
    in_text(w, "a rose")
    app.press("ctrl+h")
    app.wait(lambda: w.js(f"document.querySelectorAll('{BAR} input[type=text]').length") == 2, "both fields")
    app.type("rose")
    expect(app, lambda: (says(w) or "")[-4:], "of 2", "both are found")
    w.click(f"{BAR} input[type=text]:nth-of-type(2)")
    app.type("lily")
    w.click(f"{BAR} .line + .line button:last-child")
    has(app, ["a lily", "red **ro**se"])
    app.wait(lambda: any("1 match was left" in n for n in notices(w)), "one is told")


def test_replace_one_and_go_on(apps):
    app = start(apps, "- red red\n- red\n")
    w = app.main
    in_text(w, "red red", at=(0, 0.5))
    w.press("Home", "ctrl+h")
    app.wait(lambda: w.js(f"document.querySelectorAll('{BAR} input[type=text]').length") == 2, "both fields")
    app.type("red")
    expect(app, lambda: says(w), "1 of 3", "counted")
    w.click(f"{BAR} input[type=text]:nth-of-type(2)")
    app.type("redder")
    app.press("Return")
    has(app, ["redder red", "red"])
    app.press("Return")
    has(app, ["redder redder", "red"])  # not the new word once more


def test_replacing_goes_on_behind_the_new_words(apps):
    app = start(apps, "- aaaa aa\n")
    w = app.main
    in_text(w, "aaaa aa", at=(0, 0.5))
    w.press("Home", "ctrl+h")
    app.type("aa")
    expect(app, lambda: says(w), "1 of 3", "counted")
    w.click(f"{BAR} input[type=text]:nth-of-type(2)")
    app.type("aaa")
    app.press("Return", "Return")
    has(app, ["aaaaa aaa"])


def test_the_bar_hides_no_match(apps):
    app = start(apps, {JOURNAL: "- x\n", "pages/Long.md": "- " + "word " * 60 + "\n- last\n"})
    w = app.main
    app.press("ctrl+k")
    app.type("Long")
    app.wait(lambda: "Long" in (w.text("[role=option][aria-selected=true]") or ""), "found")
    app.press("Return")
    app.wait(lambda: "last" in rows(w), "the page")
    find(app, "word", "1 of 60")
    apart = f"""(() => {{ const a = document.querySelector('.found.now').getBoundingClientRect(), b = document.querySelector('{BAR}').getBoundingClientRect();
      return a.right <= b.left || a.bottom <= b.top || a.top >= b.bottom || a.left >= b.right }})()"""
    for _ in range(14):
        app.press("Return")
        app.wait(lambda: w.js(apart), "it can be seen")


def test_a_fold_stays_open_where_one_has_replaced(apps):
    app = start(apps, "- one\n  collapsed:: true\n\t- a boat\n- end\n")
    w = app.main
    in_text(w, "end")
    app.press("ctrl+h")
    app.type("boat")
    expect(app, lambda: says(w), "1 of 1", "found")
    w.click(f"{BAR} input[type=text]:nth-of-type(2)")
    app.type("ship")
    app.press("Return")
    app.wait(lambda: "a ship" in own_rows(w), "replaced")
    closed(app)
    w.settle()
    assert own_rows(w) == ["one", "a ship", "end"]


def test_a_word_that_begins_with_an_accent(apps):
    app = start(apps, "- úpěl ďábelské ódy\n- 神 x\n")
    w = app.main
    in_text(w, "神 x")
    for words in ["ody", "ďáb", "神"]:
        find(app, words, "1 of 1")
        time.sleep(0.6)  # it looks again after a rest
    closed(app)
    app.type("!")
    app.wait(lambda: "!" in app.read(JOURNAL), "it is saved")


def test_it_puts_back_where_one_was_writing(apps):  # S166
    app = start(apps, "- first\n- budget for May\n- a pier\n")
    w = app.main
    end_of(w, "budget for May")
    find(app, "pier", "1 of 1")
    write(app.graph, JOURNAL, "- first\n- May: no budget\n- a pier\n")
    app.wait(lambda: "May: no budget" in rows(w), "the other program's words")
    closed(app)
    app.type("XY")
    app.wait(lambda: "XY" in (app.read(JOURNAL) or ""), "the letters are saved", SLOWLY)
    lines = outline(app.read(JOURNAL))
    assert lines[0] == "first" and lines[2] == "a pier", lines
    assert lines[1].replace("XY", "") == "May: no budget", lines


def test_undo_tells_of_no_page_on_which_nothing_changed(apps):
    app = start(apps, {JOURNAL: "- of today\n", "pages/Trees.md": "- an oak\n- old oak\n", "pages/Marked.md": "<<<<<<< ours\n- oak\n=======\n- ash\n>>>>>>> theirs\n"})
    w = app.main
    in_text(w, "of today")
    w.press("ctrl+k")
    app.type("Trees")
    app.wait(lambda: "Trees" in (w.text("[role=option][aria-selected=true]") or ""), "found")
    app.press("Return")
    app.wait(lambda: rows(w) == ["an oak", "old oak"], "the page")
    app.press("ctrl+h")
    app.wait(lambda: w.js(f"document.querySelectorAll('{BAR} input[type=text]').length") == 2, "both fields")
    app.type("oak")
    expect(app, lambda: (says(w) or "")[-4:], "of 2", "both are found")
    w.click(f"{BAR} input[type=text]:nth-of-type(2)")
    app.type("elm")
    w.click(f"{BAR} .line + .line button:last-child")
    app.wait(lambda: app.read("pages/Trees.md") == "- an elm\n- old elm\n", "both are replaced", SLOWLY)
    closed(app)
    app.press("ctrl+z")
    app.wait(lambda: app.read("pages/Trees.md") == "- an oak\n- old oak\n", "both are back", SLOWLY)
    app.settle()
    assert not [n for n in notices(w) if "out of sight" in n]
    w.press("ctrl+k")
    app.type("Marked")
    app.wait(lambda: "Marked" in (w.text("[role=option][aria-selected=true]") or ""), "found")
    app.press("Return")
    app.wait(lambda: w.js("document.querySelector('.column .title')?.dataset.title") == "Marked", "a page that can only be read")
    app.press("ctrl+h")
    app.wait(lambda: w.js(f"document.querySelectorAll('{BAR} input[type=text]').length") == 2, "both fields")
    app.press("ctrl+a")
    app.type("oak")
    expect(app, lambda: says(w), "1 of 1", "it is found there, too")
    w.click(f"{BAR} .line + .line button")
    app.wait(lambda: any("can only be read" in n for n in notices(w)), "why nothing is replaced")


def test_empty_replacement_names_the_removal(apps):
    app = start(apps, "- red roses and red tulips\n")
    app.press("ctrl+h")
    app.type("red ")
    w = app.main
    expect(app, lambda: says(w), "1 of 2", "both counted")
    button = f"{BAR} .line + .line button:last-child"
    assert w.text(button) == "Remove all 2 on this page"
    w.click(button)
    has(app, ["roses and tulips"])
    closed(app)
    app.press("ctrl+z")
    has(app, ["red roses and red tulips"])


def test_single_replace_does_not_edit_an_embedded_page(apps):
    """07: 'Only matches you can see in the text of that page's own blocks change'."""
    pages = {
        JOURNAL: f"- top\n- {{{{embed (({OTHER}))}}}}\n",
        "pages/other.md": f"- a gray sea\n  id:: {OTHER}\n",
    }
    app = boot(apps, apps.graph(pages))
    w = app.main
    app.wait(lambda: "a gray sea" in rows(w), "the embed is shown")
    in_text(w, "top")
    app.press("ctrl+h")
    app.wait(lambda: w.js(f"document.querySelectorAll('{BAR} input[type=text]').length") == 2, "both fields")
    app.press("ctrl+a")
    app.type("gray")
    expect(app, lambda: says(w), "1 of 1", "only the embedded match is found")
    w.press("Tab")
    app.type("grey")
    w.click(f"{BAR} .line + .line button")
    still(app)
    assert app.read("pages/other.md") == pages["pages/other.md"], (
        f"single Replace modified the embedded page's file:\n{app.read('pages/other.md')}"
    )
    app.wait(lambda: any("another page" in n for n in notices(w)), "he is told why")
