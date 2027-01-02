"""Situations in which another program, the command line or time changes what one window is writing (part 3 and S001-S035,
S103-S168 of the task). Each names its situation of situations.md."""
import time

import pytest

from tinekit import *

pytestmark = pytest.mark.needs("window")

ID = "6a1f3c2e-1111-4222-8333-444455556666"


@pytest.mark.needs("joins")
def test_s001_an_agent_appends_while_i_type(apps):
    app = start(apps, "- order seeds\n")
    end_of(app.main, "order seeds")
    said = notices(app.main)
    app.type(" and pots")
    write(app.graph, JOURNAL, "- order seeds\n- water the figs\n")
    app.type(" today")
    shows(app, app.main, ["order seeds and pots today", "water the figs"])
    app.type("!")  # the cursor did not move
    has(app, ["order seeds and pots today!", "water the figs"])
    assert notices(app.main) == said


@pytest.mark.needs("joins")
def test_s002_different_words_of_my_line(apps):
    app = start(apps, "- call Vera about the lease on Monday\n")
    end_of(app.main, "call Vera")
    app.press(*["BackSpace"] * 6)
    app.type("Tuesday")
    write(app.graph, JOURNAL, "- call Vera about the contract on Monday\n")
    shows(app, app.main, ["call Vera about the contract on Tuesday"])
    app.type(".")
    has(app, ["call Vera about the contract on Tuesday."])


@pytest.mark.needs("joins")
def test_s003_the_same_word(apps):
    app = start(apps, "- DOING write report\n")
    end_of(app.main, "write report")
    said = notices(app.main)
    app.press("ctrl+Return")  # DOING -> DONE
    shows(app, app.main, ["DONE write report"])
    write(app.graph, JOURNAL, "- CANCELED write report\n")
    has(app, ["DONE write report", "CANCELED write report"])
    app.wait(lambda: notices(app.main) != said, "a notice says so")
    app.type(" now")
    has(app, ["DONE write report now", "CANCELED write report"])


@pytest.mark.needs("joins")
def test_s004_the_other_wording_of_a_block_with_id_and_children(apps):
    app = start(apps, f"- ship v2\n  id:: {ID}\n\t- notes\n")
    end_of(app.main, "ship v2")
    app.press("BackSpace")
    app.type("3")
    shows(app, app.main, ["ship v3", "notes"])
    write(app.graph, JOURNAL, f"- ship v4\n  id:: {ID}\n\t- notes\n")
    has(app, ["ship v3", "  notes", "ship v4"])
    assert outline(app.read(JOURNAL), hidden=True) == [f"ship v3\nid:: {ID}", "  notes", "ship v4"]


@pytest.mark.needs("joins")
def test_s005_which_of_three_twins(apps):
    app = start(apps, "- TODO call\n" * 3)
    in_text(app, "call")
    app.press("Down", "End")
    write(app.graph, JOURNAL, "- TODO call\n" * 4)
    app.wait(lambda: len(rows(app.main)) == 4, "the fourth is shown")
    app.type(" Ivo")
    app.wait(lambda: "Ivo" in (app.read(JOURNAL) or ""), "typed into the file")
    got = outline(still(app))
    assert sorted(got) == sorted(["TODO call"] * 3 + ["TODO call Ivo"]), got  # never doubles
    assert got.index("TODO call Ivo") == 2, got  # the block that was second is third now (Q11 allows one twin off: then say so)


@pytest.mark.needs("joins")
def test_s010_the_block_i_changed_is_deleted_elsewhere(apps):
    app = start(apps, "- draft intro\n- keep this\n")
    end_of(app.main, "draft intro")
    said = notices(app.main)
    app.type(" properly")
    shows(app, app.main, ["draft intro properly", "keep this"])  # else the block goes first, and typing brings it back (R5)
    write(app.graph, JOURNAL, "- keep this\n")
    has(app, ["draft intro properly", "keep this"])
    app.wait(lambda: notices(app.main) != said, "I am told")


@pytest.mark.needs("joins", "links")
def test_s012_we_both_begin_a_page(apps):
    app = start(apps, "- see [[Sauna]]\n")
    app.click(text="Sauna")
    app.wait(lambda: own_rows(app.main) == [], "the empty page")
    app.click(".cm-content .cm-line")
    app.type("stones")
    write(app.graph, "pages/Sauna.md", "- benches\n")
    has(app, ["stones", "benches"], "pages/Sauna.md")
    shows(app, app.main, ["stones", "benches"])


