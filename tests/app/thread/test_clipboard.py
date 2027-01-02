"""Copy, cut and paste in the real window: the system's clipboard as other programs see it, the file, the cursor (chapter 02)."""
import os, random, re, time

import pytest

from tinekit import *

A = "6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001"
PLAN = f"- plan\n  id:: {A}\n  collapsed:: true\n\t- paint\n\t  price:: 5\n- end\n- see (({A}))\n"
FENCE = "- plan\n\t- paint\n\t  price:: 5"


def select(window, text):
    end_of(window, text, ["Escape"])


def test_a_folded_block_with_all_under_it(apps):
    app = start(apps, PLAN)
    select(app.main, "plan")
    app.press("ctrl+c")
    app.wait(lambda: app.clipboard() == FENCE, "the outline is on the clipboard")
    assert app.read(JOURNAL) == PLAN
    app.press("ctrl+x")
    has(app, ["end", f"see (({A}))"])
    assert app.clipboard() == FENCE
    end_of(app.main, "end")
    app.press("ctrl+v")
    app.type("!")
    app.wait(lambda: app.read(JOURNAL) == f"- end\n- plan!\n  id:: {A}\n  collapsed:: true\n\t- paint\n\t  price:: 5\n- see (({A}))\n",
             "the same blocks stand behind, and the letter at the cursor")
    app.press("ctrl+z", "ctrl+z", "ctrl+z")
    app.wait(lambda: app.read(JOURNAL) == PLAN, "Undo: the letter, the paste, the cut")
    assert not [n for n in notices(app.main) if "link" in n or "clipboard" in n]


@pytest.mark.parametrize("delay", ["0", "300"])
def test_the_block_with_the_cursor_and_nothing_chosen(apps, delay):
    """the folded block goes with all under it, one writes on above, and the reference follows to where it is pasted"""
    app = start(apps, "- first\n" + PLAN, answer_ms=delay)
    end_of(app.main, "plan", ["Left", "ctrl+x"])
    app.type("!")
    has(app, ["first!", "end", f"see (({A}))"])
    assert app.clipboard() == FENCE
    end_of(app.main, "end", ["ctrl+v"])
    app.type("?")
    moved = f"- first!\n- end\n- plan?\n  id:: {A}\n  collapsed:: true\n\t- paint\n\t  price:: 5\n- see (({A}))\n"
    app.wait(lambda: app.read(JOURNAL) == moved, "the same blocks stand behind")
    app.press("ctrl+z", "ctrl+z", "ctrl+z", "ctrl+z")
    app.wait(lambda: app.read(JOURNAL) == "- first\n" + PLAN, "Undo: a letter, the paste, a letter, the cut")
    app.type("+")
    has(app, ["first", "pla+n", "  paint\nprice:: 5", "end", f"see (({A}))"])
    assert not [n for n in notices(app.main) if "link" in n or "clipboard" in n]


def test_the_only_block_with_the_cursor(apps):
    app = start(apps, f"- one\n  id:: {A}\n")
    end_of(app.main, "one", ["ctrl+x"])
    has(app, [])
    app.press("ctrl+x")  # an empty row is no block: the clipboard keeps what it has
    app.settle()
    assert app.clipboard() == "- one"
    app.press("ctrl+v")
    app.type("!")
    app.wait(lambda: app.read(JOURNAL) == f"- one!\n  id:: {A}\n", "it is back, and one writes in it")


def test_the_cursor_in_the_first_row_of_an_embed(apps):
    """a key for the whole block goes to the block that holds the embed (W14)"""
    source, embed = f"- the plan\n  id:: {A}\n\t- walls\n", f"{{{{embed (({A}))}}}}"
    app = boot(apps, apps.graph({"pages/source.md": source, JOURNAL: f"- before\n- {embed}\n- after\n"}))
    shows(app, app.main, ["before", "the plan", "walls", "after"])
    end_of(app.main, "the plan", ["ctrl+x"])
    has(app, ["before", "after"])
    assert app.clipboard() == f"- {embed}"
    end_of(app.main, "after", ["ctrl+v"])
    has(app, ["before", "after", embed])
    assert app.read("pages/source.md") == source


def test_copy_with_a_mere_cursor_means_the_block_that_cut_takes(apps):
    """in an embed's first row the block that holds the embed, for the one key as for the other (W14)"""
    source, embed = f"- the plan\n  id:: {A}\n", f"{{{{embed (({A}))}}}}"
    app = boot(apps, apps.graph({"pages/source.md": source, JOURNAL: f"- {embed}\n- after\n"}))
    shows(app, app.main, ["the plan", "after"])
    end_of(app.main, "the plan", ["ctrl+c"])
    app.wait(lambda: re.fullmatch(r"\(\([0-9a-f-]{36}\)\)", app.clipboard() or ""), "a reference")
    its = app.clipboard()[2:-2]
    app.wait(lambda: app.read(JOURNAL) == f"- {embed}\n  id:: {its}\n- after\n", "to the block that holds the embed")
    assert app.read("pages/source.md") == source


