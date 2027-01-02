"""Two windows (part 1 of the task; S065, S066, S118, S120)."""
import signal

import pytest

from tinekit import *

CASES = [(d, t) for d in ["300", "300,50", "50,300"] for t in ["letter by letter", "word by word"]]
if not FULL:
    CASES = [CASES[1], CASES[2], CASES[4]]  # each delay once, both ways of taking turns
LATE = ["0", "300"] if FULL else ["300"]
pytestmark = pytest.mark.needs("window")


def pair(apps, text, **env):
    app = start(apps, text, **env)
    return app, app.main, second_window(app)


@pytest.mark.needs("shared windows")
@pytest.mark.parametrize("delay, turns", CASES)
def test_two_windows_type_at_one_spot(apps, delay, turns):
    app, a, b = pair(apps, "- x.\n- end\n", answer_ms=delay)
    end_of(a, "x."), end_of(b, "x.")
    one, two = "abcdefgh", "STUVWXYZ"
    if turns == "letter by letter":
        for p, q in zip(one, two):
            a.type(p), b.type(q)
    else:
        a.type(one), b.type(two), a.type("ij"), b.type("KL")
        one, two = one + "ij", two + "KL"
    app.wait(lambda: rows(a) == rows(b) and len(rows(a)[0]) == len("x." + one + two), "both end alike, no letter lost", 15)
    line = rows(a)[0]
    assert line in ("x." + one + two, "x." + two + one), line  # nobody's word torn
    has(app, [line, "end"])


@pytest.mark.needs("shared windows")
def test_s065_two_windows_two_places(apps):
    app, a, b = pair(apps, "- abcdef ghijkl\n")
    end_of(a, "abcdef", keys=["Left"] * 7)
    end_of(b, "ghijkl")
    said = notices(a)
    for _ in range(3):
        a.type("1"), b.type("2")
    has(app, ["abcdef111 ghijkl222"])
    shows(app, a, ["abcdef111 ghijkl222"]), shows(app, b, ["abcdef111 ghijkl222"])
    assert notices(a) == said


@pytest.mark.needs("shared windows")
@pytest.mark.parametrize("delay", LATE)
def test_s066_deleted_in_the_other_window(apps, delay):
    app, a, b = pair(apps, "- ferry times\n- bus\n", answer_ms=delay)
    end_of(a, "ferry times")
    a.type(" today")
    has(app, ["ferry times today", "bus"])
    app.wait(lambda: rows(b)[0] == "ferry times today", "the other window has it")
    in_text(b, "ferry")
    b.press("Escape", "Delete")
    has(app, ["bus"])
    a.type("z")
    still(app)
    assert all("z" not in r for r in outline(app.read(JOURNAL)) if not r.startswith("ferry")), app.read(JOURNAL)
    for _ in range(3):
        if any(r.startswith("ferry times today") for r in outline(app.read(JOURNAL))):
            break
        b.press("ctrl+z")
        still(app)
    assert any(r.startswith("ferry times today") for r in outline(app.read(JOURNAL))), app.read(JOURNAL)


@pytest.mark.needs("shared windows")
def test_s108_two_windows_one_history(apps):
    """Undo takes back what the other window did last, here says where, and leaves the cursor (C14)."""
    app, a, b = pair(apps, {JOURNAL: "- see [[Garden]]\n- meadow\n", "pages/Garden.md": "- bed\n"})
    end_of(a, "meadow")
    a.type("c")
    b.click(text="Garden")
    shows(app, b, ["bed"])
    end_of(b, "bed")
    b.type("s")
    app.wait(lambda: "beds" in app.read("pages/Garden.md"), "saved")
    said = notices(a)
    a.press("ctrl+z")
    shows(app, b, ["bed"])
    app.wait(lambda: any("Garden" in n for n in notices(a) if n not in said), "it says where")
    a.type("d")
    has(app, ["see [[Garden]]", "meadowcd"])


@pytest.mark.parametrize("delay", LATE)
def test_s118_enter_then_type_on_a_huge_page(apps, delay):
    big = "- first\n- second\n" + "".join(f"- line {n}\n" for n in range(19998))
    app = start(apps, big, answer_ms=delay)
    end_of(app.main, "second")
    app.press("Return")
    app.type("next item")
    app.wait(lambda: outline(app.read(JOURNAL))[1:4] == ["second", "next item", "line 0"], "every character in the new block", 20)


