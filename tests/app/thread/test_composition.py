"""A composition in the app (WebKitGTK, real input methods: ibus with anthy, and perf/composition/words.py as a phone's
keyboard) while another window, the command line and another program change the row, its depth, its neighbours, and
delete it (part 2; S051, S133). Runs under perf/composition/input-methods.sh (tests/app/thread/run does that).

The same in Chromium is not here: there is no build of the app that runs in it."""
import os, pathlib, re, signal, subprocess, time

import pytest

import offers
from test_queries import picture
from app import App
from tinekit import *

pytestmark = [pytest.mark.skipif("IME_ROOT" not in os.environ, reason="not under perf/composition/input-methods.sh"),
              pytest.mark.needs("window", "composing")]

WORDS_PY = pathlib.Path(__file__).resolve().parents[3] / "perf/composition/words.py"
ID = "6a1f3c2e-1111-4222-8333-444455556666"
LANGS = {"ja": {"engine": "anthy", "keys": "nihonn", "seen": "にほん", "end": ["space", "Return"], "word": "日本"},
         "en": {"engine": "words", "keys": "garden", "seen": "garden", "end": ["space"], "word": "garden"}}


def keyboard(apps, files, ready=True, **env):
    """the app behind an input method of its own"""
    passed = ("LD_LIBRARY_PATH", "GI_TYPELIB_PATH", "PYTHONPATH", "GTK_IM_MODULE_FILE", "GSETTINGS_BACKEND", "GSETTINGS_SCHEMA_DIR",
              "IME_ROOT", "PATH")
    work = apps.folder / "ime"
    work.mkdir(exist_ok=True)
    c = conf(GTK_IM_MODULE="ibus", WORK=work, **{k: os.environ[k] for k in passed if k in os.environ}, **env)
    script = ('ibus-daemon -d --panel disable --config disable --emoji-extension disable; '
              'for i in $(seq 100); do ibus list-engine >/dev/null 2>&1 && break; sleep 0.05; done; '
              f'/usr/bin/python3 {WORDS_PY} </dev/null >/dev/null 2>&1 & '
              'for i in $(seq 100); do grep -q ready "$WORK/words.log" 2>/dev/null && break; sleep 0.05; done; exec "$0" "$@"')
    c["before"] = ["sh", "-c", script]
    app = apps.start(c, apps.graph(files), ready=ready)
    app.wait = lambda condition, what="the condition", limit=LIMIT: App.wait(app, condition, what, limit)
    engine(app, "xkb:us::eng")
    return app


def engine(app, name):
    def chosen():
        subprocess.run(["ibus", "engine", name], env=app.env, capture_output=True, timeout=5)
        return subprocess.run(["ibus", "engine"], env=app.env, capture_output=True, text=True, timeout=5).stdout.strip() == name

    app.wait(chosen, f"the input method {name}")


def compose(app, lang, window):
    """leaves the word underlined, not yet accepted; the keyboard stays on the window that has the focus"""
    engine(app, LANGS[lang]["engine"])
    for key in LANGS[lang]["keys"]:
        app.press(key)
        time.sleep(0.06)  # as fast as fingers
    app.wait(lambda: any(LANGS[lang]["seen"] in r for r in rows(window)), "the composed word stands in its row")


def said(app):
    """the input method `words` writes "said" by itself, without any key"""
    log = (pathlib.Path(app.env["WORK"]) / "words.log").read_text()
    os.kill(int(log.split("ready ")[1].split()[0]), signal.SIGUSR1)


def accept(app, lang):
    for key in LANGS[lang]["end"]:
        app.press(key)
        time.sleep(0.06)


def graph_words(app):
    return "\n".join(outline(app.read(JOURNAL)))


START = f"- above\n- trip to\n  id:: {ID}\n- below\n"


