"""Keys and the list of commands (18, 101). Real presses, through the same window as the editor."""
from tinekit import *
from test_frame import begin, tabs, SMALL
from test_settings import CONFIG, show, press, scheme
import json, os, pathlib, re

import pytest
import x11


def dialog(w):
    return w.js("[...document.querySelectorAll('.dialog .box')].at(-1)?.innerText ?? ''")


def chips(w):
    return w.js("[...document.querySelectorAll('.shortcut kbd')].map((k) => k.innerText)")


def shortcuts(app, w, words=""):
    w.press("ctrl+shift+p")
    w.type("keyboard shortcuts")
    w.press("Return")
    app.wait(lambda: "Erase backwards" in dialog(w), "even the fixed keys are listed")
    if words:
        w.type(words)
        app.wait(lambda: w.js("document.activeElement.value") == words and "Erase backwards" not in dialog(w), "the list narrows")


def test_shortcuts_in_the_file_and_another_window(apps):
    old = '{:file/name-format :triple-lowbar ; mine\n :shortcuts {:go/search ["mod+k" "mod+shift+k"] :editor/bold false :unknown/x 12 :editor/italics true}}\n'
    app = begin(apps, SMALL, **{CONFIG: old})
    w = app.main
    other = second_window(app)
    shortcuts(app, other, "bold")
    shortcuts(app, w, "bold")
    app.wait(lambda: chips(w) == [], "only this command is left, and it has no key")
    assert "unknown/x" in dialog(w) and "Italic — Invalid" in dialog(w)
    add(app, w, "ctrl+u", "ctrl+j")
    expect(app, lambda: app.read(CONFIG), old.replace("false", '"mod+u mod+j"'), "only the requested key")
    app.wait(lambda: "Ctrl+U Ctrl+J" in dialog(other), "the second window follows")
    other.press("Escape")
    in_text(other, "two", count=2)
    other.press("ctrl+u", "ctrl+j")
    has(app, ["one [[Ferry]]", "**two**", "three"])
    other.press("ctrl+z")
    has(app, ["one [[Ferry]]", "two", "three"])
    shortcuts(app, other, "bold")
    (app.graph / CONFIG).write_text(old.replace("false", '"mod+l"'))
    for window in (w, other):
        app.wait(lambda: "Ctrl+L" in dialog(window) and "Ctrl+U" not in dialog(window), "the outside change")
    w.click(".shortcut button", text="Restore defaults")
    app.wait(lambda: "Ctrl+B" in dialog(other), "the default holds again")
    app.wait(lambda: ":editor/bold" not in app.read(CONFIG), "removed")
    assert ":unknown/x 12 :editor/italics true" in app.read(CONFIG)


def test_the_keys_of_a_logseq_user_as_logseq_writes_them(apps):
    """its names for keys, `[]` for none, a key of a Mac, commands that only it has (Logseq's shortcut/utils.cljs, components/shortcut.cljs)"""
    old = """{:shortcuts
 {:editor/new-block "enter" ; as it was
  :go/backward "ctrl+open-square-bracket"
  :go/forward []
  :go/home "mod+pg-up"
  :editor/bold ["mod+u" "meta+b"]
  :ui/toggle-brackets "mod+c mod+b"}}
"""
    app = begin(apps, SMALL, **{CONFIG: old})
    w = app.main
    w.click(".mark.PageLink")
    expect(app, lambda: tabs(w), ["*Ferry"], "followed")
    w.press("ctrl+bracketleft")
    expect(app, lambda: tabs(w), ["*Journals"], "back, by the key as Logseq writes it")
    w.press("ctrl+bracketright")
    still(app)
    assert tabs(w) == ["*Journals"], "all keys of this were taken away"
    shortcuts(app, w, "bold")
    expect(app, lambda: chips(w), ["Ctrl+U", "Meta+B"], "both hold")
    said = dialog(w)
    assert "ui/toggle-brackets" in said
    assert "meta+b" not in said and "Invalid" not in said and "Fixed" not in said, "what Logseq writes is nothing to be told of"
    w.click("button[aria-label='Remove Ctrl+U']")
    add(app, w, "ctrl+Next")  # Page Down
    expect(app, lambda: app.read(CONFIG), old.replace('"mod+u" "meta+b"', '"meta+b" "mod+pg-down"'), "Logseq can read it, and the Mac's key stays")


