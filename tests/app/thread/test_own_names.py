"""The names a style sheet of one's own may set, and where its rules hold (chapter 17, row 97)."""
import json, pathlib, re

import pytest
from tinekit import *
from test_frame import begin

pytestmark = pytest.mark.needs("window")

CSS = "logseq/custom.css"
CHAPTER = pathlib.Path(__file__).parents[3] / "spec/17-plugins-and-looks.md"
by_the_chapter = pytest.mark.skipif(not CHAPTER.exists(), reason="the public copy has no specification")
TEXT = """- first
- words [[Ferry]] [[Nowhere]] #Ferry ==bright== `code` [web](https://example.org)
  kind:: thing
- parent
	- child
		- grandchild
- {{embed [[Ferry]]}}
- last
"""
ROW = "[...document.querySelectorAll('.cm-content .row')].find((r) => r.textContent.includes(%s))"
WORDS, GRANDCHILD, EMBEDDED = ROW % "'words'", ROW % "'grandchild'", "document.querySelector('.cm-content .row.embed')"


def one(selector):
    return f"document.querySelector({json.dumps(selector)})"


# of each name where it is seen, and as what; `::before` behind the element when it is drawn there
COLOURS = {
    "--ls-primary-background-color": (one("body"), "backgroundColor"),
    "--ls-secondary-background-color": (one(".side.left"), "backgroundColor"),
    "--ls-tertiary-background-color": ("document.body", "--raised"),
    "--ls-quaternary-background-color": ("document.body", "--under"),
    "--ls-primary-text-color": (WORDS, "color"),
    "--ls-secondary-text-color": ("document.body", "--quiet"),
    "--ls-title-text-color": (one(".column .title"), "color"),
    "--ls-border-color": ("document.body", "--line"),
    "--ls-link-text-color": (one(".cm-content .mark.PageLink[data-to=Ferry]"), "color"),
    "--ls-link-text-hover-color": ("document.body", "--link-over"),
    "--ls-active-primary-color": ("document.body", "--accent"),
    "--ls-a-chosen-bg": ("document.body", "--chosen"),
    "--ls-block-highlight-color": ("document.body", "--block-chosen"),
    "--ls-selection-background-color": (one(".cm-content .row"), "backgroundColor", "::selection"),
    "--ls-tag-text-color": (one(".cm-content .mark.Tag"), "color"),
    "--ls-block-bullet-color": (WORDS, "backgroundImage", "::before"),
    "--ls-page-mark-color": (one(".cm-content .mark.Highlight"), "color"),
    "--ls-page-mark-bg-color": (one(".cm-content .mark.Highlight"), "backgroundColor"),
    "--ls-page-inline-code-bg-color": (one(".cm-content .mark.Code"), "backgroundColor"),
    "--ls-page-inline-code-color": (one(".cm-content .mark.Code"), "color"),
    "--ls-block-properties-background-color": (one(".cm-content .row.said"), "backgroundColor", "::after"),
    "--ls-guideline-color": (GRANDCHILD, "backgroundImage"),
    "--tine-tag-color": (one(".cm-content .mark.Tag"), "color"),
    "--tine-bullet-color": (WORDS, "backgroundImage", "::before"),
    "--tine-highlight-bg": (one(".cm-content .mark.Highlight"), "backgroundColor"),
    "--tine-danger-color": ("document.body", "--harm"),
    "--tine-embed-bg": (EMBEDDED, "backgroundImage"),
    "--tine-embed-accent": (EMBEDDED, "backgroundImage"),
    "--tine-missing-page-color": (one(".cm-content .mark.PageLink[data-to=Nowhere]"), "color"),
    "--guide-color": (GRANDCHILD, "backgroundImage"),
    **{f"--guide-level-{n}": ("document.body", f"--guide-{n}") for n in range(1, 7)},
}
# what isn't a colour: a value to give it, and what is seen then
OTHERS = {
    "--tine-bullet-size": ("12px", (WORDS, "backgroundImage", "::before"), "5.7px"),
    "--tine-external-link-underline": ("underline wavy 3px", (one(".cm-content .mark.Address"), "textDecorationStyle"), "wavy"),
    "--tine-content-width": ("433px", (".cm-content .row", "width"), None),
    "--tine-content-width-wide": ("533px", (".cm-content .row", "width"), None),
    "--tine-page-title-size": ("51px", (one(".column .title"), "fontSize"), "51px"),
    "--tine-font-size": ("21px", (WORDS, "fontSize"), "21px"),
    "--tine-content-font": ("Content", (WORDS, "fontFamily"), "Content"),
    "--tine-editable-font": ("Editable, var(--tine-editable-emoji-font)", (WORDS, "fontFamily"), "Editable, Twemoji"),
    "--tine-mono-font": ("Mono", (one(".cm-content .mark.Code"), "fontFamily"), "Mono"),
    "--ls-font-family": ("Family", (WORDS, "fontFamily"), "Family"),
    **{f"--guide-hue-{n}": ("123", ("document.body", f"--guide-{n}"), "hsl(123") for n in range(1, 7)},
}
# What belongs to parts that aren't built: comments, and a mark of an author at the edge (a name stands there).
NOT_YET = {"--tine-comment-highlight-bg", "--tine-comment-card-bg", "--tine-author-gutter", "--tine-author-icon-size"}


