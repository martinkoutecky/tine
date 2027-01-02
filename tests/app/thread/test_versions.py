"""The older versions of a page beside what it is today, the sign that words went, and emptying (chapter 12, chapter 4)."""
from tinekit import *
from test_delete import command
from test_own_face import go
from test_zoom import bullet

LIST = "document.querySelector('.older')?.innerText ?? ''"
SIGNS = "[...document.querySelectorAll('.title .sign')].map(s => s.closest('.title').dataset.title)"
CHOSEN = "document.querySelector('.older [aria-pressed=true]')"


def picture(app, name):
    time.sleep(1.5)  # until it is painted: without a graphics card that takes a while
    app.picture(os.environ.get("PICS", str(app.home.folder)) + f"/{name}.png")


def column(w, which):
    """the lines of one of the two texts that are shown"""
    return [line.strip("\n") for line in w.js(f"[...document.querySelectorAll('.compared > .{which} > .line')].map(l => l.innerText)")]


def typed(app, words):
    """types them at the end of the first row, and waits until the file has them"""
    end_of(app.main, rows(app.main)[0])
    app.type(words)
    app.wait(lambda: words.strip() in (app.read(JOURNAL) or ""), "saved")


def went(apps, files="- one\n- two\n", **env):
    """words were typed, and another program writes the page as it had read it before them"""
    app = start(apps, files, young_ms=1500, **env)
    old = app.read(JOURNAL)
    typed(app, " walrus")
    typed(app, " heron")
    time.sleep(3)  # now they are old enough that they are not put back
    write(app.graph, JOURNAL, old.replace("two", "two of theirs"))
    app.wait(lambda: "two of theirs" in rows(app.main), "the other's text is shown", SLOWLY)
    return app


def test_a_sign_says_that_words_went_and_leads_to_them(apps):
    app = went(apps)
    w = app.main
    app.wait(lambda: len(w.js(SIGNS)) == 1, "the sign")
    picture(app, "went-sign")
    where = w.js("(() => { const [s, t] = ['.title .sign', '.cm-line'].map(q => document.querySelector(q).getBoundingClientRect()); return s.bottom <= t.top; })()")
    assert where, "it covers no text"
    app.type("z")  # the cursor is where it was, and one goes on: there are newer versions then than the one that had the words
    app.wait(lambda: "z" in app.read(JOURNAL), "saved")
    still(app)
    w.click(".title .sign")
    app.wait(lambda: "heron" in " ".join(column(w, "then")), "the one that had them stands beside today's")
    assert "heron" not in " ".join(column(w, "now")) and any("two of theirs" in line for line in column(w, "now"))
    app.wait(lambda: w.js(SIGNS) == [], "he has looked")
    picture(app, "versions")
    w.click("[role=dialog] button.yes")
    app.wait(lambda: "heron" in app.read(JOURNAL), "the page has it", 20)
    app.wait(lambda: w.js("document.activeElement.closest('.cm-content') !== null"), "the cursor is in the text again")
    w.press("ctrl+z")
    app.wait(lambda: "two of theirs" in app.read(JOURNAL) and "heron" not in app.read(JOURNAL), "one Undo")


ALL_RIGHT = "It's all right"


def test_the_sign_is_sent_away_where_it_stands(apps):
    """by one who knows it: in every window, and it doesn't come back"""
    app = went(apps)
    w = app.main
    app.wait(lambda: len(w.js(SIGNS)) == 1, "the sign")
    second = second_window(app)
    app.wait(lambda: len(second.js(SIGNS)) == 1, "in both")
    says = w.js("[...document.querySelectorAll('.title .offer')].map(b => b.ariaLabel)")
    w.click(f'.title .offer[aria-label="{ALL_RIGHT}"]')
    for one in (w, second):
        app.wait(lambda: one.js(SIGNS + ".length + document.querySelectorAll('.kept').length") == 0, "gone")
    assert ALL_RIGHT in says and not w.js("!!document.querySelector('.layer.dialog')"), "nothing opens"
    app.type("z")
    app.close()
    app = boot(apps, app.graph, home=app.home)
    still(app)
    assert app.main.js(SIGNS) == []


def test_zoomed_the_sign_stands_in_the_path(apps):
    app = went(apps)
    w = app.main
    app.wait(lambda: len(w.js(SIGNS)) == 1, "the sign")
    bullet(w, "two of theirs")
    in_path = "[...document.querySelectorAll('.to-block .went button')].map(b => b.innerText)"
    app.wait(lambda: len(w.js(in_path)) == 2, "beside the page's name")
    picture(app, "went-zoomed")
    w.click(".to-block .went .sign")
    app.wait(lambda: "heron" in " ".join(column(w, "then")), "it leads to them")
    app.wait(lambda: w.js(in_path) == [], "he has looked")