def test_a_key_with_meta_does_what_he_bound_it_to(apps):
    """the Windows key; whether the system keeps one of its own nobody can know, and a press that comes isn't kept"""
    old = '{:shortcuts {:editor/move-block-up "meta+up" :editor/move-block-down ["alt+shift+down" "meta+down"] :editor/bold ["mod+b" "meta+j"]}}'
    app = begin(apps, SMALL, **{CONFIG: old})
    w = app.main
    first, second, third = "one [[Ferry]]", "two", "three"
    end_of(w, "three")
    w.press("Super_L+Up")
    has(app, [first, third, second])
    app.screen.hold("Super_L", True)
    for key in ("Up", "Down", "Down"):
        w.press(key)
    app.screen.hold("Super_L", False)
    has(app, [first, second, third])
    w.press("Super_L+Up")
    has(app, [first, third, second])
    w.press("ctrl+z")
    has(app, [first, second, third])
    # nothing that he hasn't bound, and no letter; and Super by itself leaves nothing behind
    for key in "acvxzbuy":
        w.press("Super_L+" + key)
    nothing = [f"{held}Super_L+{key}" for held in ("", "ctrl+", "alt+") for key in ("Delete", "Return", "BackSpace", "Tab", "a")]
    w.press("Left", *nothing, "Right")
    w.press("Super_L", "Super_L+Shift_L+z", "Super_L")
    w.type("x")
    has(app, [first, second, "threex"])
    w.press("ctrl+f")
    app.wait(lambda: w.value(".find-bar input") is not None, "the field")
    w.type("one")
    w.press("Left", *nothing)
    w.type("!")
    expect(app, lambda: w.value(".find-bar input"), "on!e", "nor in a field")
    w.press("Escape")
    # let go elsewhere: the menu of the desktop has come over the window
    other = second_window(app)
    in_text(w, "threex")
    app.screen.hold("Super_L", True)
    if os.environ.get("APP_SCREEN") != "wayland":  # there KWin moves a window by that
        in_text(other, "threex")
    app.screen.hold("Super_L", False)
    end_of(w, "threex")
    w.type("y")
    has(app, [first, second, "threexy"])
    shortcuts(app, other, "move-block-up")
    assert chips(other) == ["Meta+↑"] and "don’t work here" not in dialog(other)
    add(app, other, "Super_L+Shift_L+Up")
    app.wait(lambda: chips(other) == ["Meta+↑", "Meta+Shift+↑"], "pressed, it is bound")
    end_of(w, "threexy")
    w.press("Super_L+Shift_L+Up")
    has(app, [first, "threexy", second])


def test_by_the_keyboard_alone_the_place_in_the_list_stays(apps):
    app = begin(apps, SMALL)
    w = app.main
    on = lambda: w.js("[document.activeElement.ariaLabel ?? document.activeElement.innerText, document.activeElement.closest('.shortcut')?.getAttribute('aria-label')]")
    shortcuts(app, w, "editor/bold")
    w.press("Down", "Tab", "Tab", "space")  # past the plus and the key itself
    app.wait(lambda: chips(w) == [], "taken away")
    assert on() == ["Record", "Bold"]
    w.press("Tab", "space")
    app.wait(lambda: "Ctrl+B" in dialog(w), "the default is back")
    assert on() == ["Record", "Bold"]


def test_tab_without_a_command_never_leaves_the_text(apps):
    app = begin(apps, SMALL, **{CONFIG: '{:shortcuts {:editor/indent "mod+u" :editor/outdent false}}'})
    w = app.main
    end_of(w, "two")
    w.press("Tab")
    w.type("a")
    w.press("shift+Tab")
    w.type("b")
    has(app, ["one [[Ferry]]", "twoab", "three"])
    w.press("ctrl+u")
    has(app, ["one [[Ferry]]", "  twoab", "three"])


def test_tab_goes_on_between_buttons_when_indent_has_another_key_too(apps):
    app = begin(apps, SMALL, **{CONFIG: '{:shortcuts {:editor/indent ["tab" "mod+u"]}}'})
    w = app.main
    w.click(".mark.PageLink")
    expect(app, lambda: tabs(w), ["*Ferry"], "a page without a cursor")
    on = "document.activeElement.outerHTML.slice(0, 200)"
    w.js("document.querySelector('.side.left button').focus()")
    before = w.js(on)
    w.press("Tab")
    app.wait(lambda: w.js(on) != before, "the focus goes on")
    w.press("ctrl+u")
    app.wait(lambda: any("needs the cursor" in line for line in notices(w)), "a key of his own says why it does nothing")


