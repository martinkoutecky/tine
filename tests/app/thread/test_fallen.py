"""The core of a window (`near`) falls, by a fault of ours: the window is loaded again by itself, and no letter is lost (16, W16).
`TINE_TEST_FALLS` (NEEDS.md) makes it fall, where the page says. In a composition: test_composition.py."""
import signal

import pytest

from tinekit import *

pytestmark = pytest.mark.needs("window")
AGAIN = "was loaded again"


def falls(window, where):
    window.js(f"void (sessionStorage.falls = {where!r})")


def has_fallen(window):
    return window.js("sessionStorage.falls === '' && !!document.querySelector('.cm-content')")


def says_so(app, window, whole=True):
    app.wait(lambda: any(AGAIN in n for n in notices(window)), "it says so", 20)
    said = [n for n in notices(window) if AGAIN in n]
    assert len(said) == 1 and ("Nothing that you typed is missing" in said[0]) == whole, said


def begins(apps, text, **env):
    app = start(apps, text, TINE_TEST_FALLS=1, **env)
    return app, app.main


@pytest.mark.parametrize("delay", ["0", "300"])
@pytest.mark.parametrize("where", ["typed:q", "typed:a", "slots", "hear"])
def test_in_the_middle_of_typing(apps, where, delay):
    """letters before it, the one it falls over, and all that come while there is no page"""
    app, w = begins(apps, "- first\n- second\n- third\n", answer_ms=delay)
    end_of(w, "second")
    app.type(" be")
    falls(w, where)
    app.type("aqcdefghijklmnop rstuvwxyz and more")
    has(app, ["first", "second beaqcdefghijklmnop rstuvwxyz and more", "third"], limit=20)
    app.wait(lambda: has_fallen(w), "it has fallen")
    says_so(app, w)
    app.type("!")  # the cursor is where it was
    has(app, ["first", "second beaqcdefghijklmnop rstuvwxyz and more!", "third"])
    assert "tine: the core of a window has fallen at " in app.log() and "second" not in app.log()


def test_keys_that_are_no_letters(apps):
    """it falls over Enter: the row is made once, and what follows goes into it"""
    app, w = begins(apps, "- first\n- last\n")
    end_of(w, "first")
    falls(w, "wish")
    app.press("Return")
    app.type("new")
    app.press("Return", "Tab")
    app.type("under it")
    app.press("BackSpace")
    has(app, ["first", "new", "  under i", "last"], limit=20)
    says_so(app, w)


def test_a_click_goes_elsewhere(apps):
    """the letters behind it go where he clicked, not where he was"""
    app, w = begins(apps, "- first\n- second\n- third\n")
    end_of(w, "first")
    app.type(" a")
    w.settle()
    falls(w, "go")
    in_text(w, "third")
    app.press("End")
    app.type(" b")
    has(app, ["first a", "second", "third b"], limit=20)
    says_so(app, w)


def test_a_selection_is_written_over(apps):
    """what it falls over takes the place of words"""
    app, w = begins(apps, "- one two three\n")
    end_of(w, "three", keys=["shift+ctrl+Left"])
    falls(w, "typed:Q")
    app.type("Quite")
    has(app, ["one two Quite"], limit=20)
    says_so(app, w)


def test_in_a_second_window(apps):
    """the other one goes on"""
    app, a = begins(apps, "- first\n- second\n")
    b = second_window(app)
    end_of(a, "first"), end_of(b, "second")
    falls(b, "typed:q")
    b.type("opqrst")
    says_so(app, b)
    a.type("abcd"), b.type("uv"), a.type("efgh")
    has(app, ["firstabcdefgh", "secondopqrstuv"], limit=20)
    assert not any(AGAIN in n for n in notices(a))


def test_twice_with_something_done_between(apps):
    app, w = begins(apps, "- first\n")
    end_of(w, "first")
    windows = len(app.screen.windows())
    falls(w, "typed:q typed:z")
    app.type(" aqbczde")
    has(app, ["first aqbczde"], limit=20)
    app.wait(lambda: has_fallen(w), "both times")
    assert len(app.screen.windows()) == windows