def changed(app, tine, what):
    text = app.read(JOURNAL)
    lines = text.split("\n")
    at = next(i for i, l in enumerate(lines) if l.lstrip().startswith("- trip") or l.lstrip().startswith("- journey"))
    if what == "program: neighbours":
        lines.insert(at, "- new neighbour")
        write(app.graph, JOURNAL, "\n".join(lines))
    elif what == "program: a word before":
        write(app.graph, JOURNAL, text.replace("- trip", "- journey"))
    elif what == "program: depth":
        lines[at] = "\t" + lines[at]
        lines[at + 1] = "\t" + lines[at + 1]
        write(app.graph, JOURNAL, "\n".join(lines))
    elif what == "program: delete":
        write(app.graph, JOURNAL, "- above\n- below\n")
    elif what == "command: neighbours":
        tine.ok("add", "new neighbour", "--before", ID)
    elif what == "command: the row":
        tine.ok("edit", ID, "journey to ", "--overwrite")  # with the blank: what it leaves out is gone
    elif what == "command: depth":
        read = tine.ok("journal").splitlines()  # "# NAME", "id FILE rev REV", then "POS~FP first line"
        above = next(l for l in read if l.startswith("1~")).split()[0]
        tine.ok("move", ID, "--under", f"{read[0].removeprefix('# ')}/{above}")
    elif what == "command: delete":
        tine.ok("delete", ID, "--overwrite", "--yes")


def is_kept(app, word):
    """its block was deleted here meanwhile: no part of it comes back, and he is offered what he wrote (Q-after-a-cut)"""
    app.wait(lambda: word in "".join(kept(app.home)), "the word is kept")
    app.wait(lambda: any("kept text" in line for line in notices(app.main)), "and he is told so")
    still(app)
    assert word not in app.read(JOURNAL) and "trip" not in app.read(JOURNAL)


WHAT = ["program: neighbours", "program: a word before", "program: depth", "program: delete",
        "command: neighbours", "command: the row", "command: depth", "command: delete"]


def cases(whats, short):
    """every change with both keyboards, or by default with one of them, the two taking turns"""
    return [(w, l) for n, w in enumerate(whats) for l in LANGS if FULL or l == short[n % len(short)]]


@pytest.mark.needs("joins")
@pytest.mark.parametrize("what, lang", cases(WHAT, ["ja", "ja", "ja", "ja", "en", "en", "en", "en"]))
def test_composing_while_the_row_changes(apps, cli, lang, what):
    app = keyboard(apps, {JOURNAL: START})
    end_of(app.main, "trip to")
    app.type(" ")
    compose(app, lang, app.main)
    if what.startswith("command") and (why := offers.missing("command line")):
        pytest.skip(f"not offered: command line ({why})")
    changed(app, cli(app.graph, app), what)
    mark = {"program: neighbours": "new neighbour", "command: neighbours": "new neighbour"}.get(what)
    if mark:
        app.wait(lambda: mark in rows(app.main), "the change is shown meanwhile")
    time.sleep(0.4)
    accept(app, lang)
    w = LANGS[lang]["word"]
    if what == "command: delete":
        return is_kept(app, w)
    app.wait(lambda: w in graph_words(app), "the word reaches the file")
    still(app)
    text = graph_words(app)
    assert text.count(w) == 1 and LANGS[lang]["seen"] not in text.replace(w, ""), text  # neither doubled, cut nor lost
    row = next(l for l in text.split("\n") if w in l)
    first = "journey" if what in ("program: a word before", "command: the row") else "trip"
    assert row.strip() == f"{first} to {w}", text
    if what.endswith("depth"):
        assert row.startswith("  "), text
    app.press("End")
    engine(app, "xkb:us::eng")
    app.type("!")  # the editor is not deaf and the cursor is behind the word
    app.wait(lambda: f"{first} to {w}" + (" !" if lang == "en" else "!") in graph_words(app), "typing goes on there")


@pytest.mark.needs("shared windows")
@pytest.mark.parametrize("what, lang", cases(["types in the row", "types above", "indents", "deletes"], ["en", "ja", "ja", "en"]))
def test_composing_while_another_window_changes(apps, lang, what):
    """the other window's change is under way (the core answers late) when the composition begins"""
    app = keyboard(apps, {JOURNAL: START}, answer_ms="0,1500")
    a, b = app.main, second_window(app)
    if what == "types in the row":
        end_of(b, "trip to", keys=["Home"])
    elif what == "types above":
        end_of(b, "above")
    else:
        in_text(b, "trip")
    end_of(a, "trip to")
    a.type(" ")
    app.wait(lambda: "trip to" in rows(b), "the second window is up to date")
    b.activate()
    if what.startswith("types"):
        b.type("Zed ")
    elif what == "indents":
        b.press("Tab")
    else:
        b.press("Escape", "Delete")
    a.activate()
    compose(app, lang, a)
    time.sleep(1.6)  # the change arrives during the composition
    accept(app, lang)
    w = LANGS[lang]["word"]
    if what == "deletes":
        return is_kept(app, w)
    app.wait(lambda: w in graph_words(app), "the word reaches the file", 10)
    still(app)
    text = graph_words(app)
    assert text.count(w) == 1 and w in next(l for l in text.split("\n") if "trip to" in l), text
    app.wait(lambda: [r.strip() for r in rows(a)] == [r.strip() for r in rows(b)], "both windows end alike", 10)


