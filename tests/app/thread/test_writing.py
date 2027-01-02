"""Formatting by key and by the bar at a selection, brackets that close themselves (chapter 02, Typing)."""
import os
import re

import pytest

from test_composition import compose, engine, keyboard, said
from tinekit import *

pytestmark = pytest.mark.needs("window")


def chosen(window):
    return window.js("getSelection().toString().replace(/[\\n\\u200b\\ufeff]/g, '')")


def select(app, text):
    app.main.click(text=text, at=(0.5, 0.5), count=2)
    app.wait(lambda: chosen(app.main).strip() == text, f"{text} is selected")


@pytest.mark.parametrize("keys, wanted", [("ctrl+b", "**{}**"), ("ctrl+i", "*{}*"), ("ctrl+shift+s", "~~{}~~"), ("ctrl+shift+h", "=={}==")], ids=["bold", "italic", "struck", "highlight"])
def test_a_key_puts_it_on_and_takes_it_off(apps, keys, wanted):
    app = start(apps, "- one\n- two\n")
    select(app, "one")
    app.press(keys)
    has(app, [wanted.format("one"), "two"])
    app.wait(lambda: chosen(app.main) == "one", "the word is still selected, without its signs")
    app.press(keys)
    has(app, ["one", "two"])
    app.wait(lambda: chosen(app.main) == "one", "the word is still selected")
    app.press("ctrl+z")
    has(app, [wanted.format("one"), "two"])
    app.press("ctrl+z")
    has(app, ["one", "two"])


@pytest.mark.parametrize("sign", ["/", "+"])
def test_on_an_org_page_its_own_signs_go_round_words(apps, sign):
    today = JOURNAL.replace(".md", ".org")
    app = boot(apps, apps.graph({today: "* one two\n"}))
    app.wait(lambda: rows(app.main), "today is shown")
    end_of(app.main, "one two")
    select(app, "one")
    app.type(sign)
    app.wait(lambda: app.read(today) == f"* {sign}one{sign} two\n", "the signs stand round it")


def test_the_keys_of_logseq_within_a_block(apps):
    app = boot(apps, apps.graph({JOURNAL: "- one two three\n  four five\n- next\n"}))
    app.wait(lambda: rows(app.main), "today is shown")
    end_of(app.main, "four five", ["alt+b", "alt+w"])
    has(app, ["one two three\nfive", "next"])
    app.press("alt+a", "alt+f", "alt+d")
    has(app, ["one three\nfive", "next"])
    app.press("alt+k")
    app.type("!")
    has(app, ["one!\nfive", "next"])
    app.press("alt+u", "alt+e")
    app.type("?")
    has(app, ["\nfive?", "next"])
    app.press("alt+l")
    has(app, ["", "next"])


def test_a_word_that_begins_with_an_accent(apps):
    app = start(apps, "- ódy\n")
    select(app, "ódy")
    app.press("ctrl+b")
    has(app, ["**ódy**"])
    app.wait(lambda: chosen(app.main) == "ódy", "the word is still selected")


def test_without_a_selection_one_writes_on_in_bold_and_out_of_it(apps):
    app = start(apps, "- one\n")
    end_of(app.main, "one")
    app.type(" ")
    app.press("ctrl+b")
    app.type("two")
    app.press("ctrl+b")
    app.type(" three")
    has(app, ["one **two** three"])


def test_the_bar_at_a_selection(apps):
    app = start(apps, "- one\n- two\n")
    select(app, "one")
    app.wait(lambda: app.main.js("!!document.querySelector('.bar')"), "the bar comes")
    above = app.main.js("""(() => { const b = document.querySelector('.bar').getBoundingClientRect(), r = getSelection().getRangeAt(0).getBoundingClientRect();
      return [b.top >= 0 && b.left >= 0 && b.right <= innerWidth && b.bottom <= innerHeight, b.bottom <= r.top || b.top >= r.bottom]; })()""")
    assert above == [True, True], "all of it is seen, and it does not cover the words"
    app.main.click(".bar button[aria-label=Bold]")
    has(app, ["**one**", "two"])
    app.wait(lambda: chosen(app.main) == "one", "the word is still selected")
    app.main.click(".bar button[aria-label=Link]")
    app.type("https://example.org/a")
    has(app, ["**[one](https://example.org/a)**", "two"])
    app.press("Escape")
    app.wait(lambda: not app.main.js("!!document.querySelector('.bar')"), "the bar goes")


def test_brackets(apps):
    app = start(apps, "- one\n- two\n", answer_ms="300,50")
    end_of(app.main, "one")
    app.type(' (a [[b]] "c") d')
    has(app, ['one (a [[b]] "c") d', "two"])
    select(app, "two")
    app.type("[[")
    has(app, ['one (a [[b]] "c") d', "[[two]]"])


