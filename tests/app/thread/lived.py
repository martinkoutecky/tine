"""What a window shows, as lines one can read, and a second window that has just been opened with the same in it (test_lived.py)."""
import contextlib, difflib, json, time

from tinekit import *

# What a window may have for itself, and why: neither these elements nor these classes and attributes are compared.
OWN = {
    ".notices, .kept": "what was said in a window is said where the act was done, and goes by itself",
    ".layers, .bar, .completing, .find-bar": "opened by hand in one window; menus are opened in both and compared by themselves",
    ".cm-layer, .cm-announced, .cm-cursor, .cm-widgetBuffer": "the cursor and what CodeMirror needs for it",
}
# besides, in SEEN: the blocks over the first row on the screen (`.pinned`) in the journal, which is opened at today (H5), and in
# the side bar, whose pages are opened at their beginning
OWN_CLASSES = {
    "cm-focused": "the cursor", "written": "the cursor", "focus-nothing": "the cursor", "focus-cursor": "the cursor", "focus-blocks": "the cursor", "cm-activeLine": "the cursor", "here": "the split in which the user is, of two windows",
}

# One line for each element that is seen: its name, classes, what is said of it, its own words, its colours; and where it stands.
SEEN = """((own, classes, sightOnly) => {
  const out = [];
  const clean = (s) => s.replace(/[\\u200b\\ufeff]/g, '').replace(/\\s+/g, ' ');
  const inSight = (e) => {
    let around = e.parentElement;
    while (around.parentElement && !/auto|scroll/.test(getComputedStyle(around).overflowY)) around = around.parentElement;
    const [{ top, bottom }, its] = [e.getBoundingClientRect(), around.getBoundingClientRect()];
    return bottom > Math.max(its.top, 0) + 4 && top < Math.min(its.bottom, innerHeight) - 4;
  };
  // a page was changed when he wrote, for a window open then, and when that was saved, for a later one: within the minute that is said either may be first
  const sameMinute = (all) => {
    const [at, words] = [(one) => one.querySelector('.changed')?.textContent, (one) => one.textContent];
    for (let from = 0, to; from < all.length; from = to) {
      for (to = from + 1; to < all.length && at(all[to]) === at(all[from]); ) to++;
      all.splice(from, to - from, ...all.slice(from, to).sort((a, b) => (words(a) < words(b) ? -1 : 1)));
    }
    return all;
  };
  const compared = (e) => {
    const all = [...e.children];
    if (sightOnly && e.matches('.cm-content')) return all.filter(inSight).filter((one) => !one.matches('.cm-gap'));
    return e.closest('.all-pages') && all.some((one) => one.matches('.entry')) ? sameMinute(all) : all;
  };
  const walk = (e, depth) => {
    const css = getComputedStyle(e);
    if (e.matches(own) || (e.matches('.pinned') && e.closest(".parked, .split[aria-label='Journals']")) || css.display === 'none' || css.visibility === 'hidden') return;
    const names = [...e.classList].filter((c) => !classes.includes(c) && !/^cm-|^ͼ/.test(c)).sort().map((c) => '.' + c).join('');
    const said = [];
    for (const { name, value } of e.attributes)
      if (/^(aria-(?!label$|activedescendant|controls)|data-(?!it$)|title$|checked$)/.test(name) && name !== 'aria-current') said.push(`${name}=${clean(value)}`);
    if (e.ariaLabel) said.push(`"${e.ariaLabel}"`);
    if (e.ariaCurrent) said.push('current');
    if ('value' in e && e.tagName === 'INPUT') said.push(`value=${e.value}`);
    for (const which of ['::before', '::after']) {
      const c = getComputedStyle(e, which).content;
      if (c && c !== 'none' && c !== 'normal' && c !== '""') said.push(`${which}=${clean(c)}`);
    }
    const style = css.display === 'inline' ? e.style.cssText.replace(/(^| )height: [^;]+;/, '').trim() : e.style.cssText; // a word among words has the height of its line, whatever it is given
    if (style) said.push(`style=${style}`);
    if (e.tagName === 'svg') said.push(e.innerHTML);
    const words = clean([...e.childNodes].filter((n) => n.nodeType === 3).map((n) => n.data).join('')).trim();
    if (words) said.push(`${css.color}${css.opacity === '1' ? '' : ' faint ' + css.opacity}${css.textDecorationLine === 'none' ? '' : ' ' + css.textDecorationLine}`);
    if (!/^rgba\\(0, 0, 0, 0\\)$/.test(css.backgroundColor)) said.push(`on ${css.backgroundColor}`);
    const { left, top, width, height } = e.getBoundingClientRect();
    const bare = !names && !said.length && !words;
    if (!bare) out.push(['  '.repeat(depth) + e.tagName.toLowerCase() + names + (said.length ? ` [${said.join('; ')}]` : '') + (words ? ` ${words}` : ''), [left, top, width, height].map((n) => Math.round(n * 10) / 10)]);
    if (e.tagName !== 'svg') for (const child of compared(e)) walk(child, bare ? depth : depth + 1);
  };
  const html = document.documentElement;
  out.push([`html.${[...html.classList].join('.')} ${html.dataset.look}`, [0]]);
  walk(document.getElementById('window'), 0);
  return out;
})(%s, %s, IN_SIGHT)""" % (json.dumps(", ".join(OWN)), json.dumps(list(OWN_CLASSES)))

