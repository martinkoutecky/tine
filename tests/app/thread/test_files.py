"""Files of this computer put into the notes: pasted, dropped, chosen (chapter 03, "Pictures and other files")."""
import datetime, json, os, pathlib, re, time

import pytest

from test_menu import offers
from test_pictures import PICTURES, on_the_screen, pictures, png
from test_windows import answers_the_box
from tinekit import *

pytestmark = pytest.mark.needs("window")


def assets(app):
    folder = pathlib.Path(app.graph) / "assets"
    return {p.name: p.read_bytes() for p in folder.iterdir()} if folder.exists() else {}


def clip(app, **contents):
    """on the system's clipboard, as another program puts it there"""
    app._sync_keys()
    app.screen.set_clipboard({k.replace("_", "/"): v for k, v in contents.items()})


def in_the_page(app, how, *files):
    """`files`: (name, bytes); `how` gets a DataTransfer that holds them"""
    made = ",".join(f"new File([new Uint8Array({list(data)})], {json.dumps(name)})" for name, data in files)
    app.main.js(f"(() => {{ const data = new DataTransfer(); for (const f of [{made}]) data.items.add(f); {how} }})()")


def drop(app, x, y, *files):
    app._sync_keys()  # a mouse never overtakes keys, a script does
    in_the_page(app, f"""for (const type of ['dragover', 'drop']) document.elementFromPoint({x}, {y})
        .dispatchEvent(new DragEvent(type, {{ dataTransfer: data, clientX: {x}, clientY: {y}, bubbles: true, cancelable: true }}))""", *files)


def middle_of(app, text):
    """a point in the row that holds `text`, behind its words"""
    app._sync_keys()  # else the row still grows under it
    return app.main.js(f"""(() => {{ const row = [...document.querySelectorAll('.cm-content .cm-line')].find(l => l.innerText.includes({json.dumps(text)}));
      const r = document.createRange(); r.selectNodeContents(row); const box = r.getBoundingClientRect(); return [box.right + 3, box.top + box.height / 2] }})()""")


def test_a_picture_is_pasted(apps):
    app = start(apps, "- see \n- last\n")
    end_of(app.main, "see")
    red = png(300, 200)
    clip(app, image_png=red)
    app.press("ctrl+v")
    app.wait(lambda: len(assets(app)) == 1, "the file is there")
    [(name, data)] = assets(app).items()
    assert name.endswith(".png") and data[:8] == red[:8]
    app.type(" now")  # one goes on writing behind it
    has(app, [f"see ![](../assets/{name.replace(' ', '%20')}) now", "last"])
    pictures(app, [[300, 200, 200]])
    on_the_screen(app, (200, 60, 40), 300 * 200)
    if folder := os.environ.get("PICTURES"):
        app.picture(pathlib.Path(folder, "pasted.png"))
    app.press("ctrl+z", "ctrl+z")
    has(app, ["see", "last"])
    assert len(assets(app)) == 1  # nothing takes a file away by itself


def test_words_go_before_a_picture_of_them(apps):
    app = start(apps, "- one\n")
    end_of(app.main, "one")
    clip(app, image_png=png(30, 20), text_plain=" two")
    app.press("ctrl+v")
    has(app, ["one two"])
    assert assets(app) == {}


def test_a_picture_is_copied_in_a_browser(apps):
    """it says also how a page would show the picture; that is no word"""
    app = start(apps, "- one\n")
    end_of(app.main, "one")
    clip(app, image_png=png(30, 20), text_html='<meta charset="utf-8"><img src="https://example.org/a.png" alt="a">')
    app.press("ctrl+v")
    app.wait(lambda: len(assets(app)) == 1, "the file is there")
    [name] = assets(app)
    assert re.fullmatch(r"image \d{4}-\d\d-\d\d \d\d-\d\d-\d\d\.png", name)  # it has no name of its own
    has(app, [f"one ![](../assets/{name.replace(' ', '%20')})"])


