"""One block shown by itself with all that is under it (chapter 02), as a tab, a step of the past and in the arrangement."""
import re

import pytest

from test_settings import press as sets, show
from tinekit import *

pytestmark = pytest.mark.needs("window")
PAGE = "- garden\n\t- beds\n\t\t- **beans** by the wall\n\t\t\t- poles\n\t\t- peas\n\t- shed\n- house\n"
ALL = ["garden", "beds", "beans by the wall", "poles", "peas", "shed", "house"]
BEANS = ["beans by the wall", "poles"]
BEDS = ["beds", *BEANS, "peas"]


def bullet(window, text, **how):
    """clicks at the sign before these words, close to them: not the arrow, which stands farther to the left"""
    before(window, text, 0.75, **how)


def before(window, text, ems, **how):
    wide = window.js(f"(() => {{ const l = [...document.querySelectorAll('.cm-line')].find(l => l.innerText.includes('{text}')); return parseFloat(getComputedStyle(l).fontSize) * {ems}; }})()")
    words = window.js(f"""(() => {{ const l = [...document.querySelectorAll('.cm-line')].find(l => l.innerText.includes('{text}'));
      const all = document.createTreeWalker(l, NodeFilter.SHOW_TEXT); let n; while ((n = all.nextNode())) {{ const at = n.data.indexOf('{text}');
      if (at >= 0) {{ const r = document.createRange(); r.setStart(n, at); r.setEnd(n, at + {len(text)}); return r.getBoundingClientRect().width; }} }} return 0; }})()""")
    in_text(window, text, at=(-wide / words, 0.5), **how)


def way(window):
    return window.js("[...document.querySelectorAll('.split .to-block button')].map(b => b.innerText)")


def tabs(window):
    return window.js("[...document.querySelectorAll('.split [role=tab]')].map(t => (t.ariaSelected === 'true' ? '*' : '') + t.textContent.trim())")


def is_gone(window):
    return window.js("[...document.querySelectorAll('.split .to-block')].some(b => b.innerText.includes('This block is gone.'))")


def day_of(app):
    return tabs(app.main)[0].lstrip("*")


def test_in_by_the_bullet_and_out_again(apps):
    app = start(apps, PAGE)
    w, day = app.main, day_of(app)
    bullet(w, "beans")
    shows(app, w, BEANS)
    title = way(w)[0]
    assert way(w) == [title, "garden", "beds"]
    assert tabs(w) == ["*beans by the wall"], "as one reads it, without its signs"
    w.click(".to-block button", text="beds")
    shows(app, w, BEDS)
    before(w, "beans", 1.8)
    shows(app, w, ["beds", "beans by the wall", "peas"])
    app.press("alt+Left")
    shows(app, w, BEANS)
    app.press("alt+Left")
    shows(app, w, ALL[:3] + ALL[4:])
    assert tabs(w) == [f"*{day}"]
    app.press("alt+Right")
    shows(app, w, BEANS)
    w.click(".to-block button", text=title)
    expect(app, lambda: way(w), [], "the whole page")
    assert tabs(w) == [f"*{title}"]


def test_by_keys_with_the_cursor_where_it_was(apps):
    app = start(apps, PAGE)
    w = app.main
    in_text(w, "beans", at=(1, 0.5))
    app.press("ctrl+period")
    shows(app, w, ["**beans** by the wall", "poles"])
    app.type("!")
    has(app, ["garden", "  beds", "    **beans!** by the wall", "      poles", "    peas", "  shed", "house"])
    expect(app, lambda: tabs(w), ["*beans! by the wall"], "the tab is called as it reads now")
    for wanted in (["beds", "**beans!** by the wall", "poles", "peas"], ["garden", "beds", "**beans!** by the wall", "poles", "peas", "shed"]):
        app.press("ctrl+shift+period")
        shows(app, w, wanted)
    app.press("ctrl+shift+period")
    expect(app, lambda: way(w), [], "the whole page")
    app.type("?")
    app.wait(lambda: "**beans!?** by" in app.read(JOURNAL), "the cursor has stayed in its place all the way")


def test_enter_makes_a_child_and_undo_takes_it_back(apps):
    app = start(apps, PAGE)
    w = app.main
    bullet(w, "peas")
    shows(app, w, ["peas"])
    end_of(w, "peas")
    app.press("Return")
    app.type("tall")
    shows(app, w, ["peas", "tall"])
    has(app, ["garden", "  beds", "    **beans** by the wall", "      poles", "    peas", "      tall", "  shed", "house"])
    app.press("shift+Tab")
    shows(app, w, ["peas", "tall"])  # nothing leads out of what is shown
    app.press("ctrl+z", "ctrl+z")
    has(app, outline(PAGE))
    shows(app, w, ["peas"])
    app.type("s")
    app.wait(lambda: "\t- peass\n" in app.read(JOURNAL), "the cursor is back at the end")


