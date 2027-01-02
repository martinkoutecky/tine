"""One box to jump and to search (chapter 07; row 44)."""
import json
import re
import pytest
from tinekit import *
from test_frame import begin, tabs

pytestmark = pytest.mark.needs("window")

FEW = {
    "pages/Machine Learning.md": "alias:: ML\n\n- nets of nets\n- the harbour at dawn\n",
    "pages/Harbour.md": "- boats\n",
    "pages/Old Harbour.md": "- ropes\n",
    "pages/Long.md": "".join(f"- line {i:03}\n" for i in range(200)) + "- fold\n  collapsed:: true\n\t- under it a zebra\n" + "".join(f"- line {i:03}\n" for i in range(200, 300)),
}

lines = lambda w: w.js("[...document.querySelectorAll('.picker [role=option]')].map(o => o.innerText.replace(/\\s+/g, ' ').trim())")
box = lambda w: w.js("document.querySelector('.picker')?.innerText ?? null")
# the words marked in the hits: those of the question that the list answers, which may lag behind what stands in the box
marked = lambda w: {m.lower() for m in w.js("[...document.querySelectorAll('.picker mark')].map(m => m.textContent)")}


def look_for(w, words):
    w.press("ctrl+k")
    w.type(words)


def undated(line):
    """without the day on which it stands, in whatever year the test runs"""
    return re.sub(r"^.*, \d{4} ", "", line)


def test_words_in_any_order(apps):
    app = begin(apps, "- harbour\n\t- cargo\n", **FEW)
    w = app.main
    look_for(w, "learn mach")
    app.wait(lambda: "Machine Learning" in lines(w), "words of a name")


def test_parent_headings(apps):
    app = begin(apps, "- harbour\n\t- cargo\n", **FEW)
    w = app.main
    look_for(w, "cargo")
    app.wait(lambda: any("harbour" in line and "cargo" in line for line in lines(w)), "parent above hit")


def test_pages_first_then_blocks_with_the_words_marked(apps):
    app = begin(apps, "- one [[Ferry]]\n- a harbour walk\n", **FEW)
    w = app.main
    look_for(w, "harb")
    app.wait(lambda: marked(w) == {"harb"} and len(lines(w)) >= 5, "pages and blocks, for all four letters")
    got = lines(w)
    assert got[:2] == ["Harbour", "Create page: harb"], got
    assert any("a harbour walk" in g for g in got[2:]) and any(g.startswith("Machine Learning the harbour at dawn") for g in got[2:]), got
    assert set(w.js("[...document.querySelectorAll('.picker mark')].map(m => m.textContent)")) == {"harb"}
    w.press("Down", "Down")
    before = w.js("document.querySelector('.picker [aria-selected=true]').innerText")
    w.press("Return")
    app.wait(lambda: box(w) is None, "the box is closed")
    assert before


def test_a_name_that_is_only_linked_to_is_a_page_too(apps):
    """a page exists as long as something links to it (chapter 04), so no new one stands before it"""
    app = begin(apps, "- one #ideas\n- two [[ideas]]\n", **FEW)
    w = app.main
    look_for(w, "ide")
    app.wait(lambda: any(l == "Create page: ide" for l in lines(w)) and lines(w)[0] == "ideas", "a new page is offered, too, behind the one there is")
    w.press("Return")
    expect(app, lambda: tabs(w), ["*ideas"], "it is open")
    look_for(w, "ideas")
    app.wait(lambda: lines(w)[:1] == ["ideas"] and "Create page: " not in box(w), "the name itself, and no new one")


def test_what_was_typed_a_moment_ago_is_found(apps):
    app = begin(apps, "- one\n")
    w = app.main
    w.click(text="one", at=(1, 0.5))
    w.press("End")
    w.type(" quagga")
    look_for(w, "quag")
    app.wait(lambda: any("one quagga" in l for l in lines(w)), "the line just written")


