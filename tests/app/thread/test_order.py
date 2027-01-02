"""Keys, composed words and clicks at any distance from each other, with a page and an input method that are slow by any time:
what stands in the rows is what the hand did, in its order (W6, app/src/hand.rs).

ROUNDS and GAPS (ms, with commas) make the runs longer: how often each, and how far apart the hand's doings are. SEED: other rounds."""
import os, pathlib, random, re, signal, subprocess, time
import pytest
from tinekit import *
import test_composition
from test_composition import EVENTS, KEYS, engine
from test_pdf import make_pdf, wait_pdf, wait_pdf_text

BUSY = "clearInterval(window.__busy); if (%d) window.__busy = setInterval(() => { const t = performance.now(); while (performance.now() - t < %d); }, %d)"
ROUNDS = int(os.environ.get("ROUNDS", 4))
GAPS = [float(g) / 1000 for g in os.environ.get("GAPS", "5,0").split(",")]


pytestmark = [pytest.mark.skipif("IME_ROOT" not in os.environ, reason="not under perf/composition/input-methods.sh"),
              pytest.mark.needs("window", "composing")]


def keyboard(apps, files, **env):
    """As a window manager that raises what is clicked on takes each click and gives it back, but not the keys, a key pressed
    within a millisecond of the click comes before it to the app: nobody can know better. This one leaves clicks alone."""
    return leaves_clicks_alone(test_composition.keyboard(apps, files, **env))


def leaves_clicks_alone(app):
    if app.screen.env.get("WAYLAND_DISPLAY"):
        return app  # there the compositor gives keys and clicks in their order
    wm = app.screen.wm
    rc = pathlib.Path(wm.args[wm.args.index("--config-file") + 1])
    was = rc.read_text()
    now = re.sub("<mouse>.*</mouse>", '<mouse><context name="Desktop"/></mouse>', was)
    if now != was:
        rc.write_text(now)
        wm.send_signal(signal.SIGUSR2)  # openbox reads it again
        time.sleep(0.5)
    return app


@pytest.mark.many("0.03-30-words")
@pytest.mark.parametrize("composing", ["plain", "words"])
@pytest.mark.parametrize("busy", [0, 30, 200])
@pytest.mark.parametrize("refuses_after", [0, 0.03])
def test_clicks_and_keys(apps, composing, busy, refuses_after):
    if composing == "plain" and refuses_after:
        pytest.skip("nothing refuses")
    app = keyboard(apps, {JOURNAL: "- one\n- two\n- three\n- four\n"}, REFUSES_AFTER=refuses_after)
    app.wait(lambda: len(rows(app.main)) == 4, "today is shown")
    end_of(app.main, "one")
    engine(app, "words" if composing == "words" else "xkb:us::eng")
    text = ["one", "two", "three", "four"]
    places = [app.main.locate(text=t, at=(1, 0.5)) for t in text]
    chance = random.Random(f"{busy} {os.environ['SEED']}" if "SEED" in os.environ else busy)
    app.main.js(EVENTS)
    app.main.js(BUSY % (busy, busy, busy + 20))
    at, wrong, why = 0, {}, ""
    # at 5 ms a word and a click still change places now and then: ibus itself mixes the end of a word with what follows
    for gap in GAPS if composing == "plain" or "GAPS" in os.environ else [0.05, 0.02]:
        print(f"ORDER so far, before {gap}: {wrong}", flush=True)
        for round in range(ROUNDS):
            app.main.js("window.__events.length = 0")
            did = []
            for _ in range(chance.randrange(4, 16)):
                what = chance.choice(["key"] * 4 + ["click"])
                if what == "click":
                    at = chance.choice([i for i in range(4) if i != at])
                    app.screen.click(places[at][0] + 90 + at * 12, places[at][1])
                    did.append(at)
                else:
                    key = chance.choice("abcdefg .,<")
                    app.press(KEYS.get(key, {",": "comma"}.get(key, key)))
                    text[at] = text[at][:-1] if key == "<" else text[at] + key
                    did.append(key)
                time.sleep(gap)
            app.press("z")  # a sign of the end, whatever went wrong
            app.press("space")
            text[at] += "z "
            try:
                expect(app, lambda: [r.rstrip() for r in rows(app.main)], [t.rstrip() for t in text], "the rows", 6)
            except AssertionError as e:
                wrong[gap] = wrong.get(gap, 0) + 1
                one = f"{gap} s apart, {did}: {e}\n" + ("\n".join(map(str, app.main.js("window.__events"))) if len(why) < 9000 else "") + "\n"
                print(f"ORDER wrong, round {round}: {one}", flush=True)  # at once: a long run may be ended
                why += one
            app.main.js("clearInterval(window.__busy)")
            for i in range(4):  # begun anew, slowly
                app.main.settle()
                before = app.main._count("mouse")
                app.screen.click(places[i][0] + 90 + i * 12, places[i][1])
                app.main._given("mouse", before + 1)
                app.press("y", "space")  # the space ends the word, if the input method has one
                app.wait(lambda: app.main.js(ROWS)[i].rstrip().endswith("y"), "the word has ended")
                app.main.settle()
                app.press("shift+Home", "x", "space")
                app.wait(lambda: app.main.js(ROWS)[i].rstrip() == "x", "one letter is left")
            app.main.settle()
            text, at = ["x "] * 4, 3
            expect(app, lambda: [r.rstrip() for r in rows(app.main)], ["x"] * 4, "begun anew", 10)
            app.main.js(BUSY % (busy, busy, busy + 20))
    print(f"ORDER: {composing}, page busy {busy} ms, refused after {refuses_after} s; wrong of {ROUNDS} rounds by distance: {wrong}")
    assert not why, why