def test_a_file_is_copied_in_the_file_manager(apps, tmp_path):
    app = start(apps, "- one\n")
    there = tmp_path / "my plan.zip"
    there.write_bytes(b"PK plan")
    end_of(app.main, "one")
    app.type(" ")
    clip(app, **{"text_uri-list": there.as_uri() + "\r\n", "text_plain": str(there)})
    app.press("ctrl+v")
    has(app, ["one [my plan.zip](../assets/my%20plan.zip)"])
    app.type(" ")
    app.press("ctrl+v")  # the same once more: linked twice, there once
    has(app, ["one [my plan.zip](../assets/my%20plan.zip) [my plan.zip](../assets/my%20plan.zip)"])
    assert assets(app) == {"my plan.zip": b"PK plan"}
    assert there.read_bytes() == b"PK plan"


def test_files_are_dropped(apps):
    """each where it was dropped, none over another"""
    app = start(apps, "- first\n- second\n- third\n", )
    (pathlib.Path(app.graph) / "assets").mkdir(exist_ok=True)
    (pathlib.Path(app.graph) / "assets/A.png").write_bytes(b"mine")
    end_of(app.main, "third")
    drop(app, *middle_of(app, "second"), ("a.png", png(60, 40)), ("b.pdf", b"%PDF"))
    has(app, ["first", "second ![](../assets/a_2.png)\n![b.pdf](../assets/b.pdf)", "third"])
    assert assets(app)["A.png"] == b"mine"
    app.type("!")
    has(app, ["first", "second ![](../assets/a_2.png)\n![b.pdf](../assets/b.pdf)!", "third"])
    end_of(app.main, "third")  # where the cursor is, a picture is its text
    pictures(app, [[60, 40, 40]])
    # where there is no page nothing happens, and above all the window stays
    drop(app, 2, 2, ("c.png", png(60, 40)))
    says(app, "only be dropped onto a page")
    drop(app, *middle_of(app, "first"), ("d.png", png(60, 40)))
    app.wait(lambda: "d.png" in assets(app), "the next one")
    assert "c.png" not in assets(app)


def over(app, x, y):
    """files are held there; what shows where they would come: ("line", left, top, width, height), or the word"""
    in_the_page(app, f"""document.elementFromPoint({x}, {y}).dispatchEvent(new DragEvent('dragover',
        {{ dataTransfer: data, clientX: {x}, clientY: {y}, bubbles: true, cancelable: true }}))""", ("a.png", b"a"))
    return app.main.js("""(() => { const line = document.querySelector('.drop-line:not([hidden])'); const word = document.querySelector('.drop-word:not([hidden])');
      if (!line) return word?.innerText ?? null; const b = line.getBoundingClientRect(); return ['line', b.left, b.top, b.width, b.height] })()""")


def row_box(app, text):
    return app.main.js(f"""(() => {{ const row = [...document.querySelectorAll('.cm-content .cm-line')].find(l => l.innerText.includes({json.dumps(text)}));
      const r = document.createRange(); r.selectNodeContents(row); const b = r.getBoundingClientRect(); return [b.left, b.top, b.right, b.bottom] }})()""")


def test_a_line_shows_where_a_file_comes(apps):
    """in the words, beside a row at its end, under all rows in a block of its own; no page takes none"""
    app = start(apps, "- first\n- second\n\t- third\n")
    end_of(app.main, "first")
    first, third = row_box(app, "first"), row_box(app, "third")
    middle = (first[1] + first[3]) / 2
    seen = [over(app, x, middle) for x in ((first[0] + first[2]) / 2, first[2] + 200, first[0] - 40)]
    assert [s[0] for s in seen] == ["line"] * 3 and all(s[3] == 2 for s in seen), seen
    assert first[0] < seen[0][1] < first[2] - 4
    assert all(abs(s[1] - first[2]) < 3 for s in seen[1:]), seen
    looks(app, "over-a-row")
    line = over(app, first[0] + 100, third[3] + 120)
    assert line[0] == "line" and line[4] == 2 and line[3] > 100 and abs(line[2] - third[3]) < 8 and line[1] < third[0] - 10, (line, third)
    looks(app, "under-all")
    assert "onto a page" in over(app, 5, 5)
    looks(app, "nowhere")
    app.main.js("document.dispatchEvent(new DragEvent('dragleave', { bubbles: true }))")
    app.wait(lambda: app.main.js("!document.querySelector('.drop-line, .drop-word')"), "nothing stays when it goes away")
    drop(app, first[0] + 100, third[3] + 120, ("a.zip", b"a"))
    has(app, ["first", "second", "  third", "[a.zip](../assets/a.zip)"])
    drop(app, first[0] - 40, middle, ("b.zip", b"b"))
    has(app, ["first [b.zip](../assets/b.zip)", "second", "  third", "[a.zip](../assets/a.zip)"])
    app.press("ctrl+z", "ctrl+z")
    has(app, ["first", "second", "  third"])