def both_seen(a, b):
    """How many rows beyond the edge are drawn is as it came about: if a page is not drawn whole in one of them, only what is in sight is compared."""
    in_sight = any(w.js("document.querySelector('.split .cm-gap, .parked .cm-gap') !== null") for w in (a, b))
    return seen(a, in_sight), seen(b, in_sight)


def seen(w, in_sight=False):
    all_of_it = w.js(SEEN.replace("IN_SIGHT", json.dumps(in_sight)))
    lines = "document.querySelectorAll('.split .held:not(.away) .cm-line.row').length"
    assert any(".row" in line for line, _ in all_of_it) or not w.js(lines), "the rows are not among what is compared"
    return all_of_it


def unlike(lived, fresh, names=("lived", "just opened")):
    """what is not the same, in lines: `-` the first (the window that has lived), `+` the second (the one just opened)"""
    a, b = [l for l, _ in lived], [l for l, _ in fresh]
    return list(difflib.unified_diff(a, b, *names, n=2, lineterm=""))


def arrangement(app):
    """how the first window is arranged, as it is kept for the next start"""
    kept = next(pathlib.Path(app.home.folder).rglob("windows.remembered"))
    return json.loads(kept.read_text())["windows"][0]["arrangement"]


# every column in front shows something, and an editor at least its title or a row
HAS_COME = """((all) => all.length > 0 && all.every((one) => one.innerText.trim() && [...one.querySelectorAll('.cm-editor')].every((e) => e.querySelector('.title, .row'))))(
  [...document.querySelectorAll('.split .held:not(.away)')])"""


def open_anew(app, fresh, how, limit=LIMIT):
    """the page of this window is loaded anew, arranged like this, as at a start: what it would leave to the page after it, were it to fall, is gone"""
    fresh.js("""((all) => { window.__old = true; window.__TAURI_INTERNALS__.invoke('said', { messages: [{ Arranged: { of: null, renames: 0, arrangement: all } }] }).then(() => { sessionStorage.clear(); location.reload(); }); return 0; })(%s)""" % json.dumps(how))

    def there():
        try:
            return fresh.js("!window.__old && document.readyState === 'complete' && !!document.querySelector('.split')")
        except Exception:
            return False  # between two pages

    app.wait(there, "the page is loaded anew", limit)
    with contextlib.suppress(TimeoutError):  # if nothing ever comes, the comparison says so
        app.wait(lambda: fresh.js(HAS_COME), "what it shows has come", limit)


# everything that has scrolled since, also if it has come back
SCROLLS = """(() => { window.__scrolled = []; if (!window.__scrolls) { window.__scrolls = true;
  document.addEventListener('scroll', (e) => window.__scrolled.push((e.target.className ?? 'window') + ' ' + e.target.scrollTop), true); } })()"""

def visit(show):
    return {"show": show, "place": None, "kept": None}