def test_twice_over_the_same(apps):
    """he is asked, sees what is not saved, and it is given back to him and not done a third time"""
    app, w = begins(apps, "- first\n")
    end_of(w, "first")
    windows = len(app.screen.windows())
    falls(w, "typed:q typed:q")
    app.type("q")
    app.wait(lambda: len(app.screen.windows()) > windows, "he is asked", 20)
    app.screen.press("shift+Tab")
    app.screen.press("Return")
    app.wait(lambda: len(app.screen.windows()) == windows, "again")
    app.wait(lambda: has_fallen(w) and any(AGAIN in n for n in notices(w)), "it is back", 20)
    assert any("q" == n.strip() or n.strip().endswith(": q") for n in notices(w)) or "q" in " ".join(notices(w)), notices(w)
    end_of(w, "first")
    app.type(" on")
    has(app, ["first on"])


def test_closed_when_it_falls(apps):
    """what it still had to do is done first"""
    app, w = begins(apps, "- first\n")
    end_of(w, "first")
    falls(w, "typed:q")
    app.type(" abqcd")
    w.close()
    assert app.exit(60) == 0
    assert app.read(JOURNAL) == "- first abqcd\n"


def test_a_step_that_fails_stops_no_other(apps):
    """what the shell does first when it has fallen goes wrong too: the window comes back all the same, with every letter"""
    app, w = begins(apps, "- first\n- second\n")
    end_of(w, "first")
    w.js("void (window.structuredClone = () => { throw new Error('a test') })")
    falls(w, "typed:q")
    app.type(" one q two")
    has(app, ["first one q two", "second"], limit=20)
    says_so(app, w)


def test_nothing_can_be_left_for_the_next_page(apps):
    """then it isn't loaded again by itself: he is asked, and given what isn't saved"""
    app, w = begins(apps, "- first\n- second\n")
    end_of(w, "first")
    app.type(" one")
    has(app, ["first one", "second"])
    falls(w, "typed:q")
    w.js("void (Storage.prototype.setItem = () => { throw new Error('a test') })")
    windows = len(app.screen.windows())
    app.type("q two")
    app.wait(lambda: len(app.screen.windows()) > windows, "he is asked", 20)
    app.wait(lambda: any("q two" in n for n in notices(w)), "he is given the words", 20)
    app.screen.press("shift+Tab")
    app.screen.press("Return")
    app.wait(lambda: has_fallen(w) and "first one" in rows(w), "it is back", 20)
    end_of(w, "first one")
    app.type(" on")
    has(app, ["first one on", "second"])
    assert app.close(20) == 0


def test_the_page_dies_while_one_types(apps):
    """its process is killed from outside: nobody hands anything over, but the keys wait for the next page, and the cursor is where it was"""
    from test_windows import web_processes

    app = start(apps, "- first\n- second\n- third\n")
    w = app.main
    end_of(w, "second")
    typed = "".join(chr(97 + n % 26) for n in range(60))
    before, heard = web_processes(app), None  # so many were typed when the app knew of it
    for n, letter in enumerate(typed):
        if heard is None and "the process of a page has ended" in app.log():
            heard = n
        if n == 25:
            for p in before:
                os.kill(p, signal.SIGKILL)
        app.type(letter)
        time.sleep(0.03)
    app.wait(lambda: web_processes(app) and not set(before) & set(web_processes(app)), "another process", 20)
    w.page.again()
    app.wait(lambda: app.read(JOURNAL).count(typed[-3:]) and "third" in app.read(JOURNAL), "the last letters", 20)
    still(app)
    first, second, third = outline(app.read(JOURNAL))
    assert (first, third) == ("first", "third")
    came = second.removeprefix("second")
    # only letters that had gone to the page that died can be missing
    assert heard and any(came == typed[:n] + typed[m:] for m in range(heard + 1) for n in range(m + 1)), (heard, second)


def test_files_on_their_way(apps, tmp_path):
    """one is being copied and a second waits for it: both come, and the letters behind them"""
    from test_files import comes, slow

    app, w = begins(apps, "- first\n")
    end_of(w, "first")
    app.press("space")
    slow(app, tmp_path / "one.pdf")
    w.settle()
    slow(app, tmp_path / "two.pdf")
    w.settle()
    falls(w, "typed:q")
    app.type(" aqb")
    says_so(app, w)
    app.wait(lambda: "aqb" in rows(w)[0], "the letters")
    comes(tmp_path / "one.pdf"), comes(tmp_path / "two.pdf")
    app.wait(lambda: all(f"{n}.pdf" in app.read(JOURNAL) for n in ("one", "two")) and "aqb" in app.read(JOURNAL), "all of it", 20)
    assert len(list((app.graph / "assets").iterdir())) == 2
