"""Leaving a page and coming back before all has come: what was under way for the view one has left is not read any more, and no letter,
place or list hangs on it."""
import os, random, time

import pytest

from tinekit import *

FIRST, _, LAST = os.environ.get("SEEDS", "0:5" if FULL else "0:2").partition(":")
SEEDS = range(int(FIRST), int(LAST or int(FIRST) + 1))
STEPS = int(os.environ.get("STEPS", 60 if FULL else 25))
FERRY, HARBOUR = "pages/Ferry.md", "pages/Harbour.md"
ANCHORS = {JOURNAL: "starthere", FERRY: "omegaomega", HARBOUR: "wallwall"}


def many(pages, rows):
    """pages whose first row an answer of today's shows, so that they come whole"""
    return {f"pages/Big {n}.md": f"- hit é {n} #big\n" + "- a row that nobody asked for\n" * rows for n in range(pages)}


TOP = "document.querySelectorAll('.cm-scroller').forEach(s => s.scrollTop = 0)"


@pytest.mark.parametrize("seed", SEEDS)
def test_random_away_and_back(apps, seed):
    """two windows go to and fro between three pages, often without waiting, and write; another program writes into the same pages"""
    chance = random.Random(seed)
    late = chance.choice(["0", "100,0", "300,50"])
    files = {JOURNAL: "- starthere\n- [[Ferry]]\n- {{query [[big]]}}\n", FERRY: "- omegaomega\n- [[Harbour]]\n", HARBOUR: "- wallwall\n- [[Ferry]]\n"}
    app = start(apps, {**files, **many(25, 400)}, answer_ms="0" if RELEASE else late)
    windows = [app.main, second_window(app, like=False)]
    typed, others, log = [], [], []
    offered = set()  # what was given back to him in a notice, as its place was gone

    def write_here(w):
        for again in range(5):
            w.js(TOP)
            there = app.wait(lambda: next((a for a in ANCHORS.values() if any(a in r for r in own_rows(w))), None), "one of the pages")
            try:
                end_of(w, there)
                break
            except TimeoutError:
                assert again < 4, there  # the page has gone under the mouse, or the place it was left at came after the top
        typed.append(word("q", len(typed)))
        w.type(f" {typed[-1]} ")

    for _ in range(STEPS):
        w, what = chance.choice(windows), chance.choice(["writes", "writes", "link", "link", "back", "to and fro", "other"])
        log.append((windows.index(w), what))
        w.activate()
        if what == "writes":
            write_here(w)
        elif what == "link":
            write_here(w)
            link = app.wait(lambda: next((n for n in ("Ferry", "Harbour") if w.js(f"!!document.querySelector('.cm-content .mark.PageLink[data-to={n}]')")), None), "a link")
            w.click(".cm-content .mark.PageLink", text=link)
        elif what == "back":
            w.press("alt+Left")
        elif what == "to and fro":
            write_here(w)
            w.press("alt+Left", "alt+Right", *chance.choice([[], ["alt+Left"], ["alt+Left", "alt+Right"]]))
        else:
            name = chance.choice(list(ANCHORS))
            others.append(word("z", len(others)))
            write(app.graph, name, (app.graph / name).read_text() + f"- {others[-1]}\n")
        offered.update(words_of(" ".join(str(notices(each)) for each in windows)))
        time.sleep(chance.choice([0, 0, 0.05, 0.4]))
    for name in ANCHORS:
        still(app, name, seconds=2, limit=20)
    offered.update(words_of(" ".join(str(notices(each)) for each in windows)))
    texts = ([app.read(name) for name in ANCHORS], kept(app.home) + trash(app.graph) + [" ".join(offered)])
    wrong = account(typed, others, [], texts, spare=[*ANCHORS.values(), "{{query"])
    assert not wrong["lost"] and not wrong["mixed"], (seed, late, wrong, log, [app.read(n) for n in ANCHORS])


def test_what_comes_for_the_view_he_left_is_not_read(apps):
    """counted is what `near` is given to read after the click, in letters, not the time"""
    app = start(apps, {JOURNAL: "- starthere\n- [[Ferry]]\n- {{query [[big]]}}\n", FERRY: "- omegaomega\n", **many(60, 3000)})
    w = app.main

    def leads():
        w.js(TOP)
        w.click(".cm-content .mark.PageLink", text="Ferry")
        app.wait(lambda: "omegaomega" in own_rows(w), "the page", 30)

    leads()
    time.sleep(1)
    w.js("""(() => { window.given = []; const old = TextEncoder.prototype.encodeInto;
        const leads = () => {
            const link = [...document.querySelectorAll('.cm-content .mark.PageLink')].find((l) => l.innerText.includes('Ferry')), { x, y, height } = link.getBoundingClientRect();
            for (const [Kind, name] of [[PointerEvent, 'pointerdown'], [MouseEvent, 'mousedown'], [PointerEvent, 'pointerup'], [MouseEvent, 'mouseup'], [MouseEvent, 'click']])
                link.dispatchEvent(new Kind(name, { bubbles: true, cancelable: true, detail: 1, button: 0, clientX: x + 5, clientY: y + height / 2 }));
        };
        TextEncoder.prototype.encodeInto = function (text, into) {
            if (text.length > 100000 && given.push(text.length) === 3) setTimeout(leads); // he clicks when the third of them has come
            return old.call(this, text, into);
        }; })()""")
    w.press("alt+Left")
    app.wait(lambda: w.js("given.length") >= 3, "the first of them come", 30)
    app.wait(lambda: "omegaomega" in own_rows(w), "the page", 30)
    time.sleep(3)
    read = w.js("given.length")
    assert read < 25, "whole pages were read for a view that is gone"
    w.press("alt+Left")
    app.wait(lambda: any("hit é 10" in r for r in rows(w)), "the answer is there again", 30)


