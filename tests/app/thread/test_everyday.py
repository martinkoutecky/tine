"""Small things one meets every day: what a list calls something, and what a narrow window lets one reach."""
import pytest
from tinekit import *
from test_frame import begin, tabs
from test_menu import menu
from test_search import lines, look_for
from test_settings import press, show

pytestmark = pytest.mark.needs("window")

HEAD = "tags:: plant, [[old tree]]\nauthor:: [[Ann Lee]] and #bio\n\n- **blue teapot** in [[Kitchen]] with `code` and [a map](https://x.org)\n"
DAYS = {f"journals/{day}.md": "- x\n" for day in ("2025_04_04", "2025_04_10", "2025_04_11", "2025_08_12")}
NAMES = {f"pages/{name}.md": "- x\n" for name in ("Apple", "Banana", "Zebra")}


def snap(app, name):
    """for whoever wants to look: PICTURES names a folder"""
    if os.environ.get("PICTURES"):
        app.wait(lambda: len(set(app.screen.colours(60, 60, 200, 60))) > 1, "it is painted", 20)
        time.sleep(1)
        app.picture(pathlib.Path(os.environ["PICTURES"]) / f"{name}.png")


def test_the_journals_are_found_by_their_name(apps):
    app = begin(apps, "- one [[Ferry]]\n")
    w = app.main
    w.click(".mark.PageLink", text="Ferry")
    expect(app, lambda: tabs(w), ["*Ferry"], "away")
    look_for(w, "journals")
    app.wait(lambda: lines(w)[:1] == ["Journals"] and any("Create page: " in l for l in lines(w)), "the place, and the new page behind it")
    w.press("Return")
    expect(app, lambda: (tabs(w), "one Ferry" in rows(w)), (["*Journals"], True), "today is there")
    look_for(w, "all pages")
    app.wait(lambda: lines(w)[:1] == ["All pages"], "that list too")
    w.press("Return")
    expect(app, lambda: tabs(w), ["*All pages"], "there")
    look_for(w, "f")
    app.wait(lambda: lines(w)[:1] == ["Ferry"], "it stands in nobody's way")


def test_days_stand_behind_pages_and_the_newest_first(apps):
    app = begin(apps, "- one\n", **DAYS, **NAMES)
    w = app.main
    look_for(w, "2025")
    app.wait(lambda: any("Apr 4th" in l for l in lines(w)), "days")
    assert [l for l in lines(w) if ", 2025" in l] == ["Aug 12th, 2025", "Apr 11th, 2025", "Apr 10th, 2025", "Apr 4th, 2025"]
    w.press("Escape")
    end_of(w, "one")
    w.type(" [[a")
    app.wait(lambda: menu(w) and any("Apr" in l for l in menu(w)), "names")
    names = [l.lstrip("*") for l in menu(w)]
    assert names.index("Apple") < names.index("Banana") < names.index("Aug 12th, 2025"), names
    snap(app, "days")
    w.press("Escape", "Escape")
    show(app, w, "Home page")
    press(w, "Home page", "Choose a page")
    app.wait(lambda: lines(w)[:2] == ["Apple", "Banana"], "pages before one types")


def test_a_hit_reads_as_the_block_does(apps):
    app = begin(apps, "- one\n", **{"pages/Garden.md": HEAD})
    w = app.main
    read = "blue teapot in Kitchen with code and a map"
    look_for(w, "teapot")
    app.wait(lambda: any(l.endswith(read) for l in lines(w)), f"{lines(w)}")
    snap(app, "hits")
    w.press("Escape")
    end_of(w, "one")
    w.type(" ((teapot")
    app.wait(lambda: menu(w) and any(read in l for l in menu(w)), "in the list for (( too")


def test_values_of_properties_lead_to_their_pages(apps):
    app = begin(apps, "- one [[Garden]]\n", **{"pages/Garden.md": HEAD})
    w = app.main
    w.click(".mark.PageLink", text="Garden")
    app.wait(lambda: any("plant" in r for r in rows(w)), "at the page")
    head = lambda: [r for r in rows(w) if r.startswith(("tags", "author"))]
    expect(app, head, ["tags: plant, old tree", "author: Ann Lee and #bio"], "without brackets, as elsewhere")
    colour = lambda kind, text: w.js(f"getComputedStyle([...document.querySelectorAll('.said .mark.{kind}')].find(e => e.textContent === '{text}')).color")
    # the value of `tags` is a link like another, a tag with its sign has the colour of tags
    app.wait(lambda: colour("Tag", "plant") == colour("PageLink", "Ann Lee"), "one colour, when it is known of both that there is no such page")
    assert colour("PageLink", "Ann Lee") != colour("Tag", "#bio") != w.js("getComputedStyle(document.querySelector('.said')).color")
    snap(app, "values")
    w.click(".mark.PageLink", text="Ann Lee")
    expect(app, lambda: tabs(w), ["*Ann Lee"], "it leads there")