def test_pages_he_does_not_open(apps):
    """a change of the Git branch: one line for all"""
    names = ["Tea", "Soil", "Barn"]
    app = start(apps, {JOURNAL: "- today\n", **{f"pages/{name}.md": f"- of {name}\n" for name in names}}, young_ms=1500)
    w = app.main
    for name in names:
        go(app, name)
        end_of(w, f"of {name}")
        app.type(" heron")
        app.wait(lambda: "heron" in app.read(f"pages/{name}.md"), "saved")
    time.sleep(3)
    go(app, "Tea")
    for name in names:
        write(app.graph, f"pages/{name}.md", f"- of {name}\n")
    line = "document.querySelector('.kept .all-went')?.innerText ?? ''"
    app.wait(lambda: "from 2 pages" in w.js(line), "one line for those that aren't shown", SLOWLY)
    w.click(".kept .all-went")
    listed = "[...document.querySelectorAll('.kept .went b')].map(b => b.innerText).sort().join()"
    app.wait(lambda: w.js(listed) == "Barn,Soil", "by name")
    picture(app, "went-list")
    assert w.js("[...document.querySelectorAll('.kept .went button')].at(-1).innerText") == ALL_RIGHT + " for all of them"
    other = w.js("document.querySelectorAll('.kept .went b')[1].innerText")
    w.click(".kept .went li button", text="See them")
    app.wait(lambda: "heron" in " ".join(column(w, "then")), "they are shown")
    w.press("Escape")
    app.wait(lambda: "from 1 page" in w.js(line), "that one is known")
    w.click(f'.title .offer[aria-label="{ALL_RIGHT}"]')
    go(app, other)
    app.wait(lambda: w.js(SIGNS) == [other] and w.js("!document.querySelector('.kept')"), "there the sign says it")
    go(app, "Tea")
    app.wait(lambda: "from 1 page" in w.js(line), "again")
    w.click(".kept .all-went")
    w.click(".kept .went button", text=ALL_RIGHT)
    app.wait(lambda: w.js("!document.querySelector('.kept')"), "that was the last")
    go(app, other)
    assert w.js(SIGNS) == []


def test_an_old_copy_after_restarts(apps):
    """a laptop was off for two weeks: no log knows any more what was typed since"""
    app = start(apps, {JOURNAL: "- today\n", "pages/Tea.md": "- leaves\n"}, young_ms=1500)
    go(app, "Tea")
    end_of(app.main, "leaves")
    app.type(" heron")
    app.wait(lambda: "heron" in app.read("pages/Tea.md"), "saved")
    history = lambda: [f for f in app.home.folder.rglob("history/*.texts")]
    app.close()
    app = boot(apps, app.graph, home=app.home, young_ms=1500)
    app.wait(lambda: history(), "the log is given up and sorted", 60)
    app.close()
    write(app.graph, "pages/Tea.md", "- leaves\n")
    app = boot(apps, app.graph, home=app.home, young_ms=1500)
    w = app.main
    go(app, "Tea")
    app.wait(lambda: w.js(SIGNS) == ["Tea"], "the sign", 60)
    w.click(".title .sign")
    app.wait(lambda: "heron" in " ".join(column(w, "then")), "they are shown")


def test_the_sign_survives_a_restart_and_stands_in_every_window(apps):
    app = went(apps)
    app.wait(lambda: len(app.main.js(SIGNS)) == 1, "the sign")
    app.close()
    app = boot(apps, app.graph, home=app.home)
    app.wait(lambda: len(app.main.js(SIGNS)) == 1, "after a restart, too")
    second = second_window(app)
    app.wait(lambda: len(second.js(SIGNS)) == 1, "in each window")
    second.click(".title .sign")
    for w in (app.main, second):
        app.wait(lambda: w.js(SIGNS) == [], "gone from each")


def test_an_edit_of_another_program_gives_no_sign(apps):
    app = start(apps, "- one\n- two\n")
    typed(app, " walrus")
    write(app.graph, JOURNAL, app.read(JOURNAL).replace("two", "two of theirs"))
    app.wait(lambda: "two of theirs" in rows(app.main), "the other's text is shown", SLOWLY)
    still(app)
    assert app.main.js(SIGNS) == []


def test_a_part_is_copied(apps):
    app = went(apps)
    w = app.main
    command(w, "older versions")
    app.wait(lambda: "heron" in " ".join(column(w, "then")), "the older one")
    w.click(".compared .copy")
    app.wait(lambda: "heron" in (app.clipboard() or ""), "copied")
    assert "theirs" not in app.clipboard(), "only of the older one"
    # and by selecting, down the older column: nothing of today's comes with it
    w.js("getSelection().selectAllChildren(document.querySelector('.compared > .then'))")
    w.press("ctrl+c")
    app.wait(lambda: "two" in app.clipboard() and "heron" in app.clipboard(), "the column")
    assert "theirs" not in app.clipboard()
    w.press("Escape")
    app.wait(lambda: not w.js("!!document.querySelector('[role=dialog]')"), "closed")
    end_of(w, "two of theirs", ["Return"])
    w.press("ctrl+v")
    app.wait(lambda: "heron" in app.read(JOURNAL) and "two of theirs" in app.read(JOURNAL), "put beside what is there")