@pytest.mark.needs("joins")
def test_s133_a_sync_rewords_while_composing(apps):
    app = keyboard(apps, {JOURNAL: "- trip to\n"})
    end_of(app.main, "trip to")
    app.type(" ")
    compose(app, "ja", app.main)
    write(app.graph, JOURNAL, "- journey to\n")
    time.sleep(0.4)
    accept(app, "ja")
    has(app, ["journey to 日本"])


@pytest.mark.needs("second window")
def test_s051_switched_away_and_killed_while_composing(apps):
    app = keyboard(apps, {JOURNAL: "- note\n"})
    other = second_window(app)
    end_of(app.main, "note")
    app.type(" buy ")
    compose(app, "en", app.main)
    other.activate()  # switched away
    time.sleep(2.0)
    app.kill()
    again = apps.start(conf(), app.graph, home=app.home)
    has(again, ["note buy garden"])


@pytest.mark.needs("joins")
@pytest.mark.parametrize("lang", ["ja", "en"])
def test_composing_while_the_page_is_deleted(apps, lang):
    """the deleted page is an empty page like any other (T14, Q58): the word lands in the row it is composed in, which begins the
    page anew (W5); and the keyboard is whole when the file is there again"""
    app = keyboard(apps, {JOURNAL: START})
    end_of(app.main, "trip to")
    app.type(" ")
    app.wait(lambda: app.read(JOURNAL) == START.replace("trip to", "trip to "), "it is saved")
    time.sleep(2)  # Tine has read its own file again
    compose(app, lang, app.main)
    (app.graph / JOURNAL).unlink()
    app.wait(lambda: any("deleted the file" in line for line in notices(app.main)), "the window says it")
    accept(app, lang)
    w = LANGS[lang]["word"].strip()
    app.wait(lambda: f"trip to {w}" in graph_words(app), "the word is written where it was composed")
    write(app.graph, JOURNAL, START)
    app.wait(lambda: "below" in rows(app.main), "the file is shown")
    time.sleep(1.2)
    end_of(app.main, "below")
    engine(app, "xkb:us::eng")
    app.type(" ")
    compose(app, lang, app.main)
    accept(app, lang)
    app.wait(lambda: f"below {w}" in graph_words(app), "the next word is whole")


@pytest.mark.parametrize("lang", ["ja", "en"])
def test_composing_when_the_cell_he_wrote_in_is_gone(apps, lang):
    """with the block of its query: nothing is composed where the web view's own selection was left (W6)"""
    app = keyboard(apps, {JOURNAL: "- {{query (task TODO)}}\n  tine.view:: table\n- after\n- last\n", "pages/Work.md": "- TODO dig\n  owner:: Ivo\n"})
    w, cell = app.main, ".answer-table tr[data-row] td:nth-child({})"
    app.wait(lambda: w.js("document.querySelector('.answer-table tr[data-row]') !== null"), "the table")
    w.click(cell.format(1))
    app.type("Oto")
    time.sleep(1)
    write(app.graph, JOURNAL, "- after\n- last\n")
    app.wait(lambda: w.js("document.querySelector('.answer-table') === null"), "the query is gone")
    engine(app, LANGS[lang]["engine"])
    for key in [*LANGS[lang]["keys"], *LANGS[lang]["end"]]:
        app.press(key)
        time.sleep(0.06)
    time.sleep(2)
    assert app.read(JOURNAL) == "- after\n- last\n", "in no block that he hasn't chosen"
    assert own_rows(w, ".split") == ["after", "last"]  # and not in the box, which has the words of the cell
    app.press("Return")  # he is done in the box, and its column has given up what it held
    app.wait(lambda: re.match(r"- TODO Oto\S", app.read("pages/Work.md")), "he has gone on in the block of the cell")