def test_a_hit_far_down_in_a_fold_is_shown_and_no_file_changes(apps):
    app = begin(apps, "- one [[Ferry]]\n", **FEW)
    w = app.main
    before = pages(app.graph)
    look_for(w, "zebra")
    app.wait(lambda: any("zebra" in l for l in lines(w)[1:]), "the block")
    w.click(".picker", text="under it a")
    app.wait(lambda: "under it a zebra" in rows(w), "it is on the screen")
    still(app)
    assert pages(app.graph) == before


def test_by_alias_and_date_and_with_an_early_enter(apps):
    app = begin(apps, "- one [[Ferry]]\n", **FEW)
    w = app.main
    look_for(w, "ml")
    w.press("Return")
    app.wait(lambda: "nets of nets" in rows(w), "the page of the alias")
    look_for(w, f"{TODAY:%Y-%m-%d}")
    w.press("Return")
    app.wait(lambda: "one Ferry" in rows(w), "the day")
    app.settle()
    assert sorted(p for p in pages(app.graph) if p.startswith("pages/")) == sorted([*FEW, "pages/Ferry.md"])


def test_the_page_of_exactly_this_name_comes_first(apps):
    """also if another that begins so was visited last, and however fast one is"""
    app = begin(apps, "- one [[Ferry]]\n", **{"pages/Projects.md": "- all of them\n", "pages/Projects___Garden.md": "- beans\n", "logseq/config.edn": "{:file/name-format :triple-lowbar}\n"})
    w = app.main
    look_for(w, "Projects/Garden")
    w.press("Return")
    app.wait(lambda: "beans" in rows(w), "the garden")
    look_for(w, "Projects")
    w.press("Return")
    app.wait(lambda: "all of them" in rows(w), "Projects itself")
    look_for(w, "projects")
    expect(app, lambda: lines(w)[:2], ["Projects", "Projects/Garden"], "in this order")


def test_a_part_of_a_name_that_begins_so_goes_before_a_new_page(apps):  # Q44
    app = begin(apps, "- one [[Trips/Iceland]] [[Archive/Old]]\n", **{"pages/Projects___IP survey.md": "- greedy\n", "pages/My ip surveys.md": "- x\n", "pages/Łódź.md": "- trams\n",
        "pages/Notes.md": "- the old harbour\n", "logseq/config.edn": "{:file/name-format :triple-lowbar}\n"})
    w = app.main
    look_for(w, "ip surv")
    expect(app, lambda: lines(w)[:3], ["Projects/IP survey", "Create page: ip surv", "My ip surveys"], "new after prefixes")
    w.press("Return")
    app.wait(lambda: "greedy" in rows(w), "there")
    for typed, first in (("icel", "Trips/Iceland"), ("lodz", "Łódź"), ("harb", "Create page: harb")):
        look_for(w, typed)
        app.wait(lambda: any(line.startswith(first) for line in lines(w)[:1]), typed)
        w.press("Escape")
    w.press("ctrl+k")
    w.type("ip surv")
    w.press("Return")  # at once
    app.wait(lambda: "greedy" in rows(w), "still the same page")
    app.settle()
    assert sorted(f.name for f in (app.graph / "pages").iterdir()) == sorted(["Ferry.md", "Projects___IP survey.md", "My ip surveys.md", "Łódź.md", "Notes.md"]), "no page was made"


def test_what_is_typed_right_after_enter_goes_to_the_page(apps):
    """without waiting for the box, whose answer may come later (W6)"""
    app = begin(apps, "- one [[Ferry]]\n")
    w = app.main
    w.click(text="one", at=(1, 0.5))
    w.press("ctrl+k")
    app.wait(lambda: box(w) is not None, "the box")
    w.type("Tea house")
    w.press("Return")
    w.type("green and black")
    has(app, ["green and black"], "pages/Tea house.md", SLOWLY)  # a new file on a busy disk: its flushes alone took 7 s
    assert outline(app.read(JOURNAL)) == ["one [[Ferry]]"]