def test_a_narrow_window_lets_one_reach_both_side_bars(apps):
    app = begin(apps, "- one [[Ferry]]\n")
    w = app.main
    w.click(".mark.PageLink", text="Ferry", mods=("shift",))
    app.wait(lambda: w.js("!!document.querySelector('.side.right .references')?.checkVisibility()"), "beside")
    # what is counted stands under the title, not at the border
    left = "document.querySelector('.side.right .references .list-name').getBoundingClientRect().left - document.querySelector('.side.right').getBoundingClientRect().left"
    assert w.js(left) > 8
    snap(app, "right")
    w.click(".tab", button=3)
    w.click("[role=menuitem]", text="Split right")
    app.wait(lambda: w.js("document.querySelectorAll('.split').length") == 2, "two splits")
    app.screen.place(w.xid, 0, 0, 520, 600)
    app.wait(lambda: w.js("innerWidth") < 600, "narrow")
    bar = lambda side: w.js(f"!!document.querySelector('.side.{side}')?.checkVisibility()")
    button = "button[title*='left sidebar']"
    seen = "[...document.querySelectorAll(\"" + button + "\")].filter(b => b.checkVisibility()).length"
    app.wait(lambda: w.js(seen) == 1, "also from the second split")
    snap(app, "narrow")
    w.click(".split.here " + button)
    app.wait(lambda: bar("left"), "it lies over the page")
    w.press("Escape")
    app.wait(lambda: not bar("left"), "and Escape closes it")
    look_for(w, "f")
    cut = "[...document.querySelectorAll('.among button')].filter(b => b.scrollWidth > b.clientWidth).map(b => b.innerText)"
    app.wait(lambda: w.js("document.querySelectorAll('.among button').length") > 2, "what to look among")
    assert w.js(cut) == [], "they can be read"
    snap(app, "among")


def test_blocks_pasted_onto_an_empty_one_take_its_place(apps):
    app = start(apps, "- one\n- \n- end\n")
    end_of(app.main, "one")
    app.press("Down", "Escape")
    app.main.paste("- a\n\t- b\n- c\n")
    has(app, ["one", "a", "  b", "c", "end"])


def screen_lines(w, text):
    """how far each line on the screen of the paragraph with this text reaches, without the last one"""
    return w.js("""(() => { const all = [...document.querySelectorAll('.cm-line')].filter(l => l.innerText.includes('%s'));
      const box = all[0].getBoundingClientRect(), right = new Map();
      for (const l of all) { const r = document.createRange(); r.selectNodeContents(l); for (const c of r.getClientRects()) right.set(Math.round(c.top / 8), Math.max(right.get(Math.round(c.top / 8)) ?? 0, c.right)); }
      return [...right.entries()].sort((a, b) => a[0] - b[0]).map(([, r]) => Math.round(box.right - r)).slice(0, -1); })()""" % text)


def test_no_line_of_a_long_paragraph_ends_early(apps):
    app = start(apps, "- first\n- " + " ".join(f"word{i} and" for i in range(500)) + "\n- end\n")
    w = app.main
    whole = lambda: max(screen_lines(w, "word")) < 100 and len(screen_lines(w, "word")) > 20
    app.wait(whole, f"every line is full: {screen_lines(w, 'word')}")
    snap(app, "long")
    app.screen.place(w.xid, 0, 0, 700, 700)
    app.wait(lambda: w.js("innerWidth") == 700 and whole(), "in another width too")
    w.js("document.querySelector('.split .cm-scroller').scrollTop = 0")  # it is seen from its end
    in_text(w, "word3 ", at=(1, 0.5))
    w.press("End")
    w.type("!")
    app.wait(lambda: app.read(JOURNAL).count("!") == 1, "written")
    w.press("Escape")
    app.wait(whole, "and after writing in it")
    text = app.read(JOURNAL)
    assert text.count("!") == 1 and text.replace("!", "").count("\n") == 3 and "word499 and" in text


