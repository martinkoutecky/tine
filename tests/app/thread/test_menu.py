"""The menu that stays while one types (chapter 02, Typing; design/16, W12): pages at `[[`, tags at `#`."""
import os

import pytest

from test_composition import compose, keyboard
from tinekit import *

pytestmark = pytest.mark.needs("window")
PAGES = {"pages/Cooking.md": "alias:: kitchen\n\n- soup\n", "pages/Coop shop.md": "- eggs\n", "pages/Ferry.md": "- times\n"}


def menu(window):
    """the lines of the menu, the marked one with a star; None: there is none"""
    return window.js("""(() => { const m = document.querySelector('.completing'); if (!m) return null;
      return [...m.querySelectorAll('[role=option]')].map(o => (o.ariaSelected === 'true' ? '*' : '') + o.firstElementChild.textContent); })()""")


def offers(app, wanted):
    expect(app, lambda: menu(app.main), wanted, "the menu")
    # it is seen: on a busy computer it stands in the page half a second before it is on the screen
    app.main.js("""(() => { const c = new MessageChannel(); window.isPainted = false; c.port1.onmessage = () => { window.isPainted = true; };
      requestAnimationFrame(() => requestAnimationFrame(() => c.port2.postMessage(null))); })()""")
    app.wait(lambda: app.main.js("window.isPainted"), "the menu is painted")


def at_rest(app):
    """what the file says when nothing changes any more, on the screen neither"""
    last = [None]

    def same():
        before, last[0] = last[0], rows(app.main)
        time.sleep(0.7)
        return before == last[0]

    app.wait(same, "the screen is at rest")
    has(app, last[0])
    return "\n".join(last[0])


def begin(apps, text, **env):
    return start(apps, {JOURNAL: text, **PAGES}, **env)


def test_a_page_is_chosen_and_the_words_behind_stay(apps):
    app = begin(apps, "- see for dinner\n")
    end_of(app.main, "see for dinner")
    app.press(*["Left"] * len(" for dinner"))
    app.type(" [[coo")
    offers(app, ["coo", "*Cooking", "Coop shop"])
    app.press("Down")
    offers(app, ["coo", "Cooking", "*Coop shop"])
    app.press("Up")
    app.press("Return")
    app.type("!")
    has(app, ["see [[Cooking]]! for dinner"])
    assert menu(app.main) is None
    app.press("BackSpace")
    app.press("ctrl+z", "ctrl+z")
    has(app, ["see [[Cooking]] for dinner"])
    app.press("ctrl+z")
    has(app, ["see [[coo]] for dinner"])


def test_an_alias_says_whose_it_is(apps):
    app = begin(apps, "- see\n")
    end_of(app.main, "see")
    app.type(" [[kit")
    offers(app, ["kit", "*kitchen"])
    assert "Cooking" in app.main.js("document.querySelector('.completing [aria-selected=true]').textContent")
    app.press("Tab")
    has(app, ["see [[kitchen]]"])


def test_what_is_not_there_yet_is_the_words_themselves(apps):
    app = begin(apps, "- see\n")
    end_of(app.main, "see")
    app.type(" [[new thing")
    offers(app, ["*new thing"])
    app.press("Return")
    app.type(" x")
    has(app, ["see [[new thing]] x"])


def test_ones_own_spelling_is_offered_beside_the_pages(apps):
    app = begin(apps, "- see\n")
    end_of(app.main, "see")
    app.type(" [[cooking")
    offers(app, ["cooking", "*Cooking"])
    app.press("Up")
    app.press("Return")
    has(app, ["see [[cooking]]"])


def test_who_asks_for_a_link_gets_the_list_behind_a_dollar_too(apps):
    """what opens by itself stays shut there: it could be a formula"""
    app = begin(apps, "- in $HOME\n")
    end_of(app.main, "in $HOME")
    app.type(" [[coo")
    still(app)
    assert menu(app.main) is None
    app.press(*["BackSpace"] * 5)
    app.press("ctrl+shift+p")
    app.type("Link to a page")
    app.wait(lambda: app.main.js("document.querySelector('[aria-selected=true][role=option] span')?.textContent") == "Link to a page", "the command")
    app.press("Return")
    app.type("coo")
    offers(app, ["coo", "*Cooking", "Coop shop"])
    app.press("Return")
    has(app, ["in $HOME [[Cooking]]"])


