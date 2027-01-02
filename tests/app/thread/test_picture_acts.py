"""What is done with a picture in a text: made larger and smaller, seen large, copied, removed with its file (chapter 03)."""
import os, pathlib, re

import pytest

from test_files import assets, button, clip, looks, says
from test_pictures import pictures, png, with_pictures
from tinekit import *

pytestmark = pytest.mark.needs("window")
SLOT = ".cm-content .slot"
A = "![](../assets/a.png)"
BLUE = (40, 60, 200)


def room(app):
    """of a row, for a picture"""
    return app.main.js(f"""(() => {{ const row = document.querySelector('{SLOT}').parentElement, style = getComputedStyle(row);
      return row.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight) }})()""")


def wide(app, nth=0):
    return app.main.js(f"Math.round(document.querySelectorAll('{SLOT} img')[{nth}]?.getBoundingClientRect().width ?? 0)")


def bin_of(app):
    folder = pathlib.Path(app.graph, "logseq/.recycle")
    return [p.read_bytes() for p in folder.iterdir() if p.is_file()] if folder.exists() else []


def from_menu(app, line, on=f"{SLOT} img"):
    app.main.click(on, button=3)
    app.main.click("[role^=menuitem]", text=line)


def test_pulled_to_another_size(apps):
    app = with_pictures(apps, f"- see {A} today\n- second\n", {"assets/a.png": png(300, 200)})
    pictures(app, [[300, 200, 200]])
    end_of(app.main, "second")
    app.main.drag(f"{SLOT} .grip", {"selector": SLOT, "at": (0.5, 0.95)})
    app.wait(lambda: "width" in app.read(JOURNAL), "it is written")
    [said] = re.findall(r'^- see !\[\]\(\.\./assets/a\.png\){:width "(\d+)%"} today$', app.read(JOURNAL), re.M)
    assert abs(int(said) - 100 * 150 / room(app)) <= 3, said
    assert abs(wide(app) - int(said) * room(app) / 100) <= 1
    looks(app, "pulled")
    app.press("ctrl+z")  # one step, though it went through many sizes
    has(app, [f"see {A} today", "second"])
    pictures(app, [[300, 200, 200]])
    app.press("ctrl+shift+z")
    has(app, [f'see {A}{{:width "{said}%"}} today', "second"])
    app.type(" row")  # the cursor stayed where it was
    has(app, [f'see {A}{{:width "{said}%"}} today', "second row"])


def test_escape_while_it_is_pulled(apps):
    app = with_pictures(apps, f"- {A}\n- second\n", {"assets/a.png": png(300, 200)})
    pictures(app, [[300, 200, 200]])
    end_of(app.main, "second")
    w = app.main
    (x, y), hand = w.locate(f"{SLOT} .grip"), app.screen
    hand.move(x, y)
    hand.button(True)
    for by in range(0, 120, 20):
        hand.move(x - by, y)
    app.wait(lambda: wide(app) < 250, "it follows the hand")
    app.press("Escape")
    app.wait(lambda: wide(app) == 300, "it is as it was")
    hand.move(x - 150, y)
    hand.button(False)
    w.settle()
    assert wide(app) == 300
    app.type("!")
    has(app, [A, "second!"])


def test_its_size_from_the_menu(apps):
    app = with_pictures(apps, f'- {A}{{:height 50}} one\n- {A} two\n- last\n', {"assets/a.png": png(300, 200)})
    app.wait(lambda: wide(app) == 75 and wide(app, 1) == 300, "as large as the text says")
    app.main.settle()  # so high are their rows too
    end_of(app.main, "last")
    app.main.click(f"{SLOT} img", button=3)
    app.wait(lambda: app.main.js("!!document.querySelector('[role^=menuitem]')"), "the menu")
    looks(app, "picture-menu")
    app.main.click("[role^=menuitem]", text="Picture half as wide as the text")
    has(app, [f'{A}{{:width "50%"}} one', f"{A} two", "last"])
    app.wait(lambda: abs(wide(app) - room(app) / 2) <= 1, "it is so wide")
    from_menu(app, "Picture in its own size")
    has(app, [f"{A} one", f"{A} two", "last"])
    app.press("ctrl+z", "ctrl+z")
    has(app, [f"{A}{{:height 50}} one", f"{A} two", "last"])
    app.type("!")
    has(app, [f"{A}{{:height 50}} one", f"{A} two", "last!"])