@pytest.mark.many()
@pytest.mark.parametrize("busy", [30, 200])
def test_the_page_waits_long_enough_for_the_mouse(apps, busy):
    """the count of pictures in `hand.mouse` (ui/src/surface/hand.ts) is WebKitGTK's of today: red if another one needs more"""
    app = keyboard(apps, {JOURNAL: "- one\n- two\n- three\n- four\n"})
    app.wait(lambda: len(rows(app.main)) == 4, "today is shown")
    places = [app.main.locate(text=t, at=(1, 0.5)) for t in ("one", "two", "three", "four")]
    app.main.js("window.__late = 0; document.addEventListener('handlate', () => window.__late++)")
    app.main.js(BUSY % (busy, busy, busy + 20))
    for n in range(10 * ROUNDS):
        for i in range(1 + n % 4):
            x, y = places[(n + i) % 4]
            app.screen.move(x + 40, y + 3)
            app.screen.click(x + 90 + i * 20, y)
        app.press("q")
        if n % 4 == 3:
            app.main.settle()  # so many in a row, not all of them
    app.main.settle()
    assert app.main.js("window.__late") == 0


def test_enter_right_behind_a_click(apps):
    app = keyboard(apps, {JOURNAL: "- one\n- two\n- three\n"})
    app.wait(lambda: len(rows(app.main)) == 3, "today is shown")
    x, y = app.main.locate(text="one", at=(1, 0.5))
    want = ["one", "two", "three"]
    for n in range(20):
        in_text(app.main, "three")
        app.main.press("End")
        app.main.settle()
        app.screen.move(x + 200, y + 5)
        app.screen.click(x + 90 + n % 2 * 20, y)
        app.press("Return", "q")
        want.insert(1, "q")
        shows(app, app.main, want, 5)


