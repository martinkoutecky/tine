"""17, H11: a small window closes, and the next letter stands where one was. Each small window there is, each way in which it ends: Escape, a choice, a
press beside it, the list of all commands in its place, and that another program takes away what it hangs on.
One rule holds for nearly all: the keys are where they were. `but`
says where not; who adds a line to it says why. test_escape.py asks the same of Escape for all commands, test_field.py of fields."""
import pathlib
import re
import time

import pytest

from tinekit import *

pytestmark = [pytest.mark.needs("window"), pytest.mark.many()]  # who changes how boxes open and close: VARIANTS=all

A = "6703a7ab-0e12-4c77-9d5b-0a7a5f0b1c11"
GAR = "- first\n- TODO [[Shed]] gar\n"
THINGS = f"""- DONE paint
  :LOGBOOK:
  CLOCK: [2026-07-07 Tue 14:30:05]--[2026-07-07 Tue 23:35:05] =>  09:05:00
  :END:
- told
  id:: {A}
- {{{{query (task TODO)}}}}
- {{{{query (property owner)}}}}
  tine.view:: table
- mend
  owner:: Ada
- ```js
  let a = 1
  ```
"""
GRID = "- plan\n  tine.view:: grid\n\t-\n\t\t- bread\n\t\t- milk\n"
LAST = "- the last\n"
FILES = {
    "logseq/config.edn": '{:favorites ["Tea"]}\n',
    JOURNAL: GAR + THINGS + GRID + LAST,
    "pages/Shed.md": f"- shed gar\n- a shed (({A}))\n- first\n- the last\n",
    "pages/Tea.md": "- green [[Shed]]\n- more [[Shed]] TODO\n",
    "pages/Recipe.md": "- cook\n  template:: cook\n\t- stir\n",
}
#: who has the keys
WHO = """(() => { const at = document.activeElement, name = (e) => e?.ariaLabel || e?.placeholder || e?.title || e?.textContent.trim().slice(0, 30) || e?.className || '';
  if (!at || at === document.body) return 'nobody';
  const layer = at.closest('.layer');
  const is = at.isContentEditable ? (at.closest('.split') ? 'text' : at.closest('.parked') ? 'side bar' : 'other text') : `${at.matches('input, textarea') ? 'field' : at.matches('select') ? 'choice' : at.tagName === 'BUTTON' ? 'button' : at.tagName.toLowerCase()} "${name(at)}"`;
  return layer ? `in "${layer.querySelector('.box').ariaLabel}"` : is; })()"""
#: what is chosen: blocks, a cell
SHAPE = "[...document.querySelectorAll('.cm-line.row.selected, .grid-cell.chosen')].map((e) => e.textContent.trim())"
#: where the letters came
LETTERS = """(() => { const has = (t) => t.includes('zyx');
  const row = [...document.querySelectorAll('.split .cm-line.row')].map((e) => e.textContent).find(has);
  if (row) return row.includes('gazyxr') ? 'the word' : `"${row}"`;
  const aside = [...document.querySelectorAll('.parked .cm-line.row')].map((e) => e.textContent).find(has);
  if (aside) return `aside "${aside}"`;
  const field = [...document.querySelectorAll('input, textarea')].find((e) => has(e.value));
  if (field) return `field "${field.ariaLabel || field.placeholder}"`;
  return 'nowhere'; })()"""
OPEN = "[...document.querySelectorAll('.layer, .find-bar, .completing, .bar, .writing:not(.unseen), .written-title, .builder, .cells .marked:not([hidden]), .cells .open')].map((e) => e.querySelector('.box')?.ariaLabel || e.className)"
WORDS = dict(re.findall(r"^command\.(\S+) = (.*)$", "\n".join(f.read_text() for f in (pathlib.Path(__file__).resolve().parents[3] / "words/en").glob("*.txt")), re.M))


class NothingFree(Exception):
    """it covers the window, or all that one could press"""