def test_what_one_reads_stands_still_while_a_picture_grows(apps):
    """above the row with the cursor"""
    app = with_pictures(apps, f"- {A} one\n" + "".join(f"- row {n}\n" for n in range(26)), {"assets/a.png": png(300, 200)})
    pictures(app, [[300, 200, 200]])
    end_of(app.main, "row 9")
    w = app.main
    top = """(() => { const c = document.querySelector('.cm-content'); const r = [...c.querySelectorAll('.cm-line')].find(l => l.innerText.trim() === 'row 9');
      return r && Math.round(r.getBoundingClientRect().top) })()"""
    w.wheel(1)
    w.settle()
    before, scrolled = w.js(top), w.js("document.querySelector('.cm-scroller').scrollTop")
    path = pathlib.Path(app.graph, "assets/a.png")
    path.write_bytes(png(300, 330))
    app.wait(lambda: w.js("document.querySelector('.cm-content .slot img')?.naturalHeight ?? 330") == 330, "the other picture is seen")
    app.type("9")
    w.settle()
    after = w.js(top.replace("'row 9'", "'row 99'"))
    assert abs(after - before) <= 1, (before, after)
    assert w.js("document.querySelector('.cm-scroller').scrollTop") - scrolled > 100  # it did grow above it


LARGE = """(() => { const l = document.querySelector('.large'); if (!l) return null; const p = l.querySelector('img');
  return [l.querySelector('.name').innerText, l.querySelector('.nth')?.innerText ?? '', p ? p.naturalWidth : 0] })()"""


def large(app, *wanted):
    expect(app, lambda: app.main.js(LARGE), list(wanted) if wanted else None, "what is seen large")


def test_seen_large(apps):
    text = f"- {A} one\n- ![](../assets/no.png) not there\n- under\n\t- ![](../assets/b.png)\n- last\n"
    app = with_pictures(apps, text, {"assets/a.png": png(300, 200), "assets/b.png": png(600, 100, BLUE)})
    app.wait(lambda: wide(app, 1), "both are there")
    app.main.settle()
    end_of(app.main, "last")
    app.main.click(f"{SLOT} img")
    large(app, "a.png", "1 of 3", 300)
    looks(app, "large")
    app.press("Right")
    large(app, "no.png", "2 of 3", 0)
    app.press("Right")
    large(app, "b.png", "3 of 3", 600)
    looks(app, "large-next")
    size = lambda: app.main.js("document.querySelector('.large img').getBoundingClientRect().width")
    fits = size()
    app.press("Right")  # there is none
    app.press("plus")
    app.wait(lambda: size() > fits * 1.2, "it is larger")
    app.main.wheel(-2, ".large img")
    app.wait(lambda: size() > fits * 1.4, "and larger")
    app.press("0")
    app.wait(lambda: abs(size() - fits) < 1, "it fits in again")
    app.press("Home")
    large(app, "a.png", "1 of 3", 300)
    app.press("Escape")
    large(app)
    app.type("!")  # the cursor is where it was
    has(app, outline(text)[:-1] + ["last!"])
    app.main.click(f"{SLOT} img")
    large(app, "a.png", "1 of 3", 300)
    app.main.click(".large .stage", at=(0.02, 0.5))  # beside it
    large(app)


def test_copied(apps):
    app = with_pictures(apps, f"- {A}\n- last\n", {"assets/a.png": png(300, 200)})
    pictures(app, [[300, 200, 200]])
    end_of(app.main, "last")
    from_menu(app, "Copy the picture")
    file = pathlib.Path(app.graph, "assets/a.png")
    app.wait(lambda: (app.clipboard("text/uri-list") or "").strip() == file.as_uri(), "the file manager can take the file")
    assert app.clipboard("image/png")[:4] == b"\x89PNG"  # a program that draws, the picture
    app.type(" ")
    app.press("ctrl+v")  # here it is the same file, not another
    has(app, [A, f"last {A}"])
    assert list(assets(app)) == ["a.png"]


def ask_to_remove(app):
    from_menu(app, "Remove the picture and its file")
    app.wait(lambda: "Remove a.png?" in (app.main.text("[role=dialog]") or ""), "it asks")


def remove(app):
    ask_to_remove(app)
    app.main.click("[role=dialog] button", text="Remove the picture and its file")


def test_removed_with_its_file(apps):
    data = png(300, 200)
    app = with_pictures(apps, f"- see {A} today\n- last\n", {"assets/a.png": data})
    pictures(app, [[300, 200, 200]])
    end_of(app.main, "last")
    ask_to_remove(app)
    looks(app, "removing")
    app.press("Escape")
    app.type("!")
    has(app, [f"see {A} today", "last!"])
    remove(app)
    has(app, ["see today", "last!"])
    app.wait(lambda: not assets(app), "the file is gone")
    assert bin_of(app) == [data]
    app.press("ctrl+z")
    has(app, [f"see {A} today", "last!"])
    app.wait(lambda: assets(app) == {"a.png": data}, "it is back")
    pictures(app, [[300, 200, 200]])
    app.press("ctrl+shift+z")
    app.wait(lambda: not assets(app), "gone again")
    has(app, ["see today", "last!"])
    app.type("?")
    has(app, ["see today", "last!?"])