def test_a_tag(apps):
    app = begin(apps, "- see\n")
    end_of(app.main, "see")
    app.type(" #fer")
    offers(app, ["fer", "*Ferry"])
    app.press("Return")
    app.type(" #coop")
    offers(app, ["coop", "*Coop shop"])
    app.main.click(".completing [aria-selected=true]")
    has(app, ["see #Ferry #[[Coop shop]]"])


def test_a_tag_that_no_file_is_called_by(apps):
    """a page exists as long as something links to it (chapter 04); in the spelling used most"""
    app = begin(apps, "- see\n- a #ideas\n- b #ideas and [[Ideas]]\n- c [[Ideas]] #ideas\n- [[only once]]\n")
    end_of(app.main, "see")
    app.type(" #ide")
    offers(app, ["ide", "*ideas"])
    assert app.main.js("document.querySelector('.completing [aria-selected=true]').innerText.trim()") == "ideas", "and it isn't called missing"
    app.press("Return")
    app.type(" [[onl")
    offers(app, ["onl", "*only once"])
    app.press("Return")
    app.type(" #idea")  # nothing is called so: the words themselves stay to be chosen
    offers(app, ["idea", "*ideas"])
    app.press("Up", "Return")
    app.wait(lambda: "- see #ideas [[only once]] #idea\n" in app.read(JOURNAL).replace(" \n", "\n"), "what was chosen is written")


def test_escape_shuts_it_for_good_and_enter_is_enter_again(apps):
    app = begin(apps, "- see\n")
    end_of(app.main, "see")
    app.type(" #fer")
    offers(app, ["fer", "*Ferry"])
    app.press("Escape")
    offers(app, None)
    app.type("r")
    time.sleep(0.3)
    assert menu(app.main) is None
    app.press("Return")
    app.type("[[fer")
    offers(app, ["fer", "*Ferry", "ferr"])
    has(app, ["see #ferr", "[[fer]]"])


def test_a_heading_is_no_tag(apps):
    app = begin(apps, "- see\n")
    end_of(app.main, "see")
    app.press("Return")
    app.type("# Title")
    has(app, ["see", "# Title"])
    assert menu(app.main) is None


@pytest.mark.parametrize("delay", ["0", "300"])
def test_nothing_unseen_is_put_in(apps, delay):
    """S123: all keys at the speed of a machine, before anything was drawn"""
    app = begin(apps, "- see for dinner\n", answer_ms=delay)
    end_of(app.main, "see for dinner")
    app.press(*["Left"] * len(" for dinner"))
    app.type(" [[coo\nand")
    text = at_rest(app)
    assert "Coo" not in text, text
    assert "and" in text and "for dinner" in text and "coo" in text, text


def test_the_other_window_renames_nothing_here(apps):
    """what is typed in one window is not offered as a page in it"""
    app = begin(apps, "- see\n")
    end_of(app.main, "see")
    for letter in " [[zeb":
        app.type(letter)
        time.sleep(0.15)
    offers(app, ["*zeb"])
    app.type("ra")
    offers(app, ["*zebra"])


@pytest.mark.parametrize("delay", ["0", "300"])
def test_keys_that_wait_for_enter(apps, delay):
    """the row they are for is still on its way: pressed in one go, the words are taken as they are; with a look at the menu, what is marked"""
    app = begin(apps, "- one\n", answer_ms=delay)
    end_of(app.main, "one")
    app.press("Return")
    app.type("[[fer")
    app.press("Down", "Return")
    text = at_rest(app)
    assert "Fer" not in text and "[[fer]]" in text, text
    app.press("Escape", "Return")
    app.press("End", "Return")
    app.type("[[coo")
    offers(app, ["coo", "*Cooking", "Coop shop"])
    app.press("Down", "Return")
    app.wait(lambda: "[[Coop shop]]" in app.read(JOURNAL) or "[[Cooking]]" in app.read(JOURNAL), "what was seen is put in")


@pytest.mark.parametrize("delay", ["0", "300"])
def test_enter_before_the_answer_for_the_last_letter(apps, delay):
    """what is marked on the screen fits the new letter too, which only the core can say: Enter waits for it, and all behind it"""
    app = start(apps, {JOURNAL: "- see\n", "pages/kun.md": "title:: Kůň\n\n- x\n"}, answer_ms=delay)
    end_of(app.main, "see")
    app.type(" [[ku")
    offers(app, ["ku", "*Kůň"])
    app.type("n\n")
    app.type("ab")
    has(app, ["see [[Kůň]]ab"])