def test_end_after_a_click_is_the_end_one_saw(apps):
    signs = "==some== **words** that `show` their ==signs== when **one** clicks ==here== and `then` take **more** room "
    app = start(apps, "- first\n- " + signs * 3 + "at the end\n- last\n")
    w = app.main
    line = "[...document.querySelectorAll('.cm-line')].find(l => l.innerText.includes('take'))"
    # the last word of the first line on the screen
    last = w.js("""(() => { const l = %s, r = document.createRange(), walk = document.createTreeWalker(l, NodeFilter.SHOW_TEXT); let top = null, said = '';
      for (let n; (n = walk.nextNode());) for (let i = 0; i < n.length; i++) { r.setStart(n, i); r.setEnd(n, i + 1); const b = r.getClientRects()[0]; if (!b || !b.width) continue;
        top ??= b.top; if (b.top > top + 12) return said; said += n.data[i]; } return said; })()""" % line)
    in_text(w, "some", at=(0, 0.5))
    w.press("End")
    w.type("XX")
    app.wait(lambda: "XX" in app.read(JOURNAL), "written")
    bare = app.read(JOURNAL).split("\n")[1][2:].replace("==", "").replace("**", "").replace("`", "")
    assert bare.split("XX")[0].rstrip() == last.rstrip()


@pytest.mark.parametrize("size", [(1000, 700), (460, 330)])
def test_a_menu_is_seen_whole_wherever_it_is_opened(apps, size):
    app = start(apps, "- first\n" + "- more\n" * 40)
    w = app.main
    app.screen.place(w.xid, 0, 0, *size)
    app.wait(lambda: w.js("innerWidth") == size[0] and w.js("document.querySelectorAll('.split .cm-line').length") > 5, "small")
    app.settle()
    under = lambda: w.js("[...document.querySelector('.split .cm-content').children].findLastIndex(l => l.getBoundingClientRect().bottom < innerHeight - 4) + 1")
    app.wait(lambda: under() == (time.sleep(0.3), under())[1], "the page rests in its new size")
    lowest = under()
    for name, selector, at in (("row", f".split .cm-content > :nth-child({lowest})", (0, 0.5)), ("tab", ".split .tab.front", (0.5, 0.5))):
        w.click(selector, at=at, button=3)
        app.wait(lambda: w.js("document.querySelectorAll('.layer.menu').length") == 1, "the menu")
        whole = "(() => { const e = document.querySelector('.layer.menu > .box'), b = e.getBoundingClientRect(); return b.top >= 0 && b.left >= 0 && b.right <= innerWidth && b.bottom <= innerHeight && (e.scrollHeight <= e.clientHeight || b.height > innerHeight - 24) })()"
        app.wait(lambda: w.js(whole), "all of it can be seen")
        snap(app, f"menu-{size[0]}-{name}")
        w.press("Escape")


@pytest.mark.parametrize("many, title", [(18, True), (40, False)])
def test_a_today_that_fits_is_seen_from_its_title(apps, many, title):
    """and a longer one from its end, where the cursor is (Q45)"""
    app = begin(apps, "- first\n" + "- more\n" * many + "- last\n")
    w = app.main
    seen = lambda name: w.js(f"(() => {{ const b = {name}.getBoundingClientRect(), s = document.querySelector('.split .cm-scroller').getBoundingClientRect(); return b.top >= s.top && b.bottom <= s.bottom }})()")
    app.wait(lambda: seen("[...document.querySelectorAll('.split .cm-line')].at(-1)"), "the end is seen")
    app.settle()
    assert w.js("document.querySelector('.split .cm-scroller').scrollTop === 0") == title


# a row, where to click, what to do then, and the row after XX is typed; § is another number in each row.
BESIDE_SIGNS = [
    ("one§ [[Garden§]]", ("one§", 0.5), ["End"], "one§ [[Garden§]]XX"),
    ("one§ **bold**", ("one§", 0.5), ["End"], "one§ **bold**XX"),
    ("one§ ==_both_==", ("one§", 0.5), ["End"], "one§ ==_both_==XX"),
    ("one§ [web](https://a.b)", ("one§", 0.5), ["End"], "one§ [web](https://a.b)XX"),
    ("one§ #tag", ("one§", 0.5), ["End"], "one§ #tagXX"),
    ("one§ #[[a tag]]", ("one§", 0.5), ["End"], "one§ #[[a tag]]XX"),
    ("[[Garden§]] one§", ("one§", 0.5), ["Home"], "XX[[Garden§]] one§"),
    ("**bold** one§", ("one§", 0.5), ["Home"], "XX**bold** one§"),
    ("# one§", ("one§", 0.5), ["Home"], "# XXone§"),
    ("one§ {{embed [[Nowhere]]}}", ("one§", 0.5), ["End"], "one§ {{embed [[Nowhere]]}}XX"),
    ("one§ [[Garden§]]", ("one§", 0), ["shift+End"], "XX"),
    ("one§ [[Garden§]]", ("one§", 0), ["shift+End", "ctrl+x"], "XX"),
    ("one§ [[Garden§]]", ("Garden§", 1.15), [], "one§ [[Garden§]]XX"),
    ("one§ **bold§**", ("bold§", 1.15), [], "one§ **bold§**XX"),
    ("one§ [web§](https://a.b)", ("web§", 1.15), [], "one§ [web§](https://a.b)XX"),
    ("[[Garden§]] one§", ("Garden§", -0.04), [], "XX[[Garden§]] one§"),
    ("one§ [[Garden§]]", ("first§", 1), ["End", "Down", "End"], "one§ [[Garden§]]XX"),
    ("one§ [[Garden§]]", ("last§ row of these", 1), ["End", "Up"], "one§ [[Garden§]]XX"),
    ("one§ **bold**", ("last§ row of these", 1), ["End", "Up"], "one§ **bold**XX"),
    ("[[Garden§]] one§", ("first§", 1), ["Home", "Down"], "XX[[Garden§]] one§"),
    ("one§ [[Garden§]]", ("last§", 0), ["Home", "Left"], "one§ [[Garden§]]XX"),
    ("one§ [[Garden§]]", ("one§", 0.5), ["End", "Left", "Right"], "one§ [[Garden§]]XX"),
]