def test_the_box_opens_straight_after_a_click_into_the_text(apps):
    """WebKitGTK gives a busy page the key before the click"""
    app = begin(apps, "- one\n- two\n- three\n", **FEW)
    w = app.main
    for n in range(12):
        if n % 3 == 2:
            w.press("Escape", "Escape")  # the line is selected, not written in
        else:
            in_text(w, ["one", "three"][n % 2])
        still(app)
        w.activate()
        x, y = w.locate(".split .cm-line:nth-of-type(2)")
        app.screen.click(x, y)
        app.press("ctrl+k")
        app.type("harb")
        app.wait(lambda: lines(w)[:3] == ["Harbour", "Create page: harb", "Old Harbour"], f"the box, time {n}")
        w.press("Escape")
        app.wait(lambda: box(w) is None, "closed")
    saved(app)
    assert outline(app.read(JOURNAL)) == ["one", "two", "three"], "no letter went into the text"


@pytest.mark.parametrize("time", range(4))
def test_the_first_click_of_all_and_the_box(apps, time):
    app = begin(apps, "- one\n- two\n- three\n", **FEW)
    w = app.main
    still(app)
    w.activate()
    x, y = w.locate(".split .cm-line:nth-of-type(2)")
    app.screen.click(x, y)
    app.press("ctrl+k")
    app.type("harb")
    app.wait(lambda: lines(w)[:3] == ["Harbour", "Create page: harb", "Old Harbour"], "the box")
    saved(app)
    assert outline(app.read(JOURNAL)) == ["one", "two", "three"], "no letter went into the text"


def test_the_box_keeps_the_keys_when_the_text_takes_them(apps):
    """In a build for users the click from before the key gave the focus to the text once more, some ms after the box had come."""
    app = begin(apps, "- one\n- two\n", **FEW)
    w = app.main
    in_text(w, "one")
    w.press("ctrl+k")
    app.wait(lambda: w.focus()["tag"] == "input", "the box")
    w.type("ha")
    app.wait(lambda: w.focus()["value"] == "ha", "both letters stand in it")  # one on its way when a script takes the focus is no hand's
    w.js("document.querySelector('.split .cm-content').focus(), 0")
    app.wait(lambda: w.focus()["tag"] == "input", "the box takes them back")
    w.type("rb")
    app.wait(lambda: lines(w)[:3] == ["Harbour", "Create page: harb", "Old Harbour"], "all four letters stand in the box")
    w.press("Escape")
    app.wait(lambda: "cm-content" in w.js("document.activeElement.className"), "the text has them again")
    saved(app)
    assert outline(app.read(JOURNAL)) == ["one", "two"]


@pytest.mark.parametrize("busy", [0, 100])
def test_a_click_and_the_box_at_once(apps, busy):
    """the click gives the focus to the text, and the box has all that is typed behind it"""
    app = begin(apps, "- one\n- two\n", **FEW)
    w = app.main
    in_text(w, "one")
    x, y = w.locate(text="two", at=(1, 0.5))
    if busy:
        w.js(f"window.__busy = setInterval(() => {{ const end = performance.now() + {busy}; while (performance.now() < end); }}, {busy + 20}), 0")
    for n in range(4):
        app.screen.click(x + 60 + 10 * n, y)
        app.press("ctrl+k")
        app.type("harb")
        expect(app, lambda: w.focus().get("value"), "harb", "all four letters stand in the box")
        app.press("Escape")
        app.wait(lambda: box(w) is None, "the box is closed")
    w.js("clearInterval(window.__busy), 0")
    saved(app)
    assert outline(app.read(JOURNAL)) == ["one", "two"]


def test_the_forms_and_nothing(apps):
    app = begin(apps, "- red apple\n- red pear\n- green apple\n")
    w = app.main
    found = lambda: sorted(undated(l) for l in lines(w)[1:-1])  # between the new page and the line that keeps the search
    look_for(w, "red -pear")
    expect(app, found, ["red apple"], "without a word")
    w.press("ctrl+a")
    w.type("pear OR green")
    expect(app, found, ["green apple", "red pear"], "one or the other")
    w.press("ctrl+a")
    w.type('"apple red"')
    expect(app, lambda: (len(lines(w)), "Still looking" in box(w)), (2, False), "only the new page, and to keep it")


