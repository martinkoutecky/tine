"""A window draws once what came together, and then it rests: nothing is measured or drawn while nothing happens (chapter 20: never deaf for half a second)"""
from tinekit import *

# how often the editor is told something new, and how often it measures
COUNTS = """(() => { const view = document.querySelector('.cm-content').cmTile.view, n = window.counted = { told: 0, measured: 0 };
    const [dispatch, measure] = [view.dispatch.bind(view), view.measure.bind(view)];
    view.dispatch = (...a) => { n.told++; dispatch(...a); };
    view.measure = (...a) => { n.measured++; measure(...a); }; })()"""
PAGES = 40  # more of them, and the list is folded at first


def counted(w):
    return w.js("({ ...window.counted })")


def rests(app, w):
    """nothing is told or measured for a second"""
    app.wait(lambda: counted(w) == (time.sleep(1), counted(w))[1], "the window is at rest", SLOWLY)


def test_a_page_with_many_links_to_it_is_drawn_in_few_goes(apps):
    days = {f"journals/2026_0{m}_{d:02}.md": f"- day {m} {d}\n- [[Other]] of {m} {d}\n" for m in (1, 2) for d in range(1, 29)}
    pages = {f"pages/P{n}.md": f"- over\n\t- [[Hub]] from {n}\n\t\t- below {n}\n" for n in range(PAGES)}
    app = start(apps, {JOURNAL: "- first [[Hub]]\n", "pages/Hub.md": "- hub\n", **days, **pages})
    w = app.main
    w.js(COUNTS)
    rests(app, w)
    before = counted(w)["told"]
    w.press("ctrl+k")
    w.type("Hub")
    w.press("Return")
    for _ in range(8):  # it has much else to do meanwhile, so what comes has to wait for it
        w.js("(() => { const end = performance.now() + 300; while (performance.now() < end); })()")
    app.wait(lambda: sum("from" in r for r in rows(w)) >= 10, "the references", SLOWLY)
    rests(app, w)
    told = counted(w)["told"] - before
    assert told < 40, f"{told} times for the pages of twenty references"