class Case:
    """one app in which one window after the other is opened from the middle of a word"""

    def __init__(self, apps, **env):
        self.apps, self.app, self.env = apps, None, env

    def fresh(self, on):
        self.on = on
        if self.app:
            self.app = self.app.kill()
        self.app = app = boot(self.apps, self.apps.graph(FILES), **self.env)
        self.w = app.main
        app.wait(lambda: any("gar" in row for row in rows(self.w)) and any("last" in row for row in rows(self.w)), "the page")
        app.wait(lambda: self.w.js("!!document.querySelector('.answer-table') && document.querySelectorAll('.query .build').length > 1"), "the query and the table")
        if on:
            self.w.press("ctrl+k")
            self.w.type(on)
            time.sleep(0.5)
            self.w.press("Return")
            app.wait(lambda: any("shed gar" in row for row in rows(self.w)) and self.w.js("!!document.querySelector('.references .narrow')"), on)
        self.to_word()
        self.begun = self.first = self.sign()

    def sign(self):
        return self.w.js("[...document.querySelectorAll('.cm-line.row')].map((e) => e.textContent).join('|') + [...document.querySelectorAll('.tab')].length + !!document.querySelector('.parked')") + str(self.w.js(OPEN))

    def to_word(self):
        end_of(self.w, "gar")
        self.w.press("Left")
        self.w.settle()

    def command(self, name):
        w = self.w
        w.press("ctrl+shift+p")
        self.app.wait(lambda: w.js("!!document.querySelector('.layer .picker input')"), "the list of commands")
        w.type(WORDS[name])
        self.app.wait(lambda: WORDS[name] in w.js("document.querySelector('.layer .picker [aria-selected=true]')?.textContent ?? ''"), "the command " + name)
        w.js("void (window.theList = document.querySelector('.layer .picker'))")
        w.press("Return")
        self.app.wait(lambda: not w.js("window.theList.isConnected"), "the list is gone")

    def beside(self):
        """a press on a row that nothing covers"""
        for row in ("the last", "first", "told"):
            at = self.w.js("""((words) => { const e = [...document.querySelectorAll('.split .cm-line.row')].find((e) => e.textContent.includes(words)); if (!e) return null;
                const b = e.getBoundingClientRect(), [x, y] = [b.right - 12, b.top + b.height / 2], on = document.elementFromPoint(x, y);
                return e.contains(on) || on?.matches('.layer') ? [x, y] : null; })(%r)""" % row)
            if at:
                self.app.screen.click(*self.w.on_screen(*at), 1, 1, ())
                return
        raise NothingFree

    def takes_away(self):
        write(self.app.graph, JOURNAL, GAR + LAST)
        self.app.wait(lambda: not self.w.js("!!document.querySelector('.split .answer-table, .split .worked')"), "the things are gone")


def menu(selector, **where):
    return lambda c: c.w.click(selector, button=3, **where)


def by(name):
    return lambda c: c.command(name)


def keys(*combos):
    return lambda c: c.w.press(*combos)


def item(text):
    return lambda c: c.w.click("[role^=menuitem]", text=text)


def button(text, selector=".layer button"):
    return lambda c: c.w.click(selector, text=text)


def typed(words, *then):
    def does(c):
        c.w.type(words)
        time.sleep(0.5)
        c.w.press(*then)
    return does


def of_bullet(c):
    in_text(c.w, "first", at=(-0.5, 0.5), button=3)


def then(*steps):
    def does(c):
        for step in steps:
            step(c)
            time.sleep(0.15)
    return does


def one_of(c):
    c.w.click(".answer-table tbody td", text="Ada", at=(0.9, 0.5))


def in_query(name, nth=0):
    """of the query, from its menu, as he gets there by the mouse"""
    return then(lambda c: c.w.click(".query .picture", nth=nth), item(WORDS[name]))


def aside(c):
    c.w.click(".split .mark.PageLink", text="Shed", mods=("shift",))
    c.app.wait(lambda: c.w.js("[...document.querySelectorAll('.parked .cm-line.row')].some((e) => e.textContent.includes('shed gar'))"), "the page in the side bar")
    c.w.click(".parked .cm-line", text="shed gar", at=(1, 0.5))
    c.w.press("End")


