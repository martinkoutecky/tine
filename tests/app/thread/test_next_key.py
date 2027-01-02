"""One answer to "where does what waits belong" (W6): to the last place in the queue before it, on whatever page that is."""
import os
import random

import pytest

from test_kept_place import FERRY, SEEDS, paste_comes, paste_waits
from test_files import drop, middle_of
from tinekit import *

# in s; with it, and answers at once, the test's own idea of what is right is tried
PAUSE = float(os.environ.get("PAUSE", 0))

pytestmark = pytest.mark.needs("window")
FILES = {JOURNAL: "- alpha\n- [[Ferry]]\n- last\n", FERRY: "- omega\n"}


def begin(apps):
    app = start(apps, FILES)
    app.main.click(".mark.PageLink", text="Ferry", button=2)
    app.wait(lambda: app.main.js("document.querySelectorAll('[role=tab]').length") == 2, "the other tab")
    end_of(app.main, "alpha")
    return app, app.main


def under_all(a):
    """a press under the last row of the page"""
    x, y = a.on_screen(*a.js("""(() => { const all = [...document.querySelectorAll('.cm-content .cm-line')], box = all.at(-1).getBoundingClientRect();
        return [box.left + 60, box.bottom + 40]; })()"""))
    a.app.screen.click(x, y, 1, 1, ()) if hasattr(a.app, "screen") else a.screen.click(x, y, 1, 1, ())


def test_letters_under_all_blocks_when_he_goes_on(apps):
    app, a = begin(apps)
    paste_waits(app, "PAYLOAD")
    a.type("zz")
    under_all(a)
    a.type("under")
    a.click("[role=tab]", text="Ferry")
    app.wait(lambda: "omega" in rows(a), "the other page")
    paste_comes(app)
    has(app, ["alphaPAYLOADzz", "[[Ferry]]", "last", "under"])
    assert outline(app.read(FERRY)) == ["omega"]


def test_a_paste_that_waits_before_a_link_is_followed(apps):
    app, a = begin(apps)
    paste_waits(app, "PAYLOAD")
    a.type("zz")
    a.click(".mark.PageLink", text="Ferry")
    app.wait(lambda: "omega" in rows(a), "the page of the link")
    paste_comes(app)
    has(app, ["alphaPAYLOADzz", "[[Ferry]]", "last"])
    assert outline(app.read(FERRY)) == ["omega"]


@pytest.mark.parametrize("does", ["a click", "a file", "the middle button"])
def test_the_end_of_a_row_is_behind_what_waits_to_come_there(apps, does):
    """he points behind the last letter that is drawn; what he has typed before that comes there too, and is before it"""
    app, a = begin(apps)
    paste_waits(app, "-")
    a.type("ba")
    if does == "a click":
        in_text(a, "alpha", at=(1, 0.5))
        a.type("z")
    elif does == "a file":
        drop(app, *middle_of(app, "alpha"), ("one.zip", b"PK"))
    else:
        app.copy("PRIM", selection="PRIMARY")
        in_text(a, "alpha", at=(1, 0.5), button=2)
    paste_comes(app)
    app.wait(lambda: outline(app.read(JOURNAL))[0].startswith({"a click": "alpha-baz", "a file": "alpha-ba", "the middle button": "alpha-baPRIM"}[does]), f"in the order of the hand: {outline(app.read(JOURNAL))}")
    assert does != "a file" or "one.zip" in outline(app.read(JOURNAL))[0]


def test_two_pastes_in_the_order_of_the_hand(apps):
    app, a = begin(apps)
    paste_waits(app, "ONE")
    a.press("ctrl+shift+v")
    a.type("zz")
    paste_comes(app)
    has(app, ["alphaONEONEzz", "[[Ferry]]", "last"])


@pytest.fixture
def splits(apps):
    """Alpha on the left, Beta on the right, where he has written two words; the core answers after 300 ms"""
    def begin(ms=300):
        app = start(apps, {JOURNAL: "- [[Alpha]] [[Beta]]\n", "pages/Alpha.md": "- alpha\n", "pages/Beta.md": "- beta\n"}, answer_ms=ms)
        w = app.main
        w.click(".mark.PageLink", text="Beta", mods=("ctrl", "shift"))
        w.click(".mark.PageLink", text="Alpha")
        app.wait(lambda: all(word in (w.text(f".split:{side}-of-type") or "") for side, word in (("first", "alpha"), ("last", "beta"))), "both are shown")
        goes(w, "last", "beta")
        w.type(" x1")
        w.type(" x2")
        has(app, ["beta x1 x2"], "pages/Beta.md")
        return app, w
    return begin