@pytest.mark.parametrize("goes_on", [False, True], ids=["pressed", "over_words"])
def test_a_letter_while_the_mouse_is_held_in_another_row_takes_no_sign(apps, goes_on):
    """its signs are hidden until the mouse is let go: none may pass for erased"""
    full = "run `ls  -l` or see [this](https://a.org/b_c) and **bold words** here"
    app = start(apps, f"- first\n- {full}\n")
    w = app.main
    end_of(w, "first")
    w.activate()
    (x, y), (to, _) = (w.locate(".mark.Bold", at=(at, 0.5)) for at in (0.02, 0.98))
    w.screen.move(x, y)
    w.screen.button(True, 1)
    app.wait(lambda: w.js("getSelection().focusNode?.parentElement?.closest('.cm-line')?.innerText ?? ''").startswith("run"), "the cursor is in the row")
    if goes_on:
        for i in range(1, 9):
            w.screen.move(x + (to - x) * i / 8, y)
        app.wait(lambda: chosen(w) == "bold words", "the words are selected")
    assert not any("**" in row for row in rows(w)), "its signs are hidden"
    w.screen.type("xyz")
    app.wait(lambda: any("xyz" in row for row in rows(w)), "the letters")
    w.screen.button(False, 1)
    if goes_on:
        has(app, ["first", full.replace("bold words", "xyz")])
    else:
        app.wait(lambda: "xyz" in (app.read(JOURNAL) or ""), "in the file")
        assert outline(app.read(JOURNAL))[1].replace("xyz", "") == full


def test_words_are_selected_where_one_only_reads(apps):
    """chapter 02: without opening the block; Delete there opens it first, and nothing goes unseen"""
    text = "- one **two** three\n- end\n"
    app = start(apps, "- first\n" + text)
    end_of(app.main, "end")
    app.main.drag({"selector": ".mark.Bold", "at": (0.02, 0.5)}, {"selector": ".mark.Bold", "at": (0.98, 0.5)})
    app.wait(lambda: chosen(app.main) == "two", "the word is selected")
    assert "one two three" in rows(app.main), "its signs are not drawn"
    app.press("ctrl+c")
    app.wait(lambda: "two" in (app.clipboard() or ""), "it is copied")
    assert "one two three" in rows(app.main), "nor then"
    app.press("Delete")
    app.wait(lambda: "one **two** three" in rows(app.main), "the row is open")
    assert chosen(app.main) == "two"
    has(app, ["first", "one **two** three", "end"])
    app.press("Delete")
    has(app, ["first", "one **** three", "end"])


FULL = "run `ls  -l` or see [this](https://a.org/b_c), [[Some page]] and **bold words** here"
# by what one sees: from here, to here, what is selected, and what that is in the file; a drag can't begin on a link
OVER = {
    "code": (("ls", 0.05), ("-l", 0.98), "ls  -l", "ls  -l"),
    "bold": (("bold", 0.02), ("words", 0.98), "bold words", "bold words"),
    "half": (("bold", 0.5), ("here", 0.98), "ld words here", "ld words** here"),
    "beside": (("here", 0.02), ("here", 0.98), "here", "here"),
    "links": (("see", 0.02), ("and", 0.98), "see this, Some page and", "see [this](https://a.org/b_c), [[Some page]] and"),
}


@pytest.fixture(params=OVER)
def over(request):
    """drags over words in a row whose signs are hidden; `file`: what is to be in the file with others in their place"""
    begin, end, seen, words = OVER[request.param]

    def drag(app):
        end_of(app.main, "first")
        app.main.drag(*({"selector": ".cm-line", "text": word, "at": (at, 0.5)} for word, at in (begin, end)))
        app.wait(lambda: chosen(app.main) == seen, f"{seen} is selected, not {chosen(app.main)}")
        assert not any("**" in row for row in rows(app.main)), f"its signs are hidden: {rows(app.main)}"

    def file(new):
        return f"- first\n- {FULL.replace(words, new)}\n"

    drag.seen, drag.words, drag.file = seen, words, file
    return drag


def is_file(app, wanted):
    expect(app, lambda: app.read(JOURNAL), wanted, "the bytes of the file")


@pytest.mark.parametrize("way", ["type", "Delete", "BackSpace", "paste", "cut", "without a key"])
def test_what_is_done_to_words_one_only_read_takes_no_sign_of_the_row(apps, over, way):
    app = start(apps, over.file(over.words))
    if way == "paste":
        app.copy("xyz")
    over(app)
    if way == "type":
        app.type("xyz")
    elif way == "paste":
        app.press("ctrl+v")
    elif way == "cut":
        app.press("ctrl+x")
        app.wait(lambda: app.clipboard() == over.words, "it is on the clipboard")
    elif way == "without a key":
        app.main.js("document.execCommand('insertText', false, 'xyz')")
    else:
        app.press(way)
        app.wait(lambda: any("**bold words**" in row for row in rows(app.main)), "the row is open")
        assert chosen(app.main) == over.words, "nothing is gone, and what goes next is seen"
        app.press(way)
    is_file(app, over.file("" if way in ("Delete", "BackSpace", "cut") else "xyz"))
    app.press("ctrl+z")
    is_file(app, over.file(over.words))


