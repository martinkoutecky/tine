"""The situations for which a second program and the command line are enough (no window). What a single command answers
is checked by tests/conformance; here: two or more hands at once, the lock, kills."""
import os, random, re, signal, time

import pytest

from tinekit import *

ID = "6a1f3c2e-1111-4222-8333-444455556666"
pytestmark = pytest.mark.needs("command line")


def made(apps, cli, files):
    graph = apps.graph({"logseq/config.edn": "{}\n", **files})
    return graph, cli(graph)


@pytest.mark.needs("serve")
def test_s001_six_agents_append_at_once_while_a_program_writes(apps, cli):
    graph, tine = made(apps, cli, {JOURNAL: "- start\n"})
    tine.serve()
    words = [word("z", n) for n in range(30)]
    running = []
    for n, w in enumerate(words):
        running.append(tine.start("add", w, "--journal"))
        if n % 6 == 5:
            text = (graph / JOURNAL).read_text()
            write(graph, JOURNAL, text + f"- {word('q', n)}\n")
            time.sleep(0.2)
    assert [p.wait(40) for p in running] == [0] * 30
    got = words_of((graph / JOURNAL).read_text())
    assert all(got.count(w) == 1 for w in words + [word("q", n) for n in range(5, 30, 6)]), got


@pytest.mark.needs("serve")
def test_s003_edit_by_a_mark_that_is_out_of_date_is_refused(apps, cli):
    graph, tine = made(apps, cli, {"pages/a.md": "- DOING write report\n"})
    tine.serve()
    line = next(l for l in tine.ok("page", "show", "a").splitlines() if l.startswith("1~"))
    name = "a/" + line.split()[0]
    write(graph, "pages/a.md", "- DONE write report\n")
    code, _, err = tine("edit", name, "CANCELED write report")
    assert code == 6 or code == 3, (code, err)
    assert outline((graph / "pages/a.md").read_text()) == ["DONE write report"]


@pytest.mark.needs("serve")
def test_s012_add_to_a_page_that_a_program_begins_at_the_same_time(apps, cli):
    graph, tine = made(apps, cli, {})
    tine.serve()
    p = tine.start("add", "stones", "--page", "Sauna")
    write(graph, "pages/Sauna.md", "- benches\n")
    assert p.wait(30) == 0, p.stderr.read()
    app_text = lambda: sorted(outline((graph / "pages/Sauna.md").read_text()))
    end = time.monotonic() + LIMIT
    while app_text() != ["benches", "stones"] and time.monotonic() < end:
        time.sleep(0.05)
    assert app_text() == ["benches", "stones"]


def test_s143_a_command_cannot_steal_an_id(apps, cli):
    graph, tine = made(apps, cli, {"pages/a.md": f"- other\n  id:: {ID}\n"})
    code, _, err = tine("add", f"- milk\n  id:: {ID}", "--page", "a")
    text = (graph / "pages/a.md").read_text()
    assert code != 0 or text.count(f"id:: {ID}") == 1, (code, text)
    assert outline(text, hidden=True)[0] == f"other\nid:: {ID}", text


@pytest.mark.needs("serve")
def test_s032_a_server_dies_owing_and_the_file_changes(apps, cli):
    graph, tine = made(apps, cli, {"pages/a.md": "- v1\n  id:: " + ID + "\n"})
    server = tine.serve()
    (graph / "pages").chmod(0o500)
    try:
        code, _, err = tine("edit", ID, "v2", "--overwrite", limit=60)
        assert code == 8, (code, err)  # accepted, not yet in the file (N8)
        server.send_signal(signal.SIGKILL)
        server.wait()
    finally:
        (graph / "pages").chmod(0o700)
    write(graph, "pages/a.md", f"- v3\n  id:: {ID}\n")
    tine.ok("add", "later", "--page", "a")
    got = outline((graph / "pages/a.md").read_text())
    assert sorted(got) == ["later", "v2", "v3"], got


@pytest.mark.needs("serve")
@pytest.mark.parametrize("seed", range(int(os.environ.get("KILL_SEEDS", 6 if FULL else 2))))
def test_kill_the_server_at_any_moment(apps, cli, seed):
    chance = random.Random(seed)
    graph, tine = made(apps, cli, {JOURNAL: "- start\n"})
    yes, maybe = [], []
    for _ in range(5):
        server = tine.serve()
        running = []
        for _ in range(chance.randrange(1, 8)):
            w = word("z", len(yes) + len(maybe) + len(running))
            running.append((w, tine.start("add", w, "--journal")))
        time.sleep(chance.random() * 0.5)
        server.kill()
        server.wait()
        for w, p in running:
            (yes if p.wait(40) == 0 else maybe).append(w)
    tine.ok("add", "last", "--journal")
    got = words_of((graph / JOURNAL).read_text())
    assert all(got.count(w) == 1 for w in yes), (seed, [w for w in yes if got.count(w) != 1])
    assert all(got.count(w) <= 1 for w in maybe), (seed, got)