@pytest.mark.needs("links")
@pytest.mark.parametrize("lang", ["ja", "en"])
def test_composed_after_a_click_on_a_link(apps, lang):
    """the page comes without a cursor, so the word has no place: it is offered for copying (W6), and nothing is written"""
    app = keyboard(apps, {JOURNAL: "- see [[Other]]\n- end\n", "pages/Other.md": "- there\n"}, answer_ms=1500)
    app.wait(lambda: "end" in rows(app.main), "today is shown")
    end_of(app.main, "end")
    engine(app, LANGS[lang]["engine"])
    app.click(text="Other")
    for key in LANGS[lang]["keys"]:
        app.press(key)
        time.sleep(0.06)
    accept(app, lang)
    app.wait(lambda: own_rows(app.main) == ["there"], "the page has come")
    w = LANGS[lang]["word"].strip()
    app.wait(lambda: w in str(notices(app.main)), "the word is offered")
    assert app.read("pages/Other.md") == "- there\n" and w not in app.read(JOURNAL)


@pytest.mark.parametrize("key, want", [("Return", ["trip to garden", "x"]), ("period", ["trip to garden.x"]), ("BackSpace", ["trip to gardex"])])
def test_a_key_that_a_letter_overtakes(apps, key, want):
    """ibus brings a key that the input method refuses only after its answer: a letter pressed meanwhile is there before (W6)"""
    app = keyboard(apps, {JOURNAL: "- trip to\n"}, REFUSES_AFTER="0.03")
    end_of(app.main, "trip to")
    app.type(" garden")
    engine(app, "words")
    app.press(key, "x")
    time.sleep(0.5)
    app.press("space", "BackSpace")
    has(app, want)
    shows(app, app.main, want)
    seen = [want]
    while len(seen) < 8 and seen[-1] != ["trip to"]:
        app.press("ctrl+z")
        time.sleep(0.4)
        seen.append(rows(app.main))
    assert not [r for r in seen if "gardenx" in str(r)], f"no Undo shows an order that was never typed: {seen}"
    assert seen[-1] == ["trip to"], seen


EVENTS = """window.__events = []; for (const type of ['compositionstart', 'compositionend', 'beforeinput', 'input', 'mousedown', 'selectionchange', 'keydown'])
  addEventListener(type, (e) => { const s = getSelection(); __events.push([Math.round(performance.now()), Math.round(e.timeStamp), type, e.inputType ?? e.key ?? '', (e.data ?? null) + (e.isComposing ? ' composing' : '') + (e.keyCode ?? ''), s.focusNode?.textContent, s.focusOffset]); }, true)"""


def test_a_click_that_overtakes_the_word(apps):
    """WebKit takes the accepted word out of the row and brings it back a moment later; it belongs where it was begun (W6)"""
    app = keyboard(apps, {JOURNAL: "- above\n- trip\n"})
    w, times = LANGS["ja"]["word"], 24
    end_of(app.main, "above")
    app.main.press("End")
    there = app.main.locate(text="above", at=(1, 0.5))  # the row under the words would move when they fill a line
    app.main.js(EVENTS)
    order = lambda: "\n".join(map(str, app.main.js("window.__events.slice(-40)")))
    for n in range(times):
        in_text(app, "trip")
        app.press("End")
        compose(app, "ja", app.main)
        *before, last = LANGS["ja"]["end"]
        for key in before:
            app.press(key)
            time.sleep(0.06)
        app.press(last)
        time.sleep(n % 12 / 1000)  # the moment between the two is a few milliseconds long, and comes when the keyboard has answered
        app.screen.click(*there)
        time.sleep(0.2)  # another keyboard chosen at once, and ibus never brings the word
        engine(app, "xkb:us::eng")
        app.main.press("End")
        app.type("x")
        want = ["above" + "x" * (n + 1), "trip" + w * (n + 1)]
        try:
            shows(app, app.main, want, 3)
        except AssertionError as e:
            raise AssertionError(f"{e}\nin round {n + 1}, the last events:\n{order()}") from None
    has(app, want)


KEYS = {" ": "space", ".": "period", "\n": "Return", "<": "BackSpace"}


