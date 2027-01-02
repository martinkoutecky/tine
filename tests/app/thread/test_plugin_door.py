"""The door of plugins (design/23-plugins.md) with real programs, each in its hidden web view, chosen in the real window: what a press
changes is one step, and whatever the program does, he types on and Tine closes. The cases one by one: crates/doors/src/plugins/tests.rs."""
import json, os, re, subprocess, sys, time

import pytest

from test_plugins import LOOPS, TIMES, num, with_door
from test_windows import web_processes
from tinekit import *

pytestmark = pytest.mark.needs("window")

TEXT = "- DONE first\n- second\n- third\n"
# what an author would write once for all his plugins
LIBRARY = """
const waits = new Map(); let last = 0;
const send = (line) => say(JSON.stringify(line));
const change = (press, what, seen = null) => new Promise((done, not) => { waits.set(++last, { press, done, not }); send({ Change: { number: last, press, what, seen } }); });
const answers = (is, how) => { for (const [number, one] of waits) if (is(number, one)) waits.delete(number), how(one); };
const set = ({ press, on }, name, value) => change(press, { SetProperty: { page: on.page, block: on.block, name, value } });
const adds = (label, pressed) => {
  send({ Adds: [{ Command: { name: "go", label } }] });
  hears((line) => { const { Pressed, Done, Refused, Over } = JSON.parse(line);
    if (Pressed) return pressed(Pressed);
    if (Done) answers((number) => number === Done.number, (one) => one.done());
    if (Refused) answers((number) => number === Refused.number, (one) => one.not(new Error(JSON.stringify(Refused.why))));
    if (Over) answers((_, one) => one.press === Over.press, (one) => one.not(new Error(JSON.stringify(Over.why)))); });
};
"""
DATES = LIBRARY + """
adds("Note the date it was done", async (press) => {
  if (press.on.says?.text.startsWith("DONE ")) await set(press, "finished", `[[${press.today.name}]]`);
});
"""


def switch_on(door, of, program, reads="Block", changes="Block"):
    door._wishes("SwitchOn", of, program=program, reads=reads, changes=changes)


def chooses(app, w, label="Go"):
    """its command, where he is, from the list of all commands"""

    def looks():
        w.press("ctrl+shift+p")
        app.wait(lambda: w.js("!!document.activeElement.closest('.picker')"), "the list")
        w.type(label)
        app.wait(lambda: w.js("document.activeElement.value") == label, "typed")
        if w.js("document.querySelector('[role=option][aria-selected=true] span')?.textContent") == label:
            return True
        w.press("Escape")  # once: a second one leaves the text
        return False

    app.wait(looks, "the window has the command")
    w.press("Return")


def test_note_the_date_it_was_done(apps):
    """the first plugin: one step, in each of two windows, by one program"""
    app, door = with_door(apps, TEXT)
    switch_on(door, "Dates", DATES)
    w = app.main
    end_of(w, "first")
    app.type("!")
    chooses(app, w, "Note the date it was done")
    dated = re.compile(r"- DONE first!\n  finished:: \[\[[^\]\n]+\]\]\n- second\n- third\n")
    app.wait(lambda: dated.fullmatch(app.read(JOURNAL)), "the date stands in the file")
    app.press("ctrl+z")
    app.wait(lambda: app.read(JOURNAL) == TEXT.replace("first", "first!"), "one Undo takes it back, and the letter stays")
    one = set(web_processes(app))
    other = second_window(app)
    end_of(other, "first!")
    chooses(app, other, "Note the date it was done")
    app.wait(lambda: dated.fullmatch(app.read(JOURNAL)), "also from the other window")
    assert len(set(web_processes(app)) - one) == 1, "the window's; the plugin runs once"
    end_of(other, "second")
    chooses(app, other, "Note the date it was done")
    app.wait(lambda: "The plugin “Dates” found nothing to change here." in other.text(), "he is told, where he chose it")