def test_a_letter_is_drawn_once(apps):
    """no list in between, of what was found before under what is typed now: painting it holds up the right one"""
    app = begin(apps, "- one\n", **{"pages/Quito.md": "- a\n", "pages/Quokka.md": "- b\n"})
    w = app.main
    look_for(w, "qu")
    app.wait(lambda: {"Quito", "Quokka"} <= set(lines(w)), "both")
    # the blocks may still be looked for, and after 200 ms it says so: that belongs to what was typed before
    w.js("""(() => {
        window.seen = [], window.at = performance.now();
        const sees = () => { window.at = performance.now(); window.seen.push(document.querySelector('.picker')?.innerText ?? ''); };
        new MutationObserver(sees).observe(document.body, { subtree: true, childList: true, characterData: true });
        return 0;
    })()""")
    app.wait(lambda: w.js("performance.now() - window.at > 400 && !document.querySelector('.picker').innerText.includes('Still looking')"), "all is found")
    w.js("(window.seen = []).length")
    w.type("o")
    app.wait(lambda: "Quito" not in lines(w), "the one")
    seen = w.js("window.seen")
    assert seen and not [s for s in seen if "quo" in s and "Quito" in s or "Still looking" in s]


def test_a_pointer_that_lies_still_marks_no_line(apps):
    """WebKit tells of a move whenever the lines change under the pointer: Enter would lead to where nobody pointed"""
    app = begin(apps, "- one\n", **{"pages/Quito.md": "- a quokka\n", "pages/Quokka.md": "- b\n"})
    w = app.main
    look_for(w, "quok")
    app.wait(lambda: w.js("document.querySelectorAll('.picker [role=option]').length") > 2, "the page, a new one, the block")
    which = "[...document.querySelectorAll('.picker [role=option]')].findIndex(line => line.ariaSelected === 'true')"
    told = "document.querySelectorAll('.picker [role=option]')[2].dispatchEvent(new MouseEvent('mousemove', { bubbles: true, screenX: %d, screenY: 9 }))"
    for _ in range(3):
        w.js(told % 9)
    assert w.js(which) == 0
    w.js(told % 10)
    assert w.js(which) == 2


def test_a_line_that_says_the_same_is_not_drawn_again(apps):
    """a letter costs what it changes on the screen: of up to eighty lines most stay, and one whose marked words change is drawn anew"""
    app = begin(apps, "- one\n", **{"pages/Quito.md": "- a quokka\n", "pages/Quokka.md": "- b\n"})
    w = app.main
    look_for(w, "quok")
    whole = "!document.querySelector('.picker').innerText.includes('Still looking')"
    app.wait(lambda: marked(w) == {"quok"} and w.js(whole), "the block, for all four letters")
    w.js("[...document.querySelectorAll('.picker [role=option]')].map(line => line.stood = line.innerText).length")
    w.type("k")
    app.wait(lambda: marked(w) == {"quokk"} and w.js(whole), "the same block, with one letter more marked")
    got = dict(w.js("[...document.querySelectorAll('.picker [role=option]')].map(line => [line.innerText.split('\\n')[0], line.stood !== undefined])"))
    assert got["Quokka"] is True and got["Create page: quokk"] is False, got
    assert [stayed for line, stayed in got.items() if line.startswith("Quito")] == [False], got
    assert lines(w)[0] == "Quokka" and w.js("document.querySelectorAll('.picker [aria-selected=true]').length") == 1