def test_reading_changes_no_byte(apps, cli):
    files = {"pages/a.md": "* odd\r\n\t- indented  \r\n", JOURNAL: "- x\n\n\n"}
    graph, tine = made(apps, cli, files)
    tine.ok("page", "show", "a"), tine.ok("journal")
    code, out, err = tine("page", "show", "a", "none", "a")
    assert (code, out.count("# a\n"), err.count("tine: not-found:")) == (3, 2, 1), (out, err)
    assert not (graph / "pages/none.md").exists()
    assert all((graph / n).read_bytes() == t.encode() for n, t in files.items())


@pytest.mark.needs("serve")
def test_search_finds_what_was_just_written_and_names_it_for_the_next_command(apps, cli):
    graph, tine = made(apps, cli, {"pages/a.md": "- north soil\n- x\n\t- dry soil\n\t  id:: " + ID + "\n", "pages/Soil.md": "- [[a]]\n"})
    tine.serve()
    tine.ok("add", "fresh SOIL", "--page", "a", "--no-author")
    lines = tine.ok("search", "soil").splitlines()
    assert [l.split("~")[0] for l in lines] == ["Soil", "a/1", "a/2.1", "a/3"], lines
    assert not any(ID in l for l in lines)
    tine.ok("edit", lines[2].split()[0], "wet peat")
    assert tine.ok("search", "soil -north", "--pages", "0").splitlines() == lines[3:]
    assert "wet peat" in tine.ok("search", "PEAT")
    assert "there are more; --blocks N" in tine.ok("search", "soil", "--blocks", "1")


@pytest.mark.needs("serve")
def test_an_answer_says_which_page_could_not_be_read(apps, cli):
    graph, tine = made(apps, cli, {"pages/a.md": "- north soil\n", "pages/closed.md": "- more soil\n"})
    file = graph / "pages/closed.md"
    file.chmod(0)
    try:
        tine.serve()
        for words in (["search", "soil"], ["refs", "a"], ["refs", "nobody's"], ["refs", ID, "--block"], ["pages"]):
            last = tine.ok(*words).splitlines()[-1]
            assert last.startswith("could not be read, so something may be missing: closed: "), (words, last)
    finally:
        file.chmod(0o644)


@pytest.mark.needs("serve")
def test_who_links_to_a_page(apps, cli):
    graph, tine = made(apps, cli, {"pages/a.md": "alias:: [[Other name]]\n\n- [[a]]\n",
                                   "pages/b.md": "- see [[other name]]\n\t- child\n- [[c]]\n- as ((" + ID + ")) says\n",
                                   "journals/2026_12_10.md": "- #a\n", "pages/d.md": "- here\n  id:: " + ID + "\n"})
    tine.serve()
    blind = lambda text: [re.sub("~[0-9a-f]+", "", l) for l in text.splitlines()]
    assert blind(tine.ok("refs", "A")) == ["# Dec 10th, 2026", "1 #a", "# b", "1 see [[other name]]", "  1.1 child"]
    assert blind(tine.ok("refs", "c")) == ["# b", "2 [[c]]"]  # it has no page yet
    assert tine("refs", "nobody")[0] == 3
    assert blind(tine.ok("refs", ID, "--block")) == ["# b", "3 as ((" + ID + ")) says"]
    assert tine("refs", ID[:-1] + "0", "--block")[0] == 3
    assert tine.ok("pages").splitlines() == ["Dec 10th, 2026", "a", "b", "c", "d"]


def test_today_is_created_with_its_template_and_only_once(apps, cli):
    from test_journal import title
    files = {"logseq/config.edn": '{:default-templates {:journals "daily"}}\n', "pages/Templates.md": "- Morning\n  template:: Daily\n"}
    graph = apps.graph(files)
    tine = cli(graph)
    tine.ok("page", "create", title(0))
    assert (graph / JOURNAL).read_text() == "- Morning\n"
    code, _, err = tine("page", "create", title(0))
    assert code == 6 and "page-exists" in err, (code, err)
    assert (graph / JOURNAL).read_text() == "- Morning\n"


def test_a_block_that_came_from_another_page_is_linked_like_any(apps):
    """whichever of the two pages is looked at first, one of these moves goes from it to the other"""
    apple, anchor, pear, stone = (f"{n}0f5e0c1-1111-4222-8333-444455556666" for n in "6789")
    app = start(apps, {JOURNAL: f"- apple\n  id:: {apple}\n- anchor\n  id:: {anchor}\n", "pages/Other.md": f"- pear\n  id:: {pear}\n- stone\n  id:: {stone}\n"})
    cli, w = Cli(app.home, app.graph), app.main
    for word, block, to, page in (("apple", apple, stone, "Other"), ("pear", pear, anchor, TODAY.isoformat())):
        cli.ok("move", block, "--after", to)
        w.press("ctrl+k")
        w.type(page)
        w.press("Return")
        app.wait(lambda: word in own_rows(w) and ("stone" if to == stone else "anchor") in own_rows(w), f"{word} is on the other page")
        end_of(w, word)
        app.wait(lambda: f"tine://block/{block}" in cli("page", "current")[1], f"the link to {word}")  # exit 3 until the window has first said where he is