class Small:
    """`chooses`: how one chooses in it. `hangs`: on something in the notes. `stands`: "at" something, so that a press beside it is for what is pressed; in the
    "middle", where such a press only closes it; as a "dialog", which wants an answer. `but`: what comes of an ending, if the keys are not where they were"""

    def __init__(self, opens, chooses=None, hangs=False, stands="at", start=None, on=None, **but):
        self.opens, self.chooses, self.hangs, self.stands, self.start, self.on, self.but = opens, chooses, hangs, stands, start, on, but


ROW = 'text; letters: "the lastzyx"'  # the one that was pressed
NO_CURSOR = "text; letters: nowhere"  # a page that was opened has none, nor has a chosen block
IN_LINK, IN_SLASH = 'text; letters: "TODO [[Shed]] ga[[Tezyx]]r"', 'text; letters: "TODO [[Shed]] ga /priozyxr"'
CLICKED, CODE = 'text; letters: "the zyxlast"', 'text; letters: "let a = 1zyx"'
CELL, FIND = 'field "Cell of the table"; letters: field "Cell of the table"', 'field "Find in what is open"; letters: field "Find in what is open"'

SMALL = {
    "menu of a block": Small(of_bullet, item("Numbered list")),
    "a menu behind it": Small(then(of_bullet, item("Task")), item(WORDS["editor/cycle-todo"])),
    "menu in the text": Small(lambda c: in_text(c.w, "the last", button=3), escape=CLICKED, commands=CLICKED),  # his press put the cursor there
    "menu of a link": Small(menu(".split .mark.PageLink", nth=0), item("Copy link")),
    "menu of a tab": Small(menu(".tab.front"), item("Pin tab")),
    "menu of a favourite": Small(menu(".favourites .place", text="Tea"), item("Copy link")),
    "menu of a query": Small(menu(".query .query-name"), item(WORDS["query/as-list"]), hangs=True),
    "menu of a row": Small(menu(".answer-table tbody td", text="Ada"), hangs=True),
    "menu of a column": Small(menu(".answer-table th", text="owner"), hangs=True),
    "another name for a column": Small(then(menu(".answer-table th", text="owner"), item("Rename the column")), typed("lead", "Return"), hangs=True, stands="dialog"),
    "priority": Small(by("editor/priority"), keys("Return")),
    "calendar": Small(keys("ctrl+shift+d"), keys("Return")),
    "a day to go to": Small(by("go/day"), stands="middle"),
    "commands": Small(keys("ctrl+shift+p"), typed(WORDS["editor/copy"], "Return"), stands="middle"),
    "search": Small(keys("ctrl+k"), typed("Tea", "Return"), stands="middle", choice=NO_CURSOR),
    "search this page": Small(keys("ctrl+shift+k"), typed("last", "Return"), stands="middle", choice='text; letters: "zyxthe last"'),
    "tabs": Small(keys("ctrl+shift+a"), keys("Return"), stands="middle"),
    "workspaces": Small(by("workspaces/choose")),
    "graphs": Small(by("graph/switch")),
    "templates": Small(by("editor/insert-template"), keys("Return"), stands="middle", choice='text; letters: "stirzyx"'),
    "make a template": Small(by("editor/make-template"), typed("mine", "Return"), stands="dialog"),
    "delete the page": Small(by("page/delete"), button("Delete", ".layer .yes"), stands="dialog", choice='text; letters: "zyx"'),
    "rename the page": Small(by("page/rename"), stands="dialog"),
    "icon": Small(by("page/icon"), typed("x", "Return"), stands="dialog"),
    "older versions": Small(by("page/older"), stands="dialog"),
    "trash": Small(by("page/trash"), stands="dialog"),
    "export": Small(by("page/export"), stands="dialog"),
    "settings": Small(keys("ctrl+comma"), stands="dialog"),
    "help": Small(keys("F1"), stands="dialog"),
    "about": Small(by("help/about"), stands="dialog"),
    "report": Small(by("ui/diagnostics"), stands="dialog"),
    # Escape had led from the word to here
    "splits": Small(keys("Escape", "Escape", "Escape"), keys("Return"), escape=NO_CURSOR, commands=NO_CURSOR),
    "places of a block": Small(lambda c: c.w.click(".count"), keys("Return"), hangs=True, choice=NO_CURSOR),
    "time spent": Small(lambda c: c.w.click(".worked"), hangs=True),
    "sort": Small(in_query("query/sort"), keys("Return"), hangs=True, stands="dialog"),
    "columns": Small(in_query("query/columns", 1), hangs=True, stands="dialog"),
    "formulas": Small(in_query("query/computed", 1), hangs=True, stands="middle"),
    "sample": Small(in_query("query/sample"), hangs=True, stands="dialog"),
    # it stays till it is closed, as half a condition is kept (chapter 08); nobody writes in a choice, so if it goes the letters are for nobody
    "builder, by its command": Small(in_query("query/build"), hangs=True, commands='choice "Find what"; letters: nowhere; open: builder',
                                     beside='text; letters: "firstzyx"; open: builder', gone="nobody; letters: nowhere"),
    "builder": Small(lambda c: c.w.click(".query .build"), hangs=True, commands='choice "Find what"; letters: nowhere; open: builder',
                     beside='text; letters: "firstzyx"; open: builder', gone="nobody; letters: nowhere"),
    "find": Small(keys("ctrl+f"), typed("last", "Return"), choice=FIND + "; open: find-bar", commands=FIND + "; open: find-bar", beside=ROW + "; open: find-bar"),
    "pages at [[": Small(typed("[[Te"), keys("Return"), escape=IN_LINK, choice='text; letters: "TODO [[Shed]] ga[[Tea]]zyxr"', commands=IN_LINK + "; open: completing"),
    "commands at /": Small(typed(" /prio"), keys("Return"), escape=IN_SLASH, choice='text; letters: "TODO [#A] [[Shed]] ga zyxr"', commands=IN_SLASH + "; open: completing"),
    "title": Small(lambda c: c.w.click(".split .title"), typed("X", "Return"), on="Shed", commands='field "New name"; letters: field "New name"; open: written-title'),
    "a cell": Small(one_of, hangs=True, commands=CELL + "; open: marked", gone=CELL),
    "find, and on in the text": Small(then(keys("ctrl+f"), lambda c: c.to_word()), lambda c: c.w.click(".find-bar button[aria-label=Close]"), beside=ROW + "; open: find-bar", commands="text; letters: the word; open: find-bar"),
    # Escape: back to the chosen cell; when the table goes the field stays, in a box of the window
    "a cell, written in": Small(then(one_of, keys("F2")), typed("X", "Return"), hangs=True, escape=CELL + "; open: marked", choice=CELL + "; open: marked",
                                commands=CELL + "; open: marked, open", gone=CELL),
    "references narrowed": Small(lambda c: c.w.click(".references .narrow"), on="Shed", stands="middle"),
    "bar at a selection": Small(keys("shift+Left", "shift+Left"), escape=NO_CURSOR, commands='text; letters: "TODO [[Shed]] zyxr"; open: bar'),  # Escape chooses the block
    "language of the code": Small(by("code/language"), keys("Return"), start=(lambda c: c.w.click(".split .cm-line.coded", nth=0), CODE), hangs=True, stands="middle"),
}
#: the same few from where he is not in the middle of a word, and where the keys are there
STARTS = {
    "a cell": (one_of, CELL),
    "a cell, written in": (then(one_of, keys("F2")), CELL),
    "the side bar": (aside, 'side bar; letters: aside "shed garzyx"'),
    "the field of Find": (keys("ctrl+f"), FIND),
    "a grid's cell": (then(lambda c: c.w.click(".grid-cell", text="milk"), keys("Escape")), 'text; letters: "zyx"'),
    "the chosen block": (keys("Escape"), NO_CURSOR),
}
for where, start in STARTS.items():
    for name in ("menu of a tab", "settings", "help", "delete the page", "commands"):
        SMALL[f"{name}, from {where}"] = Small(SMALL[name].opens, stands=SMALL[name].stands, start=start)
    if where != "the field of Find":  # a cell is left for it, and then he is in the text again
        SMALL[f"find, from {where}"] = Small(SMALL["find"].opens, start=start, **({"escape": "the word"} if "cell" in where else {}), commands=FIND + "; open: find-bar", beside=ROW + "; open: find-bar")