def test_who_sees_the_list_can_go_faster_than_it_is_drawn(apps):
    app = begin(apps, "- see\n")
    end_of(app.main, "see")
    app.type(" [[coo")
    offers(app, ["coo", "*Cooking", "Coop shop"])
    app.press("Down", "Return")
    has(app, ["see [[Coop shop]]"])


@pytest.mark.skipif("IME_ROOT" not in os.environ, reason="not under perf/composition/input-methods.sh")
@pytest.mark.parametrize("tap", [True, False], ids=["tapped", "accepted and Enter"])
def test_while_a_word_is_composed(apps, tap):
    """S135: the word is still underlined when the page is chosen"""
    app = keyboard(apps, {JOURNAL: "- trip to\n", "pages/Garden shed.md": "- spade\n"})
    end_of(app.main, "trip to")
    app.type(" [[")
    compose(app, "en", app.main)
    offers(app, ["garden", "*Garden shed"])
    if tap:
        app.main.click(".completing [aria-selected=true]")
    else:
        app.press("space", "BackSpace")  # this keyboard accepts by a blank, which comes along
        offers(app, ["garden", "*Garden shed"])
        app.press("Return")
    time.sleep(0.06)  # as fast as fingers: what comes 1 ms after Enter may be lost between keyboard and WebKit
    app.type("x")
    has(app, ["trip to [[Garden shed]]x"])
    shows(app, app.main, ["trip to [[Garden shed]]x"])


@pytest.mark.skipif("IME_ROOT" not in os.environ, reason="not under perf/composition/input-methods.sh")
@pytest.mark.parametrize("keys", [["Return"], ["Down", "Up", "Return"]], ids=["marked by itself", "by arrows"])
def test_enter_that_a_letter_overtakes(apps, keys):
    """what is chosen is what was seen when Enter was pressed, though the page hears of the next letter first (W6)"""
    app = keyboard(apps, {JOURNAL: "- trip to\n", "pages/Garden shed.md": "- spade\n"}, REFUSES_AFTER="0.03")
    end_of(app.main, "trip to")
    app.type(" [[")
    compose(app, "en", app.main)
    app.press("space", "BackSpace")
    time.sleep(0.3)
    offers(app, ["garden", "*Garden shed"])
    app.press(*keys)
    app.type("x")
    time.sleep(0.5)
    app.press("space", "BackSpace")  # the word that overtook Enter is accepted; Enter is played then
    has(app, ["trip to [[Garden shed]]x"])


def test_full_width_brackets(apps):
    """S136, but for the pinyin: the signs come as letters"""
    app = begin(apps, "- 去\n")
    write(app.graph, "pages/花园.md", "- 花\n")
    end_of(app.main, "去")
    app.type("【【花")
    offers(app, ["花", "*花园"])
    app.press("Return")
    app.type("x")
    has(app, ["去[[花园]]x"])


def test_a_block_by_its_words(apps):
    """the block that is linked to gets its id in the same step"""
    app = begin(apps, "- see\n- buy fresh milk\n")
    end_of(app.main, "see")
    app.type(" ((mi")
    offers(app, ["*buy fresh milk"])
    app.press("Return")
    app.wait(lambda: re.search(r"^- see \(\(([0-9a-f-]{36})\)\)\n- buy fresh milk\n  id:: \1$", app.read(JOURNAL).strip()), "a link, and the id it leads to")
    app.press("ctrl+z")
    app.wait(lambda: app.read(JOURNAL).strip() == "- see ((mi))\n- buy fresh milk", "one Undo takes both back")


LONG_NAME = "hls__Zero-Knowledge_Location_Privacy_2404.14983v2_1746716776817_0"