def test_the_keyboard_goes_through_the_list(apps):
    app = went(apps)
    w = app.main
    command(w, "older versions")
    app.wait(lambda: column(w, "then"), "the older one")
    w.js("document.querySelector('.older .saves')?.click()")
    count = w.js("document.querySelectorAll('.older button').length")
    assert count >= 2
    w.js("document.querySelector('.older button').focus()")
    w.js("document.querySelector('.older button').click()")
    for i in range(1, count):
        w.press("Down")
        app.wait(lambda: w.js(f"document.querySelectorAll('.older button')[{i}] === {CHOSEN} && document.activeElement === {CHOSEN}"), f"the {i}th")
    w.press("Escape")
    app.wait(lambda: not w.js("!!document.querySelector('[role=dialog]')"), "closed")


def test_putting_one_back_loses_nothing_that_came_meanwhile(apps):
    app = went(apps)
    w, second = app.main, second_window(app)
    command(w, "older versions")
    app.wait(lambda: "heron" in " ".join(column(w, "then")), "the older one")
    end_of(second, "two of theirs")
    second.type(" pelican")
    write(app.graph, JOURNAL, "- one\n- two of theirs\n- stork\n")
    w.click("[role=dialog] button.yes")
    app.wait(lambda: "heron" in app.read(JOURNAL), "the page has it", 20)
    still(app)
    app.wait(lambda: rows(w) == rows(second), "both windows show the same")
    command(w, "older versions")
    app.wait(lambda: column(w, "then"), "they are listed")
    while w.js("(document.querySelector('.older .saves')?.click(), !!document.querySelector('.older .saves'))"):
        pass
    found = app.read(JOURNAL) + " ".join(kept(app.home))
    for i in range(w.js("document.querySelectorAll('.older button').length")):
        w.js(f"document.querySelectorAll('.older button')[{i}].click()")
        app.wait(lambda: w.js(f"document.querySelectorAll('.older button')[{i}] === {CHOSEN}") and column(w, "then"), "a text")
        found += " ".join(column(w, "then"))
    assert "pelican" in found and "stork" in found, found


def test_they_are_emptied(apps):
    app = went(apps)
    w = app.main
    command(w, "older versions")
    app.wait(lambda: "heron" in " ".join(column(w, "then")), "the older one")
    w.click("[role=dialog] button", text="Empty…")
    app.wait(lambda: "can't be undone" in w.js("document.querySelector('[role=dialog]').innerText"), "it asks")
    picture(app, "versions-empty")
    w.press("Escape")
    command(w, "older versions")
    app.wait(lambda: "heron" in " ".join(column(w, "then")), "nothing without a yes")
    w.click("[role=dialog] button", text="Empty…")
    app.wait(lambda: "can't be undone" in w.js("document.querySelector('[role=dialog]').innerText"), "it asks")
    w.click("[role=dialog] button.yes")
    app.wait(lambda: "The older versions and their kept texts are gone" in w.js("document.querySelector('.notices').innerText"), "it is said", 20)
    command(w, "older versions")
    app.wait(lambda: w.js("(document.querySelector('.of-older > p')?.innerText ?? 'Looking').startsWith('Looking') === false"), "looked for")
    assert all("from a backup" in one or "the oldest" in one for one in w.js("[...document.querySelectorAll('.older li button')].map(b => b.innerText)"))
    assert "two of theirs" in rows(w)


def test_a_long_page_and_many_versions(apps):
    app = start(apps, "".join(f"- line {i}\n" for i in range(400)))
    w = app.main
    for n in range(4):
        end_of(w, "line 3")
        app.type(f" {word('q', n)}")
        app.wait(lambda: word("q", n) in app.read(JOURNAL), "saved")
    command(w, "older versions")
    app.wait(lambda: column(w, "then"), "the older one")
    app.wait(lambda: w.js("document.querySelectorAll('.compared .same').length") > 0, "what is the same is folded")
    assert len(column(w, "then")) < 30
    picture(app, "versions-long")
    w.js("[...document.querySelectorAll('.compared .same')].at(-1).click()")
    app.wait(lambda: len(column(w, "then")) >= 390, "and opened")


