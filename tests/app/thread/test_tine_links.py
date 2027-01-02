"""External tine:// links (spec/16, spec/12, spec/10; row 95; S188)."""
import ctypes as C
import json, shutil, subprocess, threading, urllib.parse

import pytest

import x11
from app import App
from test_capture import capture_window
from test_frame import tabs
from test_graphs import keep, make_graph, snapshot_tree, theme
from test_menus import choose
from test_where import command
from tinekit import *

pytestmark = pytest.mark.needs("window")

GRAPH_A_ID = "6a3f0c1e-0031-4c2b-9d5a-7e10b2c40031"
GRAPH_B_ID = "6a3f0c1e-0031-4c2b-9d5a-7e10b2c40032"
BLOCK_A_ID = "6a3f0c1e-0032-4c2b-9d5a-7e10b2c40032"
BLOCK_MOVED_ID = "6a3f0c1e-0032-4c2b-9d5a-7e10b2c40039"
BLOCK_DEST_ID = "6a3f0c1e-0032-4c2b-9d5a-7e10b2c40040"
BLOCK_EMBED_ID = "6a3f0c1e-0032-4c2b-9d5a-7e10b2c40044"


def run_link(app_or_home, url, screen=None, limit=15, **extra_env):
    """Runs `tine-next <url>` with the given Home and optional X screen, returning (exit, stdout, stderr)."""
    home = app_or_home.home if hasattr(app_or_home, "home") else app_or_home
    disp = screen.name if screen is not None else getattr(getattr(app_or_home, "screen", None), "name", None)
    env = dict(
        home.env,
        TINE_NEXT_INSPECT="1",
        WEBKIT_SKIA_ENABLE_CPU_RENDERING="1",
        **({} if disp is None else {"DISPLAY": disp}),
        **{k: str(v) for k, v in extra_env.items()},
    )
    p = subprocess.Popen(
        [TINE_BIN, url],
        env=env,
        cwd=home.folder,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    try:
        out, err = p.communicate(timeout=limit)
    except subprocess.TimeoutExpired:
        p.kill()
        p.communicate()
        raise AssertionError(f"tine-next {url!r} hung over {limit} s")
    return p.returncode, out, err


def start_link_cold(apps, url, home, ready_expr="document.querySelector('.cm-content')", **env):
    """Cold-launches `tine-next <url>` in `home` and returns the managed App."""
    c = {
        "cmd": [TINE_BIN, url],
        "ready": ready_expr,
        "env": {
            "TINE_NEXT_INSPECT": "1",
            "WEBKIT_SKIA_ENABLE_CPU_RENDERING": "1",
            **{k: str(v) for k, v in env.items()},
        },
    }
    app = apps.start(c, home=home, ready=True)
    app.wait = lambda condition, what="the condition", limit=LIMIT: App.wait(app, condition, what, limit)
    return app


class Browser:
    """Another program with the keyboard, as when he presses a link in it."""
    def __init__(self, app):
        self.x = x11.Display(app.screen.name)
        self.window = x11.L.XCreateSimpleWindow(self.x.d, self.x.root, 900, 600, 200, 100, 0, 0, 0xFFFFFF)
        x11.L.XMapWindow(C.c_void_p(self.x.d), C.c_ulong(self.window))
        x11.L.XSync(self.x.d, 0)
        self.app = app
        self.takes_keys()

    def takes_keys(self):
        """by another press in it, if Tine comes to the front only now for the link before"""
        def has_them():
            if self.app.screen.active() != self.window:
                self.app.screen.activate(self.window)
                return False
            return not any(w.js("document.hasFocus()") for w in self.app.windows())
        self.app.wait(has_them, "the other program has the keyboard, and Tine hasn't")

    def presses(self, url):
        self.takes_keys()
        return run_link(self.app, url)


def remember_graphs(apps, *folders):
    """Opens each graph once in one shared Home and closes it so Tine remembers them."""
    home = None
    for folder in folders:
        app = boot(apps, folder, home=home)
        app.wait(lambda: app.main.js("!!document.querySelector('.cm-content')"), "loaded")
        home = app.home
        assert app.close() == 0
    return home


def test_seven_forms_cold_and_running(apps, tmp_path):
    """All seven tine:// forms work both cold and while running, reusing the existing window."""
    alpha = make_graph(
        tmp_path,
        "Alpha",
        {
            "logseq/config.edn": "{:file/name-format :triple-lowbar}\n",
            "logseq/tine-graph-id": f"{GRAPH_A_ID}\n",
            JOURNAL: "- alpha today note\n",
            "pages/Projects.md": f"- project overview\n- targeted block\n  id:: {BLOCK_A_ID}\n",
            "pages/Project___Plan.md": "- plan details\n",
            "pages/two words.md": "- two words body\n",
        },
    )
    beta = make_graph(
        tmp_path,
        "Beta",
        {
            "logseq/config.edn": "{:file/name-format :triple-lowbar}\n",
            "logseq/tine-graph-id": f"{GRAPH_B_ID}\n",
            JOURNAL: "- beta today note\n",
            "pages/BetaNote.md": "- beta secret text\n",
        },
    )
    home = remember_graphs(apps, beta, alpha)  # Alpha is last used

    # Cold launch: tine://page/Project%2FPlan?graph=GRAPH_A_ID
    app = start_link_cold(apps, f"tine://page/Project%2FPlan?graph={GRAPH_A_ID}", home)
    w = app.main
    app.wait(lambda: "plan details" in "\n".join(rows(w)), "cold scoped page opened")
    assert len(app.windows()) == 1

    browser = Browser(app)

    # While running: short page link opens in existing Alpha window (no duplicate window)
    code, _, err = browser.presses("tine://page/two%20words")
    assert code == 0, err
    app.wait(lambda: "two words body" in "\n".join(rows(w)), "short page opened in same window")
    assert len(app.windows()) == 1

    # While running: tine://block/<id> opens page and puts cursor on the target block
    code, _, err = browser.presses(f"tine://block/{BLOCK_A_ID}")
    assert code == 0, err
    app.wait(lambda: "targeted block" in "\n".join(rows(w)), "block page opened")
    app.wait(
        lambda: "targeted block"
        in w.js(
            "(() => { const n = getSelection().anchorNode; const el = n && (n.nodeType === 1 ? n : n.parentElement); return el?.closest('.cm-line')?.innerText ?? ''; })()"
        ),
        "cursor on target block",
    )
    assert len(app.windows()) == 1

    # While running: tine://today returns to today's journal in existing window
    code, _, err = browser.presses("tine://today")
    assert code == 0, err
    app.wait(lambda: "alpha today note" in "\n".join(rows(w)), "today opened")
    assert len(app.windows()) == 1

    # While running: tine://search?q=a%26b%20c opens kept-search tab with decoded query
    code, _, err = browser.presses("tine://search?q=a%26b%20c")
    assert code == 0, err
    app.wait(
        lambda: w.js("document.querySelector('.kept-search input[type=search]')?.value") == "a&b c",
        "search view opened with decoded query",
    )
    assert len(app.windows()) == 1

    # While running: tine://capture opens capture box without filing anything
    before_alpha = snapshot_tree(alpha)
    code, _, err = browser.presses("tine://capture")
    assert code == 0, err
    box = app.wait(lambda: capture_window(app), "capture box opened", 15)
    box.page
    app.wait(lambda: box.js("document.querySelector('.capture .cm-content') !== null"), "capture box ready")
    box.press("Escape")
    app.wait(lambda: capture_window(app) is None, "box closed")
    assert snapshot_tree(alpha) == before_alpha, "tine://capture wrote nothing"

    # While running: tine://graph/<Beta> opens Beta window; second call brings existing Beta window to front
    code, _, err = browser.presses(f"tine://graph/{GRAPH_B_ID}")
    assert code == 0, err
    beta_w = app.wait(
        lambda: next((win for win in app.windows() if "Beta" in win.title), None),
        "Beta window opened",
        15,
    )
    beta_w.page
    app.wait(lambda: "beta today note" in "\n".join(rows(beta_w)), "Beta loaded")
    windows_count = len([win for win in app.windows() if "Quick capture" not in win.title])
    code, _, err = browser.presses(f"tine://page/BetaNote?graph={GRAPH_B_ID}")
    assert code == 0, err
    app.wait(lambda: "beta secret text" in "\n".join(rows(beta_w)), "Beta navigated in existing window")
    assert len([win for win in app.windows() if "Quick capture" not in win.title]) == windows_count
    assert app.close() == 0

    # Cold launch: tine://block/<id> directly finds Alpha and opens at block
    app2 = start_link_cold(apps, f"tine://block/{BLOCK_A_ID}", home)
    app2.wait(lambda: "targeted block" in "\n".join(rows(app2.main)), "cold block link opened")
    assert app2.close() == 0

    # Cold launch: tine://search?q=...
    app3 = start_link_cold(
        apps,
        "tine://search?q=beta%20secret",
        home,
        ready_expr="document.querySelector('.kept-search input[type=search]')",
    )
    assert app3.main.js("document.querySelector('.kept-search input[type=search]')?.value") == "beta secret"
    assert app3.close() == 0


@pytest.mark.parametrize("look", ["light", "dark"])
def test_special_names_alias_title_day_moved_block_and_pictures(apps, tmp_path, look):
    """Special chars, unicode, RTL, emoji, uppercase scheme, single decode, alias, title, day, moved block + pictures."""
    graph = make_graph(
        tmp_path,
        "Notes",
        {
            "logseq/config.edn": "{:file/name-format :triple-lowbar}\n",
            "logseq/tine-graph-id": f"{GRAPH_A_ID}\n",
            JOURNAL: "- today line\n",
            "journals/2026_12_10.md": "- december tenth memory\n",
            "pages/RealName.md": "alias:: Nickname\n- found via alias\n",
            "pages/titled.md": "title:: Display Title\n- found via title\n",
            "pages/100%25 done%3F.md": "- percent and question\n",
            "pages/C%23 & F%23.md": "- hashes and ampersand\n",
            "pages/%2520 literal.md": "- single decode only\n",
            "pages/Čeština.md": "- český text\n",
            "pages/🚀 Notes.md": "- emoji page body\n",
            "pages/یادداشت.md": "- متن فارسی\n",
            "pages/Origin.md": f"- movable block\n  id:: {BLOCK_MOVED_ID}\n",
            "pages/Dest.md": f"- destination top\n  id:: {BLOCK_DEST_ID}\n",
        },
    )
    app = boot(apps, graph, **theme(look))
    w = app.main
    app.wait(lambda: "today line" in "\n".join(rows(w)), "loaded")

    browser = Browser(app)
    # Uppercase scheme + alias + title + day spelling + special chars + unicode + RTL + single decode
    checks = [
        ("TINE://page/Nickname", "found via alias"),
        ("tine://page/Display%20Title", "found via title"),
        ("tine://page/2026-12-10", "december tenth memory"),
        ("tine://page/100%25%20done%3F", "percent and question"),
        ("tine://page/C%23%20%26%20F%23", "hashes and ampersand"),
        ("tine://page/%2520%20literal", "single decode only"),
        ("tine://page/%C4%8Ce%C5%A1tina", "český text"),
        (f"tine://page/{urllib.parse.quote('🚀 Notes', safe='')}", "emoji page body"),
        (f"tine://page/{urllib.parse.quote('یادداشت', safe='')}", "متن فارسی"),
    ]
    for url, expected_text in checks:
        code, _, err = browser.presses(url)
        assert code == 0, f"{url}: {err}"
        app.wait(lambda t=expected_text: t in "\n".join(rows(w)), f"{url} -> {expected_text}")

    # Picture 1: followed link on real page in light & dark
    w.activate()
    keep(app, f"tine-links-page-{look}")

    # Move block from Origin to Dest via CLI, then follow tine://block/<BLOCK_MOVED_ID>
    cli = Cli(app.home, graph)
    cli.ok("move", BLOCK_MOVED_ID, "--under", BLOCK_DEST_ID)
    code, _, err = browser.presses(f"tine://block/{BLOCK_MOVED_ID}")
    assert code == 0, err
    app.wait(lambda: "*Dest" in tabs(w) and "movable block" in "\n".join(rows(w)), "moved block found on Dest")

    # Malformed link shows notice in light & dark without moving away from Dest
    code, _, err = browser.presses("tine://page/DoesNotExist")
    assert code == 3, f"expected 3, got {code}: {err}"
    app.wait(lambda: any("DoesNotExist" in n for n in notices(w)), "not-found notice shown")
    assert "*Dest" in tabs(w)
    keep(app, f"tine-links-notice-{look}")
    w.activate()
    assert run_link(app, "tine://page/RealName")[0] == 0
    app.wait(lambda: any("sent a tine:// link: RealName" in n for n in notices(w)), "offered")
    keep(app, f"tine-links-offered-{look}")
    assert app.close() == 0


NASTY = [
    ("tine://", 2), ("tine://open/etc/passwd", 2), ("tine://page/a/b", 2), ("tine://page/a%00b", 2), ("tine://page/a%0Ab", 2), ("tine://page/a%+Ab", 2),
    ("tine://page/%FF%FE", 2), ("tine://search?q=", 2), ("tine://capture?text=injected", 2), ("tine://page/Exists?graph=/etc", 2), ("tine://graph/../../etc", 2),
    ("tine://delete/Exists", 2), ("tine://page/Exists#x", 2), ("tine://page/" + "a" * 17000, 2), ("tine://block/--yes", 2),
    ("tine://page/..%2F..%2F..%2Fetc%2Fpasswd", 3), ("tine://page/pages%2FExists.md", 3), ("tine://page/%2Fetc%2Fpasswd", 3), ("tine://page/--version", 3),
    ("tine://page/GhostOnlyLinked", 3), ("tine://page/NoSuchPage", 3), ("tine://page/%3Cimg%20src%3Dx%20onerror%3Ddocument.title%3D1%3E", 3),
    ("tine://page/" + "%E2%80%AE" + "b" * 3000, 3), ("tine://page/%24%28touch%20x%29%60id%60", 3),
    ("tine://block/00000000-0000-4000-8000-000000000000", 3), ("tine://graph/00000000-0000-4000-8000-000000000000", 3),
]


def nasty_graph(tmp_path, name="Notes"):
    return make_graph(
        tmp_path,
        name,
        {
            "logseq/config.edn": "{:file/name-format :triple-lowbar}\n",
            "logseq/tine-graph-id": f"{GRAPH_A_ID}\n",
            JOURNAL: "- stay right here\n",
            "pages/Exists.md": "- real page [[GhostOnlyLinked]]\n",
        },
    )


def test_a_strangers_links_change_nothing_while_he_types(apps, tmp_path):
    """Whatever a link says, a good one too: each letter lands where he writes, nothing else changes, nothing opens."""
    graph = nasty_graph(tmp_path)
    app = boot(apps, graph)
    w = app.main
    app.wait(lambda: "stay right here" in "\n".join(rows(w)), "loaded")
    end_of(w, "stay right here")
    before, tabs_before, came = snapshot_tree(graph), tabs(w), []
    good = [("tine://page/Exists", 0), ("tine://today", 0), ("tine://capture", 0), ("tine://search?q=real", 0), (f"tine://graph/{GRAPH_A_ID}", 0)]
    links = [link for two in zip(NASTY, good * 9) for link in two]

    def sends():
        for url, exit in links:
            came.append((url[:50], run_link(app, url)[0], exit))

    sender = threading.Thread(target=sends)
    sender.start()
    typed = ""
    while sender.is_alive():
        for word in (" one", " two", " three"):
            w.type(word)
            typed += word
            time.sleep(0.1)  # 40 letters a second: quicker than a hand, and no more than the page can take
    sender.join()
    assert [c for c in came if c[1] != c[2]] == []
    w.settle()
    app.wait(lambda: app.read(JOURNAL).strip().endswith(typed[-40:]), "what he typed last is in the file", 30)
    assert app.read(JOURNAL).strip() == f"- stay right here{typed}", "every letter where he wrote"
    after = snapshot_tree(graph)
    assert {k for k in before.keys() | after.keys() if before.get(k) != after.get(k) and not k.startswith("logseq/")} == {JOURNAL}
    assert tabs(w) == tabs_before and len(app.windows()) == 1
    assert app.close() == 0


def test_a_link_while_tine_starts_is_not_lost(apps, tmp_path):
    """The program answers before its window hears: the link waits for it, and so does why one is not followed."""
    graph = nasty_graph(tmp_path)
    home = remember_graphs(apps, graph)
    for url, seen in [("tine://page/Exists", lambda w: "*Exists" in tabs(w) or any("sent a tine:// link: Exists" in n for n in notices(w))),
                      ("tine://page/NoSuchPage", lambda w: any("NoSuchPage" in n for n in notices(w)))]:
        app = boot(apps, graph, home=home, ready=False)
        app.wait(app.windows, "its window")
        run_link(app, url)
        app.ready()
        app.wait(lambda: seen(app.main), url)
        assert app.close() == 0


def test_what_stood_over_the_page_before_goes(apps, tmp_path):
    """A menu of what was shown, and why the link before was not followed. That one brings Tine to the front, too."""
    app = boot(apps, nasty_graph(tmp_path))
    w = app.main
    in_text(w, "stay right here")
    browser = Browser(app)
    assert browser.presses("tine://page/NoSuchPage")[0] == 3
    app.wait(lambda: app.screen.active() == w.xid, "he sees why")
    assert any("NoSuchPage" in n for n in notices(w))
    w.click(".split .cm-content", button=3, text="stay right here", at=(-0.2, 0.5))  # its bullet
    app.wait(lambda: w.js("!!document.querySelector('[role=menu]')"), "its menu")
    assert browser.presses("tine://page/Exists")[0] == 0
    app.wait(lambda: "*Exists" in tabs(w), "followed")
    app.wait(lambda: not w.js("!!document.querySelector('[role=menu]')"), "the menu has gone")
    assert not any("NoSuchPage" in n for n in notices(w))
    assert app.close() == 0


def test_offered_while_he_writes_and_followed_when_he_says_so(apps, tmp_path):
    graph = nasty_graph(tmp_path)
    app = boot(apps, graph)
    w = app.main
    app.wait(lambda: "stay right here" in "\n".join(rows(w)), "loaded")
    end_of(w, "stay right here")
    assert run_link(app, "tine://page/Exists")[0] == 0
    app.wait(lambda: any("sent a tine:// link: Exists" in n for n in notices(w)), "it is offered")
    w.type(" on")
    app.wait(lambda: "stay right here on" in app.read(JOURNAL), "he types on")
    w.click(".notices button", text="Open")
    app.wait(lambda: "*Exists" in tabs(w), "followed")
    app.wait(lambda: not any("sent a tine://" in n for n in notices(w)), "the notice has gone")
    assert app.close() == 0


def test_a_link_in_a_note_is_followed_at_once(apps, tmp_path):
    graph = nasty_graph(tmp_path)
    (graph / JOURNAL).write_text("- first\n- see [over there](tine://page/Exists)\n")
    app = boot(apps, graph)
    w = app.main
    app.wait(lambda: "first" in "\n".join(rows(w)), "loaded")
    in_text(w, "first")
    in_text(w, "over there")
    app.wait(lambda: "*Exists" in tabs(w), "followed without a question")
    assert app.close() == 0


def test_not_followed_is_said_where_it_is_seen(apps, tmp_path):
    """From a browser nobody sees our standard error. Two copies of a graph (S188, first half): none is chosen for him."""
    copy1, copy2 = nasty_graph(tmp_path, "CopyOne"), tmp_path / "CopyTwo"
    shutil.copytree(copy1, copy2)
    home = remember_graphs(apps, copy1, copy2)
    before = snapshot_tree(copy1), snapshot_tree(copy2)
    for url, says in [("tine://page/NoSuchPage", "NoSuchPage"), ("tine://open/etc/passwd", "can't be read"), (f"tine://graph/{GRAPH_A_ID}", "several of your graphs")]:
        app = start_link_cold(apps, url, home)
        app.wait(lambda: any(says in n for n in notices(app.main)), says)
        assert "*Journals" in tabs(app.main)
        assert app.close() == 0
    assert (snapshot_tree(copy1), snapshot_tree(copy2)) == before

    app = boot(apps, copy1, home=home)
    w = app.main
    app.wait(lambda: "stay right here" in "\n".join(rows(w)), "loaded")
    tabs_before, browser = tabs(w), Browser(app)
    for url, exit in NASTY + [(f"tine://graph/{GRAPH_A_ID}", 3)]:
        assert browser.presses(url)[0] == exit, url[:60]
    assert tabs(w) == tabs_before and len(app.windows()) == 1
    assert (snapshot_tree(copy1), snapshot_tree(copy2)) == before
    assert app.close() == 0


def test_a_block_in_a_closed_graph_is_found(apps, tmp_path):
    """Markdown and Org; what only refers to it is not it."""
    notes = nasty_graph(tmp_path)
    (notes / "pages/Refers.md").write_text(f"- see (({BLOCK_A_ID}))\n")
    org = make_graph(tmp_path, "Org", {"logseq/config.edn": "{:file/name-format :triple-lowbar}\n", JOURNAL: "- org today\n",
                                       "pages/Old.org": f"* other\n* wanted one\n:PROPERTIES:\n:id: {BLOCK_A_ID}\n:END:\n"})
    home = remember_graphs(apps, org, notes)
    app = boot(apps, notes, home=home)
    app.wait(lambda: "stay right here" in "\n".join(rows(app.main)), "loaded")
    assert Browser(app).presses(f"tine://block/{BLOCK_A_ID}")[0] == 0
    other = app.wait(lambda: next((win for win in app.windows() if "Org" in win.title), None), "the window of its graph", 15)
    other.page
    app.wait(lambda: "wanted one" in "\n".join(rows(other)), "the page of the block")
    assert app.close() == 0


def test_copy_links_page_current_embed_and_git_graph(apps, tmp_path):
    """page current (including embed, O(1), no id write), Copy link to page/block/graph, and Git graph without id."""
    graph = make_graph(
        tmp_path,
        "Main",
        {
            "logseq/config.edn": "{:file/name-format :triple-lowbar}\n",
            "logseq/tine-graph-id": f"{GRAPH_A_ID}\n",
            JOURNAL: "- host line\n- {{embed [[Embedded]]}}\n",
            "pages/Embedded.md": f"- embedded with id\n  id:: {BLOCK_EMBED_ID}\n- embedded without id\n",
            "pages/Project___Plan.md": "- plain block without id\n",
        },
    )
    app = boot(apps, graph)
    w = app.main
    cli = Cli(app.home, graph)
    app.wait(lambda: "embedded with id" in "\n".join(rows(w)), "embed shown")

    # Cursor inside an embed: page current returns host page url and embedded block's block_url (without writing any id)
    in_text(w, "embedded with id")
    app.wait(
        lambda: BLOCK_EMBED_ID in cli("page", "current", "--json")[1],
        "page current reports embedded block url",
    )
    data = json.loads(cli.ok("page", "current", "--json"))
    assert data["url"].startswith("tine://page/") and f"?graph={GRAPH_A_ID}" in data["url"]

    # Cursor on embedded block WITHOUT id:: -> block_url is null, and NO id:: is written
    before_embed = app.read("pages/Embedded.md")
    in_text(w, "embedded without id")
    app.wait(
        lambda: json.loads(cli.ok("page", "current", "--json")).get("block_url") is None,
        "no block_url for idless block",
    )
    assert app.read("pages/Embedded.md") == before_embed

    # Open Project/Plan, copy external page link via command palette, verify exact URL & round-trip
    w.press("ctrl+k")
    app.wait(lambda: w.js("document.activeElement?.closest('.picker') !== null"), "page picker opened")
    w.type("Project/Plan")
    w.press("Return")
    app.wait(lambda: "plain block without id" in "\n".join(rows(w)), "Project/Plan opened")
    command(app, w, "copy page link for other", "Copy page link for other programs")
    expected_page_url = f"tine://page/Project%2FPlan?graph={GRAPH_A_ID}"
    app.wait(lambda: app.clipboard() == expected_page_url, "copied page link on clipboard")

    # Copy link to block via block menu -> assigns id::, saves to disk, copies tine://block/<uuid>
    in_text(w, "plain block without id")
    choose(app, w, ".split .cm-content", "Copy link to block", text="plain block without id", at=(-0.2, 0.5))
    app.wait(lambda: "id:: " in app.read("pages/Project___Plan.md"), "block got id:: on disk")
    block_id = next(l.split("id:: ")[1].strip() for l in app.read("pages/Project___Plan.md").splitlines() if "id:: " in l)
    expected_block_url = f"tine://block/{block_id}"
    app.wait(lambda: app.clipboard() == expected_block_url, "copied block link on clipboard")

    # of two blocks there is no one link: it says so
    in_text(w, "plain block without id")
    w.press("End", "Return")
    w.type("below")
    w.press("Escape", "shift+Up")
    command(app, w, "copy link to block", "Copy link to block")
    app.wait(lambda: any("Only a single block" in n for n in notices(w)), "why nothing is copied")

    # Copy link to graph via command palette
    command(app, w, "copy link to graph", "Copy link to graph")
    expected_graph_url = f"tine://graph/{GRAPH_A_ID}"
    app.wait(lambda: app.clipboard() == expected_graph_url, "copied graph link on clipboard")
    assert app.close() == 0

    # Round-trip: follow the copied block link cold!
    app2 = start_link_cold(apps, expected_block_url, app.home)
    app2.wait(lambda: "plain block without id" in "\n".join(rows(app2.main)), "followed copied block link cold")
    assert app2.close() == 0

    # Git graph without tine-graph-id: short page link works, graph link refused, NEVER writes logseq/tine-graph-id
    git_graph = make_graph(
        tmp_path,
        "GitRepo",
        {
            "logseq/config.edn": "{:file/name-format :triple-lowbar}\n",
            JOURNAL: "- git note\n",
            "pages/GitPage.md": "- git page body\n",
        },
    )
    (git_graph / ".git").mkdir()
    g_app = boot(apps, git_graph)
    gw = g_app.main
    g_app.wait(lambda: "git note" in "\n".join(rows(gw)), "git graph loaded")
    assert not (git_graph / "logseq/tine-graph-id").exists()
    gw.press("ctrl+k")
    g_app.wait(lambda: gw.js("document.activeElement?.closest('.picker') !== null"), "git page picker opened")
    gw.type("GitPage")
    gw.press("Return")
    g_app.wait(lambda: "git page body" in "\n".join(rows(gw)), "GitPage opened")
    command(g_app, gw, "copy page link for other", "Copy page link for other programs")
    g_app.wait(lambda: any("kept in Git" in n for n in notices(gw)), "it says what this link lacks")
    g_app.wait(lambda: g_app.clipboard() == "tine://page/GitPage", "short page link on clipboard")
    command(g_app, gw, "copy link to graph", "Copy link to graph")
    g_app.wait(lambda: any("no identity" in n.lower() for n in notices(gw)), "refused graph link without writing id")
    assert not (git_graph / "logseq/tine-graph-id").exists(), "must never write tine-graph-id into a Git graph"
    assert g_app.close() == 0


def test_guide_excluded_and_serve_handoff(apps, tmp_path):
    """Links never target or copy from the Guide (N17); links work cleanly while `tine serve` holds a closed graph."""
    graph = make_graph(
        tmp_path,
        "Served",
        {
            "logseq/config.edn": "{:file/name-format :triple-lowbar}\n",
            "logseq/tine-graph-id": f"{GRAPH_A_ID}\n",
            JOURNAL: "- served today\n",
            "pages/HeldPage.md": "- served page body\n",
        },
    )
    home = remember_graphs(apps, graph)

    # Start `tine serve` on the closed graph: missing link must fail with exit 3 without killing `serve`
    c = Cli(home, graph)
    try:
        c.serve()
        # Valid link takes over from `tine serve` and opens HeldPage
        app = start_link_cold(apps, f"tine://page/HeldPage?graph={GRAPH_A_ID}", home)
        w = app.main
        app.wait(lambda: "served page body" in "\n".join(rows(w)), "opened HeldPage after taking over from serve")

        # Open Guide beside it and verify copying a link in the Guide is refused
        command(app, w, "open the guide", "Open the Guide")
        guide_w = app.wait(
            lambda: next((win for win in app.windows() if "Guide" in win.title), None),
            "Guide window opened",
            15,
        )
        guide_w.page
        app.wait(lambda: len(rows(guide_w)) > 0, "Guide loaded")
        command(app, guide_w, "copy page link for other", "Copy page link for other programs")
        app.wait(lambda: any("guide" in n.lower() for n in notices(guide_w)), "Guide link copy refused")
        assert app.close() == 0
    finally:
        c.close()