def test_what_is_cut_unseen_is_told_with_the_way_back(apps):
    text = "- plan\n  collapsed:: true\n\t- paint\n\t\t- red\n- open\n\t- seen\n- end\n"
    app = start(apps, text)
    said = lambda: [n for n in notices(app.main) if "Cut, with" in n]
    end_of(app.main, "open", ["ctrl+x"])
    has(app, ["plan", "  paint", "    red", "end"])
    app.settle()
    assert not said()  # one saw what went
    end_of(app.main, "plan", ["ctrl+x"])
    app.wait(lambda: any("Cut, with 2 blocks under it." in n for n in said()), "how much went unseen")
    app.main.click(".notices button", text="Undo")
    has(app, ["plan", "  paint", "    red", "end"])
    app.wait(lambda: not said(), "said and gone")
    end_of(app.main, "plan", ["ctrl+x"])
    app.wait(said, "again")
    app.type(" x")
    app.settle()
    assert said(), "he may not have looked up yet"
    end_of(app.main, "end")
    app.settle()
    assert said(), "nor is he done with it when he goes on elsewhere"
    time.sleep(10)
    end_of(app.main, "end")
    app.wait(lambda: not said(), "later it goes with a press")


def test_cut_of_all_that_a_reference_shows(apps):
    """the block goes with what stood under it, and what is typed then doesn't bring back half of it"""
    note = "- see [[Ferry]]\n\t- under it\n"
    app = start(apps, {JOURNAL: "- to [[Ferry]]\n", "pages/Note.md": note, "pages/Ferry.md": "- times\n"})
    app.main.click(".mark.PageLink", text="Ferry")
    app.wait(lambda: "see Ferry" in rows(app.main), "the references")
    end_of(app.main, "see", ["ctrl+x"])
    has(app, [], "pages/Note.md")
    app.type("zz")
    app.settle()
    assert outline(app.read("pages/Note.md")) == []
    assert app.clipboard() == "- see [[Ferry]]\n\t- under it"
    assert any("No block has the cursor" in n for n in notices(app.main))


def test_the_pages_own_properties_are_not_cut(apps):
    text = "tags:: a\n\n- one\n"
    app = boot(apps, apps.graph({JOURNAL: text}))
    app.wait(lambda: "one" in rows(app.main), "today is shown")
    app.copy("from before")
    end_of(app.main, "tags", ["ctrl+x"])
    app.settle()
    assert (app.clipboard(), app.read(JOURNAL)) == ("from before", text)


@pytest.mark.parametrize("key", ["ctrl+x", "Delete", "shift+Delete"])
def test_an_open_menu_keeps_the_keys_from_the_blocks_behind(apps, key):
    text = "- one [[Ferry]]\n- two\n"
    app = start(apps, text)
    app.copy("from before")
    app.main.click(".mark.PageLink", button=2)  # a second tab, so that there is a row of them
    select(app.main, "two")
    app.main.click("[role=tab]", text="Journals", button=3)
    app.wait(lambda: app.main.js("!!document.querySelector('[role=menu]')"), "the menu")
    app.press(key)
    app.settle()
    assert (app.clipboard(), app.read(JOURNAL)) == ("from before", text)


@pytest.mark.parametrize("delay", ["0", "50", "300"])
def test_letters_right_behind_cut_and_paste(apps, delay):
    app = start(apps, "- one\n- two\n- three\n", answer_ms=delay)
    select(app.main, "one")
    app.press("ctrl+x")
    end_of(app.main, "two")
    app.press("ctrl+v")
    app.type("abc")
    app.press("Return")
    app.type("def")
    wanted = ["two", "oneabc", "def", "three"]
    has(app, wanted)
    shows(app, app.main, wanted)


def test_cut_in_one_window_and_pasted_in_two(apps):
    app = start(apps, f"- one\n  id:: {A}\n- two\n- see (({A}))\n", answer_ms=100)
    other = second_window(app)
    select(app.main, "one")
    app.press("ctrl+x")
    app.wait(lambda: app.clipboard() == "- one", "cut")
    for window in (other, app.main):
        window.activate()
        end_of(window, "two")
        window.press("ctrl+v")
        app.wait(lambda: rows(window).count("one") >= 1, "pasted")
    app.wait(lambda: outline(app.read(JOURNAL)).count("one") == 2, "both are in the file")
    assert app.read(JOURNAL).count(f"id:: {A}") == 1
    app.wait(lambda: any("new copy" in n for n in notices(app.main)), "it says that the link does not follow")