def typed_and_saved(apps, before, more, **env):
    app = start(apps, f"- {before}\n", **env)
    end_of(app.main, before)
    app.type(more)
    has(app, [before + more])
    return app


@pytest.mark.needs("joins")
def test_s017_a_stale_copy_with_something_new(apps):
    app = typed_and_saved(apps, "plan: paint", " the fence")
    write(app.graph, JOURNAL, "- plan: paint\n- buy brush\n")
    has(app, ["plan: paint the fence", "buy brush"])
    shows(app, app.main, ["plan: paint the fence", "buy brush"])


@pytest.mark.needs("joins")
def test_a_kept_text_goes_back(apps):
    """my words, dropped by another program, are kept; one click puts them back, Undo keeps them again (C12, D8)"""
    his, link = "- plan: paint\n- see [[Garden]]\n", "see [[Garden]]"
    app = start(apps, his)
    end_of(app.main, "plan: paint")
    app.type(" the fence")
    has(app, ["plan: paint the fence", link])
    write(app.graph, JOURNAL, his)
    has(app, ["plan: paint the fence", link], limit=SLOWLY)  # put back once
    still(app)
    write(app.graph, JOURNAL, his)
    without = lambda: len(rows(app.main)) == 2 and rows(app.main)[0] == "plan: paint"
    back = lambda: len(rows(app.main)) == 3 and "the fence" in rows(app.main)[2]
    app.wait(without, "the second time it is taken as it is", SLOWLY)

    def says(*words):
        app.wait(lambda: all(any(w in line for line in notices(app.main)) for w in words), f"it says {words}")

    def is_quiet():
        app.wait(lambda: not any("kept text" in line for line in notices(app.main)), "nothing is kept any more")

    says("were kept", "1 kept text", "Put back")
    app.click(text="Put back")
    app.wait(back, "the words are back")
    app.wait(lambda: "the fence" in outline(app.read(JOURNAL))[-1], "in the file too")
    is_quiet()
    app.type("again")  # the cursor is at their start
    app.wait(lambda: rows(app.main)[2].startswith("again"), "typed there")
    app.press("ctrl+z", "ctrl+z")  # the word (T10), then what the click has put back
    says("1 kept text")
    app.wait(without, "it is off the page")

    app.press("Up")  # a row with the cursor in it is no link
    app.click(text="Garden")
    app.wait(lambda: own_rows(app.main) == [], "another page, an empty one")
    app.click(text="1 kept text")
    app.click(text="Put back")
    app.wait(back, "its page is shown, with it")
    app.press("ctrl+z")
    says("1 kept text")
    app.click(text="Throw away")
    says("only copy")
    app.click(text="Throw it away")
    is_quiet()
    assert not any("the fence" in t for t in kept(app.home))
    assert outline(still(app)) == ["plan: paint", link]


@pytest.mark.needs("joins")
def test_s014_another_program_deletes_todays_file(apps):
    """what stood there is kept; today is an empty page, one writes on, and the text can go back"""
    app = typed_and_saved(apps, "plan: paint", " the fence")
    (app.graph / JOURNAL).unlink()
    app.wait(lambda: any("deleted the file" in line for line in notices(app.main)), "it says so", SLOWLY)
    still(app)
    assert not (app.graph / JOURNAL).exists(), "the file is not made again"
    assert any("plan: paint the fence" in t for t in kept(app.home))
    # the row with the cursor is drawn until the cursor leaves it
    app.click(".side.left", text="All pages")
    app.wait(lambda: app.main.js("!document.querySelector('.cm-content .cm-line')") or own_rows(app.main) == [], "another place")
    app.click(".side.left", text="Journals")
    app.wait(lambda: own_rows(app.main) == [], "today is empty")
    app.click(".cm-content .cm-line")
    app.type("milk")
    has(app, ["milk"])
    app.click(text="Put back")
    has(app, ["milk", "plan: paint the fence"])
    shows(app, app.main, ["milk", "plan: paint the fence"])


@pytest.mark.needs("joins")
def test_whoever_types_on_in_a_row_of_a_deleted_page_begins_it_anew_with_that_row(apps):
    app = typed_and_saved(apps, "plan: paint", " the fence")
    (app.graph / JOURNAL).unlink()
    app.wait(lambda: any("deleted the file" in line for line in notices(app.main)), "it says so", SLOWLY)
    app.type(" red")
    has(app, ["plan: paint the fence red"])
    assert any("plan: paint the fence" in t for t in kept(app.home))