@pytest.mark.parametrize("where", ["here", "another page", "a page nobody opened, by its name alone"])
def test_what_another_uses_stays(apps, where):
    app = with_pictures(apps, f"- see {A} today\n" + (f"- {A} too\n" if where == "here" else "") + "- last\n", {"assets/a.png": png(300, 200)})
    if where == "another page":
        write(app.graph, "pages/Ferry.md", f"- {A}\n")
    elif where != "here":
        write(app.graph, "pages/Ferry.md", '- <img src="../assets/a.png">\n')
    app.wait(lambda: wide(app), "it is there")
    remove(app)
    says(app, "a.png stays")
    has(app, ["see today", *([f"{A} too"] if where == "here" else []), "last"])
    assert list(assets(app)) == ["a.png"] and not bin_of(app)


def test_of_several_called_off_those_already_there_go(apps, tmp_path):
    app = start(apps, "- first\n- last\n")
    end_of(app.main, "first")
    (tmp_path / "a.zip").write_bytes(b"a")
    os.mkfifo(tmp_path / "b.zip")
    clip(app, **{"text_uri-list": "".join(f"{(tmp_path / n).as_uri()}\r\n" for n in ("a.zip", "b.zip"))})
    app.press("ctrl+v")
    says(app, "on their way")
    app.wait(lambda: "a.zip" in assets(app), "the first is there")
    button(app, "Call it off")
    app.wait(lambda: not assets(app), "it goes too")
    app.wait(lambda: bin_of(app) == [b"a"], "to the trash")
    app.type("!")
    has(app, ["first!", "last"])


def test_pasted_after_it_was_removed_it_comes_back(apps):
    """its block was cut, and pasted when the file had gone"""
    data = png(300, 200)
    app = with_pictures(apps, f"- {A} one\n- {A} two\n- last\n", {"assets/a.png": data})
    app.wait(lambda: wide(app, 1), "both are there")
    app.main.settle()
    end_of(app.main, "two")
    app.press("Escape", "ctrl+x")
    has(app, [f"{A} one", "last"])
    remove(app)
    has(app, ["one", "last"])
    app.wait(lambda: not assets(app), "the file is gone")
    end_of(app.main, "last")
    app.press("ctrl+v")
    app.wait(lambda: assets(app) == {"a.png": data}, "it is back")
    app.wait(lambda: wide(app), "one sees it again")


@pytest.mark.parametrize("how", ["typed", "another program", "while Tine was closed"])
def test_named_again_after_a_restart_it_comes_back(apps, how):
    data = png(300, 200)
    app = with_pictures(apps, f"- {A} one\n- last\n", {"assets/a.png": data})
    pictures(app, [[300, 200, 200]])
    end_of(app.main, "last")
    remove(app)
    has(app, ["one", "last"])
    assert app.close() == 0  # at once: it waits until the file has gone
    assert assets(app) == {} and bin_of(app) == [data]
    named = f"- one\n- last\n- again {A}\n"
    if how == "while Tine was closed":
        write(app.graph, JOURNAL, named)
    app = boot(apps, app.graph, home=app.home)
    app.wait(lambda: rows(app.main), "today is shown")
    if how == "typed":
        end_of(app.main, "last")
        app.type(f" {A}")
        end_of(app.main, "one")
    elif how == "another program":
        write(app.graph, JOURNAL, named)
    app.wait(lambda: assets(app) == {"a.png": data}, "it is back")
    app.wait(lambda: not bin_of(app), "and no longer in the trash")
    pictures(app, [[300, 200, 200]])
    has(app, ["one", f"last {A}"] if how == "typed" else ["one", "last", f"again {A}"])


def test_moved_to_another_place(apps):
    """as one does it: copied, removed, pasted there"""
    data = png(300, 200)
    app = with_pictures(apps, f"- {A} one\n- last\n", {"assets/a.png": data})
    pictures(app, [[300, 200, 200]])
    app.main.settle()
    end_of(app.main, "last")
    from_menu(app, "Copy the picture")
    app.wait(lambda: app.clipboard("text/uri-list"), "it is copied")
    remove(app)
    has(app, ["one", "last"])
    app.wait(lambda: not assets(app), "the file is gone")
    app.type(" ")
    app.press("ctrl+v")
    app.wait(lambda: assets(app) == {"a.png": data}, "it is back")
    app.type(" now")  # beside the cursor one sees its text
    has(app, ["one", f"last {A} now"])
    pictures(app, [[300, 200, 200]])


def test_keys_after_a_click_beside_the_buttons(apps):
    app = with_pictures(apps, f"- {A} one\n- ![](../assets/b.png)\n- last\n", {"assets/a.png": png(300, 200), "assets/b.png": png(600, 100, BLUE)})
    app.wait(lambda: wide(app, 1), "both are there")
    app.main.settle()
    app.main.click(f"{SLOT} img")
    large(app, "a.png", "1 of 2", 300)
    app.main.click(".large .about", at=(0.05, 0.5))
    app.press("Right")
    large(app, "b.png", "2 of 2", 600)
    app.main.click(".large .about button:last-child")
    large(app)