def test_a_file_is_dropped_under_all_by_another_program(apps, tmp_path):
    app = start(apps, "- first\n- second\n")
    there = tmp_path / "a plan.png"
    there.write_bytes(png(60, 40))
    box = row_box(app, "second")
    x, y = app.main.on_screen(box[0] + 100, box[3] + 150)
    assert app.screen.drop(x, y, {"text/uri-list": there.as_uri() + "\r\n"})
    has(app, ["first", "second", "![](../assets/a%20plan.png)"])
    x, y = app.main.on_screen(5, 5)
    assert not app.screen.drop(x, y, {"text/uri-list": there.as_uri() + "\r\n"})
    app.type("!")  # the window stays, and the cursor
    has(app, ["first", "second", "![](../assets/a%20plan.png)!"])


def test_a_file_is_dropped_by_another_program(apps, tmp_path):
    """the way it really comes: the system's drag, to the page, into the graph"""
    app = start(apps, "- first\n- second\n")
    there = tmp_path / "a plan.png"
    there.write_bytes(png(60, 40))
    x, y = app.main.on_screen(*middle_of(app, "first"))
    assert app.screen.drop(x, y, {"text/uri-list": there.as_uri() + "\r\n"})
    has(app, ["first ![](../assets/a%20plan.png)", "second"])
    end_of(app.main, "second")
    pictures(app, [[60, 40, 40]])
    assert there.exists()


def test_who_writes_on_is_left_there(apps, tmp_path):
    """a large file takes its time: its link comes where it was pasted, and the letters stay where they are typed"""
    app = start(apps, "- first\n- second\n")
    film = tmp_path / "film.mp4"
    os.mkfifo(film)  # it is read to its end when this test says so
    end_of(app.main, "first")
    clip(app, **{"text_uri-list": film.as_uri() + "\r\n"})
    app.press("ctrl+v")
    app.type(" written")
    end_of(app.main, "second")
    app.type(" too")
    has(app, ["first written", "second too"])
    with film.open("wb") as going:
        going.write(bytes(5 << 20))
        going.flush()
        app.type(" now")
        has(app, ["first written", "second too now"])
        assert "film.mp4" not in assets(app)
    has(app, ["first ![](../assets/film.mp4) written", "second too now"])
    app.type(" here")
    has(app, ["first ![](../assets/film.mp4) written", "second too now here"])
    assert len(assets(app)["film.mp4"]) == 5 << 20


def slow(app, path):
    """pasted at the cursor, a file that comes only when somebody writes it"""
    os.mkfifo(path)
    clip(app, **{"text_uri-list": path.as_uri() + "\r\n"})
    app.press("ctrl+v")


def comes(path):
    path.write_bytes(path.name.encode())


def says(app, *words, window=None):
    app.wait(lambda: any(all(w in n for w in words) for n in notices(window or app.main)), f"it is said: {words}")


def looks(app, name):
    if folder := os.environ.get("PICTURES"):
        time.sleep(1)  # it stands in the page before it is on the screen
        app.picture(pathlib.Path(folder, f"{name}.png"))


def button(app, words):
    app.main.js(f"[...document.querySelectorAll('.notices button')].find(b => b.innerText === {json.dumps(words)}).click()")