def test_the_four_ways_and_the_menu(apps):
    app = start(apps, PAGE)
    w, day = app.main, day_of(app)
    parked = lambda: [r.rstrip() for r in w.js("[...document.querySelectorAll('.parked .cm-line')].map(l => l.innerText)")]
    bullet(w, "beans", button=2)
    expect(app, lambda: tabs(w), [f"*{day}", "beans by the wall"], "a tab behind")
    bullet(w, "shed", mods=("shift",))
    expect(app, parked, ["shed"], "the side bar has it")
    bullet(w, "beans")
    expect(app, lambda: tabs(w), [day, "*beans by the wall"], "it was open already")
    w.click("[role=tab]", text=day)
    expect(app, lambda: own_rows(w, ".split"), ALL, "the day")
    bullet(w, "house", button=3)
    w.click("[role=menuitem]", text="Zoom into block")
    page = app.wait(lambda: w.js("document.querySelector('.to-block button')?.innerText"), "its page is named")
    expect(app, lambda: way(w), [page], "its page alone is above it")
    assert tabs(w) == ["*house", "beans by the wall"]


def test_at_the_right_the_head_alone_says_what_it_is(apps):
    """a page its name; of a block its page and what it stands under, which lead there"""
    app = start(apps, {JOURNAL: PAGE, "pages/Barn.md": "- hay [[Loft]]\n"})
    w = app.main
    head = lambda: w.js("[...document.querySelectorAll('.parked > header :is(.parked-name, .way button)')].map(b => b.innerText.trim())")
    again = lambda: w.js("document.querySelectorAll('.parked .column :is([data-title], .way)').length")
    bullet(w, "beans", mods=("shift",))
    expect(app, lambda: head()[1:], ["garden", "beds"], "the way to it")
    day = head()[0]
    assert re.fullmatch(r"\w+ \d+\w\w, \d{4}", day), "behind its page"
    assert again() == 0
    w.click(".parked > header .way button", text="beds")
    expect(app, lambda: own_rows(w, ".split"), BEDS, "as every link there it leads on in the split")
    w.click(".parked-name")
    expect(app, head, ["beans by the wall"], "folded it says which block")
    w.click(".parked-name")
    w.press("ctrl+k")
    w.type("Barn")
    w.press("shift+Return")
    expect(app, head, ["Barn", day, "garden", "beds"], "a page its name")
    assert again() == 0


def test_s165_zoomed_on_a_block_that_leaves(apps):
    app = start(apps, {JOURNAL: PAGE, "pages/Barn.md": "- hay\n"})
    w = app.main
    bullet(w, "beans")
    shows(app, w, BEANS)
    beans = "\t\t- **beans** by the wall\n\t\t\t- poles\n"
    write(app.graph, "pages/Barn.md", "- hay\n- **beans** by the wall\n\t- poles\n")
    write(app.graph, JOURNAL, PAGE.replace(beans, ""))
    app.wait(lambda: way(w)[:1] == ["Barn"] or is_gone(w), "it is followed, or said to be gone")
    assert own_rows(w) in ([], BEANS), "never another block"
    write(app.graph, "pages/Barn.md", "- hay\n")
    app.wait(lambda: is_gone(w), "it is said")
    assert own_rows(w) == []
    assert tabs(w) == ["*beans by the wall"]


def test_after_a_restart(apps):
    graph, home = apps.graph({JOURNAL: PAGE, "pages/Oak.md": "- acorn\n\t- leaf\n"}), apps.home()
    app = boot(apps, graph, home=home)
    w = app.main
    app.wait(lambda: rows(w) == ALL, "today is shown")
    bullet(w, "beans")
    shows(app, w, BEANS)
    app.wait(lambda: '"beans by the wall"' in "".join(p.read_text() for p in pathlib.Path(home.folder).rglob("windows.remembered")), "the arrangement is kept")
    app.close()
    write(graph, JOURNAL, "- new\n" + PAGE)
    app = boot(apps, graph, home=home)
    w = app.main
    shows(app, w, BEANS)
    assert way(w)[1:] == ["garden", "beds"]
    app.close()
    write(graph, JOURNAL, PAGE.replace("**beans** by the wall", "beans, no more"))
    app = boot(apps, graph, home=home)
    w = app.main
    shows(app, w, ["garden", "beds", "beans, no more", "poles", "peas", "shed", "house"])
    app.wait(lambda: "not to be found" in str(notices(w)) and "beans by the wall" in w.js("[...document.querySelectorAll('q')].map(q => q.innerText)"), "it is said which one is missing")