def test_an_unreadable_map_stays_untouched_until_repaired(apps):
    old = '{:shortcuts ["mod+q"] ; handwritten\n}\n'
    app = begin(apps, SMALL, **{CONFIG: old})
    w = app.main
    shortcuts(app, w, "bold")
    assert ":shortcuts" in dialog(w) and CONFIG in dialog(w) and "Ctrl+B" in dialog(w)
    assert w.js("document.querySelector('.shortcut button') === null")
    assert app.read(CONFIG) == old
    (app.graph / CONFIG).write_text('{:shortcuts {:editor/bold ("mod+u")}}')
    app.wait(lambda: w.js("!!document.querySelector('.shortcut .adds')") and "Ctrl+U" in dialog(w), "a valid list works again")
    w.click(".shortcut .adds")
    w.press("ctrl+j")
    (app.graph / CONFIG).write_text(old)
    app.wait(lambda: "Start again" in dialog(w), "the file changed during recording")
    assert w.js("document.querySelector('.record .yes').disabled")
    w.press("Return", "Return", "Escape")
    still(app)
    assert app.read(CONFIG) == old


def test_t_and_t_t_in_file_order_and_in_text(apps):
    short, long = ':ui/toggle-left-sidebar "t"', ':ui/toggle-settings "t t"'
    config = lambda first, second: "{:shortcuts {" + first + " " + second + "}}"
    app = begin(apps, SMALL, **{CONFIG: config(long, short)})
    w = app.main
    shortcuts(app, w, "toggle-left-sidebar")
    assert "T T belongs to" in dialog(w)
    w.press("Escape")
    end_of(w, "two")
    w.type("tt")
    has(app, ["one [[Ferry]]", "twott", "three"])
    w.press("ctrl+f")
    app.wait(lambda: w.value(".find-bar input") is not None, "the field")
    w.type("tt")
    expect(app, lambda: w.value(".find-bar input"), "tt", "the field keeps both letters")
    w.press("Escape", "Escape", "Escape", "t", "t")
    app.wait(lambda: "Light or dark" in dialog(w), "the earlier long sequence wins")
    w.press("Escape")
    shortcuts(app, w, "toggle-left-sidebar")
    (app.graph / CONFIG).write_text(config(short, long))
    app.wait(lambda: "Overrides T T" in dialog(w), "reordering the file changes the winner")
    w.press("Escape")
    app.wait(lambda: not dialog(w) and "cm-content" in w.js("document.activeElement.className"), "the text has the keys again")
    w.press("t")  # a letter pressed before one sees where it goes is no command
    app.wait(lambda: not w.js("!!document.querySelector('.side.left .rows')?.checkVisibility()"), "the short key wins immediately")


def test_the_list_in_light_and_dark(apps):
    app = begin(apps, SMALL, **{CONFIG: '{:shortcuts {:editor/bold ["mod+b" "Ctrl+K"]}}'})
    w = app.main
    for look in ("Light", "Dark"):
        show(app, w, "Light or dark")
        press(w, "Light or dark", look)
        expect(app, lambda: scheme(w), look.lower(), "the colours changed")
        w.press("Escape", "Escape", "Escape", "g", "s")
        app.wait(lambda: "Fixed keys" in dialog(w), "the file-graph shortcut opens the list")
        if look == "Dark":
            w.type("ctrl+k")
            app.wait(lambda: "Fixed keys" not in dialog(w), "both claims on one key")
        assert "Overrides Ctrl+K" in dialog(w) and "belongs to Bold" in dialog(w)
        if folder := os.environ.get("PICTURES"):
            w.settle()
            time.sleep(0.35)  # allow paint for the picture
            app.picture(pathlib.Path(folder) / (look.lower() + ".png"))
        w.press("Escape")


def test_record_and_see_a_clash_before_saving(apps):
    app = begin(apps, SMALL)
    w = app.main
    shortcuts(app, w, "bold")
    assert "Ctrl+B" in dialog(w)
    w.click(".shortcut .adds")
    w.press("ctrl+k")
    app.wait(lambda: "Search or go to a page" in dialog(w), "who would lose the key")
    if folder := os.environ.get("PICTURES"):
        time.sleep(0.35)  # let the compositor catch up for the screenshot without sending Pause
        app.picture(pathlib.Path(folder) / "record.png")
    w.press("ctrl+u", "g")
    app.wait(lambda: "Ctrl+K Ctrl+U G" in dialog(w), "one after another")
    w.press("Escape", "Escape")
    saved(app)
    assert outline(app.read(JOURNAL)) == ["one [[Ferry]]", "two", "three"]
    assert app.read(CONFIG) is None