@pytest.mark.parametrize("composing", ["plain", "words"])
@pytest.mark.parametrize("n", range(max(1, ROUNDS // 2)))
def test_closed_right_behind_the_last_letter(apps, composing, n):
    """the page is busy, so nearly all letters are still on their way when the window is asked to close"""
    files = {JOURNAL: "".join(f"- row {i} with a [[link]]\n" for i in range(3000))}
    app = keyboard(apps, files)
    app.wait(lambda: len(rows(app.main)) > 3, "today is shown")
    if composing == "words":
        engine(app, "words")
    app.main.js(BUSY % (60, 60, 65))
    app.type("abcdefghijklmnopqrstuvwxyz ")
    app.main.close()
    app.exit(20)
    last = lambda: app.read(JOURNAL).rstrip().rsplit("\n", 1)[1]
    if "is not saved yet" in app.log():  # on a slow computer: it stands in the program's log, and Tine says so
        print("saved when opened again; until then", last())
        app = boot(apps, app.graph, home=app.home)
    app.wait(lambda: last() == "- abcdefghijklmnopqrstuvwxyz", "all is saved")


@pytest.mark.many("q-30")
@pytest.mark.parametrize("busy", [0, 30, 100])
@pytest.mark.parametrize("key", ["q", "Return"])
def test_one_key_behind_a_click(apps, key, busy):
    """at which distance is one key done where the cursor was before the click?"""
    was = ["one", "two", "three", "four"]
    app = keyboard(apps, {JOURNAL: "- one\n- two\n- three\n- four\n"})
    app.wait(lambda: rows(app.main) == was, "today is shown")
    places = [app.main.locate(text=t, at=(1, 0.5)) for t in was]
    end_of(app.main, "four")
    at, wrong = 3, {}
    app.main.js(BUSY % (busy, busy, busy + 20))
    for gap in GAPS:
        wrong[gap] = 0
        for n in range(ROUNDS):
            at = (at + 1 + n % 3) % 4
            time.sleep(0.25 + busy / 200)
            app.screen.click(places[at][0] + 60 + n % 20 * 3, places[at][1])
            time.sleep(gap)
            app.press(key)
            want = [t + "q" if i == at else t for i, t in enumerate(was)] if key == "q" else [r for i, t in enumerate(was) for r in ([t, ""] if i == at else [t])]
            if at == 3 and key == "Return":
                want = [*was, ""]
            app.wait(lambda: app.main.js(ROWS) != was, "something happens")
            time.sleep(0.1 + busy / 200)
            got = [r.rstrip() for r in app.main.js(ROWS)][: 5 if key == "Return" else 4]
            if got != want:
                wrong[gap] += 1
                print("ONE wrong", gap, "clicked", at, got)
            app.press("ctrl+z")
            app.wait(lambda: rows(app.main) == was, "undone")
    assert not any(wrong.values()), wrong
    print(f"ONE: {key}, page busy {busy} ms, wrong of {ROUNDS} by distance: {wrong}, load {os.getloadavg()}")


def ends(app):
    """the input method dies"""
    for p in [p for p in os.listdir("/proc") if p.isdigit()]:
        try:
            if b"composition/words.py" in open(f"/proc/{p}/cmdline", "rb").read() and f"WORK={app.env['WORK']}".encode() in open(f"/proc/{p}/environ", "rb").read():
                os.kill(int(p), 9)
        except OSError:
            pass


def told(app):
    return "input method" in " ".join(map(str, notices(app.main))).lower()


def goes_on(app):
    """he is told that the input method does not answer, and presses that: without it, then"""
    app.wait(lambda: told(app), "he is told")
    app.screen.click(*app.main.locate("[data-goes-on] button"))


@pytest.mark.parametrize("behind", [[], ["q"]], ids=["the last key", "with a key behind it"])
def test_an_input_method_that_never_answers_holds_nothing_for_ever(apps, behind):
    """a click waits for it until he says that all is to go on; what it had comes when it is gone"""
    app = keyboard(apps, {JOURNAL: "- one\n- two\n- three\n"}, REFUSES_AFTER=3600)
    app.wait(lambda: len(rows(app.main)) == 3, "today is shown")
    places = [app.main.locate(text=t, at=(1, 0.5)) for t in ("one", "two", "three")]
    end_of(app.main, "one")
    engine(app, "words")
    app.press("a", "b", "period", *behind)
    here = "getSelection().anchorNode?.parentElement?.closest('.cm-line')?.textContent.trim()"
    for at in (1, 2):
        app.screen.click(places[at][0] + 60, places[at][1])
        app.wait(lambda: told(app), "he is told")
        time.sleep(1.5)
        assert "one" in (app.main.js(here) or ""), "no click elsewhere ends the wait, however late it comes"
    goes_on(app)
    app.wait(lambda: "three" in (app.main.js(here) or ""), "both clicks are done")
    print("gone on", rows(app.main))
    ends(app)
    time.sleep(1.5)
    print("AT THE END", rows(app.main))
    assert sum(r.count(".") for r in rows(app.main)) == 1 and "ab" in "".join(rows(app.main)), rows(app.main)


@pytest.mark.parametrize("after", [0.35, 1.5])
def test_a_click_after_he_is_told_waits_like_any_other(apps, after):
    """the input method needs 2 s, he is told after 0.3; who clicks elsewhere then decides nothing"""
    app = keyboard(apps, {JOURNAL: "- one\n- two\n"}, REFUSES_AFTER=2)
    app.wait(lambda: len(rows(app.main)) == 2, "today is shown")
    x, y = app.main.locate(text="two", at=(1, 0.5))
    end_of(app.main, "one")
    engine(app, "words")
    app.press("a", "b", "period", "c", "d", "period")
    time.sleep(after)
    app.screen.click(x + 60, y)
    app.press("e", "f", "period")
    expect(app, lambda: [r.rstrip() for r in rows(app.main)], ["oneab.cd.", "twoef."], "the rows", 20)


def test_keys_that_a_silent_input_method_had_come_in_their_order(apps):
    """it is silent from the first key on, so it has them all when he goes on without it; ibus gives them back in any order"""
    app = keyboard(apps, {JOURNAL: "- one\n- two\n"}, REFUSES_AFTER=3600)
    app.wait(lambda: len(rows(app.main)) == 2, "today is shown")
    x, y = app.main.locate(text="two", at=(1, 0.5))
    end_of(app.main, "one")
    engine(app, "words")
    app.press("End", *"abcdefgh", "period", "q")
    app.screen.click(x + 60, y)
    goes_on(app)
    ends(app)
    app.wait(lambda: "abcdefgh.q" in "".join(rows(app.main)), "all of them, in their order")


def test_an_input_method_that_keeps_releases_asks_him_once_at_most(apps):
    """what shows that it has done with a key never comes back from it"""
    app = keyboard(apps, {JOURNAL: "- one\n- two\n- three\n"}, KEEPS_RELEASES=1)
    app.wait(lambda: len(rows(app.main)) == 3, "today is shown")
    text = ["one", "two", "three"]
    places = [app.main.locate(text=t, at=(1, 0.5)) for t in text]
    end_of(app.main, "one")
    engine(app, "words")
    app.press("a", "b", "period")
    text[0] += "ab."
    time.sleep(1)
    for n in range(6):
        at = 1 + n % 2
        app.screen.click(places[at][0] + 60 + 20 * n, places[at][1])
        if n == 0:
            goes_on(app)
        time.sleep(0.6)
        begun = time.monotonic()
        app.press("q", "period")
        text[at] += "q."
        expect(app, lambda: [r.rstrip() for r in rows(app.main)], text, "the rows", 3)
        assert time.monotonic() - begun < 1.5


def test_closed_while_keys_wait_for_a_click(apps):
    app = keyboard(apps, {JOURNAL: "- one\n- two\n"})
    app.wait(lambda: len(rows(app.main)) == 2, "today is shown")
    end_of(app.main, "one")
    x, y = app.main.locate(text="two", at=(1, 0.5))
    app.main.js(BUSY % (200, 200, 220))
    app.screen.click(x + 60, y)
    time.sleep(0.02)
    app.type("abcdef")
    app.main.close()
    assert app.exit(60) == 0
    assert app.read(JOURNAL) == "- one\n- twoabcdef\n", app.read(JOURNAL)


# ---- a button that is held
def held(app, start, end, keys, gap):
    """presses at `start`, goes to `end`, types with the button down, lets it go"""
    app.screen.move(*start)
    app.screen.button(True)
    time.sleep(gap)
    for part in (0.3, 0.7, 1):
        app.screen.move(start[0] + (end[0] - start[0]) * part, start[1] + (end[1] - start[1]) * part)
        time.sleep(gap)
    for key in keys:
        app.press(key)
        time.sleep(gap)
    app.screen.button(False)
    time.sleep(gap)


@pytest.mark.many("over rows-30")
@pytest.mark.parametrize("busy", [0, 30, 200])
@pytest.mark.parametrize("to", ["in the row", "over rows"])
def test_keys_while_one_drags(apps, busy, to):
    """fast it is what it is slowly"""
    was = ["one two three", "four five six", "seven"]
    app = keyboard(apps, {JOURNAL: "".join(f"- {t}\n" for t in was)})
    app.wait(lambda: rows(app.main) == was, "today is shown")
    begin = app.main.locate(text="two", at=(0, 0.5))
    end = app.main.locate(text="two", at=(1, 0.5)) if to == "in the row" else app.main.locate(text="five", at=(1, 0.5))
    keys = ["q", "w"] if to == "in the row" else ["Delete"]
    results = []
    for gap in [0.3, *[g for g in GAPS for _ in range(ROUNDS)]]:
        app.main.js(BUSY % ((busy, busy, busy + 20) if results else (0, 0, 20)))
        held(app, begin, end, keys, gap)
        app.wait(lambda: rows(app.main) != was, "something happens")
        app.press("z")
        app.main.settle()
        time.sleep(0.3)
        results.append(rows(app.main))
        app.main.js("clearInterval(window.__busy)")
        for _ in range(8):
            if rows(app.main) == was:
                break
            app.press("ctrl+z")
            time.sleep(0.3)
        expect(app, lambda: rows(app.main), was, "undone")
        in_text(app.main, "seven")
        app.main.settle()
        time.sleep(0.4)
    print("HELD", to, busy, results[0], [r == results[0] for r in results])
    assert all(r == results[0] for r in results), results


@pytest.mark.parametrize("where", ["beside the window", "over another program"])
def test_a_button_let_go_elsewhere_holds_nothing_up(apps, where):
    app = keyboard(apps, {JOURNAL: "- one\n- two\n"})
    app.wait(lambda: rows(app.main) == ["one", "two"], "today is shown")
    app.screen.place(app.main.xid, 0, 0, 900, 700)
    time.sleep(0.5)
    x, y = app.main.locate(text="one", at=(1, 0.5))
    x2, y2 = app.main.locate(text="two", at=(1, 0.5))
    for n in range(ROUNDS):
        app.screen.move(x + 60, y)
        app.screen.button(True)
        app.screen.move(1200, 850)
        other = None
        if where == "over another program":
            other = subprocess.Popen(["xmessage", "-geometry", "+1000+750", "hello"], env=app.env)
            time.sleep(1)
        app.screen.button(False)
        if other:
            other.kill()
            other.wait()
            time.sleep(0.5)
        app.screen.click(x2 + 60, y2)
        begun = time.monotonic()
        app.type("a")
        app.wait(lambda: rows(app.main)[1] == "two" + "a" * (n + 1), "the letter behind the click is there")
        assert time.monotonic() - begun < 3


# ---- the keyboard goes elsewhere, and a click brings it back
NOTES = ["one", "two", "three", "four"]


def beside_a_pdf(apps, **env):
    """the note, and a PDF beside it"""
    app = keyboard(apps, {JOURNAL: "- one\n- two\n- three\n- four\n- [the paper](../assets/paper.pdf)\n"}, **env)
    app.wait(lambda: rows(app.main)[:4] == NOTES, "today is shown")
    assets = pathlib.Path(app.graph) / "assets"
    assets.mkdir(exist_ok=True)
    (assets / "paper.pdf").write_bytes(make_pdf(["Words of the paper", "More of them"]))
    in_text(app.main, "the paper")
    reader = wait_pdf(app)[0]
    wait_pdf_text(app, reader, "Words of the paper")
    return app, reader


# not here: another program, brought to the front within milliseconds of a word being composed. Half of these runs end wrong (G28)
@pytest.mark.many("a PDF-words-0.03-200")
@pytest.mark.parametrize("busy", [0, 200])
@pytest.mark.parametrize("elsewhere, composing, refuses_after", [("another program", "plain", 0), ("a PDF", "plain", 0), ("a PDF", "words", 0), ("a PDF", "words", 0.03)])
def test_typed_and_away_and_back_by_a_click(apps, elsewhere, busy, composing, refuses_after):
    """each word stands where the cursor was when it was typed, however late the page and the input method are"""
    other = None
    if elsewhere == "a PDF":
        app, reader = beside_a_pdf(apps, REFUSES_AFTER=refuses_after)
        box = app.main.locate(".pdf-stage-host", at=(0.5, 0.6))
        away = lambda: app.screen.click(*box)
    else:
        app = keyboard(apps, {JOURNAL: "- one\n- two\n- three\n- four\n"}, REFUSES_AFTER=refuses_after)
        app.wait(lambda: rows(app.main) == NOTES, "today is shown")
        other = subprocess.Popen(["xmessage", "-geometry", "300x80+900+700", "hello"], env=app.env)
        others = lambda: [w for w in app.screen.windows() if w != app.main.xid]
        app.wait(others, "the other program is there")
        app.screen.activate(app.main.xid)
        away = lambda: (app.screen.activate(others()[0]), app.wait(lambda: app.screen.active() != app.main.xid, "the other has the keyboard"))
    places = [app.main.locate(".cm-content", text=t, at=(1, 0.5)) for t in NOTES]
    end_of(app.main, "one")
    engine(app, "words" if composing == "words" else "xkb:us::eng")
    app.main.js(BUSY % (busy, busy, busy + 20))
    text, at = list(NOTES), 0
    for n in range(3 * ROUNDS):
        for key in ("a", "b", "period"):  # the last is refused by the input method, and comes back late
            app.press(key)
        text[at] += "ab."
        away()
        time.sleep([0, 0.05, 0.4][n % 3])
        at = (at + 1 + n % 2) % 4
        if other:  # a press alone brings no window to the front here, and until it is there the keys are the other program's
            app.screen.activate(app.main.xid)
            app.wait(lambda: app.screen.active() == app.main.xid, "the window has the keyboard")
        app.screen.click(places[at][0] + 100 + n % 7, places[at][1])
    app.press("z", "period")
    text[at] += "z."
    if other:
        other.kill()
    shows_rows(app, text)
    assert "input method" not in " ".join(map(str, notices(app.main))).lower()
    app.main.js("clearInterval(window.__busy)")
    app.close()
    app.wait(lambda: app.proc.poll() is not None, "it closes at once", 10)


@pytest.mark.many("30")
@pytest.mark.parametrize("busy", [0, 30, 200])
def test_f6_to_a_pdf_and_back_loses_no_letter(apps, busy):
    app, reader = beside_a_pdf(apps)
    end_of(app.main, "one")
    app.main.js(BUSY % (busy, busy, busy + 20))
    text = list(NOTES)
    for n in range(3 * ROUNDS):
        app.press("F6")
        time.sleep([0, 0.02, 0.1, 0.4][n % 4])
        app.press("F6", "a", "b")
        text[0] += "ab"
        time.sleep([0, 0.3][n % 2])
    shows_rows(app, text)


def test_a_word_begun_stays_when_one_clicks_on_a_pdf(apps):
    app, reader = beside_a_pdf(apps)
    end_of(app.main, "one")
    engine(app, "words")
    app.press("a", "b")
    app.wait(lambda: rows(app.main)[0] == "oneab", "it is being composed")
    app.screen.click(*app.main.locate(".pdf-stage-host", at=(0.5, 0.6)))
    app.wait(lambda: reader.evaluate("document.hasFocus()"), "the PDF has the keyboard")
    time.sleep(0.5)
    shows_rows(app, ["oneab", *NOTES[1:]])


def test_what_is_typed_while_a_pdf_opens_goes_into_the_note(apps):
    app = keyboard(apps, {JOURNAL: "- one\n- two\n- three\n- four\n- [the paper](../assets/paper.pdf)\n"})
    app.wait(lambda: rows(app.main)[:4] == NOTES, "today is shown")
    (pathlib.Path(app.graph) / "assets").mkdir(exist_ok=True)
    (pathlib.Path(app.graph) / "assets/paper.pdf").write_bytes(make_pdf(["Words of the paper"]))
    one = app.main.locate(text="one", at=(1, 0.5))
    in_text(app.main, "the paper")
    app.screen.click(one[0] + 100, one[1])
    typed = ""
    for n in range(40):
        app.press(letter := "abcdefghij"[n % 10])
        typed += letter
        time.sleep(0.03)
    wait_pdf(app)
    shows_rows(app, ["one" + typed, *NOTES[1:]])


# ---- fcitx5, whose client for GTK 3 (Debian's) is another program than the one of ibus
def fcitx(apps, files):
    """the app behind fcitx5 with anthy, which is off until `on`"""
    passed = ("LD_LIBRARY_PATH", "GI_TYPELIB_PATH", "GTK_IM_MODULE_FILE", "GSETTINGS_BACKEND", "GSETTINGS_SCHEMA_DIR", "FCITX_ADDON_DIRS",
              "DBUS_SESSION_BUS_ADDRESS", "PATH")
    folder = apps.folder / "fcitx/fcitx5"
    folder.mkdir(parents=True, exist_ok=True)
    items = "".join(f"[Groups/0/Items/{i}]\nName={name}\nLayout=\n\n" for i, name in enumerate(["keyboard-us", "anthy"]))
    (folder / "profile").write_text(f"[Groups/0]\nName=Default\nDefault Layout=us\nDefaultIM=anthy\n\n{items}[GroupOrder]\n0=Default\n")
    c = conf(GTK_IM_MODULE="fcitx", **{k: os.environ[k] for k in passed if k in os.environ})
    script = (f'XDG_CONFIG_HOME={folder.parent} fcitx5 --disable=wayland,waylandim >"{folder}/log" 2>&1 & '
              'for i in $(seq 200); do fcitx5-remote >/dev/null 2>&1 && break; sleep 0.05; done; exec "$0" "$@"')
    c["before"] = ["sh", "-c", script]
    return leaves_clicks_alone(apps.start(c, apps.graph(files)))


@pytest.mark.parametrize("busy", [0, 30])
def test_fcitx_clicks_and_keys(apps, busy):
    """keys right behind clicks and clicks right behind keys, with its keyboard and within its words"""
    was = ["one", "two", "three", "four"]
    app = fcitx(apps, {JOURNAL: "- one\n- two\n- three\n- four\n"})
    app.wait(lambda: rows(app.main)[:4] == was, "today is shown")
    places = [app.main.locate(text=t, at=(1, 0.5)) for t in was]
    end_of(app.main, "four")
    app.main.js(BUSY % (busy, busy, busy + 20))
    text = list(was)
    for n in range(6 * ROUNDS):
        at = (n * 3) % 4
        app.screen.click(places[at][0] + 100 + n % 7, places[at][1])
        app.press("q")
        text[at] += "q"
    shows_rows(app, text)
    remote = lambda *a: subprocess.run(["fcitx5-remote", *a], env=app.env, capture_output=True, text=True, timeout=5).stdout.strip()
    app.wait(lambda: (remote("-o"), remote())[1] == "2", "fcitx composes")
    app.screen.click(places[0][0] + 100, places[0][1])
    app.press("n", "i", "h", "o", "n", "n", "space", "Return")
    app.screen.click(places[2][0] + 100, places[2][1])
    app.press("n", "e", "k", "o", "space", "Return")
    app.wait(lambda: sum(len(r) for r in rows(app.main)[:4]) > sum(map(len, text)), "words come")
    app.main.settle()
    got = [r.rstrip() for r in rows(app.main)][:4]
    assert [got[1], got[3]] == [text[1], text[3]] and got[0].startswith(text[0]) and got[0] != text[0] and got[2].startswith(text[2]) and got[2] != text[2], got


def shows_rows(app, text):
    expect(app, lambda: [r.rstrip() for r in rows(app.main)][: len(text)], text, "the rows", 40)  # a page busy for 200 ms again and again has them after ten seconds