@pytest.mark.needs("links")
@pytest.mark.parametrize("delay", LATE)
def test_s120_click_a_link_and_type_at_once(apps, delay):
    app = start(apps, {JOURNAL: "- mmm\n- go [[Trip]]\n", "pages/Trip.md": "- packed\n"}, answer_ms=delay)
    end_of(app.main, "mmm")
    app.click(text="Trip")
    app.type("abc")
    app.wait(lambda: rows(app.main)[:1] == ["packed"] or "abc" in "".join(rows(app.main)), "the page arrives")
    still(app)
    assert outline(app.read(JOURNAL)) == ["mmm", "go [[Trip]]"], "nothing went into the block that was left"


def test_the_app_opens_at_today(apps):
    """a short today above six full days, which are read in whatever order: today stands at the top"""
    day = time.time()
    files = {time.strftime("journals/%Y_%m_%d.md", time.localtime(day - n * 86400)): "".join(f"- day {n} row {i} {'words ' * 30}\n" for i in range(12)) for n in range(1, 7)}
    app = start(apps, files | {JOURNAL: "- of today\n"})
    app.wait(lambda: "of today" in rows(app.main), "today is there")
    time.sleep(1)
    assert app.main.js("document.querySelector('.cm-scroller').scrollTop") == 0


def test_tab_and_shift_tab(apps):
    app = start(apps, "- above\n- operand\n\t- child\n")
    end_of(app.main, "operand")
    app.press("Tab")
    has(app, ["above", "  operand", "    child"])
    app.press("shift+Tab")
    has(app, ["above", "operand", "  child"])
    app.press("ctrl+z")
    has(app, ["above", "  operand", "    child"])


def web_processes(app):
    told = subprocess.run(["ps", "-eo", "pid,ppid,comm"], capture_output=True, text=True).stdout.splitlines()[1:]
    parents = {int(p): (int(up), name) for p, up, name in (line.split(None, 2) for line in told)}
    def is_ours(p):
        while p in parents and p != app.proc.pid:
            p = parents[p][0]
        return p == app.proc.pid
    return [p for p, (_, name) in parents.items() if name.startswith("WebKitWebProces") and is_ours(p)]


def test_a_window_whose_page_has_died_closes(apps):
    """nobody is there to say the last words (N13)"""
    app = start(apps, "- first\n")
    for p in web_processes(app):
        os.kill(p, signal.SIGKILL)
    app.main.close()
    assert app.exit(20) == 0


def test_a_window_whose_page_has_died_comes_back(apps):
    """the process of a page can die under it, in the driver of the graphics or without memory: nobody has to do anything"""
    app = start(apps, "- first\n")
    end_of(app.main, "first")
    app.type(" and more")
    app.wait(lambda: "first and more" in app.read(JOURNAL), "saved")

    def dies():
        before = web_processes(app)
        for p in before:
            os.kill(p, signal.SIGKILL)
        return before

    before = dies()
    app.wait(lambda: web_processes(app) and not set(before) & set(web_processes(app)), "another process", 20)
    app.main.page.again()
    app.wait(lambda: rows(app.main)[:1] == ["first and more"], "the page again")
    app.wait(lambda: any("was loaded again" in n for n in notices(app.main)), "it says so")
    end_of(app.main, "first and more")
    app.type(" still")
    app.wait(lambda: "first and more still" in app.read(JOURNAL), "one writes on")
    windows = len(app.screen.windows())
    before = dies()  # he has written there since: it comes again by itself
    app.wait(lambda: web_processes(app) and not set(before) & set(web_processes(app)), "another process", 20)
    app.main.page.again()
    app.wait(lambda: rows(app.main)[:1] == ["first and more still"], "the page once more")
    dies()  # and now before he has touched it: he is asked, or it might go on for ever
    app.wait(lambda: len(app.screen.windows()) > windows, "it is asked", 20)
    question = app.windows()[-1]
    app.wait(lambda: app.screen.active() == question.xid and question.js("document.activeElement?.localName") == "button", "one sees the question and can answer", 20)
    app.screen.press("shift+Tab")
    app.screen.press("Return")
    app.wait(lambda: len(app.screen.windows()) == windows and web_processes(app), "again")
    app.main.page.again()
    app.wait(lambda: rows(app.main)[:1] == ["first and more still"], "and there it is")
    assert app.close() == 0