def test_a_file_is_called_off(apps, tmp_path):
    """it alone: neither what was typed since, there or elsewhere, nor another file"""
    app = start(apps, "- first\n- second\n")
    end_of(app.main, "first")
    slow(app, tmp_path / "a.mp4")
    says(app, "on their way")
    app.type(" since")
    end_of(app.main, "second")
    app.type(" later")
    has(app, ["first since", "second later"])
    button(app, "Call it off")
    app.wait(lambda: not any("on their way" in n for n in notices(app.main)), "it waits no more")
    app.type("!")
    has(app, ["first since", "second later!"])
    with open(tmp_path / "a.mp4", "wb", 0) as writes:
        try:
            writes.write(b"a.mp4")
        except BrokenPipeError:
            pass  # nobody reads it any more
    drop(app, *middle_of(app, "second"), ("b.zip", b"b"))
    has(app, ["first since", "second later! [b.zip](../assets/b.zip)"])
    assert assets(app) == {"b.zip": b"b"}
    app.kill()  # it isn't on its way any more
    app = boot(apps, app.graph, home=app.home)
    app.wait(lambda: len(rows(app.main)) == 2, "today is shown")
    app.main.settle()
    assert not any("a.mp4" in n for n in notices(app.main))


@pytest.mark.parametrize("keys", [("Escape", "Delete"), ("Escape", "ctrl+x")])
def test_a_block_goes_while_its_file_is_on_its_way(apps, tmp_path, keys):
    """deleted stays deleted, and he is told where the file is"""
    app = start(apps, "- first\n- second\n- third\n")
    end_of(app.main, "second")
    slow(app, tmp_path / "a.mp4")
    says(app, "on their way")
    app.press(*keys)
    has(app, ["first", "third"])
    comes(tmp_path / "a.mp4")
    says(app, "assets/a.mp4", "gone")
    looks(app, f"place-gone-{keys[1]}")
    still(app)
    has(app, ["first", "third"])
    assert rows(app.main) == ["first", "third"] and assets(app) == {"a.mp4": b"a.mp4"}
    app.press("ctrl+z")
    has(app, ["first", "second", "third"])


def test_two_windows_while_a_file_is_on_its_way(apps, tmp_path):
    """what the other window writes or deletes meanwhile stands, and the link comes where it was asked for"""
    app = start(apps, "- first\n- second\n- third\n")
    other = second_window(app)
    app.main.activate()
    end_of(app.main, "first")
    slow(app, tmp_path / "a.mp4")
    says(app, "on their way")
    end_of(app.main, "third")
    slow(app, tmp_path / "b.mp4")
    other.activate()
    end_of(other, "first")
    other.type(" theirs")
    in_text(other, "third")
    other.press("Escape", "Delete")
    has(app, ["first theirs", "second"])
    comes(tmp_path / "a.mp4")
    comes(tmp_path / "b.mp4")
    has(app, ["first ![](../assets/a.mp4) theirs", "second"])
    says(app, "assets/b.mp4", "gone")
    app.wait(lambda: rows(other) == rows(app.main, but_held=True) and len(rows(other)) == 2, "both windows show it")
    assert set(assets(app)) == {"a.mp4", "b.mp4"}


def test_a_file_on_an_org_page(apps):
    org = JOURNAL.replace(".md", ".org")
    app = boot(apps, apps.graph({org: "* first\n"}))
    app.wait(lambda: "first" in rows(app.main), "today is shown")
    drop(app, *middle_of(app, "first"), ("a b.png", png(60, 40)), ("c.zip", b"c"))
    app.wait(lambda: app.read(org).count("../assets/") == 2, "both links")
    assert app.read(org).startswith("* first [[../assets/a b.png]]\n"), app.read(org)
    pictures(app, [[60, 40, 40]])


def test_closing_while_a_file_is_on_its_way(apps, tmp_path):
    """it says what it waits for; at the second press the app asks, and closing now takes nothing but the file"""
    app = start(apps, "- first\n")
    end_of(app.main, "first")
    slow(app, tmp_path / "a.mp4")
    app.type(" since")
    has(app, ["first since"])
    app.main.close()
    says(app, "a.mp4", "closes by itself")
    looks(app, "closes-behind")
    box = answers_the_box(app)
    looks(app, "close-anyway")
    app.screen.press("Return")
    app.wait(lambda: box not in app.screen.windows(), "the box goes")
    assert app.proc.poll() is None, "to wait is the default"
    comes(tmp_path / "a.mp4")
    assert app.exit(20) == 0
    has(app, ["first ![](../assets/a.mp4) since"])