@pytest.mark.parametrize("place, some", [("journal", slice(0, 7)), ("journal", slice(7, 14)), ("journal", slice(14, None)), ("embed", slice(0, None, 3))])
def test_beside_signs_that_are_not_drawn_one_writes_outside_of_them(apps, place, some):
    cases = [(row, word, at, keys, meant, f"{n}.") for n, (row, (word, at), keys, meant) in enumerate(BESIDE_SIGNS)][some]
    page = "".join(f"- first{n}\n- {row}\n- last{n} row of these\n".replace("§", n) for row, *_, n in cases)
    file = JOURNAL if place == "journal" else "pages/Source.md"
    app = start(apps, {JOURNAL: page if place == "journal" else "- top\n- {{embed [[Source]]}}\n", "pages/Source.md": page})
    w = app.main
    app.wait(lambda: any("row of these" in r for r in rows(w)), "the rows")
    w.press("Escape", "Escape", "Escape", "ctrl+Home")  # today is seen from its end
    for row, word, at, keys, meant, n in cases:
        w.press("Escape", "Escape", "Escape")
        in_sight = f"""(() => {{ const line = [...document.querySelectorAll('.cm-line')].find((l) => l.innerText.includes('first{n}')), at = line?.getBoundingClientRect();
            if (at && at.top > 150 && at.bottom < innerHeight - 150) return true;
            line?.scrollIntoView({{ block: 'center' }}); return !!line && line.getBoundingClientRect().top === at.top; }})()"""
        app.wait(lambda: w.js(in_sight), "its rows are in sight")  # the view may still go to the cursor at the end of today
        in_text(w, word.replace("§", n), at=(at, 0.5))
        w.press(*keys)
        w.type("XX")
        page = page.replace(f"- {row}\n".replace("§", n), f"- {meant}\n".replace("§", n))
        app.wait(lambda: app.read(file).count("XX") == page.count("XX"), row)
        assert app.read(file) == page, (row, keys)


def test_on_the_brackets_of_a_link_one_is_beside_it(apps):
    """also of one that goes over two lines; whatever the button"""
    long = "a name of many words " * 8 + "its end"
    app = start(apps, f"- first\n- one [[Garden]]\n- two [[{long}]]\n- last\n")
    w = app.main
    link, bracket = ".cm-line .mark.PageLink:not(.written)", ".cm-line .mark.PageLink[data-to^='{}'] .bracket.{}"
    menu = lambda: w.js("document.querySelector('.layer.menu')?.innerText ?? ''")
    w.click(link, text="Garden", button=3)
    app.wait(lambda: "Open in new tab" in menu(), "the menu of the page")
    w.press("Escape")
    w.press("Escape")
    w.click(bracket.format("Garden", "closes"), button=3)
    app.wait(lambda: menu() and "Open in new tab" not in menu(), "the menu of the words")
    for _ in range(3):
        w.press("Escape")
    app.wait(lambda: w.js(f"document.querySelectorAll({link!r}).length") == 2, "one reads again")
    w.click(bracket.format("a name", "closes"))
    w.type("XX")
    app.wait(lambda: f"two [[{long}]]XX" in app.read(JOURNAL), "behind it")


def test_what_is_dragged_over_from_behind_a_link_takes_the_whole_link(apps):
    app = start(apps, "- first\n- one two [[Garden]]\n- last\n")
    w = app.main
    w.drag(dict(selector=".cm-content", text="Garden", at=(1.15, 0.5)), dict(selector=".cm-content", text="two", at=(-0.02, 0.5)))
    w.press("ctrl+x")
    has(app, ["first", "one", "last"])
    w.press("ctrl+v")
    has(app, ["first", "one two [[Garden]]", "last"])