WAYS = ("escape", "choice", "beside", "commands", "gone")


def ends(c, how, small):
    w = c.w
    if how == "escape":
        w.press("Escape")
    elif how == "choice":
        small.chooses(c)
    elif how == "beside":
        c.beside()
    elif how == "commands":
        w.press("ctrl+shift+p")
        time.sleep(0.3)
        w.press("Escape")
    else:
        c.takes_away()
        if w.js("!!document.querySelector('.layer')"):
            w.press("Escape")


def wanted(small, how):
    before = small.start[1] if small.start else "the word"
    return small.but.get(how) or {"at": ROW, "middle": before, "dialog": "it stays"}[small.stands] if how == "beside" else small.but.get(how, before)


def seen(c, small, how):
    if not c.app or c.on != small.on or c.sign() != c.first:
        c.fresh(small.on)
    else:
        c.to_word()
    w = c.w
    c.first = None  # till it is seen that all is as it was
    if small.start:
        small.start[0](c)
        time.sleep(0.2)
    before, shape = w.js(OPEN), w.js(SHAPE)
    small.opens(c)
    c.app.wait(lambda: w.js(OPEN) != before, "it is open")
    time.sleep(0.3)
    sign = c.w.js(OPEN)
    ends(c, how, small)
    time.sleep(0.4)
    w.settle()
    left, who = [one for one in w.js(OPEN) if one not in before], w.js(WHO)
    if how == "beside" and who.startswith("in ") and w.js(OPEN) == sign:
        return "it stays"
    if how in ("escape", "commands") and not small.but and w.js(SHAPE) != shape:
        return f"chosen: {w.js(SHAPE)}, and not {shape}"
    w.type("zyx")
    w.settle()
    time.sleep(0.15)
    came = w.js(LETTERS)
    if who == "text" and came == "the word" and not left:
        w.press("BackSpace", "BackSpace", "BackSpace")
        w.settle()
        c.first = c.begun
        return "the word"
    return f"{who}; letters: {came}" + (f"; open: {', '.join(left)}" if left else "")