def closes_beside(app, tmp_path):
    """a second window, into which a file is on its way, is closed: it goes at once, as the first one is there"""
    second = second_window(app)
    end_of(second, "first")
    slow(app, tmp_path / "a.mp4")
    second.type(" since")
    second.close()
    app.wait(lambda: len(app.windows()) == 1, "it goes at once")
    app.main.activate()
    has(app, ["first since"])


def test_a_window_goes_and_its_file_comes(apps, tmp_path):
    app = start(apps, "- first\n")
    closes_beside(app, tmp_path)
    comes(tmp_path / "a.mp4")
    has(app, ["first ![](../assets/a.mp4) since"])
    assert app.close() == 0


def test_a_window_goes_and_then_the_row_of_its_file(apps, tmp_path):
    """nothing links to it when it comes, and the window that is left says where it lies"""
    app = start(apps, "- first\n- second\n")
    second = second_window(app)
    end_of(second, "first")
    slow(app, tmp_path / "a.mp4")
    second.type(" since")
    second.close()
    app.wait(lambda: len(app.windows()) == 1, "it goes at once")
    app.main.activate()
    has(app, ["first since", "second"])
    end_of(app.main, "since")
    app.press("Escape", "Delete")
    has(app, ["second"])
    comes(tmp_path / "a.mp4")
    says(app, "assets/a.mp4", "nothing links to it")
    assert set(assets(app)) == {"a.mp4"}
    looks(app, "told-in-the-other-window")


def test_the_last_window_waits_for_the_file_of_another(apps, tmp_path):
    app = start(apps, "- first\n")
    closes_beside(app, tmp_path)
    app.main.close()
    says(app, "a.mp4", "closes by itself")
    box = answers_the_box(app)
    app.screen.press("Return")
    app.wait(lambda: box not in app.screen.windows(), "the box goes")
    comes(tmp_path / "a.mp4")
    assert app.exit(20) == 0
    has(app, ["first ![](../assets/a.mp4) since"])


def test_closed_without_the_file_of_another(apps, tmp_path):
    app = start(apps, "- first\n")
    closes_beside(app, tmp_path)
    app.main.close()
    says(app, "a.mp4", "closes by itself")
    answers_the_box(app, "shift+Tab", "Return")
    assert app.exit(20) == 0
    has(app, ["first since"])
    assert assets(app) == {}


def test_closed_without_its_file(apps, tmp_path):
    """he has decided so: nothing of it is there, and the next start says nothing"""
    app = start(apps, "- first\n")
    end_of(app.main, "first")
    slow(app, tmp_path / "a.mp4")
    app.type(" since")
    app.main.close()
    says(app, "a.mp4", "closes by itself")
    app.type(" and since then")  # only the file is left out
    answers_the_box(app, "shift+Tab", "Return")
    assert app.exit(20) == 0
    has(app, ["first since and since then"])
    assert assets(app) == {}
    app = boot(apps, app.graph, home=app.home)
    app.wait(lambda: rows(app.main) == ["first since and since then"], "today is shown")
    app.main.settle()
    assert not any("a.mp4" in n for n in notices(app.main))


def test_killed_while_a_file_is_on_its_way(apps, tmp_path):
    """the next start says so, once"""
    app = start(apps, "- first\n")
    end_of(app.main, "first")
    slow(app, tmp_path / "a.mp4")
    app.type(" since")
    has(app, ["first since"])
    app.kill()
    app = boot(apps, app.graph, home=app.home)
    says(app, "a.mp4", "never arrived")
    looks(app, "never-came")
    has(app, ["first since"])
    assert app.close() == 0
    app = boot(apps, app.graph, home=app.home)
    app.wait(lambda: rows(app.main) == ["first since"], "today is shown")
    app.main.settle()
    assert not any("a.mp4" in n for n in notices(app.main))


def test_a_folder_is_pasted(apps, tmp_path):
    app = start(apps, "- first\n")
    end_of(app.main, "first")
    (tmp_path / "all").mkdir()
    clip(app, **{"text_uri-list": (tmp_path / "all").as_uri() + "\r\n"})
    app.press("ctrl+v")
    says(app, "all", "it is a folder")
    app.type(" more")
    has(app, ["first more"])
    assert assets(app) == {}