def test_a_reference_and_an_embed(apps):
    app = start(apps, "- one\n- two\n")
    end_of(app.main, "one")
    app.press("ctrl+c")
    app.wait(lambda: re.fullmatch(r"\(\([0-9a-f-]{36}\)\)", app.clipboard() or ""), "a reference")
    reference = app.clipboard()
    app.wait(lambda: app.read(JOURNAL) == f"- one\n  id:: {reference[2:-2]}\n- two\n", "the block has the id, and nothing else has changed")
    app.press("ctrl+e")
    app.wait(lambda: app.clipboard() == f"{{{{embed {reference}}}}}", "an embed of the same")
    end_of(app.main, "two")
    app.type(" ")
    app.press("ctrl+v")
    has(app, ["one", f"two {{{{embed {reference}}}}}"])


def test_words_within_a_row(apps):
    app = start(apps, "- one two three\n- end\n")
    end_of(app.main, "one two three", ["ctrl+shift+Left", "ctrl+x"])
    has(app, ["one two", "end"])
    assert app.clipboard() == "three"
    end_of(app.main, "end", ["ctrl+v"])
    app.type("!")
    has(app, ["one two", "endthree!"])
    app.press("ctrl+z", "ctrl+z", "ctrl+z")
    has(app, ["one two three", "end"])


def test_a_clipboard_that_takes_nothing(apps):
    app = start(apps, "- one\n- two\n")
    app.copy("from before")
    app.js("(DataTransfer.prototype.setData = () => {}, 0)")
    end_of(app.main, "one", ["ctrl+x"])
    app.wait(lambda: any("clipboard can't be reached" in n for n in notices(app.main)), "it says so")
    assert outline(still(app)) == ["one", "two"]


def test_an_outline_from_another_program(apps):
    app = start(apps, "- one\n- \n- end\n")
    end_of(app.main, "one", ["Down"])
    app.main.paste("# Head\nwords\n\n- a\n\t- b\r\n- c")
    app.type("!")
    has(app, ["one", "# Head\nwords", "a", "  b", "c!", "end"])
    app.press("ctrl+z", "ctrl+z")
    has(app, ["one", "", "end"])
    app.main.paste("first\n\nsecond\nline")
    has(app, ["one", "first", "second\nline", "end"])


def test_as_plain_text(apps):
    app = start(apps, "- one\n- end\n")
    end_of(app.main, "one")
    app.copy("- a\n- b", "<p>rich</p>")
    app.press("ctrl+shift+v")
    app.type("!")
    shows(app, app.main, ["one- a", "- b!", "end"])


def test_the_middle_button(apps):
    app = start(apps, "- one\n- end\n")
    app.copy("wrong")
    app.copy(" right", selection="PRIMARY")
    app.press("Escape", "Escape")  # out of today, where one writes from the start
    app.click(text="end", button=2)
    app.settle()
    assert rows(app.main) == ["one", "end"], "no text is being written"
    end_of(app.main, "one")
    app.click(text="end", at=(1, 0.5), button=2)
    app.type("!")
    has(app, ["one", "end right!"])


def test_too_deep(apps):
    app = start(apps, "- one\n")
    end_of(app.main, "one")
    app.main.paste("\n".join("\t" * i + "- x" for i in range(1000)))
    app.wait(lambda: any("too large" in n for n in notices(app.main)), "it says so")
    assert outline(still(app)) == ["one"]


def test_five_thousand_lines_and_a_word(apps):
    """S128"""
    app = start(apps, "- list:\n- end\n")
    end_of(app.main, "list:")
    text = "\n".join("\t" * (i % 4) + f"- line number {i} of a long outline" for i in range(5000))
    app.copy(text)
    start_at = time.monotonic()
    app.press("ctrl+v")
    app.type("done")
    app.wait(lambda: "number 4999 of a long outlinedone" in (app.read(JOURNAL) or ""), "all is in the file", 30)
    print(f"in the file after {time.monotonic() - start_at:.1f} s")
    app.press("ctrl+z", "ctrl+z")
    has(app, ["list:", "end"], limit=30)