def test_a_missed_second_letter_cannot_begin_another_command(apps):
    app = begin(apps, SMALL)
    w = app.main
    w.click(".mark.PageLink")
    expect(app, lambda: tabs(w), ["*Ferry"], "a page without a cursor")
    w.press("g", "g", "j")
    still(app)
    assert tabs(w) == ["*Ferry"]
    w.press("Escape", "g", "j")
    expect(app, lambda: tabs(w), ["*Journals"], "Escape ends the word")


def add(app, w, *keys):
    before = dialog(w)
    w.click(".shortcut .adds")
    app.wait(lambda: "Enter finishes" in dialog(w), "listening")
    w.press(*keys, "Return", "Return")  # a click after keys would send the driver's Pause as another key
    app.wait(lambda: "Enter finishes" not in dialog(w) and dialog(w) != before, "the graph accepted the shortcut")


def test_two_bindings_a_word_and_a_chord(apps):
    app = begin(apps, SMALL)
    w = app.main
    shortcuts(app, w, "toggle-settings")
    for left in (1, 0):
        w.click(".shortcut .key .picture")
        app.wait(lambda: len(chips(w)) == left, "one binding fewer")
    add(app, w, "ctrl+u", "ctrl+j", "ctrl+p")
    add(app, w, "u", "i")
    w.press("Escape")
    in_text(w, "two", at=(1, 0.5))
    w.type("ui")
    w.press("ctrl+u")
    w.type("i")
    w.press("ctrl+j", "ctrl+p")
    w.press("Escape", "Escape")
    has(app, ["one [[Ferry]]", "twouii", "three"])
    w.press("ctrl+u", "ctrl+j", "ctrl+p")
    app.wait(lambda: "Light or dark" in dialog(w), "a three-key command")
    w.press("Escape", "u", "i")
    app.wait(lambda: "Light or dark" in dialog(w), "two plain letters with no cursor")


def test_settings_clash_priority_key_labels_and_restore(apps):
    app = begin(apps, SMALL)
    w = app.main
    show(app, w, "shortcuts")
    w.click(".settings .extra", text="Keyboard shortcuts")
    app.wait(lambda: "Erase backwards" in dialog(w), "the shortcut list")
    w.type("toggle-left-sidebar")
    add(app, w, "ctrl+k")
    assert "Overrides Ctrl+K" in dialog(w)
    w.press("Escape", "Escape")
    app.wait(lambda: "Ctrl+K" in w.js("document.querySelector('.left [aria-label*=sidebar]').title"), "button follows")
    w.press("ctrl+k")
    app.wait(lambda: not w.js("!!document.querySelector('.side.left .rows')?.checkVisibility()"), "custom wins over default")
    shortcuts(app, w, "toggle-settings")
    add(app, w, "ctrl+k")
    assert "belongs to Show or hide the left sidebar" in dialog(w)
    w.press("Escape", "ctrl+k")
    app.wait(lambda: w.js("!!document.querySelector('.side.left .rows')?.checkVisibility()"), "the earlier one wins")
    shortcuts(app, w, "toggle-left-sidebar")
    w.click(".shortcut button", text="Restore defaults")
    w.press("Escape", "ctrl+k")
    app.wait(lambda: "Light or dark" in dialog(w), "the next one now wins")


def test_a_shorter_binding_cannot_hide_an_earlier_sequence(apps):
    app = begin(apps, SMALL)
    w = app.main
    shortcuts(app, w, "toggle-settings")
    add(app, w, "ctrl+u", "ctrl+j")
    w.press("Escape")
    shortcuts(app, w, "toggle-left-sidebar")
    add(app, w, "ctrl+u")
    assert "Ctrl+U Ctrl+J belongs to" in dialog(w)
    w.press("Escape", "ctrl+u", "ctrl+j")
    app.wait(lambda: "Light or dark" in dialog(w), "the longer sequence won")
    w.press("Escape")
    end_of(w, "two")
    w.type("!")
    w.press("ctrl+u", "ctrl+z")
    has(app, ["one [[Ferry]]", "two", "three"])
    w.type("?")
    has(app, ["one [[Ferry]]", "two?", "three"])