PARTS = 6


@pytest.mark.parametrize("part", range(PARTS))
def test_where_the_keys_are_afterwards(apps, part):
    c, wrong = Case(apps), []
    for name, small in list(SMALL.items())[part::PARTS]:
        for how in WAYS:
            if (how == "choice" and not small.chooses) or (how == "gone" and not small.hangs):
                continue
            try:
                got = seen(c, small, how)
            except NothingFree:
                continue
            except (AssertionError, TimeoutError) as e:
                got = f"{type(e).__name__}: {str(e)[:200]}"
            if got != wanted(small, how):
                wrong.append(f"{name}, {how}: {got}\n    and not {wanted(small, how)}")
                print(wrong[-1], flush=True)
    assert not wrong, "\n".join(wrong)


@pytest.mark.parametrize("part", range(PARTS // 2))
def test_what_he_types_at_once_behind_his_choice(apps, part):
    """however long the core takes: what he has chosen is done, and the letters are where they would be had he waited"""
    c, wrong = Case(apps, answer_ms=400), []
    for name, small in [one for one in SMALL.items() if one[1].chooses][part :: PARTS // 2]:
        c.fresh(small.on)
        w = c.w
        if small.start:
            small.start[0](c)
        before = w.js(OPEN)
        small.opens(c)
        c.app.wait(lambda: w.js(OPEN) != before, "it is open")
        time.sleep(1)
        small.chooses(c)
        w.type("zyx")
        where = wanted(small, "choice")
        where = where if "letters" not in where else re.search("letters: ([^;]*)", where)[1]
        try:
            c.app.wait(lambda: w.js(LETTERS) == where and not w.js("!!document.querySelector('.layer')"), "the letters")
        except TimeoutError:
            wrong.append(f"{name}: {w.js(LETTERS)}\n    and not {where}; open: {w.js(OPEN)}")
            print(wrong[-1], flush=True)
    assert not wrong, "\n".join(wrong)