def test_a_new_tab_from_the_box_is_shown_at_once(apps):
    """by key and by the middle button; the page one was on stays in its tab, and links still open behind (Q-result-in-a-new-tab)"""
    app = begin(apps, "- one [[Ferry]]\n- two\n", **FEW)
    w = app.main
    in_text(w, "two", count=2)  # the system pastes with the middle button what is chosen
    look_for(w, "harb")
    app.wait(lambda: marked(w) == {"harb"} and len(lines(w)) >= 3, "found")
    w.press("Down", "Down", "ctrl+Return")
    expect(app, lambda: (tabs(w), box(w)), (["Journals", "*Old Harbour"], None), "the tab in front, no box")
    shows(app, w, ["ropes"])
    look_for(w, "zebra")
    app.wait(lambda: any("zebra" in l for l in lines(w)[1:]), "the block")
    w.click(".picker", text="under it a", button=2)
    expect(app, lambda: (tabs(w), box(w)), (["Journals", "Old Harbour", "*Long"], None), "the tab of the block in front, no box")
    app.wait(lambda: "under it a zebra" in rows(w), "at its block")
    w.click("[role=tab]", text="Journals")
    app.wait(lambda: "one Ferry" in rows(w), "the journals are where they were")
    w.click(".mark.PageLink", button=2)
    expect(app, lambda: tabs(w), ["*Journals", "Ferry", "Old Harbour", "Long"], "from a link: behind")
    w.click(".left .place", text="Harbour", button=2)
    expect(app, lambda: tabs(w)[0], "*Journals", "from the side bar: behind")
    assert len(tabs(w)) == 5
    still(app)
    assert outline(app.read(JOURNAL)) == ["one [[Ferry]]", "two"] and app.read("pages/Long.md") == FEW["pages/Long.md"]


def test_an_early_enter_with_ctrl_leads_to_the_new_tab_too(apps):
    """and what is typed after it goes there"""
    app = begin(apps, "- one [[Ferry]]\n")
    w = app.main
    w.press("ctrl+k")
    app.wait(lambda: box(w) is not None, "the box")
    w.type("Tea house")
    w.press("ctrl+Return")
    w.type("green and black")
    has(app, ["green and black"], "pages/Tea house.md", SLOWLY)  # a new file on a busy disk: its flushes alone took 7 s
    assert (tabs(w), box(w)) == (["Journals", "*Tea house"], None)
    assert outline(app.read(JOURNAL)) == ["one [[Ferry]]"]


def test_more_are_shown_when_asked_for(apps):
    app = begin(apps, "- one [[Ferry]]\n", **FEW)
    w = app.main
    look_for(w, "line")
    app.wait(lambda: marked(w) == {"line"} and any("250 more blocks" in l for l in lines(w)), "fifty, and that there are more")
    count = len(lines(w))
    w.press("Up", "Up")  # past the line that keeps the search
    w.press("Return")
    app.wait(lambda: len(lines(w)) > count + 100, "more")


def choose(w, words):
    w.js(f"[...document.querySelectorAll('.among button')].forEach((b) => b.toggleAttribute('data-it', b.innerText === {json.dumps(words)}))")
    w.click("[data-it]")


def test_only_names_or_blocks_or_this_page(apps):
    app = begin(apps, "- one [[Ferry]]\n- a harbour walk\n", **FEW)
    w = app.main
    look_for(w, "harb")
    app.wait(lambda: any("harbour walk" in l for l in lines(w)), "everything")
    choose(w, "Pages")
    expect(app, lambda: lines(w), ["Harbour", "Create page: harb", "Old Harbour"], "names only, and one could be made")
    choose(w, "Blocks")
    expect(app, lambda: sorted(undated(l) for l in lines(w)), ["Keep as a search tab: harb", "Machine Learning the harbour at dawn", "a harbour walk"], "blocks only")
    w.type("our")  # the keys are in the box again
    app.wait(lambda: len(lines(w)) == 3 and w.js("document.querySelector('.picker input').value") == "harbour", "typed on")
    w.press("Escape")
    look_for(w, "machine lear")
    app.wait(lambda: lines(w)[:1] == ["Machine Learning"], "the page")
    w.press("Return")
    app.wait(lambda: "nets of nets" in rows(w), "on that page")
    w.press("ctrl+shift+k")
    w.type("harb")
    expect(app, lambda: lines(w), ["Machine Learning the harbour at dawn"], "on this page only")
    w.press("Return")
    app.wait(lambda: box(w) is None, "there")