def test_text_and_fixed_keys_in_the_recorder(apps):
    app = begin(apps, SMALL)
    w = app.main
    shortcuts(app, w, "bold")
    w.click(".shortcut .adds")
    w.press("BackSpace")
    app.wait(lambda: "Fixed key" in dialog(w), "it says why")
    assert w.js("document.querySelector('.record .yes').disabled")
    w.press("Escape", "Escape")
    saved(app)
    assert app.read(JOURNAL) == SMALL


def test_record_on_several_layouts(apps):
    app = begin(apps, SMALL)
    w = app.main
    shortcuts(app, w, "bold")
    for layout, variant, code, key in [("ru", "", 45, "K"), ("ru", "", 60, "."), ("ru", "", 34, "["), ("il", "", 47, ";"), ("de", "", 20, "ß"), ("gr", "", 45, "K"), ("il", "", 45, "K"),
                                       ("fr", "", 24, "A"), ("us", "dvorak", 42, "I")]:
        w.click(".shortcut .adds")
        app.wait(lambda: "Enter finishes" in dialog(w), "record")
        app.screen.layout(layout, variant)
        for k, down in [(37, True), (code, True), (code, False), (37, False)]:
            app.screen._key(k, down)
        x11.L.XSync(app.screen.x.d, 0)
        expect(app, lambda: w.text(".record kbd"), "Ctrl+" + key, layout + variant)
        w.press("Escape")
        app.wait(lambda: "Enter finishes" not in dialog(w), "recording cancelled")


def test_an_edit_in_the_middle_ends_a_sequence(apps):
    app = begin(apps, SMALL)
    w = app.main
    shortcuts(app, w, "toggle-settings")
    add(app, w, "ctrl+u", "ctrl+j")
    w.press("Escape")
    end_of(w, "two")
    w.press("ctrl+u", "BackSpace", "ctrl+j")
    w.type("!")
    has(app, ["one [[Ferry]]", "tw!", "three"])
    assert not dialog(w)


ALTGR, SHIFT, LEFT_ALT = 108, 50, 64


def with_held(app, code, *held):
    """a key by its place, as the layout set last has it"""
    for k in held:
        app.screen._key(k, True)
    app.screen._key(code, True)
    app.screen._key(code, False)
    for k in reversed(held):
        app.screen._key(k, False)
    x11.L.XSync(app.screen.x.d, 0)


# by place: q 24, e 26, a 38, s 39, f 41, v 55, 7 to 0 from 16 on
@pytest.mark.parametrize("name, signs", [
    ("de", [("@", 24), ("€", 26), ("]", 18)]),
    ("pl", [("ą", 38), ("ę", 26), ("ś", 39), ("Ą", 38, SHIFT)]),
    ("cz", [("@", 55), ("€", 26), ("]", 42)]),
    ("fr", [("€", 26), ("@", 19), ("]", 20)]),
])
def test_what_altgr_writes_is_text(apps, name, signs):
    """in a row, while a sequence of keys waits, in a dialog's field and with no cursor"""
    app = begin(apps, SMALL)
    w = app.main
    shortcuts(app, w, "toggle-settings")
    add(app, w, "ctrl+u", "ctrl+j")
    w.press("Escape")
    end_of(w, "two")
    app.screen.layout(name)
    word = "".join(sign for sign, *_ in signs)
    for _, code, *held in signs:
        with_held(app, code, ALTGR, *held)
    has(app, ["one [[Ferry]]", "two" + word, "three"])
    for _, code, *held in signs:
        w.press("ctrl+u")
        with_held(app, code, ALTGR, *held)
        w.press("ctrl+j")
    has(app, ["one [[Ferry]]", "two" + word * 2, "three"])
    assert not dialog(w)
    w.press("ctrl+f")
    app.wait(lambda: w.value(".find-bar input") is not None, "the field")
    for _, code, *held in signs:
        with_held(app, code, ALTGR, *held)
    expect(app, lambda: w.value(".find-bar input"), word, "in a field")
    w.press("Escape", "Escape", "Escape")
    for _, code, *held in signs:
        with_held(app, code, ALTGR, *held)
    app.wait(lambda: any("cursor" in line for line in notices(w)), "a letter with no cursor is a letter")
    has(app, ["one [[Ferry]]", "two" + word * 2, "three"])
    end_of(w, "three")
    with_held(app, {"fr": 24}.get(name, 38), LEFT_ALT)
    w.type("x")
    has(app, ["one [[Ferry]]", "two" + word * 2, "xthree"])