def seen(w, where):
    element, what, *behind = where
    style = f"getComputedStyle({element}, {json.dumps(behind[0]) if behind else 'null'})"
    return w.js(f"{style}.getPropertyValue({json.dumps(what)}).trim()" if what.startswith("--") else f"{style}[{json.dumps(what)}]")


@by_the_chapter
def test_every_name_of_the_chapter_is_here_or_said_to_be_missing():
    chapter = CHAPTER.read_text()
    told = next(line for line in chapter.splitlines() if "Names a stylesheet may set" in line) + next(line for line in chapter.splitlines() if "Logseq's colour variables" in line)
    names = {name for name in re.findall(r"`(--[a-z0-9-]+)`", told)}
    for of in ("--guide-hue-", "--guide-level-"):
        names |= {f"{of}{n}" for n in range(1, 7)}
    missing = names - set(COLOURS) - set(OTHERS) - NOT_YET - {"--tine-editable-emoji-font"}
    assert not missing, missing


@pytest.mark.parametrize("on", [":root", "html[data-colours]", "body"])
def test_each_colour_is_seen_where_it_belongs(apps, on):
    app = begin(apps, TEXT, **{CSS: "b { color: red }\n"})
    w = app.main
    app.wait(lambda: w.js(f"!!{EMBEDDED}"), "the embed")
    for n, (name, where) in enumerate(COLOURS.items()):
        colour = f"rgb({n + 1}, 2, 3)"
        write(app.graph, CSS, f"{on} {{ {name}: {colour} }}\n")
        expect(app, lambda: colour in seen(w, where) or seen(w, where), True, f"{name} on {on}")


def test_what_is_no_colour_works_too(apps):
    app = begin(apps, TEXT, **{CSS: "b { color: red }\n"})
    w = app.main
    for name, (value, where, wanted) in OTHERS.items():
        write(app.graph, CSS, f":root {{ {name}: {value} }}\n")
        if wanted is None:
            w.js(f"document.documentElement.dataset.wide = '{str('wide' in name).lower()}', 0")
            width = lambda: w.js("(() => { const s = getComputedStyle(document.querySelector('.cm-scroller')); return Math.round(document.querySelector('.cm-scroller').clientWidth - parseFloat(s.paddingLeft) - parseFloat(s.paddingRight)) })()")
            expect(app, width, int(value[:-2]), name)
        else:
            expect(app, lambda: wanted in seen(w, where) or seen(w, where), True, name)


def test_the_stronger_name_and_each_ones_own_choice(apps):
    app = begin(apps, TEXT, **{CSS: ":root { --tine-tag-color: rgb(1, 2, 3); --ls-tag-text-color: rgb(4, 5, 6); --guide-color: rgb(7, 8, 9); --guide-level-2: rgb(10, 11, 12) }\n"})
    w = app.main
    assert seen(w, COLOURS["--ls-tag-text-color"]) == "rgb(1, 2, 3)", "Tine's name before Logseq's"
    assert [seen(w, ("document.body", f"--guide-{n}")) for n in (1, 2, 3)] == ["rgb(7, 8, 9)", "rgb(10, 11, 12)", "rgb(7, 8, 9)"]
    write(app.graph, CSS, ".mark.Code { color: var(--ls-link-text-color) }\n")
    expect(app, lambda: seen(w, COLOURS["--ls-page-inline-code-color"]), seen(w, COLOURS["--ls-link-text-color"]), "a sheet can read them")