def test_undo_while_a_file_is_on_its_way(apps, tmp_path):
    """the paste has its place among what was done: what was typed since goes first, then the paste, for good"""
    app = start(apps, "- first\n- second\n")
    for name in ("a.mp4", "b.mp4"):
        os.mkfifo(tmp_path / name)
    for name, row, typed in (("a.mp4", "first", " since"), ("b.mp4", "second", " later")):
        end_of(app.main, row)
        clip(app, **{"text_uri-list": (tmp_path / name).as_uri() + "\r\n"})
        app.press("ctrl+v")
        app.type(typed)
    has(app, ["first since", "second later"])
    app.wait(lambda: any("on their way" in n for n in notices(app.main)), "it is said that they are on their way")
    if folder := os.environ.get("PICTURES"):
        app.picture(pathlib.Path(folder, "on-its-way.png"))
    app.press("ctrl+z")
    has(app, ["first since", "second"])
    app.press("ctrl+z")  # the second file is called off
    comes(tmp_path / "a.mp4")
    app.wait(lambda: set(assets(app)) == {"a.mp4"}, "the first is there")
    has(app, ["first ![](../assets/a.mp4) since", "second"])
    app.press("ctrl+z")
    has(app, ["first ![](../assets/a.mp4)", "second"])
    app.press("ctrl+z")
    has(app, ["first", "second"])


def test_what_can_not_be_kept_is_said(apps):
    """no link to what is not there; and what is there stays"""
    app = start(apps, "- first\n")
    folder = pathlib.Path(app.graph) / "assets"
    folder.mkdir(exist_ok=True)
    folder.chmod(0o500)
    try:
        drop(app, *middle_of(app, "first"), ("a.zip", b"x"))
        app.wait(lambda: any("a.zip" in n for n in notices(app.main)), "it is said")
    finally:
        folder.chmod(0o700)
    app.type(" more")
    has(app, ["first more"])
    assert assets(app) == {}


def test_a_file_is_chosen(apps, tmp_path):
    app = start(apps, "- first\n- second\n")
    there = tmp_path / "chosen.zip"
    there.write_bytes(b"chosen")
    end_of(app.main, "first")
    app.type(" /file")
    offers(app, ["*Insert a picture or file…"])
    app.press("Return")
    app.wait(lambda: app.screen.active() != app.main.xid, "the system asks which")

    def is_taken():
        """GTK loses letters that come while its field for the path opens: then once more"""
        if app.screen.active() == app.main.xid:
            return True
        app.screen.press("ctrl+l")
        time.sleep(0.5)
        app.screen.press("ctrl+a")
        app.screen.type(str(there))
        time.sleep(0.5)
        app.screen.press("Return")
        time.sleep(1)
        return False

    app.wait(is_taken, "the system's window takes the path", 30)
    has(app, ["first [chosen.zip](../assets/chosen.zip)", "second"])
    assert assets(app) == {"chosen.zip": b"chosen"}


def test_names_by_a_pattern(apps):
    app = start(apps, "- first\n")
    app.press("ctrl+,")
    app.wait(lambda: app.main.js("!!document.querySelector('.settings')"), "the settings")
    app.type("called")
    box = "document.querySelector('.settings .setting input')"
    app.wait(lambda: app.main.js("document.activeElement.value") == "called", "the whole word")
    app.wait(lambda: app.main.js(f"{box}?.value") == "<name>", "the setting")
    if folder := os.environ.get("PICTURES"):
        time.sleep(1)  # it stands in the page before it is on the screen
        app.picture(pathlib.Path(folder, "names.png"))
    app.main.js(f"{box}.select(); {box}.focus()")
    app.type("<date> <time> <nam>")
    app.wait(lambda: "<nam> stands for nothing" in app.main.text(".settings"), "it is said at once")
    looks(app, "unknown-sign")
    app.press("Tab")
    app.main.js(f"{box}.select(); {box}.focus()")
    app.type("<date> <name>")
    app.wait(lambda: "stands for nothing" not in app.main.text(".settings"), "and that it is right again")
    app.press("Tab", "Escape")
    if app.main.js("!!document.querySelector('.settings')"):
        app.press("Escape")
    app.wait(lambda: app.main.js("!document.querySelector('.settings')"), "the settings are closed")
    drop(app, *middle_of(app, "first"), ("a.png", png(60, 40)))
    today = f"{datetime.date.today():%Y-%m-%d}"
    has(app, [f"first ![](../assets/{today}%20a.png)"])