def test_closed_right_behind_the_last_letter(apps):
    """keys that the system has and the page has not yet count too (N13); the page is slow, as on a busy computer"""
    app = start(apps, "- first\n" + "".join(f"- row {i} with a [[link]]\n" for i in range(3000)))
    end_of(app.main, "first")
    app.main.js("setInterval(() => { const t = performance.now(); while (performance.now() - t < 60); }, 65)")
    app.type(" abcdefghijklmnopqrstuvwxyz")
    app.main.close()
    assert app.exit(60) == 0  # however slow the page is
    assert app.read(JOURNAL).startswith("- first abcdefghijklmnopqrstuvwxyz\n"), app.read(JOURNAL)[:60]


@pytest.mark.parametrize("delay", LATE)
def test_s105_undo_word_by_word(apps, delay):
    """typed as fast as keys can be sent, with an answer that comes late; then a paste, which is one step"""
    app = start(apps, "- shopping\n", answer_ms=delay)
    end_of(app.main, "shopping")
    app.press("Return")
    app.type("eggs, milk and flour")
    app.main.paste(" from the big shop")
    app.type("s now")
    steps = ["eggs,", "eggs, milk", "eggs, milk and", "eggs, milk and flour", "eggs, milk and flour from the big shop",
             "eggs, milk and flour from the big shops", "eggs, milk and flour from the big shops now"]
    shows(app, app.main, ["shopping", steps[-1]])
    for step in reversed(steps[:-1]):
        app.press("ctrl+z")
        shows(app, app.main, ["shopping", step])
    app.press("ctrl+z")
    shows(app, app.main, ["shopping"])
    for step in steps:
        app.press("ctrl+shift+z")
        shows(app, app.main, ["shopping", step])
    app.press("shift+Home", "ctrl+x")
    shows(app, app.main, ["shopping"])
    app.press("ctrl+z")
    shows(app, app.main, ["shopping", steps[-1]])
    has(app, ["shopping", steps[-1]])


@pytest.mark.needs("shared windows")
@pytest.mark.parametrize("delay", LATE)
def test_each_line_a_block(apps, delay):
    """a list without dashes in one block; typing goes on at the same letter, and undo gives the one block back"""
    before = "- shop\n\t- milk\n\t  shelf:: 3\n\t  id:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001\n\t  eggs\n\t  flour\n\t\t- fat\n- end\n"
    app, a, b = pair(apps, before, answer_ms=delay)
    one = rows(a)
    end_of(a, "eggs")
    a.press("ctrl+alt+Return")
    a.type("!")
    apart = ["shop", "  milk\nshelf:: 3", "    fat", "  eggs!", "  flour", "end"]
    has(app, apart)
    assert "id:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001\n\t\t- fat\n\t- eggs!" in app.read(JOURNAL), app.read(JOURNAL)
    app.wait(lambda: rows(a) == rows(b) == ["shop", "milk", "shelf: 3", "fat", "eggs!", "flour", "end"], "both windows show it")
    a.press("ctrl+z")  # the letter
    shows(app, a, ["shop", "milk", "shelf: 3", "fat", "eggs", "flour", "end"])
    a.press("ctrl+z")
    # the cursor is in this block again, and where one writes a property has its own signs
    shows(app, a, ["shop", "milk", "shelf:: 3", "eggs", "flour", "fat", "end"]), shows(app, b, one)
    app.wait(lambda: app.read(JOURNAL) == before, "the file is as it was")