@pytest.mark.needs("joins")
def test_closed_before_it_is_known_that_the_file_is_gone(apps):
    app = typed_and_saved(apps, "plan: paint", " the fence")
    (app.graph / JOURNAL).unlink()
    time.sleep(1.5)  # a file that is gone is waited for: it may be about to come again
    app.type(" red")
    time.sleep(2)
    assert app.close() == 0
    again = boot(apps, app.graph, home=app.home)
    again.wait(lambda: "1 kept text" in again.main.text(), "the bar says so", SLOWLY)
    assert any("the fence red" in t for t in kept(app.home)), "with what he typed last"


@pytest.mark.needs("joins")
def test_s018_the_same_old_text_twice(apps):
    app = typed_and_saved(apps, "plan: paint", " the fence")
    write(app.graph, JOURNAL, "- plan: paint\n")
    has(app, ["plan: paint the fence"], limit=SLOWLY)  # put back once
    still(app)
    write(app.graph, JOURNAL, "- plan: paint\n")
    app.wait(lambda: rows(app.main) == ["plan: paint"], "the second time it is taken as it is")
    assert outline(still(app)) == ["plan: paint"]
    assert any("the fence" in t for t in kept(app.home)), "the words are in the kept texts (D8)"


@pytest.mark.needs("joins")
def test_s020_two_programs_one_after_the_other(apps):
    app = start(apps, "- alpha\n- beta\n")
    end_of(app.main, "alpha")
    app.type("one")
    write(app.graph, JOURNAL, "- alpha\n- betatwo\n")
    time.sleep(0.02)  # the situation says so
    write(app.graph, JOURNAL, "- alpha\n- betatwo\n- gamma\n")
    has(app, ["alphaone", "betatwo", "gamma"])
    shows(app, app.main, ["alphaone", "betatwo", "gamma"])


@pytest.mark.needs("joins")
def test_s024_my_own_save_comes_back(apps):
    app = typed_and_saved(apps, "te", "a")
    said = notices(app.main)
    app.type(" and honey")
    write(app.graph, JOURNAL, "- tea\n")
    has(app, ["tea and honey"])
    assert outline(still(app)) == ["tea and honey"]
    assert rows(app.main) == ["tea and honey"] and notices(app.main) == said


@pytest.mark.needs("joins", "shared windows")
def test_a_line_taken_away_under_the_cursor(apps):
    """another program takes away the line in which my cursor stands: there it stays, struck out, until the cursor leaves it
    (design/16, W5); no other window has it, and a letter typed in it brings it back into the file"""
    app = start(apps, "- one\n- two\n- three\n")
    one, other = app.main, second_window(app)
    end_of(one, "three")
    write(app.graph, JOURNAL, "- one\n- two\n")
    shows(app, other, ["one", "two"])
    app.wait(lambda: taken_away(one) == ["three"], "the line is struck out")
    assert rows(one) == ["one", "two", "three"]
    one.press("Up")
    shows(app, one, ["one", "two"])
    write(app.graph, JOURNAL, "- one\n")
    app.wait(lambda: taken_away(one) == ["two"], "the next one is struck out")
    one.type("!")
    has(app, ["one", "two!"])
    shows(app, other, ["one", "two!"])
    assert rows(one) == ["one", "two!"] and taken_away(one) == []


@pytest.mark.needs("joins")
def test_s035_a_fold_arrives_while_i_type_under_it(apps):
    app = start(apps, "- Kitchen\n\t- paint\n")
    end_of(app.main, "paint")
    said = notices(app.main)
    app.press(*["BackSpace"] * 5)
    app.type("tile")
    write(app.graph, JOURNAL, "- Kitchen\n  collapsed:: true\n\t- paint\n")
    app.wait(lambda: "collapsed:: true" in app.read(JOURNAL) and "tile" in app.read(JOURNAL), "both changes are in the file")
    app.type("s")  # the cursor is not hidden under the fold
    has(app, ["Kitchen", "  tiles"])
    assert "tiles" in [r.strip() for r in rows(app.main)] and notices(app.main) == said


@pytest.mark.needs("joins", "save switch")
def test_save_takes_two_seconds_program_rewrites_then_undo(apps):
    """the thread's third test"""
    app = start(apps, "- one\n- two\n", save_ms=2000)
    end_of(app.main, "one")
    app.type(" aa")
    app.wait(lambda: saving(app.graph), "the save is under way", 10)
    write(app.graph, JOURNAL, "- one\n- two theirs\n")
    time.sleep(1.2)  # a pause starts the next undo step (T10)
    end_of(app.main, "one aa")
    app.type(" bb")
    has(app, ["one aa bb", "two theirs"], limit=12)
    app.press("ctrl+z")
    has(app, ["one aa", "two theirs"], limit=12)
    app.press("ctrl+z")
    has(app, ["one", "two theirs"], limit=12)
    shows(app, app.main, ["one", "two theirs"])