HELD = """(() => [...document.querySelectorAll('*')].filter((e) => getComputedStyle(e).scrollMarginTop === '7px')
  .map((e) => e.closest('.column') ? 'notes' : e.localName))()"""


def test_rules_hold_in_the_notes_and_nowhere_else(apps):
    """whatever is open over them, or beside them"""
    app = begin(apps, TEXT, **{CSS: "* { scroll-margin-top: 7px }\n"})
    w = app.main
    of_the_page = lambda: sorted(set(w.js(HELD)))
    expect(app, of_the_page, ["body", "html", "notes"], "at the start")
    opens = {
        "the settings": ("ctrl+comma",), "the search": ("ctrl+k",), "the list of commands": ("ctrl+shift+p",), "the help": ("F1",), "finding": ("ctrl+f",),
    }
    for what, keys in opens.items():
        w.press(*keys)
        over = app.wait(lambda: w.js("[...document.querySelectorAll('[data-over]')].filter((o) => o.checkVisibility()).map((o) => o.dataset.over)"), what)
        assert over and of_the_page() == ["body", "html", "notes"], f"{what}: {of_the_page()}"
        w.press("Escape")
        app.wait(lambda: not w.js("[...document.querySelectorAll('[data-over=layer], [data-over=find]')].some((o) => o.checkVisibility())"), f"{what} has gone")
    w.click(".cm-content", text="parent", button=3)
    app.wait(lambda: w.js("!!document.querySelector('[role=menu]')"), "a menu")
    assert of_the_page() == ["body", "html", "notes"]
    w.press("Escape")
    end_of(w, "last")
    app.type(" [[Fe")
    app.wait(lambda: w.js("!!document.querySelector('[data-over=completing]')"), "names to choose from")
    assert of_the_page() == ["body", "html", "notes"]


@pytest.mark.parametrize("text", [".tag, b::before, [title=\"a,b\"] { color: rgb(1, 2, 3) }\nspan { color: rgb(1, 2, 3) }\n", "@font-face { font-family: Far; src: url(x.woff2) }\n@media all { @keyframes turns { to { rotate: 9deg } } span, a { color: rgb(1, 2, 3) } }\n"])
def test_what_a_scope_can_not_hold(apps, text):
    app = begin(apps, TEXT, **{CSS: text + "span { animation: turns 1s }\n"})
    w = app.main
    assert seen(w, (one(".cm-content .mark.Tag"), "color")) == "rgb(1, 2, 3)"
    assert not w.js("[...document.querySelectorAll('span, a')].some((e) => !e.closest('.column') && getComputedStyle(e).color === 'rgb(1, 2, 3)')"), "not outside the notes"
    if "font-face" in text:
        assert w.js("[...document.fonts].some((f) => f.family.includes('Far'))"), "a font is of the whole page"
        app.wait(lambda: w.js("document.getAnimations().some((a) => a.animationName === 'turns')"), "and a movement")


PARTS = {"h1": "Large", "a": "Ferry/North", "strong": "bold", "em": "slanted", "del": "gone", "code": "code", "mark": "bright", "blockquote": "said by another", "pre": "made = 1"}


def test_parts_of_a_note_go_by_what_they_are_on_the_web(apps):
    """a sheet made for pages of the web, or for Logseq, finds them; the rest of the window has such elements too, and stays"""
    block = "- first\n- # Large\n- a [[Ferry/North]] **bold** *slanted* ~~gone~~ `code` ==bright== #Tagged [web](https://example.org)\n- > said by another\n- ```\n  made = 1\n  ```\n- last\n"
    app = begin(apps, block, **{CSS: "b { color: red }\n"})
    w = app.main
    has = lambda tag, text: f"[...document.querySelectorAll('.cm-content {tag}')].find((e) => e.textContent.includes({json.dumps(text)}))"
    for n, (tag, text) in enumerate(PARTS.items()):
        app.wait(lambda: w.js(f"!!{has(tag, text)}"), f"{text} is a {tag}")
        write(app.graph, CSS, f"{tag} {{ color: rgb({n + 1}, 2, 3) }}\n")
        expect(app, lambda: w.js(f"getComputedStyle({has(tag, text)}).color"), f"rgb({n + 1}, 2, 3)", tag)
    for tag in ("strong", "em", "code"):
        assert w.js(f"getComputedStyle({has(tag, PARTS[tag])}).display") == "inline"
    write(app.graph, CSS, "h1 { color: rgb(9, 9, 9) }\n")
    expect(app, lambda: w.js("getComputedStyle(document.querySelector('.column .title')).color"), "rgb(9, 9, 9)", "the title is one, too")
    assert app.read(JOURNAL) == block