def test_selected_words_are_looked_for_in_one_step(apps):
    app = begin(apps, "- one [[Ferry]]\n- dawn\n", **FEW)
    w = app.main
    in_text(w, "dawn", at=(0, 0.5))
    w.press("Home", "shift+End", "ctrl+k")
    app.wait(lambda: any("harbour at dawn" in l for l in lines(w)), "without typing a letter")
    w.type("zebra")
    app.wait(lambda: any("under it a zebra" in l for l in lines(w)), "what is typed takes their place")
    w.press("Escape")
    saved(app)
    assert outline(app.read(JOURNAL)) == ["one [[Ferry]]", "dawn"]


def test_what_one_chooses_often_comes_first_and_can_be_forgotten(apps):
    from test_settings import look, press, show
    graph, home = apps.graph({JOURNAL: "- one\n", "pages/Harbinger.md": "- x\n", **FEW}), apps.home()
    app = boot(apps, graph, home)
    w = app.main
    app.wait(lambda: "one" in rows(w), "today")

    def first(app, names, why):
        look_for(app.main, "harb")
        app.wait(lambda: marked(app.main) == {"harb"}, "the answer to all four letters")  # a later one would move the mark back
        expect(app, lambda: lines(app.main)[:3], names, why)

    usual, mine = ["Harbinger", "Harbour", "Create page: harb"], ["Harbour", "Harbinger", "Create page: harb"]
    for why in ("the usual order", "once is no habit"):
        first(app, usual, why)
        w.press("Down", "Return")
        app.wait(lambda: "boats" in rows(w), "there")
    first(app, mine, "chosen twice")
    w.press("Escape")
    app.settle()
    assert app.close() == 0
    app = boot(apps, graph, home)
    w = app.main
    app.wait(lambda: rows(w), "open")
    first(app, mine, "remembered")
    w.press("Escape")
    show(app, w, "choose often")
    press(w, "What you choose often comes first")
    expect(app, lambda: look(w).get("What you choose often comes first"), "false", "it says that it is off, and then it is")
    w.press("Escape")
    first(app, usual, "switched off")
    w.press("Escape")
    show(app, w, "choose often")
    press(w, "What you choose often comes first")
    expect(app, lambda: look(w).get("What you choose often comes first"), "true", "on again")
    w.press("Escape")
    first(app, usual, "and forgotten")


def test_a_date_without_its_year_leads_to_the_day(apps):
    import datetime
    day = datetime.date.today() + datetime.timedelta(days=9)
    title = f"{day:%b} {day.day}{ {1: 'st', 2: 'nd', 3: 'rd'}.get(day.day % 10 if day.day not in (11, 12, 13) else 0, 'th') }"
    app = begin(apps, "- one\n")
    look_for(app.main, title)
    app.main.press("Return")
    expect(app, lambda: tabs(app.main), [f"*{title}, {day.year}"], "the day, though nobody has written on it")


def test_literal_name_precedes_pinyin_prefix(apps):
    app = start(apps, {JOURNAL: "- one\n", "pages/Old zhong.md": "- x\n", "pages/中国.md": "- y\n"}, LC_ALL="zh_CN.UTF-8")
    look_for(app.main, "zhong")
    expect(app, lambda: lines(app.main)[:2], ["Old zhong", "中国"], "letters before sound")
    app.press("Return")
    expect(app, lambda: tabs(app.main), ["*Old zhong"], "Enter opens the literal match")


def test_a_day_that_begins_so_goes_before_a_page_that_has_the_letters_inside(apps):
    app = start(apps, {JOURNAL: "- one\n", "journals/2026_03_03.md": "- y\n", "pages/Kamarád.md": "- x\n"})
    look_for(app.main, "mar")
    wanted = ["Mar 3rd, 2026", "Create page: mar", "Kamarád"]
    expect(app, lambda: lines(app.main)[:3], wanted, "what begins so, a new page, the others")


def test_chinese_names_by_pinyin(apps):
    app = start(apps, {JOURNAL: "- one\n", "pages/中国历史.md": "- x\n"}, LC_ALL="zh_CN.UTF-8")
    look_for(app.main, "zgls")
    app.main.press("Return")
    expect(app, lambda: tabs(app.main), ["*中国历史"], "found by its initials")