def goes(w, side, word):
    w.click(f".split:{side}-of-type .held:not(.away) .cm-line", text=word, at=(1, 0.5))
    w.press("End")


def both(app, alpha, beta):
    there = lambda: [outline(app.read(f"pages/{p}.md")) for p in ("Alpha", "Beta")]
    try:
        app.wait(lambda: there() == [[alpha], [beta]], "both", limit=30)
    except TimeoutError:
        assert there() == [[alpha], [beta]]


def test_undo_twice_a_word_and_a_word_in_the_other_split(splits):
    app, w = splits()
    w.press("ctrl+z", "ctrl+z")
    w.type(" b1")
    goes(w, "first", "alpha")
    w.type(" a1")
    both(app, "alpha a1", "beta b1")


def test_undo_in_the_other_split_leaves_the_keys_where_they_go(splits):
    app, w = splits()
    goes(w, "first", "alpha")
    w.type(" a1")
    has(app, ["alpha a1"], "pages/Alpha.md")
    w.press("ctrl+z", "ctrl+z")
    w.type(" more")
    app.wait(lambda: any("more" in (app.read(f"pages/{p}.md") or "") for p in ("Alpha", "Beta")), "the word stands on one of the pages")


def test_an_escape_behind_another_is_no_answer_to_the_notice(splits):
    """which one ends the wait is told by their order, not by a clock"""
    app, w = splits(900)
    w.press("ctrl+z")
    w.type(" b1")
    w.press("Escape")
    app.wait(lambda: any("Wait no longer" in n for n in notices(w)), "he is told")
    w.settle()  # an Escape answers only what has been painted
    w.press("Escape")
    both(app, "alpha", "beta x1 b1")


def test_an_escape_at_the_notice_ends_the_wait_and_the_words_come_back(splits):
    app, w = splits(900)
    w.press("ctrl+z")
    w.type(" b1")
    app.wait(lambda: any("Wait no longer" in n for n in notices(w)), "he is told")
    w.settle()  # an Escape answers only what has been painted
    w.press("Escape")
    app.wait(lambda: any("b1" in n for n in notices(w)), "they are offered back")
    both(app, "alpha", "beta x1")


def two_pages(apps, **pages):
    """the journal on the left, the other page on the right; he writes on the left"""
    app = start(apps, {JOURNAL: "- one\n- [[Beta]]\n- three\n", "pages/Beta.md": "- beta\n", **pages})
    w = app.main
    end_of(w, "one")
    w.click(".mark.PageLink", text="Beta", mods=("ctrl", "shift"))
    app.wait(lambda: "beta" in (w.text(".split:last-of-type") or ""), "it is beside")
    w.type("x")
    has(app, ["onex", "[[Beta]]", "three"])
    return app, w


def test_a_tab_that_comes_to_the_front_has_the_cursor_that_he_left_there(apps):
    app = start(apps, {JOURNAL: "- [[Alpha]] [[Beta]]\n", "pages/Alpha.md": "- top\n- alpha\n", "pages/Beta.md": "- beta\n"})
    w = app.main
    w.click(".mark.PageLink", text="Alpha")
    app.wait(lambda: "alpha" in rows(w), "the first")
    end_of(w, "alpha")
    w.type("a")
    for n in range(3):
        w.press("ctrl+t")
        w.click(".mark.PageLink", text="Beta")
        app.wait(lambda: any(r.startswith("beta") for r in rows(w)), "the second")
        w.press("ctrl+w")
        w.type(str(n))  # at once
    has(app, ["top", "alphaa012"], "pages/Alpha.md")