@pytest.mark.parametrize("kind", ["md", "org"])
def test_a_block_by_several_words_shows_its_text_and_enter_takes_it(apps, kind):
    """a page's properties hold the words too, but nothing can lead to them: Enter would do nothing"""
    day = JOURNAL.replace(".md", f".{kind}")
    said = {"md": "abstract:: We introduce a proof\n\n- We introduce Zero-Knowledge Location Privacy\n",
            "org": "#+ABSTRACT: We introduce a proof\n\n* We introduce Zero-Knowledge Location Privacy\n"}[kind]
    config = {"logseq/config.edn": "{:preferred-format :Org}\n"} if kind == "org" else {}
    app = start(apps, {**config, day: {"md": "- see\n", "org": "* see\n"}[kind], f"pages/{LONG_NAME}.{kind}": said})
    end_of(app.main, "see")
    app.type(" ((we introduce")
    offers(app, ["*We introduce Zero-Knowledge Location Privacy"])
    words, page, menu_is = app.main.js("""(() => { const line = document.querySelector('.completing [role=option]');
      return [...line.children, document.querySelector('.completing .list')].map(e => [e.clientWidth, e.scrollWidth]); })()""")
    assert words[0] > 200, f"its text is {words[0]} pixels wide"
    assert menu_is[1] <= menu_is[0], "and nothing has to be moved sideways"
    app.press("Return")
    app.press("Return")
    app.type("after it")
    bullet = {"md": "-", "org": "\\*"}[kind]
    app.wait(lambda: re.fullmatch(rf"{bullet} see \(\([0-9a-f-]{{36}}\)\) ?\n{bullet} after it", app.read(day).strip()), "the link, and a block behind it")


def test_enter_where_no_block_is_found_begins_the_next_one(apps):
    """the signs that closed themselves stay with the words; they do not come behind what is typed next"""
    app = begin(apps, "- see\n")
    end_of(app.main, "see")
    app.type(" ((no such words")
    still(app)
    assert menu(app.main) in (None, [])
    app.press("Return")
    app.type("after it")
    has(app, ["see ((no such words))", "after it"])


def test_a_code_block(apps):
    app = begin(apps, "- see\n")
    end_of(app.main, "see")
    app.press("Return")
    app.type("```ru")
    offers(app, ["ru", "*ruby", "rust"])
    app.press("Down", "Return")
    app.type("let a")
    has(app, ["see", "```rust\nlet a\n```"])


def test_plain_code_by_enter(apps):
    app = begin(apps, "- see\n")
    end_of(app.main, "see")
    app.press("Return")
    app.type("```")
    app.wait(lambda: menu(app.main) and menu(app.main)[0] == "*Plain code", "plain code is marked")
    time.sleep(1)
    app.press("Return")
    app.type("x")
    has(app, ["see", "```\nx\n```"])


def test_a_box(apps):
    app = begin(apps, "- see\n")
    end_of(app.main, "see")
    app.press("Return")
    app.type("<qu")
    offers(app, ["*Quote"])
    app.press("Return")
    app.type("said")
    has(app, ["see", "#+BEGIN_QUOTE\nsaid\n#+END_QUOTE"])


def test_a_placeholder(apps):
    app = begin(apps, "- due\n")
    end_of(app.main, "due")
    app.type(" <%tom")
    offers(app, ["*Tomorrow"])
    app.press("Return")
    has(app, ["due <% tomorrow %>"])


def test_a_property(apps):
    """names in use, then the single values they have; nothing is marked by itself in a value"""
    app = start(apps, {JOURNAL: "- see\n", "pages/A.md": "- a\n  status:: open\n- b\n  status:: done\n- c\n  status:: open\n"})
    end_of(app.main, "see")
    app.press("shift+Return")
    app.type("::sta")
    offers(app, ["sta", "*status"])
    app.press("Return")
    offers(app, ["open", "done"])
    app.press("Down", "Return")
    has(app, ["see\nstatus:: open"])


def test_enter_behind_a_value(apps):
    app = start(apps, {JOURNAL: "- see\n", "pages/A.md": "- a\n  status:: open\n"})
    end_of(app.main, "see")
    app.press("shift+Return")
    app.type("status:: op")
    offers(app, ["open"])
    app.press("Return")
    app.type("due:: soon")  # among properties Enter adds a line (02)
    has(app, ["see\nstatus:: op\ndue:: soon"])


def test_what_the_core_has_found_is_not_judged_again(apps):
    app = start(apps, {JOURNAL: "- see\n", "pages/Ada.md": "- x\n", "pages/kun.md": "title:: Kůň\n\n- x\n", "pages/中国历史.md": "- x\n"}, LC_ALL="zh_CN.UTF-8")
    end_of(app.main, "see")
    for typed, found in (("ａｄａ", "Ada"), ("kun", "Kůň"), ("zgls", "中国历史")):
        app.type(f" [[{typed}")
        offers(app, [typed, f"*{found}"])
        app.press("Return")
    has(app, ["see [[Ada]] [[Kůň]] [[中国历史]]"])