@pytest.mark.needs("joins")
def test_s103_undo_after_a_sync_changed_another_block(apps):
    words = ["one", "two", "three", "four", "five", "six", "seven"]
    app = start(apps, "".join(f"- {w}\n" for w in words))
    end_of(app.main, "one")
    app.type(" mine")
    has(app, ["one mine", *words[1:]])
    write(app.graph, JOURNAL, "".join(f"- {w}\n" for w in ["one mine", *words[1:6], "seven theirs"]))
    app.wait(lambda: "seven theirs" in rows(app.main), "shown")
    app.press("ctrl+z")
    has(app, ["one", *words[1:6], "seven theirs"])


@pytest.mark.needs("joins", "journal days", "command line")
def test_s106_undo_a_move_after_the_destination_was_edited(apps, cli):
    app = start(apps, {JOURNAL: f"- farm\n- goat\n  id:: {ID}\n", YESTERDAY: "- sold\n"})
    in_text(app, "goat")
    app.press("alt+shift+Down")
    app.wait(lambda: "goat" in app.read(YESTERDAY) and "goat" not in app.read(JOURNAL), "the goat moved to the day below")
    tine = cli(app.graph, app)
    tine.ok("add", "kid", "--under", ID)
    app.wait(lambda: "kid" in app.read(YESTERDAY), "the agent's child is there")
    app.press("ctrl+z")
    still(app, YESTERDAY), still(app)
    both = outline(app.read(JOURNAL)) + outline(app.read(YESTERDAY))
    words = [b.strip() for b in both]
    assert words.count("goat") == 1 and words.count("kid") == 1, both
    assert both[[b.strip() for b in both].index("kid") - 1].strip() == "goat", both  # the child goes with its block or stays with it


def test_s143_typing_what_looks_like_a_bullet_and_an_id(apps):
    app = start(apps, f"- list\n- other\n  id:: {ID}\n")
    end_of(app.main, "list")
    app.press("shift+Return")
    app.type("- milk")
    app.press("shift+Return")
    app.type(f"id:: {ID}")
    app.press("Escape", "Escape")
    app.wait(lambda: "milk" in (app.read(JOURNAL) or ""), "saved")
    text = still(app)
    assert outline(text)[0] == "list" and "  milk" == outline(text)[1].split("\n")[0], text
    other = outline(text, hidden=True)[-1]
    assert other == f"other\nid:: {ID}", text  # not stolen
    assert text.count(f"id:: {ID}") == 1 or any(ID in t for t in kept(app.home)), text  # refused with the text kept
    shows(app, app.main, [r for r in rows(app.main) if r])


@pytest.mark.needs("joins", "command line")
def test_s168_typing_on_a_large_page_while_an_agent_writes(apps, cli):
    seconds = int(os.environ.get("STRESS_SECONDS", 30 if FULL else 6))
    big = "- top\n" + "".join(f"- line {n} of a long page\n" for n in range(20000))
    app = start(apps, big)
    end_of(app.main, "top")
    tine = cli(app.graph, app)
    mine, theirs, end = [], [], time.monotonic() + seconds
    while time.monotonic() < end:
        theirs.append(word("z", len(theirs)))
        running = tine.start("add", theirs[-1], "--journal")
        next_second = time.monotonic() + 1
        while time.monotonic() < next_second:
            mine.append(word("q", len(mine)))
            app.type(" " + mine[-1])
            time.sleep(0.05)
        assert running.wait(20) == 0, running.stderr.read()
    wanted = "- top " + " ".join(mine)
    app.wait(lambda: wanted in app.read(JOURNAL), "all I typed, in order", 20)
    last = still(app)
    assert all(last.count(w) == 1 for w in theirs), [w for w in theirs if last.count(w) != 1]
    assert rows(app.main)[0] == wanted[2:]


