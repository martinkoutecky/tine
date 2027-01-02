"""What a plugin adds is a command like Tine's own, and comes and goes while Tine runs: in the list of all, at `/`, in search, in
Help, on the page of keys and by a key. Each plugin runs in its hidden web view; switching it on again is another release."""
import json

import pytest

from test_keys import add, chips, dialog, shortcuts
from test_plugin_door import LIBRARY, switch_on
from test_plugins import Door, with_door
from test_settings import CONFIG
from tinekit import *

pytestmark = pytest.mark.needs("window")

TEXT = "- first\n- second\n- third\n"
# adds these commands, and each writes its name onto the block it was chosen for
OFFERS = LIBRARY + """
send({ Adds: %s.map(([name, label]) => ({ Command: { name, label } })) });
hears((line) => { const { Pressed } = JSON.parse(line);
  if (Pressed) send({ Change: { number: 1, press: Pressed.press, what: { SetProperty: { page: Pressed.on.page, block: Pressed.on.block, name: "did", value: Pressed.command } }, seen: null } }); });
"""
MARK, WATER = ["mark", "Mark the habit"], ["water", "Water the plants"]


def offers(door, *commands, of="Habits"):
    switch_on(door, of, OFFERS % json.dumps(commands))


def options(w):
    return w.js("[...document.querySelectorAll('[role=option]')].map((o) => o.querySelector('span')?.textContent)")


def in_palette(app, w, words, there=True):
    """opens the list of all commands until this one is in it, or is no more"""

    def looks():
        w.press("ctrl+shift+p")
        app.wait(lambda: w.js("!!document.activeElement.closest('.picker')"), "the list")
        w.type(words)
        app.wait(lambda: w.js("document.activeElement.value") == words, "typed")
        if (words in options(w)) == there:
            return True
        w.press("Escape")  # once: a second one leaves the text
        return False

    app.wait(looks, f"{words}: {there}")


def did(name, block="second", more=""):
    return TEXT.replace(block, f"{block}{more}\n  did:: {name}")


def says(app, w, text):
    app.wait(lambda: text in w.text(), text)


def test_an_open_list_and_a_command_that_goes(apps):
    app, door = with_door(apps, TEXT)
    w = app.main
    offers(door, MARK, WATER)
    end_of(w, "second")
    in_palette(app, w, MARK[1])
    w.press("Return")
    expect(app, lambda: app.read(JOURNAL), did("mark"), "done where he is")
    w.press("ctrl+z")
    expect(app, lambda: app.read(JOURNAL), TEXT, "one Undo")
    in_palette(app, w, MARK[1])
    offers(door, ["mark", "Mark it twice"])  # the list stands open
    time.sleep(2)
    assert MARK[1] in options(w), "what he reads stays"
    w.press("Return")
    expect(app, lambda: app.read(JOURNAL), did("mark"), "by its name it is there still")
    w.press("ctrl+z")
    expect(app, lambda: app.read(JOURNAL), TEXT, "one Undo")
    in_palette(app, w, "Mark it twice")
    w.press("Escape")
    in_palette(app, w, WATER[1], there=False)
    w.press("Escape")
    in_palette(app, w, "Mark it twice")
    door._wishes("SwitchOff", "Habits")
    time.sleep(1)
    w.press("Return")
    says(app, w, "No plugin offers “Habits/mark” now.")
    w.type("x")
    expect(app, lambda: app.read(JOURNAL), TEXT.replace("second", "secondx"), "he goes on where he was")


def test_at_the_slash(apps):
    app, door = with_door(apps, TEXT)
    w = app.main
    offers(door, MARK)
    end_of(w, "second")
    in_palette(app, w, MARK[1])
    w.press("Escape")
    w.type(" /mark")
    app.wait(lambda: options(w) == [MARK[1]], "offered where he writes")
    w.press("Return")
    expect(app, lambda: app.read(JOURNAL), did("mark", more=" "), "done, and what he typed for it is gone")
    w.type("!")
    expect(app, lambda: app.read(JOURNAL), did("mark", more=" !"), "the cursor stays")
    w.type(" /mark")
    app.wait(lambda: options(w) == [MARK[1]], "offered again")
    expect(app, lambda: app.read(JOURNAL), did("mark", more=" ! /mark"), "his letters are there: the list is asked for no more")
    door._wishes("SwitchOff", "Habits")
    time.sleep(1)
    w.press("Return")
    says(app, w, "No plugin offers “Habits/mark” now.")
    expect(app, lambda: app.read(JOURNAL), did("mark", more=" ! /mark"), "nothing he typed is taken away")
    w.press("BackSpace")
    app.wait(lambda: MARK[1] not in options(w), "offered no more")