def test_in_the_dark_and_among_several_days(apps):
    """the sign stands at the day it is about, and not at the others"""
    app = went(apps, {JOURNAL: "- one\n- two\n", YESTERDAY: "- the day before\n"}, GTK_THEME="Adwaita:dark")
    w = app.main
    app.wait(lambda: len(w.js(SIGNS)) == 1, "the sign")
    app.wait(lambda: w.js("document.querySelectorAll('.title').length") >= 2, "two days")
    assert w.js(SIGNS) == [w.js("document.querySelector('.title').dataset.title")]
    picture(app, "went-dark")
    w.click(".title .sign")
    app.wait(lambda: "heron" in " ".join(column(w, "then")), "the older one")
    picture(app, "versions-dark")


def test_the_sign_goes_when_the_words_are_back(apps):
    """as with `git stash` and `git stash pop`, or typed again"""
    app = went(apps)
    w = app.main
    app.wait(lambda: len(w.js(SIGNS)) == 1, "the sign")
    write(app.graph, JOURNAL, "- one walrus heron\n- two\n")
    app.wait(lambda: w.js(SIGNS) == [], "they stand there again", SLOWLY)
    time.sleep(3)
    write(app.graph, JOURNAL, "- one\n- two\n")
    app.wait(lambda: len(w.js(SIGNS)) == 1, "gone once more", SLOWLY)
    typed(app, " heron")
    still(app)
    assert len(w.js(SIGNS)) == 1, "one of two"
    typed(app, " walrus")
    app.wait(lambda: w.js(SIGNS) == [], "typed again")


def test_today_is_today_while_the_list_is_open(apps):
    app = start(apps, "- one\n")
    w = app.main
    typed(app, " heron")
    command(w, "older versions")
    app.wait(lambda: column(w, "then"), "a text")
    w.js("document.querySelector('.older button').click()")
    app.wait(lambda: "stands on the page now" in w.js("document.querySelector('.older-text').innerText"), "the newest is today's")
    assert w.js("document.querySelector('[role=dialog] button.yes').disabled")
    write(app.graph, JOURNAL, "- one heron and stork\n")
    app.wait(lambda: "stork" in " ".join(column(w, "now")), "another program wrote", SLOWLY)
    assert "stands on the page now" not in w.js("document.querySelector('.older-text').innerText")
    assert w.js("[...document.querySelectorAll('.compared mark')].map(m => m.innerText.trim())") == ["and stork"], "what differs in the line"
    w.click("[role=dialog] button.yes")
    app.wait(lambda: app.read(JOURNAL) == "- one heron\n", "put back", 20)


def test_saves_close_to_each_other_are_one_line(apps):
    app = start(apps, "- one\n")
    w = app.main
    for n in range(6):
        typed(app, f" {word('q', n)}")
    command(w, "previous versions")  # it is found by what one wants, too
    app.wait(lambda: column(w, "then"), "they are listed")
    count = lambda: w.js("document.querySelectorAll('.older button[aria-pressed]').length")
    few = count()
    said = w.js("document.querySelector('.older .saves').innerText")
    picture(app, "versions-rows")
    assert "saves shortly before" in said and few <= 3, (said, few)
    w.js("document.querySelector('.older button').focus()")
    w.press("End")
    app.wait(lambda: w.js(f"[...document.querySelectorAll('.older button')].at(-1) === {CHOSEN} && document.activeElement === {CHOSEN}"), "the end")
    w.press("Home")
    app.wait(lambda: w.js(f"document.querySelector('.older button') === {CHOSEN} && document.activeElement === {CHOSEN}"), "the beginning")
    w.press("Down")
    app.wait(lambda: w.js("document.activeElement.className") == "saves", "the others behind it")
    w.press("Return")
    app.wait(lambda: count() == few + int(said.split()[0]), "all of them")
    w.press("Down")
    app.wait(lambda: w.js(f"document.querySelectorAll('.older button')[2] === {CHOSEN}"), "and one goes on through them")
    picture(app, "versions-rows-open")


def test_a_small_window(apps):
    app = went(apps)
    w = app.main
    os.remove(os.path.join(app.graph, JOURNAL))
    app.wait(lambda: w.js("!!document.querySelector('.kept')"), "a kept text", SLOWLY)
    w.click(".notices button", text="OK")  # what is told stands over everything
    app.screen.place(w.xid, 0, 0, 480, 800)
    app.wait(lambda: w.js("innerWidth") < 500, "narrow")
    command(w, "older versions")
    app.wait(lambda: column(w, "then"), "a text")
    picture(app, "versions-narrow")
    on_top = "[...document.querySelectorAll('[role=dialog] .buttons button')].every(b => { const r = b.getBoundingClientRect(); return b.contains(document.elementFromPoint(r.left + r.width / 2, r.bottom - 3)); })"
    assert w.js(on_top), "nothing lies over the buttons"
    w.press("Escape")
    app.wait(lambda: w.js("getComputedStyle(document.querySelector('.kept')).display !== 'none'"), "it is there again")