@pytest.mark.needs("joins", "command line")
def test_words_of_another_carry_his_name(apps, cli):
    """The name stands beside the first of his blocks, its line in the file stays out of the text (chapter 11)."""
    app = start(apps, "- mine\n")
    tine = cli(app.graph, app)
    tine.ok("add", "one", "--journal", "--author", "Vera")
    tine.ok("add", "two", "--journal", "--author", "Vera")
    shows(app, app.main, ["mine", "one", "two"])
    names = """[...document.querySelectorAll(".cm-line.row")].map((l) =>
        { const after = getComputedStyle(l, "::after"); return [l.dataset.author ?? "", after.content.replace(/^none$/, ""), parseFloat(after.width) > 1]; })"""
    assert app.main.js(names)[:3] == [["", "", False], ["Vera", '"Vera"', True], ["Vera", '"Vera"', False]]  # the second has it for a screen reader alone; behind them the empty row of today
    end_of(app.main, "one")
    app.type(" more")
    app.press("Down", "End")
    app.type("!")
    app.wait(lambda: "two!" in app.read(JOURNAL), "saved")
    signed = "- mine\n- one more\n  tine.author:: Vera\n- two!\n  tine.author:: Vera\n"
    assert app.read(JOURNAL) == signed
    def take_off(row):
        app.main.click(f".cm-line.row.{row}", at=(0.02, 0.5), button=3)
        app.main.wheel(15, "[role=menu]")  # a long menu in a low window: the line is near its end
        app.main.click("[role=menu]", text="Remove author")
    is_so = lambda text: app.wait(lambda: app.read(JOURNAL) == text, f"the file is {text!r}")
    take_off("signed:not(.named)")  # one, by the menu of its bullet; one goes on writing where one was
    app.type("?")
    is_so("- mine\n- one more\n  tine.author:: Vera\n- two!?\n")
    app.press("ctrl+z", "ctrl+z")
    is_so(signed)
    app.press("Escape", "shift+Up")  # all that are selected, and one Undo
    take_off("named")
    is_so("- mine\n- one more\n- two!\n")
    app.press("ctrl+z")
    is_so(signed)


@pytest.mark.parametrize("by", ["a link", "its new name"])
def test_end_stays_in_its_row_when_references_come_under_it(apps, by):
    """W5, W6: End after a click means the line that was clicked, and what comes in behind it is another block, of another page"""
    links = "- new [[Later]]\n" if by == "its new name" else "- none\n"
    app = start(apps, {JOURNAL: "- today\n", "pages/Now.md": "- top\n- body\n", "pages/Links.md": links})
    app.press("ctrl+k")
    app.type("Now")
    app.wait(lambda: app.main.js("document.querySelector('[role=option][aria-selected=true]')?.innerText.includes('Now')"), "it is found")
    app.press("Return")
    app.wait(lambda: "body" in rows(app.main), "the page")
    in_text(app.main, "body", at=(1, 0.5))
    if by == "a link":
        write(app.graph, "pages/Links.md", "- new [[Now]]\n")
    else:
        write(app.graph, "pages/Now.md", "title:: Later\n\n- top\n- body\n")
    app.wait(lambda: any(r.startswith("new ") for r in rows(app.main)), "the references")
    app.press("End")
    app.type(" typed")
    app.wait(lambda: app.read("pages/Now.md").endswith("- body typed\n"), "it stands where the cursor was")
    assert "typed" not in app.read("pages/Links.md")


@pytest.mark.parametrize("key, wanted", [("Home", "!two"), ("End", "two!")])
def test_home_and_end_stay_in_the_row_that_was_clicked(apps, key, wanted):
    """rows of another program come in right before it and right behind it"""
    app = start(apps, "- one\n- two\n")
    in_text(app.main, "two", at=(0 if key == "Home" else 1, 0.5))
    write(app.graph, JOURNAL, "- one\n- before\n- two\n- behind\n")
    shows(app, app.main, ["one", "before", "two", "behind"])
    app.press(key)
    app.type("!")
    has(app, ["one", "before", wanted, "behind"])


def test_deleted_pages_share_one_notice(apps):
    app = start(apps, {JOURNAL: "- today\n", "pages/Oak.md": "- oak wood\n"})
    w = app.main
    for path, words, n in [(JOURNAL, "today", 1), ("pages/Oak.md", "oak wood", 2)]:
        if n == 2:
            w.press("ctrl+k")
            w.type("Oak")
            w.press("Return")
        in_text(w, words)
        (app.graph / path).rename(app.graph.parent / f"aside{n}")
        app.wait(lambda: len(kept(app.home)) >= n, "kept", SLOWLY)
    app.wait(lambda: any("×2" in line for line in notices(w)), "the count", SLOWLY)
    assert w.js("document.querySelectorAll('.notices p').length") == 1, notices(w)
    assert "Put back" not in w.text(".notices")
    w.click(".notices button", text="Look at them")
    app.wait(lambda: "today" in w.text(".kept") and "oak wood" in w.text(".kept"), "both texts")