# what stands in the text after each change of it: the titles and the rows, with the signs of a row that is written in
SEEN = """(() => { const text = document.querySelector('.split .cm-content'); window.seen = [];
    const now = () => [...text.querySelectorAll('.title[data-title]')].map((t) => t.dataset.title) + '|' + [...text.querySelectorAll('.cm-line')].map((l) => l.textContent).join('|');
    new MutationObserver(() => seen.at(-1) !== now() && seen.push(now())).observe(text, { subtree: true, childList: true, characterData: true }); })()"""


def test_the_page_he_leaves_is_not_drawn_once_more(apps):
    """the row he wrote in shows its signs until the other page is there: what stands on a page that goes is nobody's any more"""
    app = start(apps, {JOURNAL: "- today\n- **bold** end\n- see [[Ferry]]\n", FERRY: "- omega\n"}, answer_ms=400)
    w = app.main
    end_of(w, "end")
    w.type("x")
    app.wait(lambda: app.read(JOURNAL) == "- today\n- **bold** endx\n- see [[Ferry]]\n", "it is saved")
    time.sleep(1)
    w.js(SEEN)
    w.click(".cm-content .mark.PageLink", text="Ferry")
    app.wait(lambda: "omega" in own_rows(w), "the page")
    seen = w.js("seen")
    assert not [s for s in seen if "see" in s], seen


def test_who_waits_no_longer_sees_the_page_he_is_on_as_it_is(apps):
    """he has given up a page of which not even the name has been answered: what he has before him is drawn as any page is, and the other comes when it comes"""
    app = start(apps, {JOURNAL: "- today\n- **bold** end\n- see [[Ferry]]\n", FERRY: "- omega\n"}, answer_ms=3000)
    w = app.main
    end_of(w, "end")
    assert any("**" in r for r in rows(w))
    w.click(".cm-content .mark.PageLink", text="Ferry")
    w.type("mine")
    app.wait(lambda: any("still" in n for n in notices(w)), "he is told")
    w.settle()
    w.press("Escape")
    app.wait(lambda: "mine" in " ".join(notices(w)), "the letters are offered back")
    assert "bold end" in rows(w), rows(w)
    app.wait(lambda: "omega" in own_rows(w), "the page comes all the same")
    assert "mine" not in app.read(JOURNAL) + app.read(FERRY)


def into_row5(w):
    """the cursor, into a row of the references, far down"""
    for _ in range(40):
        if w.js("[...document.querySelectorAll('.cm-line')].some(l => l.innerText.includes('row5x') && l.getBoundingClientRect().bottom < innerHeight - 60)"):
            break
        w.wheel(5, ".split .column")
        time.sleep(0.1)
    time.sleep(0.5)
    end_of(w, "row5x")


def test_back_to_a_row_in_the_references(apps):
    """they come after the page stands, and the cursor and what stood on top are found in them"""
    files = {FERRY: "".join(f"- omega {n}\n" for n in range(60)), JOURNAL: "- [[Ferry]]\n"}
    files |= {f"pages/From {n}.md": f"- see [[Ferry]] row{n}x\n\t- below it\n" for n in range(8)}
    app = start(apps, files)
    w = app.main
    w.click(".cm-content .mark.PageLink", text="Ferry")
    app.wait(lambda: "omega 1" in rows(w), "the page")
    into_row5(w)
    place = "(() => { const l = [...document.querySelectorAll('.cm-line')].find(l => l.innerText.includes('row5x')); return l ? Math.round(l.getBoundingClientRect().top) : null; })()"
    time.sleep(0.5)
    before = w.js(place)
    w.press("alt+Left")
    app.wait(lambda: not any("row5x" in r for r in rows(w)), "the journal")
    w.press("alt+Right")
    app.wait(lambda: abs((w.js(place) or -999) - before) <= 2, "it stands where it stood")
    w.type(" goeson")
    app.wait(lambda: "row5x goeson" in app.read("pages/From 5.md"), "his letters go there")


def test_to_and_fro_quickly_keeps_the_place_in_the_references(apps):
    """he leaves again before the references have come back; his place in them is still the one he comes back to"""
    files = {FERRY: "".join(f"- omega {n}\n" for n in range(60)), JOURNAL: "- [[Ferry]]\n"}
    files |= {f"pages/From {n}.md": f"- see [[Ferry]] row{n}x\n\t- below it\n" for n in range(8)}
    app = start(apps, files)
    w = app.main
    w.click(".cm-content .mark.PageLink", text="Ferry")
    app.wait(lambda: "omega 1" in rows(w), "the page")
    into_row5(w)
    w.press("alt+Left", "alt+Right", "alt+Left", "alt+Right")
    app.wait(lambda: any("row5x" in r for r in rows(w)), "the references, where he was")
    time.sleep(0.5)
    w.type(" goeson")
    app.wait(lambda: "row5x goeson" in app.read("pages/From 5.md"), "his letters go there")