@pytest.mark.parametrize("refuses_after", [0, 0.004, 0.03])
def test_keys_come_in_the_order_pressed(apps, refuses_after):
    """words begun, taken back and accepted, with keys between them that the input method refuses and gives back late (W6).
    A whole word that is begun and accepted before the key pressed ahead of it has come can't be told from one before the key:
    the rounds in which that happens are counted, and must be none where the keys are farther apart than that delay."""
    app = keyboard(apps, {JOURNAL: "- begin\n"}, REFUSES_AFTER=refuses_after)
    end_of(app.main, "begin")
    engine(app, "words")
    app.main.js(EVENTS)
    chance = random.Random(int(refuses_after * 1000))
    last = lambda: app.main.js(ROWS)[-20:]  # of a long page only what is near is drawn
    wrong, why = {}, ""
    for gap in (0.04, 0.02, 0.01, 0.005, 0):
        for round in range(40 if FULL else 8):
            app.main.js("window.__events.length = 0")
            said = "\n".join(last())
            keys = [chance.choice("qxz" * 3 + " ..\n\n<<") for _ in range(chance.randrange(3, 14))] + ["z", " "]
            for key in keys:
                app.press(KEYS.get(key, key))
                time.sleep(gap)
                said = said[:-1] if key == "<" else said + key
            try:
                expect(app, lambda: "\n".join(app.main.js(ROWS))[-60:], said[-60:], "the window's end", 2)
            except AssertionError as e:
                wrong[gap] = wrong.get(gap, 0) + 1
                if gap > refuses_after + 0.005:
                    order = "\n".join(map(str, app.main.js("window.__events")))
                    why += f"{e}\nround {round}, keys {''.join(keys)!r}, {gap} s apart; the events:\n{order}\n"
                app.press("End")
    print(f"ORDER: refused after {refuses_after} s; wrong rounds by the distance of the keys: {wrong}")
    assert not why, why


@pytest.mark.parametrize("lang", LANGS if FULL else ["ja"])
def test_s134_midnight_while_composing(apps, lang):
    from test_journal import midnight, top_of

    app = keyboard(apps, {JOURNAL: START})
    w = app.main
    end_of(w, "trip to")
    app.press("space")
    compose(app, lang, w)
    stood = top_of(w, "trip to")
    midnight(app, w)
    time.sleep(0.5)
    assert abs(top_of(w, "trip to") - stood) < 1, "the row one writes in has not moved"
    accept(app, lang)
    app.wait(lambda: f"trip to {LANGS[lang]['word']}" in graph_words(app), "the word ends on the old day")


def test_a_word_from_the_first_letter_on(apps):
    """pressed while the window has the keyboard and not yet a page; the input method has them when the page does"""
    app = keyboard(apps, {}, ready=False)
    engine(app, "words")
    app.wait(lambda: app.screen.active() in app.screen.windows(app.pid), "a window has the keyboard")
    for key in "garden":
        app.press(key)
    app.press("space")
    app.type("x")
    app.ready()
    has(app, ["garden x"])


@pytest.mark.parametrize("name, refuses_after", [("xkb:us::eng", 0), ("words", 0), ("words", 0.1)])
def test_closed_while_keys_are_in_the_input_method(apps, name, refuses_after):
    """the page is slow, the input method too, and the window is closed at once (N13)"""
    app = keyboard(apps, {JOURNAL: "- first\n"}, REFUSES_AFTER=refuses_after)
    engine(app, name)
    end_of(app.main, "first")
    app.press("space")
    app.main.settle()
    app.main.js("setInterval(() => { const t = performance.now(); while (performance.now() - t < 60); }, 65)")
    app.type("abcdefghijkl.")
    app.main.close()
    assert app.exit(60) == 0
    assert app.read(JOURNAL) == "- first abcdefghijkl.\n"


@pytest.mark.needs("second window")
@pytest.mark.parametrize("lang", ["ja", "en"])
def test_filed_from_the_box_while_composing(apps, lang):
    """The word goes with the rest, once, also one that is still underlined (15, S055)."""
    from test_capture import capture_window, open_capture

    app = keyboard(apps, {JOURNAL: "- above\n"})
    box = open_capture(app)
    box.type("trip to ")
    compose(app, lang, box)
    if lang == "ja":
        app.press("Return")  # anthy keeps all keys for itself while the word is underlined
    box.press("ctrl+Return")
    app.wait(lambda: capture_window(app) is None, "it is filed")
    app.wait(lambda: "trip" in graph_words(app), "it stands in the notes")
    text = graph_words(app)
    assert text.count("trip to") == 1 and text.count(LANGS[lang]["seen"]) == 1, text