def test_an_address_over_words(apps):
    app = start(apps, "- see the fence\n- http://old.org\n")
    end_of(app.main, "see the fence", ["ctrl+shift+Left"])
    app.main.paste("https://a.org/x")
    app.type("!")
    has(app, ["see the [fence](https://a.org/x)!", "http://old.org"])
    app.press("Down", "End", "shift+Home")
    app.main.paste("https://a.org/x")
    has(app, ["see the [fence](https://a.org/x)!", "https://a.org/x"])


WEB = """<meta charset="utf-8"><style>p { color: red }</style><script>document.title = 'it ran'</script>
<h2>The <em>fence</em></h2><p>Paint it <b style="font-weight:normal">very</b> <span style="font-weight:700">white</span>,
 <a href="javascript:alert(1)">now</a> or <a href="https://a.org/x" onclick="document.title = 'it ran'">later</a>.</p>
<ul><li>brush<ul><li>wide</li></ul></li><li><img src="x:y" onerror="document.title = 'it ran'" alt="a pot"> of paint</li></ul>
<iframe srcdoc="<script>top.document.title = 'it ran'</script>"></iframe>"""


def test_from_a_web_page(apps):
    app = start(apps, "- one\n- end\n")
    title = app.js("document.title")
    end_of(app.main, "one")
    app.main.paste("The fence Paint it very white, now or later. brush wide of paint", WEB)
    app.type("!")
    has(app, ["one", "## The *fence*", "  Paint it very **white**, now or [later](https://a.org/x).", "  brush", "    wide",
              "  a pot of paint!", "end"])
    assert app.js("document.title") == title
    app.press("ctrl+z", "ctrl+z")
    has(app, ["one", "end"])
    app.main.paste("- a\n- b", "<div style='white-space: pre'><b>- a</b><br>- b</div>")
    has(app, ["one", "a", "b", "end"])


def test_no_paste_makes_the_page_another(apps):
    """S151, S144"""
    app = start(apps, "")
    app.click(".cm-content .cm-line")
    app.main.paste("title:: Somebody Else\n- x")
    app.wait(lambda: "- x" in (app.read(JOURNAL) or ""), "it is in the file")
    assert app.read(JOURNAL).startswith("-"), "the properties are of a block"
    app.main.paste("<<<<<<< ours\na\n=======\nb\n>>>>>>> theirs")
    app.type("!")
    app.wait(lambda: "theirs!" in (app.read(JOURNAL) or ""), "one can write on")


FIRST, _, LAST = os.environ.get("SEEDS", "0:2").partition(":")


@pytest.mark.parametrize("seed", range(int(FIRST), int(LAST or int(FIRST) + 1)))
@pytest.mark.parametrize("clicks", [False, True], ids=["keys", "clicks"])
def test_random_keys_come_to_the_same_however_late_the_answers(apps, seed, clicks):
    chance = random.Random(seed)
    letters = (c for _ in range(9) for c in LETTERS)
    acts = [["ctrl+v"], ["ctrl+v"], ["Escape", "ctrl+x", "Return"], ["Escape", "ctrl+c", "Return"], ["shift+Left", "ctrl+x"], ["ctrl+x"],
            ["Return"], ["Tab"], ["Up"], ["ctrl+z"], ["ctrl+shift+z"], ["ctrl+shift+v"]]
    if clicks:  # into the first row, so that stays the first: nothing here takes it away or puts one above it
        acts = [["ctrl+v"], ["ctrl+v", "ctrl+v"], ["click", "End"], ["click", "End"], ["shift+Left", "ctrl+x"], ["Return"], ["ctrl+z"], ["ctrl+shift+v"]]
    keys = [("".join(next(letters) for _ in range(chance.randint(1, 4))), chance.choice(acts)) for _ in range(20)]
    meant = None
    for delay in ("0", "50", "300"):
        app = start(apps, "- one\n- two\n\t- under\n- three\n", answer_ms=delay)
        app.copy("- first\n\t- second")
        end_of(app.main, "two")
        for word, act in keys:
            app.type(word)
            for one in act:
                if one == "click":
                    app.main.click(".cm-line.row", at=(0.9, 0.5))
                else:
                    app.press(one)
            if meant is None:  # each is answered before the next
                app.wait(lambda: rows(app.main) == (time.sleep(0.05), rows(app.main))[1], "the screen is at rest")
        meant = meant or rows(app.main)
        app.log_path.open("a").write(f"\nseed {seed}, {delay} ms: {keys}\n")
        shows(app, app.main, meant, 20)
        assert not any("clipboard" in n for n in notices(app.main))