def test_an_assigned_letter_is_text_in_find(apps):
    app = begin(apps, SMALL)
    w = app.main
    shortcuts(app, w, "replace-in-page")
    add(app, w, "t")
    w.press("Escape", "ctrl+f")
    app.wait(lambda: w.value(".find-bar input") is not None, "the find field")
    w.type("two")
    expect(app, lambda: w.value(".find-bar input"), "two", "letters stay in the field")
    assert w.js("document.querySelectorAll('.find-bar input[type=text]').length") == 1


def test_palette_menu_and_key_agree_and_undo_returns_the_cursor(apps):
    app = begin(apps, SMALL)
    w = app.main
    end_of(w, "two")
    shortcuts(app, w, "editor/indent")
    add(app, w, "ctrl+u")
    w.click("button[aria-label='Remove Tab']")
    w.press("Escape", "ctrl+shift+p")
    w.type("indent")
    expect(app, lambda: w.text("[role=option][aria-selected=true] kbd"), "Ctrl+U", "the palette")
    w.press("Escape", "Escape")
    in_text(w, "two", button=3)
    w.click("[role=menuitem]", text="Move or sort…")
    expect(app, lambda: w.js("""[...document.querySelectorAll('[role=menuitem]')].find(
        b => b.querySelector('span')?.innerText === 'Indent')?.querySelector('kbd')?.innerText"""), "Ctrl+U", "the menu")
    w.press("Escape")
    end_of(w, "two")
    w.press("ctrl+u")
    has(app, ["one [[Ferry]]", "  two", "three"])
    w.press("ctrl+z")
    has(app, ["one [[Ferry]]", "two", "three"])
    w.type("!")
    has(app, ["one [[Ferry]]", "two!", "three"])


def test_a_click_on_a_key_records_another_in_its_place(apps):
    app = begin(apps, SMALL, **{CONFIG: '{:shortcuts {:editor/bold ["mod+b" "mod+j"]}}'})
    w = app.main
    shortcuts(app, w, "bold")
    assert chips(w) == ["Ctrl+B", "Ctrl+J"]
    w.click(".shortcut .key button")
    app.wait(lambda: "Enter finishes" in dialog(w), "listening")
    w.press("ctrl+u", "Return", "Return")
    app.wait(lambda: chips(w) == ["Ctrl+J", "Ctrl+U"], "the other one stays")
    expect(app, lambda: app.read(CONFIG), '{:shortcuts {:editor/bold ["mod+j" "mod+u"]}}', "in the file")


# The signs that a key bears alone or with Shift, without AltGr and without waiting for a letter; only those that every board of the country has.
SIGNS = {"us": "`~!@#$%^&*()-_=+[]{}\\|;:'\",<.>/?", "cs": ";+=)-,.%/(\"!'_:?", "de": "+#<,.-!\"$%&/()=?*'>;:_", "fr": "&\"'(-_)=$*<,;:!+%>?./", "es": "'+<,.-!\"$%&/()=?*>;:_"}
ABOVE = {",": "<", ".": ">", "/": "?", ";": ":", "'": '"', "[": "{", "]": "}", "\\": "|", "-": "_", "=": "+", "`": "~"}


@pytest.mark.parametrize("land", SIGNS)
def test_every_command_with_keys_has_one_that_can_be_typed_there(land):
    """no app: the list of the defaults, as it is written. A sign that needs AltGr can't be typed with Ctrl."""
    here = pathlib.Path(__file__).resolve().parents[3] / "ui/src/shell/commands"
    listed = [found for file in sorted(here.glob("*.ts")) for found in re.findall(r'name: "([^"]+)", keys: \[((?:"(?:[^"\\]|\\.)*"(?:, )?|\.\.\.\w+(?:, )?)*)\]', file.read_text())]
    assert len(listed) > 100
    def typed(key):
        *held, sign = key.split("+")
        return len(sign) > 1 or sign.isalnum() or (ABOVE[sign] if "shift" in held else sign) in SIGNS[land]
    lost = {name: keys for name, keys in listed if keys and "..." not in keys and not any(all(map(typed, one.split())) for one in json.loads(f"[{keys}]"))}
    assert not lost