def test_a_line_that_undo_brings_back_gets_its_due(apps):
    """W3: a line that begins like a block becomes one when its block is left, also if not typing but an Undo has put it there;
    page and file never say different things"""
    app = start(apps, "- first\n- last\n")
    end_of(app.main, "first")
    app.press("shift+Return")
    app.type("- milk")
    app.type(" too")
    end_of(app.main, "last")
    shows(app, app.main, ["first", "milk too", "last"])
    has(app, ["first", "  milk too", "last"])
    app.press("ctrl+z")  # the last word, and what leaving the block did with it (T11)
    shows(app, app.main, ["first", "- milk", "last"])
    end_of(app.main, "last")
    shows(app, app.main, ["first", "milk", "last"])
    has(app, ["first", "  milk", "last"])


CURSOR_ROW = """(() => { const at = getSelection().getRangeAt(0).startContainer, row = (at.nodeType === 3 ? at.parentElement : at).closest('.cm-line');
  const { top, bottom } = row.getBoundingClientRect(); return top >= 0 && bottom <= innerHeight ? row.innerText.trim() : null })()"""


def test_to_the_parent_and_the_neighbours_of_a_long_branch(apps):
    """one key, however much lies between; the file keeps every byte of its odd form; the cursor is seen where it went"""
    long = lambda name: f"- {name}\n" + "".join(f"\t- {name} {n}\n\t\t- under {name} {n}\n" for n in range(300))
    text = "kind:: list\n\n" + long("first") + "-   second  \n  with a line more\n\t- folded\n\t  collapsed:: true\n\t\t- hidden\n\t- shown\n" + long("third")
    app = start(apps, {JOURNAL: text, YESTERDAY: "- yesterday\n"})
    app.wait(lambda: "first" in rows(app.main), "the page is there")
    end_of(app.main, "first")
    seen = lambda row: app.wait(lambda: app.main.js(CURSOR_ROW) == row, f"the cursor is seen in {row}")
    app.press("alt+pagedown", "alt+pagedown")  # from the very top, over rows that were never drawn
    seen("third")
    app.press("alt+pagedown", "alt+home")  # neither the next day nor what stands before the first bullet
    app.press("alt+pageup", "alt+pageup", "alt+pageup", "alt+home")
    seen("first")
    app.press("alt+pagedown", "Down", "alt+pagedown", "alt+pagedown", "alt+home", "alt+pageup")
    still(app)
    assert app.read(JOURNAL) == text
    app.type("!")
    app.wait(lambda: "- first!\n" in app.read(JOURNAL), "the cursor is at the end of the first branch")
    assert app.read(JOURNAL).replace("- first!\n", "- first\n") == text
    assert app.read(YESTERDAY) == "- yesterday\n"


def test_neighbours_only_under_the_same_parent(apps):
    app = start(apps, "- ant\n\t- bee\n\t\t- cow\n\t- dog\n\t  more\n- elk\n\t- fox\n")
    end_of(app.main, "cow")
    app.press("alt+pageup", "alt+pagedown")
    app.type("1")  # cow is alone
    app.press("alt+home")
    app.type("2")
    app.press("alt+pageup", "alt+pagedown")
    app.type("3")  # behind the last line of dog
    app.press("alt+pagedown")
    app.type("4")  # fox has another parent
    app.press("alt+pageup")
    app.type("5")
    app.press("alt+home")
    app.type("6")
    app.press("alt+pagedown", "Down", "End", "alt+pageup")
    app.type("7")
    has(app, ["ant6", "  bee25", "    cow1", "  dog\nmore34", "elk", "  fox7"])


def test_neighbours_of_an_embed_and_in_it(apps):
    """its first row stands for the block that holds it, but is the parent of what is under it"""
    app = start(apps, {JOURNAL: "- before\n- {{embed ((60f5e0c1-1111-4222-8333-444455556666))}}\n- behind\n", "pages/Shed.md": "- tools\n  id:: 60f5e0c1-1111-4222-8333-444455556666\n\t- saw\n\t- axe\n"})
    app.wait(lambda: "axe" in rows(app.main), "the embed is there")
    end_of(app.main, "behind")
    app.press("alt+pageup", "alt+pagedown")
    app.type("1")
    app.press("alt+pageup", "alt+pageup")
    app.type("2")
    end_of(app.main, "saw")
    app.press("alt+pagedown")
    app.type("3")
    app.press("alt+home")
    app.type("4")
    app.wait(lambda: app.read("pages/Shed.md") == "- tools4\n  id:: 60f5e0c1-1111-4222-8333-444455556666\n\t- saw\n\t- axe3\n", "in the embed")
    has(app, ["before2", "{{embed ((60f5e0c1-1111-4222-8333-444455556666))}}", "behind1"])