def arranged(splits, parked=(), left=(), here=0):
    """splits: for each what its tabs show, the first in front; left: the parts of the left side bar that are folded"""
    tab = lambda show: {"pinned": False, "level": 0, "folded": False, "at": 0, "visits": [visit(show)]}
    return {"left": {"open": True, "width": 240, "folded": list(left)}, "right": {"open": bool(parked), "width": 300, "folded": []}, "references": [],
            "parked": [{"show": show, "kept": None, "folded": False} for show in parked],
            "splits": [{"front": 0, "tabs": [tab(show) for show in tabs]} for tabs in splits], "here": here, "share": 0.5}


AT_FAR = arranged([[{"Page": "Far"}]])


def by_chance(c, names, long):
    """a window as somebody may have left it yesterday; more often than not a page that scrolls is in front"""
    shows = ["Journal", {"View": {"name": "all-pages", "about": None}}] + [{"Page": name} for name in names]
    some = lambda most: c.sample(shows, c.randint(1, most))
    splits = [some(3) for _ in range(c.choice([1, 1, 2]))]
    if c.random() < 0.6:
        splits[0][0] = {"Page": long}
    return arranged(splits, some(2) if c.random() < 0.6 else (), [part for part, often in (("tabs", 0.4), ("recent", 0.1), ("favourites", 0.2)) if c.random() < often])


# where the system draws a scrollbar, which fades by itself, and where notices stand: left, top, right, bottom
PASSING = """[...document.querySelectorAll('.notices, .kept')].map((e) => e.getBoundingClientRect()).map((b) => [b.left - 20, b.top - 20, b.right + 20, b.bottom + 20]).concat([...document.querySelectorAll('*')].filter((e) => e.scrollHeight > e.clientHeight && /auto|scroll/.test(getComputedStyle(e).overflowY))
  .map((e) => [e.getBoundingClientRect(), getComputedStyle(e).direction === 'rtl']).map(([b, left]) => [left ? b.left - 1 : b.right - 14, b.top, left ? b.left + 14 : b.right + 1, b.bottom]))"""


def painted_anew(before, now, width, but):
    """the box (left, top, right, bottom) of the pixels that are another, without those in `but`; None: there are none.
    One step of 255 is none: letters are smoothed so much otherwise when the scrollbar beside them fades"""
    if before == now:
        return None
    line = 4 * width
    box = None
    for y in range(len(before) // line):
        a, b = before[y * line:(y + 1) * line], now[y * line:(y + 1) * line]
        if a == b:
            continue
        for x in range(width):
            if any(abs(a[4 * x + k] - b[4 * x + k]) > 1 for k in range(3)) and not any(l <= x <= r and t <= y <= u for l, t, r, u in but):
                box = (min(x, box[0]), box[1], max(x, box[2]), y) if box else (x, y, x, y)
    return box


# a block that is shown alone and then deleted: who saw it is told that it is gone, who comes later gets its page (H5)
IS_GONE = "document.querySelector('.way.to-block .none') !== null"

IN_TEXT = "document.querySelector('.focus-cursor, .focus-blocks') !== null"
# As by Escape in each column that has a cursor: its row shows its source, and a journal that is opened has an empty row for it.
# (By the page and not by a key, as the user has left some of these columns, and the window just opened is a measure and no user.)
LEAVES = """document.querySelectorAll('.focus-cursor > .cm-scroller > .cm-content, .focus-blocks > .cm-scroller > .cm-content').forEach((e) =>
  e.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', code: 'Escape', keyCode: 27, bubbles: true, cancelable: true })))"""

# each split: what it shows, and how far it is scrolled
TOPS = """[...document.querySelectorAll('.split:not(.away)')].map((s) => [s.querySelector('.tab.front').innerText.trim(), s.querySelector('.held:not(.away) .cm-scroller')?.scrollTop ?? 0])"""

# the rows of a page itself, by their numbers: how one folds what refers to it, or answers a query, the window doesn't keep (17, "Not built")
OF_PAGES = """[...document.querySelectorAll('.cm-line.row')].map((l, n) => l.matches('.answer') || [...l.closest('.cm-content').querySelectorAll('.references')].some((e) => e.compareDocumentPosition(l) & 4) ? -1 : n)"""