def test_after_a_restart_the_id_decides(apps):
    """two blocks with the same words have changed places while Tine was closed"""
    one, two = "- beans\n  id:: 6500aaaa-0000-4000-8000-000000000001\n\t- poles\n", "- beans\n  id:: 6500aaaa-0000-4000-8000-000000000002\n\t- cans\n"
    graph, home = apps.graph({JOURNAL: one + two}), apps.home()
    app = boot(apps, graph, home=home)
    w = app.main
    app.wait(lambda: rows(w)[-1:] == ["cans"], "today is shown")
    bullet(w, "beans")
    app.wait(lambda: rows(w)[-1:] == ["poles"], "the first one is shown")
    app.wait(lambda: "000000000001" in "".join(p.read_text() for p in pathlib.Path(home.folder).rglob("windows.remembered")), "the arrangement is kept")
    app.close()
    write(graph, JOURNAL, two + one)
    app = boot(apps, graph, home=home)
    w = app.main
    app.wait(lambda: rows(w)[-1:] == ["poles"], f"the same one: {rows(w)}")


def test_a_favourite_and_the_home_page_are_pages(apps):
    app = start(apps, PAGE)
    w = app.main
    bullet(w, "beans")
    shows(app, w, BEANS)
    w.click("[role=tab]", text="beans", button=3)
    app.wait(lambda: w.js("document.querySelectorAll('[role=menuitem]').length") > 0, "the menu")
    entries = w.js("[...document.querySelectorAll('[role=menuitem]')].map(e => e.innerText)")
    assert not [e for e in entries if "avorite" in e or "home page" in e]


DEEP = "- top\n" + "".join(f"- part {p}\n" + "".join(f"\t- chapter {p}{c}\n" + "".join(f"\t\t- line {p}{c}{n:02}\n" for n in range(30)) for c in "ab") for p in "xy") + "- last\n"


def stands(app, window):
    """the wheel's turns come late on a busy computer"""
    seen = [None]

    def same():
        before, seen[0] = seen[0], window.js("document.querySelector('.split .cm-scroller').scrollTop")
        time.sleep(0.15)
        return before == seen[0]

    app.wait(same, "nothing moves any more")


def pinned(window):
    return window.js("[...document.querySelectorAll('.split .pinned button')].map(b => b.innerText)")


def test_the_parents_stay_at_the_top(apps):
    app = start(apps, DEEP)
    w = app.main
    stands(app, w)  # today is opened at its end
    w.js("document.querySelector('.split .cm-scroller').scrollTop = 0")
    in_text(w, "chapter xa", at=(1, 0.5))
    expect(app, lambda: pinned(w), [], "nothing at the beginning")
    while not w.js("[...document.querySelectorAll('.cm-line')].some(l => l.innerText.includes('line xb10') && l.getBoundingClientRect().bottom < innerHeight / 2)"):
        w.wheel(3, ".split .column")
        stands(app, w)
    expect(app, lambda: pinned(w), ["part x", "chapter xb"], "what the topmost row stands under")
    first = w.js("""(() => { const under = document.querySelector('.split .pinned').getBoundingClientRect().bottom;
      return [...document.querySelectorAll('.split .cm-line')].find(l => l.getBoundingClientRect().top >= under - 1).innerText.trim(); })()""")
    in_text(w, first, at=(1, 0.5))
    app.press(*["Up"] * 2)  # the first row is line xb02 or a later one: it stays under chapter xb
    seen = """(() => { const l = getSelection().anchorNode.parentElement.closest('.cm-line').getBoundingClientRect();
      return l.top >= document.querySelector('.split .pinned').getBoundingClientRect().bottom - 1; })()"""
    app.wait(lambda: w.js(seen), "the cursor is never behind them")
    w.click(".split .pinned button", text="chapter xb")
    app.wait(lambda: pinned(w) == ["part x"], "its own row is there now")
    app.wait(lambda: w.js("""(() => { const l = [...document.querySelectorAll('.split .cm-line')].find(l => l.innerText.includes('chapter xb')).getBoundingClientRect();
      return Math.abs(l.top - document.querySelector('.split .pinned').getBoundingClientRect().bottom) <= 3; })()"""), "right under those over it")
    show(app, w, "blocks above")
    sets(w, "Keep the blocks above in sight")
    w.press("Escape")
    expect(app, lambda: pinned(w), [], "switched off, nothing stands there")