# what one drags over, from here to here and back again, and the row with "xyz" in its place: a sign stays or goes with its other one
WHOLE = [
    ("**bold words** here", ("bold", "words"), "**xyz** here"),
    ("***bold words***", ("bold", "words"), "***xyz***"),
    ("TODO see **bold words** here", ("bold", "words"), "TODO see **xyz** here"),
    ("## **bold words** here", ("bold", "words"), "## **xyz** here"),
    ("word " * 18 + "**bold words** here", ("bold", "words"), "word " * 18 + "**xyz** here"),
    ("word " * 20 + "**bold words** here", ("bold", "words"), "word " * 20 + "**xyz** here"),
    ("see **bold words** here", ("see", "words"), "xyz here"),
    ("**bold words** here", ("bold", "here"), "xyz"),
    ("see [this](https://a.org) here", ("see", "this"), "xyz here"),
    ("see [[Some page]] here", ("see", "page"), "xyz here"),
]


@pytest.mark.parametrize("back", [False, True], ids=["forwards", "backwards"])
def test_signs_go_or_stay_in_pairs(apps, back):
    def own(what, i):  # every row has words of its own, that end in a broad letter
        return re.sub("(bold|words|see|here|this|page)", rf"\1{'abcdehnoux'[i]}", what)

    app = start(apps, "- first\n" + "".join(f"- {own(row, i)}\n" for i, (row, *_) in enumerate(WHOLE)))
    w = app.main
    wrong = []
    for i, (row, ends, wanted) in enumerate(WHOLE):
        ends, wanted = [own(word, i) for word in ends], own(wanted, i)
        if back and "[" in row:
            continue  # a drag can't begin on a link
        end_of(w, "first")
        drag = [{"selector": ".cm-line", "text": word, "at": (at, 0.5)} for word, at in zip(ends, (0.02, 0.98))]
        w.drag(*(reversed(drag) if back else drag))
        app.wait(lambda: chosen(w), f"words are selected in {row[-40:]}")
        before = app.read(JOURNAL)
        app.type("xyz")
        app.wait(lambda: "xyz" in app.read(JOURNAL), "in the file")
        if (now := app.read(JOURNAL).split("\n")[i + 1]) != f"- {wanted}":
            wrong.append((row[-40:], now[-40:]))
        app.press("ctrl+z")
        is_file(app, before)
    assert not wrong


@pytest.mark.skipif("IME_ROOT" not in os.environ, reason="not under perf/composition/input-methods.sh")
@pytest.mark.parametrize("way", ["composed", "said"])
def test_what_an_input_method_writes_over_words_one_only_read(apps, over, way):
    app = keyboard(apps, {JOURNAL: over.file(over.words)})
    engine(app, "words")
    over(app)
    if way == "composed":
        compose(app, "en", app.main)
        app.press("space")
    else:
        said(app)
    is_file(app, over.file("garden " if way == "composed" else "said"))


@pytest.mark.skipif("IME_ROOT" not in os.environ, reason="not under perf/composition/input-methods.sh")
def test_a_word_without_a_key_while_the_mouse_is_held(apps):
    app = keyboard(apps, {JOURNAL: f"- first\n- {FULL}\n"})
    engine(app, "words")
    w = app.main
    end_of(w, "first")
    (x, y), (to, _) = (w.locate(".mark.Bold", at=(at, 0.5)) for at in (0.02, 0.98))
    w.screen.move(x, y)
    w.screen.button(True, 1)
    try:
        for i in range(1, 9):
            w.screen.move(x + (to - x) * i / 8, y)
        app.wait(lambda: chosen(w) == "bold words", "the words are selected")
        said(app)
        app.wait(lambda: any("said" in row for row in rows(w)), "the word")
    finally:
        w.screen.button(False, 1)
    is_file(app, f"- first\n- {FULL.replace('bold words', 'said')}\n")


def test_code_and_an_address_are_copied_by_one_click(apps):
    app = start(apps, "- first\n- run `ls  -l` or see [this](https://a.org/b_c)\n")
    end_of(app.main, "first")
    app.main.settle()  # a key takes the button away
    for selector, text in [(".mark.Code", "ls  -l"), (".mark.Address", "https://a.org/b_c")]:
        app.main.js(f"document.querySelector('{selector}').dispatchEvent(new MouseEvent('mouseover', {{ bubbles: true, clientX: document.querySelector('{selector}').getBoundingClientRect().left + 2, clientY: document.querySelector('{selector}').getBoundingClientRect().top + 5 }}))")
        app.wait(lambda: app.main.js("document.querySelector('.copies:not([hidden])')?.ariaLabel") == "Copy", "the button")
        over = app.main.js(f"(() => {{ const [b, r, c] = ['.copies', '.row:has({selector})', '{selector}'].map(s => document.querySelector(s).getBoundingClientRect()); return [b.top >= r.top && b.bottom <= r.bottom, b.left >= c.right]; }})()")
        assert over == [True, True], "behind it, over no letter of another line"
        app.screen.move(*app.main.locate(".copies"))
        app.screen.button(True)
        time.sleep(0.1)  # as a hand does: the page has had the press before the release comes
        app.screen.button(False)
        app.wait(lambda: app.clipboard() == text, f"{text} is on the clipboard")
    app.type("!")
    app.wait(lambda: outline(app.read(JOURNAL))[0] == "first!", "the cursor has stayed")