def test_what_it_may_not_it_cannot(apps):
    app, door = with_door(apps, TEXT)
    switch_on(door, "Reads", LIBRARY + 'adds("Go", (press) => set(press, "x", press.on.says?.text ?? "nothing").catch(() => {}));', "Nothing", "Nothing")
    end_of(app.main, "second")
    app.type("x")
    chooses(app, app.main)
    app.wait(lambda: "wanted to change something that you have not allowed it to" in app.main.text(), "he is told")
    app.wait(lambda: app.read(JOURNAL) == TEXT.replace("second", "secondx"), "nothing else has changed")


FLOODS = {
    "changes": "for (let n = 0; ; n++) await set(press, 'n', String(n));",
    "changes at once": "for (let n = 0; n < 1e5; n++) set(press, 'n', String(n)).catch(() => {});",
    "refused changes": "for (let n = 0; n < 1e5; n++) change(press.press, { SetProperty: { page: press.on.page, block: press.on.block, name: 'no name', value: null } }).catch(() => {});",
    "no lines": "for (;;) say('{');",
    "lists": "for (let n = 0; ; n++) send({ Adds: [{ Command: { name: 'go', label: String(n) } }] });",
}


@pytest.mark.parametrize("what", list(FLOODS))
def test_he_types_on_beside_it(apps, what):
    """no letter is lost and none is late, nor is closing; of the plugin's act only what Undo takes back is left"""
    app, door = with_door(apps, TEXT)
    switch_on(door, what, LIBRARY + 'adds("Go", async (press) => { %s });' % FLOODS[what])
    w, typed, times = app.main, "", {}
    w.js(TIMES)
    for side in ("outside", "plugin"):
        others = [subprocess.Popen([sys.executable, "-Ic", LOOPS]) for _ in range(3)] if side == "outside" else []
        if side == "plugin":
            end_of(w, "first")
            chooses(app, w)
        end_of(w, "second" + typed)
        w.js("void (window.__keys.length = 0)")
        for n in range(60):
            letter = chr(97 + len(typed) % 26)
            typed += letter
            app.type(letter)
            time.sleep(0.03)
        app.wait(lambda: "second" + typed in w.text(), "every letter stands")
        times[side] = w.js("window.__keys")
        for one in others:
            one.kill()
            one.wait()
    print(f"   {what}: beside the plugin {num(times['plugin'])}; beside a load outside {num(times['outside'])}; load {os.getloadavg()[0]:.0f}")
    assert sorted(times["plugin"])[-6] < 2 * max(times["outside"]) + 50, "the plugin makes letters late"
    began = time.monotonic()
    app.close()
    print(f"   closed in {time.monotonic() - began:.1f} s")
    assert f"- second{typed}\n- third\n" in app.read(JOURNAL)


def test_closing_over_one_that_loops(apps):
    app, door = with_door(apps, TEXT)
    switch_on(door, "Loops", LIBRARY + 'adds("Go", (press) => { set(press, "x", "y"); for (;;); });')
    end_of(app.main, "second")
    chooses(app, app.main)
    app.wait(lambda: "- second\n  x:: y\n" in app.read(JOURNAL), "the change before the loop is done")
    chooses(app, app.main)  # waits behind the first
    app.type("typed")
    app.close()  # waits less long than the door lets a plugin loop
    assert app.read(JOURNAL) == "- DONE first\n- secondtyped\n  x:: y\n- third\n"


def test_one_that_loops_is_ended(apps):
    app, door = with_door(apps, TEXT, TINE_TEST_PLUGINS_TIME_MS="2000")
    switch_on(door, "Loops", LIBRARY + 'adds("Go", () => { for (;;); });')
    end_of(app.main, "second")
    chooses(app, app.main)
    app.wait(lambda: "The plugin “Loops” did not come to an end" in app.main.text(), "he is told")
    app.type("x")
    app.wait(lambda: app.read(JOURNAL) == TEXT.replace("second", "secondx"), "he goes on")