def test_no_jump_from_what_stands_before_the_first_bullet(apps):
    app = start(apps, "words before\n\n- a\n")
    end_of(app.main, "words before")
    app.press("alt+pagedown", "alt+pageup", "alt+home")
    app.type("!")
    app.wait(lambda: app.read(JOURNAL).startswith("words before!\n"), "the cursor has stayed")
    assert "- a\n" in app.read(JOURNAL)


HANGS = "setTimeout(() => { for (;;); }, 50); 1"


def answers_the_box(app, *keys):
    """the box of the app's own that asks about a silent window; the keyboard goes to it"""
    window = app.main.xid
    app.main.close()
    box = app.wait(lambda: next((w for w in app.screen.windows() if w != window), None), "the question comes, though the page hangs")
    app.screen.activate(box)
    app.wait(lambda: app.screen.active() == box, "the box has the keyboard")
    for key in keys:
        app.screen.press(key)
    return box


def test_a_window_whose_page_hangs_is_closed_by_the_users_word(apps):
    """Q55: the first time it is waited for; then the user is asked, by the app and not by the page, and to wait is the default"""
    app = start(apps, "- first\n")
    end_of(app.main, "first")
    app.type(" kept")
    has(app, ["first kept"])
    app.main.js(HANGS)
    time.sleep(0.5)  # it does now
    app.main.close()
    time.sleep(1)
    assert app.proc.poll() is None and len(app.screen.windows()) == 1
    box = answers_the_box(app, "Return")
    app.wait(lambda: box not in app.screen.windows(), "the box goes")
    time.sleep(1)
    assert app.proc.poll() is None, "to wait is the default"
    answers_the_box(app, "shift+Tab", "Return")
    assert app.exit(20) == 0
    assert app.read(JOURNAL).startswith("- first kept\n")


@pytest.mark.needs("links")
def test_closed_while_letters_wait_for_their_page(apps):
    """W6 and N13: they are not said before the page is there, so the window stays until it is"""
    app = start(apps, "- go [[Trip]]\n", answer_ms="1500")  # a page with nothing on it is written in at once
    app.wait(lambda: "go" in "".join(rows(app.main)), "today is there")
    app.click(text="Trip")
    app.type("abc")
    app.main.close()
    assert app.exit(30) == 0
    assert app.read("pages/Trip.md") == "- abc\n"


@pytest.mark.parametrize("turn", range(8))
def test_a_window_closes_that_had_the_keyboard_before_its_page(apps, turn):
    """N13: a window that loses the keyboard gives its page a sign; one given before the page listened never comes"""
    app = start(apps, "- one\n")
    first = app.main
    first.press("ctrl+n")
    second = app.wait(lambda: next((w for w in app.windows() if w.xid != first.xid), None), "a new window appears")
    app.wait(lambda: app.screen.active() == second.xid, "it has the keyboard")
    time.sleep(0.03 * turn)
    # asked again and again: the window manager may give it to the new one once more
    app.wait(lambda: app.screen.active() == first.xid or app.screen.activate(first.xid), "the first has it again")
    second.close()
    app.wait(lambda: len(app.windows()) == 1, "the new window closes")
    first.close()
    assert app.exit() == 0