def test_the_hooks_of_the_chapter(apps):
    app = begin(apps, "- TODO task\n- TODO other\n- see [[Ferry/North]] and #Ferry and [web](https://example.org)\n  more\n- hers\n  tine.author:: Ada\n- hers too\n  tine.author:: Ada\n- \u0634\u0646\u0628\u0647\n")
    w = app.main
    there = lambda selector: w.js(f"document.querySelectorAll({json.dumps(selector)}).length")
    for selector in (".page-ref[data-ref='ferry/north']", ".tag[data-ref='ferry']", ".external-link", ".ls-block .block-task-checkbox", ".ls-block .block-marker", ".ls-block[dir=rtl]"):
        app.wait(lambda: there(f".cm-content {selector}"), selector)
    assert there(".cm-content .row.ls-block") == 6, "a block once, however many lines it has"
    assert w.js("document.documentElement.dataset.theme") in ("light", "dark")
    w.click(".tick")
    app.wait(lambda: there(".block-task-checkbox.just-toggled") and there(".block-marker.just-toggled"), "ticked by himself", 3)
    app.wait(lambda: not there(".just-toggled"), "for a moment")
    app.wait(lambda: "DONE task" in app.read(JOURNAL), "saved")
    write(app.graph, JOURNAL, app.read(JOURNAL).replace("TODO other", "DONE other"))
    app.wait(lambda: there(".tick[aria-checked=true]") == 2, "one is ticked elsewhere")
    assert not there(".just-toggled"), "not by himself"
    assert there(".authored[data-author=Ada]") == 2 and w.js("getComputedStyle(document.querySelector('.authored')).getPropertyValue('--author-color')")
    assert not there("html.tine-author-marks-off"), "only who has switched them off"
    assert there(".authored.author-run-continues:not(.author-run-continued)") == 1 and there(".authored.author-run-continued:not(.author-run-continues)") == 1


# What belongs to parts that aren't built (questions/Q-HOOKS.md).
HOOKS_NOT_YET = {"author-tinted", "author-chip", "agent", *(f"comment-{of}" for of in "group card in-thread quote quote-anchor header date composer popup-content".split())}


@by_the_chapter
def test_every_hook_of_the_chapter_is_tried_or_said_to_be_missing():
    here = pathlib.Path(__file__)
    chapter = CHAPTER.read_text()
    told = next(line for line in chapter.splitlines() if "Hooks a stylesheet may select" in line)
    hooks = {c for words in re.findall(r"`([^`]+)`", told) for c in re.findall(r"\.([a-z][a-z-]+)", words)}
    tried = here.read_text().split("def test_the_hooks_of_the_chapter")[1]
    missing = {hook for hook in hooks - HOOKS_NOT_YET if hook not in tried}
    assert len(hooks) > 15 and not missing, missing


@pytest.mark.parametrize("look", ["Light", "Dark"])
def test_the_root_says_how_dark_it_is(apps, look):
    from test_settings import press, show
    app = begin(apps, TEXT, **{CSS: "html[data-theme=light] .tag { color: rgb(1, 1, 1) } html[data-theme=dark] .tag { color: rgb(2, 2, 2) }\n"})
    w = app.main
    w.press("ctrl+comma")
    w.click(".settings aside button", text="Appearance")
    press(w, "Light or dark", look)
    expect(app, lambda: seen(w, (one(".cm-content .tag"), "color")), "rgb(1, 1, 1)" if look == "Light" else "rgb(2, 2, 2)", look)