def test_attachments_outside_the_graph(apps, tmp_path):
    """only after one has allowed it, once for this folder"""
    there, graph = tmp_path / "my attachments", pathlib.Path(apps.graph({JOURNAL: "- see ![](../assets/old.png)\n- last\n"}))
    there.mkdir()
    (there / "old.png").write_bytes(png(60, 40))
    if (graph / "assets").exists():
        (graph / "assets").rmdir()
    (graph / "assets").symlink_to(there)
    app = boot(apps, graph)
    app.wait(lambda: rows(app.main), "today is shown")
    allow = "[...document.querySelectorAll('.notices button')].find(b => b.innerText.startsWith('Allow'))"
    app.wait(lambda: app.main.js(f"!!{allow}"), "it asks")
    assert any(str(there) in n for n in notices(app.main))
    if folder := os.environ.get("PICTURES"):
        time.sleep(1)  # it stands in the page before it is on the screen
        app.picture(pathlib.Path(folder, "asks.png"))
    end_of(app.main, "last")
    drop(app, *middle_of(app, "last"), ("new.png", png(30, 20)))
    app.wait(lambda: any("new.png" in n for n in notices(app.main)), "it is said that it was not added")
    says(app, "new.png", "you have to allow it first")
    looks(app, "not-allowed")
    assert [p.name for p in there.iterdir()] == ["old.png"]
    app.main.js(f"{allow}.click()")
    pictures(app, [[60, 40, 40]])
    app.wait(lambda: not app.main.js(f"!!{allow}"), "it asks no more")
    drop(app, *middle_of(app, "last"), ("new.png", png(30, 20)))
    has(app, ["see ![](../assets/old.png)", "last ![](../assets/new.png)"])
    assert sorted(p.name for p in there.iterdir()) == ["new.png", "old.png"]
    assert app.close() == 0
    app = boot(apps, app.graph, home=app.home)
    app.wait(lambda: rows(app.main), "today is shown")
    end_of(app.main, "see")
    pictures(app, [[30, 20, 20]])
    assert not app.main.js(f"!!{allow}")


def test_attachments_outside_not_on_this_device(apps, tmp_path):
    """the no is kept; the empty place of the picture says why and leads to the question, and so does a new file"""
    there, graph = tmp_path / "my attachments", pathlib.Path(apps.graph({JOURNAL: "- see ![](../assets/old.png)\n- last\n"}))
    there.mkdir()
    (there / "old.png").write_bytes(png(60, 40))
    if (graph / "assets").exists():
        (graph / "assets").rmdir()
    (graph / "assets").symlink_to(there)
    app = boot(apps, graph)
    says(app, "my attachments")
    button(app, "Not on this device")
    asks = lambda: any("my attachments" in n for n in notices(app.main))
    app.wait(lambda: not asks(), "it asks no more")
    assert app.close() == 0
    app = boot(apps, app.graph, home=app.home)
    app.wait(lambda: rows(app.main), "today is shown")
    end_of(app.main, "last")
    why = "document.querySelector('.slot .missing button')"
    app.wait(lambda: app.main.js(f"!!{why}"), "the place says why")
    app.main.settle()
    assert not asks()
    looks(app, "not-here")
    app.main.click(".slot .missing button")
    says(app, "my attachments")
    button(app, "Not on this device")
    app.wait(lambda: not asks(), "it asks no more")
    drop(app, *middle_of(app, "last"), ("new.png", png(30, 20)))
    says(app, "new.png", "you have to allow it first")
    says(app, "in", "my attachments")
    looks(app, "not-here-asks")
    button(app, "Allow this folder")
    pictures(app, [[60, 40, 40]])
    has(app, ["see ![](../assets/old.png)", "last"])