@pytest.mark.parametrize("lang", LANGS)
def test_composing_over_the_words_of_a_cell(apps, lang):
    """the cell is only selected when the composition begins: its first key opens it and is part of the word"""
    before = "- my work\n  tine.view:: table\n\t- TODO paint\n\t  owner:: Ivo\n\t- mend\n- after\n"
    app = keyboard(apps, {JOURNAL: before})
    w = app.main
    w.click(".answer-table td", text="paint", at=(0.5, 0.5))
    engine(app, LANGS[lang]["engine"])
    for key in LANGS[lang]["keys"]:
        app.press(key)
        time.sleep(0.06)
    app.wait(lambda: LANGS[lang]["seen"] in w.js("document.activeElement.value ?? document.activeElement.textContent"), "the composed word stands in the cell")
    picture(app, f"cell-composing-{lang}")
    accept(app, lang)
    engine(app, "xkb:us::eng")
    app.press("Tab")
    app.wait(lambda: f"- TODO {LANGS[lang]['word']}" in app.read(JOURNAL), "the word reaches the file")
    assert "paint" not in app.read(JOURNAL) and "owner:: Ivo" in app.read(JOURNAL)


@pytest.mark.parametrize("lang", LANGS)
def test_undo_of_a_composed_word_in_a_field(apps, lang):
    """it is one step: nothing of it that was never accepted comes back"""
    app = keyboard(apps, {JOURNAL: "- above\n"})
    w = app.main
    w.press("ctrl+f")
    field = lambda: w.js("document.activeElement.matches('.find-bar input') ? document.activeElement.value : null")
    app.wait(lambda: field() == "", "the field of Find")
    app.type("red ")
    engine(app, LANGS[lang]["engine"])
    for key in LANGS[lang]["keys"]:
        app.press(key)
        time.sleep(0.06)
    app.wait(lambda: LANGS[lang]["seen"] in field(), "the composed word stands there")
    accept(app, lang)
    engine(app, "xkb:us::eng")
    whole = f"red {LANGS[lang]['word']}"
    app.wait(lambda: field().strip() == whole, "it is accepted")
    for key, last in (("ctrl+z", ""), ("ctrl+y", whole)):
        seen = []
        for _ in range(5):
            app.press(key)
            w.settle()
            seen.append(field())
        assert set(seen) <= {"", "red ", whole, whole + " "} and seen[-1].strip() == last, seen
    assert app.read(JOURNAL) == "- above\n"


@pytest.mark.parametrize("lang", LANGS)
def test_the_core_falls_while_composing(apps, lang):
    """the core of the window falls and it is loaded again (test_fallen.py): the word that is underlined when it falls is composed to its end, and stands there once"""
    from test_fallen import AGAIN, falls, says_so

    app = keyboard(apps, {JOURNAL: "- trip to\n- after\n"}, TINE_TEST_FALLS=1)
    w = app.main
    end_of(w, "trip to")
    app.press("space")
    w.settle()
    falls(w, "typed")
    compose(app, lang, w)
    assert not any(AGAIN in n for n in notices(w)), "the word is ended first"
    accept(app, lang)
    engine(app, "xkb:us::eng")
    app.type(" end")
    says_so(app, w)
    app.wait(lambda: " end" in graph_words(app), "all of it")
    assert graph_words(app).split("\n")[0].split() == ["trip", "to", LANGS[lang]["word"], "end"], graph_words(app)


@pytest.mark.parametrize("lang", LANGS)
@pytest.mark.parametrize("where", ["behind the paste", "behind a click"])
def test_a_word_begun_behind_keys_that_wait(apps, lang, where):
    """it stands where the cursor was seen while it is composed, and goes where it was meant to"""
    from test_kept_place import paste_comes, paste_waits
    app = keyboard(apps, {JOURNAL: "- alpha\n- last\n"})
    a = app.main
    app.wait(lambda: "alpha" in rows(a), "today is shown")
    end_of(a, "alpha")
    paste_waits(app, "-PASTE-")
    if where == "behind a click":
        in_text(a, "last", at=(1, 0.5))
    compose(app, lang, a)
    accept(app, lang)
    a.type("z")  # the next word is begun, and the paste comes into it
    paste_comes(app)
    time.sleep(0.5)
    app.press(LANGS[lang]["end"][-1])
    word = LANGS[lang]["word"] + (" " if lang == "en" else "") + "z"
    there = ["alpha-PASTE-" + word, "last"] if where == "behind the paste" else ["alpha-PASTE-", "last" + word]
    expect(app, lambda: outline(app.read(JOURNAL)), there, "in the order of the hand", SLOWLY)
