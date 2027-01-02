"""What the core alone can do (Undo, Redo) while it answers late and the letters go on at the speed of a machine: they come to
stand on its answer, in their order, on the screen as in the file."""
import os, random, re

import pytest

from tinekit import *

pytestmark = pytest.mark.needs("window")
FIRST, _, LAST = os.environ.get("SEEDS", "0:3").partition(":")
SEEDS = range(int(FIRST), int(LAST or int(FIRST) + 1))
UNDO, REDO = "ctrl+z", "ctrl+shift+z"


def play(app, keys):
    for letters, combo in keys:
        if letters is not None:
            app.type(letters)
        else:
            app.press(combo)


def letters(text):
    return text, None


def press(combo):
    return None, combo


@pytest.mark.parametrize("delay", ["0", "50", "300"])
@pytest.mark.parametrize("keys, wanted", [
    ([letters("ab"), press(UNDO), letters("uvwxyz")], ["oneuvwxyz", "two"]),
    ([letters("ab"), press(UNDO), press(REDO), letters("uvwxyz")], ["oneabuvwxyz", "two"]),
    ([letters("ab"), press("Return"), letters("cd"), press(UNDO), press(UNDO), letters("uvwxyz")], ["oneabuvwxyz", "two"]),
    ([letters("ab"), press(UNDO), letters("uvw"), press("Return"), letters("xyz"), press(UNDO), letters("rst")], ["oneuvw", "rst", "two"]),
], ids=["undo", "redo", "twice", "again"])
def test_letters_behind_it(apps, delay, keys, wanted):
    app = start(apps, "- one\n- two\n", answer_ms=delay)
    end_of(app.main, "one")
    play(app, keys)
    has(app, wanted)
    shows(app, app.main, wanted)


def by_chance(chance):
    """hardly anything but letters, Undo and Redo, which the core alone can do; between any two bursts of letters something else,
    now and then a quote, which comes with its other half, or a formatting"""
    keys, alphabet = [], (c for _ in range(9) for c in LETTERS)
    for _ in range(25):
        if chance.random() < 0.5 and (not keys or keys[-1][0] is None):
            keys.append(letters("".join(next(alphabet) for _ in range(chance.randint(1, 5))) + chance.choice(["", "", "", '"'])))
        else:
            keys.append(press(chance.choice([UNDO, UNDO, UNDO, REDO, "Return", "BackSpace", "Left", "ctrl+Return", "ctrl+b"])))
    return keys


@pytest.mark.parametrize("seed", SEEDS)
def test_random_keys_come_to_the_same_however_late_the_answers(apps, seed):
    keys = by_chance(random.Random(seed))
    meant = None
    for delay in ("0", "50", "300"):
        app = start(apps, "- one\n- two\n- three\n", answer_ms=delay)
        end_of(app.main, "two")
        for key in keys:
            play(app, [key])
            if meant is None:  # each is answered before the next
                app.wait(lambda: rows(app.main) == (time.sleep(0.03), rows(app.main))[1], "the screen is at rest")
        meant = meant or rows(app.main)
        app.log_path.open("a").write(f"\nseed {seed}, {delay} ms: {keys}\n")
        shows(app, app.main, meant, 20)
        words = [re.sub(r"\d+ min$", "", row).rstrip() for row in meant]  # the time a task has run is drawn, not written
        plain = lambda rows: [row.replace("**", "") for row in rows]  # the signs show only in the row with the cursor
        app.wait(lambda: plain(outline(app.read(JOURNAL))) == plain(words), "the file says the same")


@pytest.mark.needs("joins")
def test_letters_behind_a_put_back_text_and_its_undo(apps):
    """the button's wish has its target in the core as well; where the cursor is after the Undo: C14"""
    his = "- plan: paint\n- end\n"
    app = start(apps, his, answer_ms=300)
    end_of(app.main, "plan: paint")
    app.type(" the fence")
    has(app, ["plan: paint the fence", "end"])
    write(app.graph, JOURNAL, his)
    has(app, ["plan: paint the fence", "end"], limit=SLOWLY)
    still(app)
    write(app.graph, JOURNAL, his)
    app.wait(lambda: rows(app.main) == ["plan: paint", "end"], "it is taken off the page and kept", SLOWLY)
    app.click(text="Put back")
    app.type("uvwxyz")
    app.wait(lambda: len(rows(app.main)) == 3 and rows(app.main)[2].startswith("uvwxyz"), "the letters stand at its start, in order")
    has(app, rows(app.main))
    app.press(UNDO, UNDO)
    app.type("rstuvw")
    app.wait(lambda: len(rows(app.main)) == 2 and "".join(rows(app.main)).count("rstuvw") == 1, "it is off the page, the letters are in order")
    has(app, rows(app.main))


def test_a_busy_page_parts_no_word(apps):
    """The pause that ends a step of Undo is one of the hand: these letters are typed at once, and the page hears of the last
    ones much later."""
    app = start(apps, "- one\n- two\n")
    end_of(app.main, "one")
    app.type(" wo")
    shows(app, app.main, ["one wo", "two"])
    app.main.js("void setTimeout(() => { const t = performance.now(); while (performance.now() - t < 1500); }, 0)")
    app.type("rd")
    has(app, ["one word", "two"])
    app.press(UNDO)
    has(app, ["one", "two"])