@pytest.mark.parametrize("way", ["cross", "ctrl+q", "signal"])
def test_all_that_was_written_is_there_when_opened_again(apps, way):
    """N13: many letters with an Enter and a paste among them, for a page that comes late, and files that are slow:
    what is not in the file when the program ends is in the log, and comes into it at the next start"""
    app = start(apps, "- pasted\n- between\n- go [[Trip]]\n", answer_ms="1500", **({"save_ms": "20000"} if way == "signal" else {}))  # (with slow files one is asked at an orderly end)
    app.wait(lambda: "pasted" in rows(app.main), "today is there")
    end_of(app.main, "pasted")
    app.press("shift+Home", "ctrl+c")
    app.click(text="Trip")
    app.type("a" * 40)
    app.press("Return", "ctrl+v")
    app.type("b" * 40)
    wanted = f"- {'a' * 40}\n- pasted{'b' * 40}\n"
    if way == "signal":  # nobody is asked then: what the core has had for a moment is in the log
        app.wait(lambda: "b" * 40 in "".join(rows(app.main)), "all is on the screen")
        time.sleep(3)
        app.signal(signal.SIGTERM)
        app.exit(30)
    else:
        app.main.close() if way == "cross" else app.press("ctrl+q")
        assert app.exit(30) == 0
    trip = lambda of: of.read("pages/Trip.md") if (of.graph / "pages/Trip.md").exists() else ""
    assert way != "signal" or trip(app) != wanted, "it was not in time for the file, or this shows nothing"
    again = apps.start(conf(), app.graph, home=app.home)
    expect(again, lambda: trip(again), wanted, "every letter is in the file", 20)


@pytest.mark.needs("shared windows")
def test_two_windows_quit_right_behind_the_last_letters(apps):
    """the one at the back has keys of its own that it has not seen yet, and the keyboard belongs to the other"""
    app, a, b = pair(apps, "- first\n- second\n" + "".join(f"- row {i} with a [[link]]\n" for i in range(18)))
    end_of(a, "first"), end_of(b, "second")
    for w in (a, b):
        w.js("setInterval(() => { const t = performance.now(); while (performance.now() - t < 60); }, 65); 1")
    for w, text in ((a, " abcdefghijkl"), (b, " mnopqrstuvwxyz")):
        app.screen.activate(w.xid)
        app.wait(lambda: app.screen.active() == w.xid, "it has the keyboard")
        app.screen.type(text)
    a.close(), b.close()
    assert app.exit(60) == 0
    assert app.read(JOURNAL).startswith("- first abcdefghijkl\n- second mnopqrstuvwxyz\n"), app.read(JOURNAL)[:80]


@pytest.mark.needs("shared windows")
def test_an_undo_waits_for_the_last_letters_of_the_other_window(apps):
    """T3: that window is slow, and the Undo means what was typed last wherever it was, however long that takes to come"""
    app, a, b = pair(apps, "- first\n- second\n")
    end_of(a, "first"), end_of(b, "second")
    b.type(" mine")
    has(app, ["first", "second mine"])
    app.screen.activate(a.xid)
    app.wait(lambda: app.screen.active() == a.xid, "it has the keyboard")
    a.js("setTimeout(() => { const t = performance.now(); while (performance.now() - t < 4000); }, 50); 1")
    time.sleep(0.5)
    app.screen.type(" his")
    app.screen.activate(b.xid)
    app.wait(lambda: app.screen.active() == b.xid, "it has the keyboard")
    app.screen.press("ctrl+z")
    app.wait(lambda: "typed last in another window" in " ".join(notices(b)), "he is told what it waits for")
    app.wait(lambda: rows(b) == ["first", "second mine"] and "another window" not in " ".join(notices(b)), "and then it is done", 15)
    has(app, ["first", "second mine"])
    b.press("ctrl+z")
    has(app, ["first", "second"])


@pytest.mark.needs("shared windows")
def test_an_undo_without_a_window_that_hangs(apps):
    """T17: only the user ends the waiting"""
    app, a, b = pair(apps, "- first\n- second\n")
    end_of(a, "first"), end_of(b, "second")
    b.type(" mine")
    has(app, ["first", "second mine"])
    app.screen.activate(a.xid)
    app.wait(lambda: app.screen.active() == a.xid, "it has the keyboard")
    a.js(HANGS)
    time.sleep(0.5)
    app.screen.type(" his")
    app.screen.activate(b.xid)
    app.wait(lambda: app.screen.active() == b.xid, "it has the keyboard")
    app.screen.press("ctrl+z")
    app.wait(lambda: "typed last in another window" in " ".join(notices(b)), "he is told what it waits for")
    time.sleep(1)
    assert rows(b) == ["first", "second mine"]
    b.click(text="Do it without that")
    has(app, ["first", "second"])