@pytest.mark.parametrize("delay", ["0", "300"])
def test_right_behind_a_click_on_a_link(apps, delay):
    """the page one leaves gets nothing; the page that comes has no cursor yet, so nothing is pasted there either"""
    app = start(apps, {JOURNAL: "- one [[other]]\n- end\n", "pages/other.md": "- there\n"}, answer_ms=delay)
    end_of(app.main, "end")
    app.copy("word")
    app.click(text="other")
    app.press("ctrl+v")
    app.wait(lambda: rows(app.main)[:1] == ["there"], "the page of the link; its references stand under it")
    assert still(app) == "- one [[other]]\n- end\n"
    assert app.clipboard() == "word"
    app.click(text="there")
    app.press("End", "ctrl+v")
    has(app, ["thereword"], "pages/other.md")


@pytest.mark.parametrize("closed", [False, True], ids=["killed", "closed"])
def test_s062_a_cut_and_then_the_end(apps, closed):
    """nobody hears of a cut while the clipboard has it; after a crash the blocks can be put back with one click, and whoever
    has closed Tine himself can paste them still, though no program has them on the clipboard any more"""
    app = start(apps, PLAN)
    select(app.main, "plan")
    app.press("ctrl+x")
    app.wait(lambda: app.read(JOURNAL) == f"- end\n- see (({A}))\n", "the file is without them")
    time.sleep(1)
    counted = lambda a: any("kept text" in line for line in notices(a.main))
    assert not counted(app)
    app.close() if closed else app.kill()
    again = boot(apps, app.graph, home=app.home)
    again.wait(lambda: "end" in rows(again.main), "the page is there")
    if closed:
        time.sleep(1)
        assert not counted(again) and not again.clipboard()
        again.press("Escape", "Escape", "Escape")  # today opens with a cursor (Q45)
        again.press("ctrl+v")
        again.wait(lambda: any("Click where" in line for line in notices(again.main)), "a paste without a place says so")
        end_of(again.main, "end")
        again.screen.set_clipboard({"image/x-unknown": "x"}, "CLIPBOARD")
        again.press("ctrl+v")
        again.wait(lambda: any("nothing that can be pasted" in line for line in notices(again.main)), "and what can't be pasted is not replaced by the cut")
        assert again.read(JOURNAL) == f"- end\n- see (({A}))\n"
        again.screen.clipboards.pop("CLIPBOARD").close()
        again.press("ctrl+v")
        again.type("!")
        again.wait(lambda: again.read(JOURNAL) == f"- end\n- plan!\n  id:: {A}\n  collapsed:: true\n\t- paint\n\t  price:: 5\n- see (({A}))\n",
                   "all of them, and the reference leads there again")
        return
    again.wait(lambda: counted(again), "the cut is told of")
    again.click(text="1 kept text")
    again.click(text="Put back")
    again.wait(lambda: again.read(JOURNAL) == f"- end\n- see (({A}))\n- plan\n  id:: {A}\n  collapsed:: true\n\t- paint\n\t  price:: 5\n",
               "all of them, and the reference leads there again")


def test_in_an_embed_and_across_it(apps):
    """What is copied, cut and pasted inside an embed is the source's; the embed itself is the page's (W14, C15)."""
    source, embed = "pages/source.md", f"{{{{embed (({A}))}}}}"
    files = {source: f"- the plan\n  id:: {A}\n\t- walls\n\t- roof\n- other\n", JOURNAL: f"- before\n- {embed}\n- after\n"}
    app = boot(apps, apps.graph(files))
    shows(app, app.main, ["before", "the plan", "walls", "roof", "after"])
    select(app.main, "walls")
    app.press("ctrl+x")
    has(app, ["the plan", "  roof", "other"], source)
    assert app.clipboard() == "- walls"
    end_of(app.main, "the plan")
    app.press("ctrl+v")
    app.type("!")
    has(app, ["the plan", "  walls!", "  roof", "other"], source)
    has(app, ["before", embed, "after"])
    end_of(app.main, "the plan")
    app.press("ctrl+c")  # in the first row that is the block which holds the embed, as for the cut key
    app.wait(lambda: (app.clipboard() or "").startswith("((") and A not in app.clipboard(), "a reference to the holder")
    app.main.paste("- a\n- b")
    has(app, ["the plan", "  a", "  b", "  walls!", "  roof", "other"], source)
    has(app, ["before", embed, "after"])
    select(app.main, "the plan")
    app.press("ctrl+x")
    has(app, ["before", "after"])
    app.wait(lambda: app.clipboard() == f"- {embed}", "the block that holds it, as it is written")
    has(app, ["the plan", "  a", "  b", "  walls!", "  roof", "other"], source)
    end_of(app.main, "after")
    app.press("ctrl+v")
    has(app, ["before", "after", embed])
