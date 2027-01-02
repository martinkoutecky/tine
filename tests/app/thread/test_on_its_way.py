"""What keys wait for may never come: then he is told, and what he has typed goes where it was meant for, or back to him (W6)."""
import time

from test_kept_place import no_longer
from tinekit import *

SLOW, QUICK = "pages/Slow.md", "pages/Quick.md"


def begin(apps, tmp_path):
    """the page Slow does not come until `comes` is called"""
    gate = tmp_path / "gate"
    app = start(apps, "- to [[Slow]] now\n- to [[Quick]] now\n", held=f'"Slow":{gate}')
    return app, lambda: gate.write_text("")


def told(window, words="Slow is still on its way"):
    return any(words in n for n in notices(window))


def test_letters_for_a_page_wait_for_it_as_long_as_it_takes(apps, tmp_path):
    app, comes = begin(apps, tmp_path)
    app.click(".cm-content", text="Slow")
    app.type("kept")
    app.wait(lambda: told(app.main), "he is told")
    app.type(" on")
    time.sleep(3)
    assert outline(app.read(JOURNAL)) == ["to [[Slow]] now", "to [[Quick]] now"]
    comes()
    has(app, ["kept on"], SLOW)
    app.wait(lambda: not told(app.main), "the notice goes")
    app.type("!")
    has(app, ["kept on!"], SLOW)


def test_who_waits_no_longer_has_the_letters_back(apps, tmp_path):
    app, comes = begin(apps, tmp_path)
    app.click(".cm-content", text="Slow")
    app.type("mine")
    app.wait(lambda: told(app.main), "he is told")
    app.main.settle()  # an Escape answers only what has been painted
    app.press("Escape")
    app.wait(lambda: "mine" in " ".join(notices(app.main)) and not told(app.main), "they are offered back")
    comes()
    app.wait(lambda: app.main.js("!!document.querySelector('.title[data-title=Slow]')"), "the page comes all the same")
    still(app)
    assert not app.read(SLOW)


def test_letters_find_their_page_when_he_has_gone_on_to_another(apps, tmp_path):
    app, comes = begin(apps, tmp_path)
    app.click(".cm-content", text="Slow")
    app.type("for slow")
    app.press("Return")
    app.type("too")
    app.click(".cm-content", text="Quick")
    app.type("for quick")
    has(app, ["for quick"], QUICK)
    assert not app.read(SLOW)
    comes()
    has(app, ["for slow", "too"], SLOW)
    app.type("!")
    has(app, ["for quick!"], QUICK)
    has(app, ["for slow", "too"], SLOW)


def test_a_click_comes_after_the_keys_that_wait(apps):
    app = start(apps, "- one\n- two\n", answer_ms=300)
    end_of(app.main, "one")
    app.type("ab")
    has(app, ["oneab", "two"])
    app.press("ctrl+z")
    app.type("c")
    in_text(app.main, "two", at=(1, 0.5))
    app.type("d")
    has(app, ["onec", "twod"])


def test_what_is_pressed_on_the_text_comes_after_the_keys_that_wait(apps):
    """a task state: the next Undo takes back that one, not the letters before it"""
    app = start(apps, "- one\n- TODO call\n- last\n", answer_ms=1500)
    w = app.main
    end_of(w, "one")
    app.type("ab")
    app.wait(lambda: rows(w)[0] == "oneab", "it is written")
    time.sleep(2.5)
    app.press("ctrl+z")
    app.type("q")
    w.click(".mark.State", text="TODO")
    app.wait(lambda: rows(w)[1] != "TODO call", "the state is another")
    time.sleep(2.5)
    app.press("ctrl+z")
    app.wait(lambda: rows(w)[:3] == ["oneq", "TODO call", "last"], "only that is taken back")


def test_an_undo_that_comes_late_leaves_him_where_he_writes(apps):
    app = start(apps, "- one\n- two\n", answer_ms=2500)
    w = app.main
    end_of(w, "one")
    app.type("ab")
    has(app, ["oneab", "two"])
    time.sleep(3)
    app.press("ctrl+z")
    app.type("x")
    app.wait(lambda: any("Wait no longer" in n for n in notices(w)), "he is told")
    no_longer(app)
    end_of(w, "two")
    app.type("c")
    app.wait(lambda: rows(w)[:2] == ["one", "twoc"], "Undo comes")
    app.type("d")
    has(app, ["one", "twocd"])


def test_letters_behind_enter_in_the_search_box(apps):
    app = start(apps, "- one\n- [[Quick]]\n")
    end_of(app.main, "one")
    app.press("ctrl+k")
    app.wait(lambda: app.main.js("!!document.querySelector('.picker input')"), "the box")
    app.type("Quick")
    app.press("Return")
    app.type("there")
    has(app, ["there"], QUICK)
    assert outline(app.read(JOURNAL)) == ["one", "[[Quick]]"]


def test_a_paste_finds_its_page_when_he_has_gone_on_to_another(apps, tmp_path):
    app, comes = begin(apps, tmp_path)
    app.copy("- pasted\n- outline")
    app.click(".cm-content", text="Slow")
    app.type("a ")
    app.press("ctrl+v")
    app.click(".cm-content", text="Quick")
    app.type("for quick")
    has(app, ["for quick"], QUICK)
    comes()
    app.wait(lambda: "outline" in (app.read(SLOW) or ""), "it is pasted there")
    app.type("!")
    has(app, ["for quick!"], QUICK)
    assert "pasted" in app.read(SLOW) and app.read(SLOW).startswith("- a ")