@pytest.mark.parametrize("page", ["New", "Old"])
def test_a_link_in_the_split_he_does_not_write_in_opens_where_his_keys_are(apps, page):
    """An empty page has the cursor, and one with text has none: that is said, and nothing is written anywhere."""
    app, w = two_pages(apps, **{"pages/Beta.md": "- beta [[New]] [[Old]]\n", "pages/Old.md": "- old\n"})
    w.click(".split:last-of-type .mark.PageLink", text=page, mods=("ctrl", "shift"))
    w.type("word")
    if page == "New":
        has(app, ["word"], "pages/New.md")
    else:
        app.wait(lambda: any("No block has the cursor" in n for n in notices(w)), "he is told")
        assert app.read("pages/Old.md") == "- old\n"
    assert outline(app.read(JOURNAL)) == ["onex", "[[Beta]]", "three"]
    assert w.js("[...document.querySelectorAll('.split')].findIndex((s) => s.contains(document.activeElement))") == 0


def test_undo_of_a_cut_in_the_other_split_takes_the_keys_to_the_block(apps):
    app, w = two_pages(apps)
    w.click(".split:first-of-type .cm-line", text="three")
    w.press("Escape", "ctrl+x")
    has(app, ["onex", "[[Beta]]"])
    goes(w, "last", "beta")
    w.press("Return", "ctrl+v")
    has(app, ["beta", "three"], "pages/Beta.md")
    w.press("ctrl+z")
    has(app, ["beta"], "pages/Beta.md")
    w.settle()
    is_told = any("out of sight" in n for n in notices(w))
    w.press("ctrl+z", "ctrl+z")
    w.press("Down", "Up", "Return")  # the keys of who has a block selected
    w.type("word")
    app.wait(lambda: "word" in app.read(JOURNAL), "he goes on there")
    assert outline(app.read("pages/Beta.md")) == ["beta"]
    assert not is_told, "by the first Undo nothing had changed on the page it was cut from"


@pytest.mark.parametrize("seed", SEEDS)
def test_random_words_undo_and_clicks_in_two_splits(splits, seed):
    """every word goes where he was by then: where he had clicked, or where Undo and Redo have led him"""
    chance = random.Random(seed)
    app, w = splits(0 if PAUSE else "300,50" if seed % 2 else 300)
    here, count = "Beta", 0
    done, undone = [("Beta", " x1"), ("Beta", " x2")], []
    for _ in range(25):
        if chance.random() < 0.35:
            here = "Alpha" if here == "Beta" else "Beta"
            goes(w, "first" if here == "Alpha" else "last", here.lower())
        what = chance.random()
        if what < 0.45:
            count += 1
            new = " " + word_of_one_step(here[0].lower(), count)
            w.type(new)
            done.append((here, new))
            undone.clear()
        else:
            old, new = (done, undone) if what < 0.78 else (undone, done)
            w.press("ctrl+z" if old is done else "ctrl+shift+z")
            if old:
                new.append(old.pop())
                here = new[-1][0]
        time.sleep(chance.uniform(0.02, 0.06) + PAUSE)
    both(app, *(name.lower() + "".join(words for page, words in done if page == name) for name in ("Alpha", "Beta")))


def test_a_sign_of_two_units_waits_like_any_letter(apps):
    """WebKitGTK brings 𝒳 and each emoji as a composed word that nobody has begun"""
    app, a = begin(apps)
    paste_waits(app, "PAYLOAD")
    a.type("𝒳z")
    in_text(a, "last", at=(1, 0.5))
    a.press("End")
    a.type("👩b")
    paste_comes(app)
    has(app, ["alphaPAYLOAD𝒳z", "[[Ferry]]", "last👩b"])


def test_a_word_with_an_emoji_is_one_step_though_it_has_waited(splits):
    """it goes by when the keys were pressed: behind an Undo that is answered late they all wait, longer than a pause is"""
    app, w = splits(1500)
    w.press("ctrl+z")
    w.type(" b1👩\u200d👩\u200d👧z")
    both(app, "alpha", "beta x1 b1👩\u200d👩\u200d👧z")
    w.press("ctrl+z")
    both(app, "alpha", "beta x1")


def test_a_sign_of_two_units_waits_also_where_no_cursor_is_yet(splits):
    """Undo brings the cursor, 300 ms later"""
    app, w = splits()
    w.press("Escape", "Escape")
    w.settle()
    w.press("ctrl+z")
    w.type("👩b")
    both(app, "alpha", "beta x1👩b")