def test_a_key_of_his_own_over_going_and_coming_and_a_restart(apps):
    app, door = with_door(apps, {JOURNAL: TEXT, CONFIG: "{:a 1}\n"})
    w = app.main
    offers(door, MARK)
    in_palette(app, w, MARK[1])
    w.press("Escape")
    shortcuts(app, w, "habits")  # found by its name, which stays when its words are gone
    add(app, w, "ctrl+u")
    app.wait(lambda: '{:tine-plugin.Habits/mark "mod+u"}' in app.read(CONFIG), "a name that Logseq can read")
    door._wishes("SwitchOff", "Habits")  # the page of keys stands open
    app.wait(lambda: "Its plugin does not offer it now" in dialog(w), "the row says so")
    offers(door, MARK)
    app.wait(lambda: "Its plugin does not offer it now" not in dialog(w) and chips(w) == ["Ctrl+U"], "and is as before")
    w.press("Escape")
    end_of(w, "second")
    w.press("ctrl+u")
    expect(app, lambda: app.read(JOURNAL), did("mark"), "by the key")
    w.press("ctrl+z")
    expect(app, lambda: app.read(JOURNAL), TEXT, "one Undo")
    assert app.close() == 0

    door = Door()
    app = boot(apps, app.graph, home=app.home, TINE_TEST_PLUGINS=str(door.port))
    w = app.main
    app.wait(lambda: "second" in w.text(), "the page")
    end_of(w, "second")
    w.press("ctrl+u")
    says(app, w, "No plugin offers “Habits/mark” now.")
    shortcuts(app, w, "habits")
    assert chips(w) == ["Ctrl+U"] and "Its plugin does not offer it now" in dialog(w)
    w.press("Escape")
    offers(door, MARK)
    end_of(w, "second")
    in_palette(app, w, MARK[1])
    assert w.text("[role=option][aria-selected=true] kbd") == "Ctrl+U"
    w.press("Escape")
    w.press("ctrl+u")
    expect(app, lambda: app.read(JOURNAL), did("mark"), "his key has waited for it")


def test_between_two_keys_that_belong_together(apps):
    app, door = with_door(apps, {JOURNAL: TEXT, CONFIG: '{:shortcuts {:tine-plugin.Habits/mark "mod+u mod+j" :editor/bold "mod+j"}}\n'})
    w = app.main
    offers(door, MARK)
    in_palette(app, w, MARK[1])
    w.press("Escape")
    end_of(w, "second")
    w.press("ctrl+u")
    offers(door, WATER, MARK)
    time.sleep(2)
    w.press("ctrl+j")
    expect(app, lambda: app.read(JOURNAL), did("mark"), "the second key is still the second")


def test_help_and_a_menu_stand_open(apps):
    app, door = with_door(apps, TEXT)
    w = app.main
    w.press("F1")
    app.wait(lambda: "Help" in dialog(w), "Help")
    w.type("habit")
    offers(door, MARK)
    app.wait(lambda: MARK[1] in dialog(w), "it comes into Help")
    door._wishes("SwitchOff", "Habits")
    app.wait(lambda: MARK[1] not in dialog(w), "and goes")
    w.press("Escape", "Escape")
    in_text(w, "second", button=3)
    app.wait(lambda: w.js("document.querySelectorAll('[role=menuitem]').length") > 1, "a menu")
    lines = w.js("[...document.querySelectorAll('[role=menuitem]')].map((l) => l.innerText)")
    offers(door, MARK)
    time.sleep(2)
    assert w.js("[...document.querySelectorAll('[role=menuitem]')].map((l) => l.innerText)") == lines, "it stands as it was"
    w.press("Escape")
    w.type("x")
    app.wait(lambda: "x" in app.read(JOURNAL), "he writes on")
    w.press("ctrl+k")
    w.type(MARK[1])
    app.wait(lambda: MARK[1] in options(w), "the search box has it too")


def test_a_key_of_a_command_that_is_gone_can_be_taken_away(apps):
    app = start(apps, {JOURNAL: TEXT, CONFIG: '{:a 1 :shortcuts {:tine-plugin.Habits/mark "mod+u"}}\n'})
    w = app.main
    shortcuts(app, w, "habits")
    assert chips(w) == ["Ctrl+U"] and "Also in the file" not in dialog(w)
    w.click("button[aria-label='Remove Ctrl+U']")
    app.wait(lambda: "tine-plugin" not in app.read(CONFIG), "nothing of it stays in the file")
    app.wait(lambda: "Habits/mark" not in dialog(w), "nor on the page")
