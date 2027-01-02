"""Help, the editable Guide graph, first-run screen, release notes, and About (chapter 18, row 105).

Tests Help search (all ten beginner searches, stop words, palette order, empty Enter, no duplicates, Escape-first keys,
F1 over Settings and modal dialogs), opening the Guide as its own graph in a second window without touching the user's
graph, Start the Guide afresh (another Guide, nothing of the old one touched), the five-minute beginner walk, every live example in the
Guide graph, and every CLI example in Guide/Safety and command line (including stopping on error).
"""
import json, os, pathlib, re, subprocess

import pytest

from tinekit import *
from test_calculator import BESIDE
from test_frame import begin, SMALL
from test_menu import offers
from test_settings import CONFIG
from test_zoom import bullet

pytestmark = pytest.mark.needs("window")


def theme(name):
    return {"GTK_THEME": "Adwaita:dark"} if name == "dark" else {}


def keep(app, name):
    if folder := os.environ.get("PICTURES"):
        app.main.settle()
        time.sleep(0.35)
        app.picture(pathlib.Path(folder, f"{name}.png"))


def open_help(app):
    app.main.press("F1")
    app.wait(lambda: app.main.js("!!document.querySelector('.help')"), "Help opens")


def search_help(app, text):
    app.main.click(".help input[type='search']")
    app.main.press("ctrl+a", "BackSpace")
    if text:
        app.main.type(text)


def first_command(app):
    return app.main.js("document.querySelector('.help .key-list li button span')?.textContent ?? null")


def all_commands(app):
    return app.main.js("[...document.querySelectorAll('.help .key-list li button span:first-child')].map(e => e.textContent)")


@pytest.mark.parametrize("look", ["light", "dark"])
def test_help_search_ten_beginner_queries_keys_and_f1_over_dialogs(apps, look):
    app = start(apps, "- hello\n", **theme(look))
    assert app.main.js("!!document.querySelector('button[aria-label=\"Help\"]')"), "toolbar ? button is shown"

    open_help(app)
    app.wait(lambda: app.main.js("document.activeElement?.matches('.help input[type=\"search\"]')"), "search box focused")
    keep(app, f"help-{look}")

    # Enter with nothing typed runs nothing
    app.main.press("Return")
    app.main.settle()
    assert app.main.js("!!document.querySelector('.help')"), "Enter on empty search keeps Help open"

    # No duplicate Paste row: Paste shows once with Ctrl+V
    search_help(app, "paste")
    app.wait(lambda: all_commands(app) and all("paste" in c.lower() for c in all_commands(app)), "Paste results filtered")
    paste_rows = app.main.js("""[...document.querySelectorAll('.help .key-list li')].map(li => [
      li.querySelector('span')?.textContent?.trim(), li.querySelector('.keys, kbd')?.textContent?.trim() ?? ''
    ])""")
    exact_paste = [r for r in paste_rows if r[0] == "Paste"]
    assert len(exact_paste) == 1 and "Ctrl+V" in exact_paste[0][1], paste_rows

    # Keys that need Escape first say so, and raw/formatted keys both search
    search_help(app, "all pages")
    app.wait(lambda: "Escape, then" in app.main.js("document.querySelector('.help .body').innerText")
             and "G A" in app.main.js("document.querySelector('.help .body').innerText"), "g a says Escape, then G A")
    search_help(app, "fold")
    app.wait(lambda: "Ctrl+↑" in app.main.js("document.querySelector('.help .body').innerText"), "fold shows Ctrl+↑")
    search_help(app, "Ctrl+Up")
    app.wait(lambda: "Collapse" in app.main.js("document.querySelector('.help .body').innerText"), "Ctrl+Up finds Fold")
    search_help(app, "Escape")
    app.wait(lambda: "Close the topmost menu" in app.main.js("document.querySelector('.help .body').innerText"), "fixed key found")

    # All ten beginner searches from guide-look-found.md
    for query, want in [
        ("how do I get back", "Back"),
        ("where are my notes", "Settings"),
        ("make a list", "Numbered list"),
        ("delete a page", "Delete page"),
        ("new page", "A new page"),
        ("add a picture", "Insert a picture or file"),
        ("recover deleted notes", "Deleted pages and files"),
        ("print", "Print / export to PDF"),
        ("export", "Export"),
    ]:
        search_help(app, query)
        app.wait(lambda w=want: (first_command(app) or "").startswith(w), f"{query!r} leads with {want!r}, got {first_command(app)!r}")
        if query == "delete a page":
            app.wait(lambda: any("Deleted pages and files" in c for c in all_commands(app)), "where they go is offered, too")
        if query == "where are my notes":
            app.wait(lambda: any("Show in folder" in c for c in all_commands(app)), "its file is offered, too")

    # Interface size is now built, so "bigger text" finds the zoom command
    search_help(app, "bigger text")
    app.wait(lambda: (first_command(app) or "").startswith("Make everything larger"), f"'bigger text' leads with Make everything larger, got {first_command(app)!r}")

    # What goes by itself, or stands in Settings, is explained in a sentence
    for query, phrase in [
        ("save", "saves automatically"),
        ("fonts", "fonts are chosen in Settings"), ("dark", "light or dark, the accent colour"),
    ]:
        search_help(app, query)
        app.wait(lambda p=phrase: p in app.main.js("document.querySelector('.help .body').innerText"), f"{query!r} explains {phrase!r}")
    search_help(app, "fonts")
    app.wait(lambda: (first_command(app) or "").startswith("Choose fonts"), "and a command leads there")

    # Empty, absent, and huge values
    search_help(app, "")
    app.wait(lambda: app.main.js("document.querySelectorAll('.help .key-list li').length > 20"), "empty shows full list")
    search_help(app, "zzzznosuchcommand")
    app.wait(lambda: "No command matches that." in app.main.js("document.querySelector('.help .body').innerText"), "absent message")
    app.main.js("""(() => { const el = document.querySelector('.help input[type="search"]');
      el.value = 'x'.repeat(2000); el.dispatchEvent(new Event('input', { bubbles: true })); })()""")
    app.wait(lambda: "No command matches that." in app.main.js("document.querySelector('.help .body').innerText"), "huge input handled")

    # Escape closes Help and returns focus to the editor
    app.main.press("Escape")
    app.wait(lambda: app.main.js("!document.querySelector('.help')"), "Help closed")
    app.wait(lambda: app.main.js("!!document.activeElement?.closest('.cm-content')"), "focus returned to editor")

    # Palette order: running a command from Help moves it to the top next time
    app.main.click("button[aria-label='Help']")
    app.wait(lambda: app.main.js("!!document.querySelector('.help')"), "Help opens from ? button")
    search_help(app, "all pages")
    app.wait(lambda: first_command(app) == "Go to the list of all pages", "all pages first")
    app.main.press("Return")
    app.wait(lambda: app.main.js("!document.querySelector('.help') && !!document.querySelector('.all-pages')"), "command ran")

    open_help(app)
    app.wait(lambda: first_command(app) == "Go to the list of all pages", "recently used command rises first (palette order)")
    app.main.press("Escape")
    app.wait(lambda: app.main.js("!document.querySelector('.help')"), "Help closed")

    if look == "light":
        # F1 works while Settings is open
        app.main.press("ctrl+comma")
        app.wait(lambda: app.main.js("!!document.querySelector('.settings')"), "Settings open")
        app.main.press("F1")
        app.wait(lambda: app.main.js("!!document.querySelector('.help')"), "F1 opens Help over Settings")
        app.main.press("Escape")
        app.wait(lambda: app.main.js("!document.querySelector('.help')"), "Help closed")

        # F1 works while a modal dialog (Trash) is open and Escape returns to that dialog
        app.main.press("ctrl+shift+p")
        app.wait(lambda: app.main.js("!!document.querySelector('.picker input')"), "palette open")
        app.main.type("Deleted pages")
        app.wait(lambda: "Deleted pages" in (app.main.text(".picker") or ""), "Deleted pages offered")
        app.main.press("Return")
        app.wait(lambda: app.main.js("!!document.querySelector('[role=dialog][aria-label=\"Deleted pages and files\"]')"), "Trash dialog open")
        app.main.press("F1")
        app.wait(lambda: app.main.js("!!document.querySelector('.help')"), "F1 opens Help over modal dialog")
        app.main.press("Escape")
        app.wait(lambda: app.main.js("!document.querySelector('.help') && !!document.querySelector('[role=dialog][aria-label=\"Deleted pages and files\"]')"), "Escape returns to Trash dialog")
        app.main.press("Escape")
        app.wait(lambda: app.main.js("!document.querySelector('[role=dialog]')"), "Trash dialog closed")

        # Settings switch hides the ? button while F1 still works
        app.main.press("ctrl+comma")
        app.wait(lambda: app.main.js("!!document.querySelector('.settings')"), "Settings open")
        app.main.js("document.querySelector('#setting-helpButton').scrollIntoView({ block: 'center' })")  # as one turns the wheel
        app.main.click(".setting:has(#setting-helpButton) button.switch")
        app.wait(lambda: app.main.js("!document.querySelector('button[aria-label=\"Help\"]')"), "? button hidden")
        app.main.press("Escape")
        app.wait(lambda: app.main.js("!document.querySelector('.settings')"), "Settings closed")
        open_help(app)
        app.main.press("Escape")


def test_help_tabs_release_notes_first_run_and_about(apps):
    app = start(apps, "- hello\n")
    cli = Cli(app.home, app.graph)
    ver_line = cli.ok("--version").strip()
    m = re.search(r"(\d+\.\d+\.\d+.*)", ver_line)
    assert m, ver_line
    version = m.group(1)

    open_help(app)

    # Release notes tab
    app.main.click(".help [role='tab']", text="Release notes")
    app.wait(lambda: version in app.main.js("document.querySelector('.help .body').innerText"), "release notes show version")
    body = app.main.js("document.querySelector('.help .body').innerText")
    assert "Not built yet:" in body and "Writing:" in body, body

    # About tab + Copy version + honest privacy wording
    app.main.click(".help [role='tab']", text="About")
    app.wait(lambda: "GNU AGPL-3.0" in app.main.js("document.querySelector('.help .body').innerText"), "licence shown")
    about_text = app.main.js("document.querySelector('.help .body').innerText")
    assert version in about_text and "KaTeX" in about_text and "broken query" in about_text, about_text
    assert "never its text" not in about_text, about_text
    app.main.click(".help .version button")
    app.wait(lambda: app.clipboard() == version, "exact version copied")
    app.wait(lambda: "Copied" in app.main.js("document.querySelector('.help .version button').innerText"), "button confirms copy")

    # First-run screen tab
    app.main.click(".help [role='tab']", text="First-run screen")
    app.wait(lambda: "Welcome to Tine Next" in app.main.js("document.querySelector('.help .body').innerText"), "welcome shown")
    welcome_text = app.main.js("document.querySelector('.help .body').innerText")
    assert "Looking changes no file" not in welcome_text and "Coming from Logseq" in welcome_text, welcome_text


def test_open_guide_in_own_window_focus_and_start_afresh(apps):
    app = start(apps, "- my private note\n")
    before_files = pages(app.graph)
    guide_dir = app.home.folder / "data/net.tine.next/guide"
    assert not guide_dir.exists(), "Guide graph is not written until asked"

    # Open the Guide: writes Guide graph beside drawers, leaves user's graph untouched, opens second window
    open_help(app)
    before_windows = set(app.screen.windows())
    app.main.click(".help header button", text="Open the Guide")
    app.wait(lambda: (guide_dir / "pages/Guide.md").is_file(), "Guide pages written in data folder", 20)
    guide_xid = app.wait(lambda: next((w for w in app.screen.windows() if w not in before_windows), None), "Guide window opens", 20)
    guide_cli = Cli(app.home, guide_dir)
    app.wait(lambda: guide_current(guide_cli) == "Guide", "Guide window opens on Guide page", 20)
    assert pages(app.graph) == before_files, "Opening Guide never writes into user's graph"

    # User's Ctrl+K stays completely free of Guide pages
    app.main.press("ctrl+k")
    app.wait(lambda: app.main.js("!!document.querySelector('.picker input')"), "search open")
    app.main.type("Guide/Math")
    app.wait(lambda: "Create page: " in app.main.js("document.querySelector('.picker').innerText"), "no Guide page in user graph")
    assert "Guide/Math and calculations" not in app.main.js("document.querySelector('.picker').innerText")
    app.main.press("Escape")
    app.wait(lambda: app.main.js("!document.querySelector('.picker')"), "search closed")

    # Opening the Guide again focuses the existing Guide window instead of spawning a third
    open_help(app)
    app.main.click(".help header button", text="What Tine can do")
    app.wait(lambda: guide_current(guide_cli) == "Guide/What Tine can do", "existing Guide window navigates to What Tine can do", 20)
    assert len(app.screen.windows()) == 2, "no duplicate Guide window spawned"

    # Afresh, asked for here while the Guide is open: another one, and nothing of the one before is touched
    write(guide_dir, "pages/Guide___Writing.md", "- my edited writing page\n")
    write(guide_dir, "pages/Extra scratch.md", "- extra page\n")
    before = pages(guide_dir)
    fresh = start_afresh(app, app.main, guide_dir)
    assert "Writing and outlining" in (fresh / "pages/Guide___Writing.md").read_text()
    assert not (fresh / "pages/Extra scratch.md").exists()
    assert pages(guide_dir) == before and guide_xid in app.screen.windows(), "the old Guide is as it was, and open"
    assert pages(app.graph) == before_files

    # The Guide is the new one from now on, and that window comes forward
    open_help(app)
    app.main.click(".help header button", text="What Tine can do")
    app.wait(lambda: guide_current(Cli(app.home, fresh)) == "Guide/What Tine can do", "the new Guide goes there", 20)
    assert len(app.screen.windows()) == 3


def start_afresh(app, w, before):
    """From this window; the folder of the new Guide, whose window is open."""
    there = {f.name for f in before.parent.iterdir()}
    open_help(app)
    w.click(".help header button", text="Start the Guide afresh")
    app.wait(lambda: w.js("!!document.querySelector('.dialog .yes')"), "asked first")
    keep(app, "afresh-asked")
    w.click(".dialog .yes")
    app.wait(lambda: str(before) in w.js("document.body.innerText"), "it says where the one before is", 20)
    keep(app, "afresh-said")
    fresh = next(f for f in before.parent.iterdir() if f.is_dir() and re.fullmatch(r"guide \d+", f.name) and f.name not in there)
    app.wait(lambda: guide_current(Cli(app.home, fresh)) == "Guide", "the new Guide opens on its first page", 20)
    return fresh


def test_guide_graph_beginner_walk_and_every_live_example(apps):
    # Prepare the Guide graph through Help from a user graph, then open the Guide graph directly for full inspection
    user_app = start(apps, "- user private note\n")
    guide_dir = user_app.home.folder / "data/net.tine.next/guide"
    before_user = pages(user_app.graph)
    open_help(user_app)
    before_windows = set(user_app.screen.windows())
    user_app.main.click(".help header button", text="Open the Guide")
    guide_xid = user_app.wait(lambda: next((w for w in user_app.screen.windows() if w not in before_windows), None), "Guide window opens", 20)
    guide_cli = Cli(user_app.home, guide_dir)
    user_app.wait(lambda: guide_current(guide_cli) == "Guide", "Guide loaded", 20)
    user_app.screen.close_window(guide_xid)
    user_app.wait(lambda: guide_xid not in user_app.screen.windows(), "Guide window closed", 20)

    # Boot the Guide graph with inspector attached (same home so it shares the real data folder)
    app = boot(apps, guide_dir, home=user_app.home)
    w = app.main
    app.wait(lambda: "Welcome to Tine" in "\n".join(rows(w)), "Guide graph opens directly on Guide")
    app.wait(lambda: "Five-minute walk" in "\n".join(rows(w)), "beginner walk shown on first page")
    app.wait(lambda: "Guide/Writing" in w.text(".cm-content"), "namespace Guide tree and links shown")
    keep(app, "guide-first-page")

    # Opening Guide/Days and tasks did NOT start a stray clock on DOING
    assert "CLOCK:" not in (app.read("pages/Guide___Days and tasks.md") or ""), "no stray clock in Guide"

    # 1. Five-minute beginner walk on Guide.md: write, Enter, Tab, autosave, Escape + g a, link, back, delete & restore
    end_of(w, "Try typing here")
    app.type(" hello")
    app.press("Return")
    app.type("child line")
    app.press("Tab")
    app.wait(lambda: "- Try typing here hello\n" in (app.read("pages/Guide.md") or "")
             and "\t\t\t- child line\n" in (app.read("pages/Guide.md") or ""), "autosaved nested child line")

    # Escape then g a opens All pages; Alt+Left returns to Guide
    w.press("Escape", "g", "a")
    app.wait(lambda: w.js("!!document.querySelector('.all-pages')"), "Escape then g a opens All pages")
    w.press("alt+Left")
    app.wait(lambda: "Welcome to Tine" in "\n".join(rows(w)), "Alt+Left goes back to Guide")

    # Click [[My first note]] link -> empty page without file -> write -> delete -> Undo -> delete -> restore from Trash
    there = "[...document.querySelectorAll('.mark.PageLink')].find((l) => l.textContent === 'My first note')"
    w.wheel(5, ".split .column")
    app.wait(lambda: w.js(f"(() => {{ const l = {there}; if (!l) return false; const b = l.getBoundingClientRect(); return b.top > 60 && b.bottom < innerHeight - 60; }})()"), "the link is in sight")
    w.click(".mark.PageLink", text="My first note", at=(0.97, 0.25))  # it may go over two lines: on its first
    app.wait(lambda: w.js("document.querySelector('.title')?.dataset.title === 'My first note'"), "My first note opened")
    assert not (guide_dir / "pages/My first note.md").exists(), "missing page has no file until written"
    w.click(".cm-line")
    app.type("first note text")
    app.wait(lambda: "first note text" in (app.read("pages/My first note.md") or ""), "new page saved automatically")

    # Alt+Left back and Alt+Right forward
    w.press("alt+Left")
    app.wait(lambda: "Welcome to Tine" in "\n".join(rows(w)), "back to Guide")
    w.press("alt+Right")
    app.wait(lambda: "first note text" in "\n".join(rows(w)), "forward to My first note")

    # Delete My first note, restore with Undo, delete again, restore from Trash dialog
    def run_palette(text):
        w.press("ctrl+shift+p")
        app.wait(lambda: w.js("!!document.querySelector('.picker input')"), "palette open")
        app.type(text)
        app.wait(lambda: text in (w.text(".picker") or ""), f"{text} offered")
        app.press("Return")

    run_palette("Delete page")
    app.wait(lambda: w.js("!!document.querySelector('.dialog .yes')"), "delete confirm")
    w.click(".dialog .yes")
    app.wait(lambda: not (guide_dir / "pages/My first note.md").exists(), "My first note moved to trash")
    w.press("ctrl+z")
    app.wait(lambda: "first note text" in (app.read("pages/My first note.md") or ""), "Undo restored page")
    run_palette("Delete page")
    app.wait(lambda: w.js("!!document.querySelector('.dialog .yes')"), "delete confirm 2")
    w.click(".dialog .yes")
    app.wait(lambda: not (guide_dir / "pages/My first note.md").exists(), "deleted again")
    run_palette("Deleted pages")
    app.wait(lambda: "My first note" in (w.text(".dialog .trash") or ""), "My first note in Trash dialog")
    w.click(".dialog .trash button", text="Put back")
    app.wait(lambda: (guide_dir / "pages/My first note.md").is_file(), "restored from Trash")
    w.press("Escape")

    def open_page(name):
        w.press("ctrl+k")
        app.wait(lambda: w.js("!!document.querySelector('.picker input')"), "search open")
        app.type(name)
        app.wait(lambda: name in (w.text(".picker") or ""), f"{name} in picker")
        app.press("Return")

    # 2. Guide/Writing: fold/unfold, click bullet to zoom in and zoom out, checkbox toggle, cloze reveal, table, box, quote, colour
    open_page("Guide/Writing")
    app.wait(lambda: "Writing and outlining" in "\n".join(rows(w)), "Writing opened")
    assert "Hidden until you open the block above" not in "\n".join(rows(w)), "folded block starts hidden"
    in_text(w, "Collapsed block")
    w.press("ctrl+Down")
    app.wait(lambda: "Hidden until you open the block above" in "\n".join(rows(w)), "Ctrl+Down unfolds block")
    bullet(w, "Parent block")
    app.wait(lambda: "Child block inside the outline" in "\n".join(rows(w)) and "Writing and outlining" not in "\n".join(rows(w)), "bullet click zooms in")
    w.press("ctrl+shift+period", "ctrl+shift+period")
    app.wait(lambda: "Writing and outlining" in "\n".join(rows(w)), "Ctrl+Shift+. zooms back out")
    w.js("document.querySelector('.check').scrollIntoView({ block: 'center' })")
    w.click(".check")
    app.wait(lambda: "* [x] Open item" in (app.read("pages/Guide___Writing.md") or ""), "checkbox toggles live")
    w.js("document.querySelector('.mark.Cloze').scrollIntoView({ block: 'center' })")
    assert w.js("getComputedStyle(document.querySelector('.mark.Cloze')).color === 'rgba(0, 0, 0, 0)'"), "cloze hidden initially"
    w.click(".mark.Cloze")
    app.wait(lambda: w.js("getComputedStyle(document.querySelector('.mark.Cloze')).color !== 'rgba(0, 0, 0, 0)'"), "cloze revealed on click")

    # 3. Guide/Links and pages: live block reference, live embed, and Guide Note template
    open_page("Guide/Links and pages")
    app.wait(lambda: "Referenced source block" in "\n".join(rows(w)), "block ref rendered")
    app.wait(lambda: "Child inside the referenced block" in "\n".join(rows(w)), "embed rendered")
    w.press("Escape", "g", "j")
    app.wait(lambda: "Referenced source block" not in "\n".join(rows(w)) and w.js("!!document.querySelector('.cm-line')"), "today's journal open")
    w.click(".cm-line")
    app.type("/templ")
    offers(app, ["*Template", "Make a template…"])
    app.press("Return")
    app.wait(lambda: w.js("!!document.querySelector('.picker')"), "template picker open")
    app.type("Guide Note")
    app.wait(lambda: "Guide Note" in (w.text(".picker") or ""), "Guide Note offered")
    app.press("Return")
    app.wait(lambda: "Written on [[" in (app.read(JOURNAL) or "") and "<% today %>" not in (app.read(JOURNAL) or ""), "template filled")

    # 4. Guide/Finding and queries: all 4 live queries return results with zero errors
    open_page("Guide/Finding and queries")
    app.wait(lambda: w.js("""(() => { const qs = [...document.querySelectorAll('.query')];
      return qs.length === 4 && qs.every(q => /\\b[1-9]\\d* result/.test(q.innerText)) && !document.querySelector('.query .problem'); })()"""),
      "all 4 live queries return results without error")

    # 5. Guide/Math and calculations: live calc + click-to-copy + offline KaTeX
    open_page("Guide/Math and calculations")
    expect(app, lambda: [(l, r) for l, r, _ in w.js(BESIDE)], [("price = 120", "120"), ("price * 21%", "25.2"), ("last + price", "145.2")], "live calc")
    app.wait(lambda: w.js("document.querySelectorAll('.cm-content .katex').length >= 3"), "KaTeX formulas rendered")
    keep(app, "guide-math-real")
    w.click(".slot .result", text="145.2")
    app.wait(lambda: app.clipboard() == "145.2", "clicking calc result copies it")

    # 6. Guide/Safety and command line: EVERY CLI command run on the Guide's own graph + stop-on-error check
    cli = Cli(app.home, guide_dir)
    assert cli.ok("--version").strip()
    assert cli.ok("--help").strip()
    assert cli.ok("status").strip()
    assert cli.ok("doctor").strip()
    assert "Guide" in cli.ok("pages")
    assert "Welcome to Tine" in cli.ok("page", "show", "Guide")
    assert cli.ok("page", "current").strip()
    assert "Guide" in cli.ok("search", "outline")
    assert "Guide" in cli.ok("refs", "Guide")
    assert "Review the outline" in cli.ok("query", "(task TODO)")
    assert "Review the outline" in cli.ok("query", "@block and task = 'TODO'", "--tql")

    # Chained && write walk succeeds on the Guide graph
    walk_cmd = " && ".join([
        f'"{TINE_BIN}" -g "{guide_dir}" add "A note from the terminal" --journal',
        f'"{TINE_BIN}" -g "{guide_dir}" journal today',
        f'"{TINE_BIN}" -g "{guide_dir}" page create "Guide CLI Scratch"',
        f'"{TINE_BIN}" -g "{guide_dir}" add "Draft note" --page "Guide CLI Scratch"',
        f'"{TINE_BIN}" -g "{guide_dir}" page rename "Guide CLI Scratch" "Guide CLI Scratchpad" --yes',
        f'"{TINE_BIN}" -g "{guide_dir}" prop set --page "Guide CLI Scratchpad" status draft',
        f'"{TINE_BIN}" -g "{guide_dir}" page delete "Guide CLI Scratchpad" --yes',
    ])
    res = subprocess.run(["bash", "-c", walk_cmd], env=app.home.env, capture_output=True, text=True, timeout=30)
    assert res.returncode == 0, f"CLI walk failed: {res.stdout}\n{res.stderr}"
    assert "A note from the terminal" in res.stdout
    assert not (guide_dir / "pages/Guide CLI Scratchpad.md").exists()

    # Safety check: if Guide CLI Scratchpad already exists, && stops at rename and NEVER deletes it
    cli.ok("page", "create", "Guide CLI Scratchpad")
    cli.ok("add", "KEEP ME", "--page", "Guide CLI Scratchpad")
    res_stop = subprocess.run(["bash", "-c", walk_cmd], env=app.home.env, capture_output=True, text=True, timeout=30)
    assert res_stop.returncode != 0, "chained walk must stop on rename collision"
    assert "KEEP ME" in (app.read("pages/Guide CLI Scratchpad.md") or ""), "existing page must survive collision"

    # 7. The folder that the page names for the terminal is this one
    assert f"GRAPH='{guide_dir}'" in (app.read("pages/Guide___Safety and command line.md") or "")

    # 8. Afresh from inside the Guide: this window stays, with what is written in it
    before = pages(guide_dir)
    fresh = start_afresh(app, w, guide_dir)
    assert pages(guide_dir) == before and app.proc.poll() is None
    guide_text = (fresh / "pages/Guide.md").read_text()
    assert "Welcome to Tine" in guide_text and "Try typing here hello" not in guide_text
    assert f"GRAPH='{fresh}'" in (fresh / "pages/Guide___Safety and command line.md").read_text()
    assert pages(user_app.graph) == before_user, "user's own graph was never touched"


def guide_current(cli):
    code, out, _ = cli("page", "current", "--json")
    return json.loads(out).get("name", "") if code == 0 and out.strip() else ""


def test_afresh_after_a_crash_keeps_what_only_the_log_has(apps):
    """What was typed while the page could not be saved, and the program died, is still in the old Guide."""
    user_app = start(apps, "- my private note\n")
    guide_dir = user_app.home.folder / "data/net.tine.next/guide"
    there = set(user_app.screen.windows())
    open_help(user_app)
    user_app.main.click(".help header button", text="Open the Guide")
    xid = user_app.wait(lambda: next((w for w in user_app.screen.windows() if w not in there), None), "Guide opens", 20)
    user_app.wait(lambda: guide_current(Cli(user_app.home, guide_dir)) == "Guide", "Guide loaded", 20)
    user_app.screen.close_window(xid)
    user_app.wait(lambda: xid not in user_app.screen.windows(), "Guide closed", 20)

    guide = boot(apps, guide_dir, home=user_app.home)
    guide.wait(lambda: "Try typing here" in "\n".join(rows(guide.main)), "Guide shown")
    guide.main.settle()
    (guide_dir / "pages").chmod(0o500)
    try:
        end_of(guide.main, "Try typing here")
        guide.type(" only in the log")
        guide.main.settle()
        time.sleep(1)
        guide.kill()
    finally:
        (guide_dir / "pages").chmod(0o700)
    assert "only in the log" not in (guide_dir / "pages/Guide.md").read_text()

    there = set(user_app.screen.windows())
    open_help(user_app)
    user_app.main.click(".help header button", text="Start the Guide afresh")
    user_app.wait(lambda: user_app.main.js("!!document.querySelector('.dialog .yes')"), "asked first")
    user_app.main.click(".dialog .yes")
    xid = user_app.wait(lambda: next((w for w in user_app.screen.windows() if w not in there), None), "a fresh Guide", 20)
    time.sleep(2)
    user_app.screen.close_window(xid)
    user_app.wait(lambda: xid not in user_app.screen.windows(), "closed", 20)

    again = boot(apps, guide_dir, home=user_app.home)
    again.wait(lambda: "only in the log" in "\n".join(rows(again.main)), "the words are in the old Guide", 20)


def test_a_page_is_named_for_a_graph_that_was_open_before(apps):
    """its windows come again as they were, and the first one goes to that page; and it closes by a key"""
    app = start(apps, {JOURNAL: "- today\n", "pages/Plan.md": "- the plan\n"})
    assert app.close() == 0
    for _ in range(2):
        app = apps.start({**conf(), "cmd": [TINE_BIN, "open", "{graph}", "--page", "Plan"]}, app.graph, home=app.home)
        app.wait(lambda: "the plan" in "\n".join(rows(app.main)), "the page is shown")
        assert app.main.title == f"{app.graph.name} – Tine Next"
        app.main.press("ctrl+q")
        assert app.exit(20) == 0


def test_a_window_whose_page_fails_says_so_and_can_be_closed(apps):
    graph = apps.graph({JOURNAL: "- today\n"})
    for keys, comes in ((["Escape"], False), (["shift+Tab", "Return"], True)):
        app = apps.start(conf(TINE_TEST_WHITE="1"), graph, ready=False)
        box = app.wait(lambda: next((w for w in app.screen.windows() if "Next" not in app.screen.title(w)), None), "it is asked what to do")
        app.wait(lambda: app.screen.active() == box, "the question has the keyboard")
        keep_screen(app, "white")
        for key in keys:
            app.screen.press(key)
        if comes:
            app.wait(lambda: len(app.screen.windows()) == 1, "it is answered")
            app.ready()
            app.wait(lambda: rows(app.main) == ["today"], "the second try shows it")
            assert app.close() == 0
        else:
            assert app.exit(20) == 0


def keep_screen(app, name):
    if folder := os.environ.get("PICTURES"):
        time.sleep(0.5)
        app.picture(pathlib.Path(folder, f"{name}.png"))


def test_help_shows_the_keys_that_he_has(apps):
    app = begin(apps, SMALL, **{CONFIG: '{:shortcuts {:editor/bold "mod+u" :editor/italics false}}\n'})
    app.main.press("F1")
    keys = lambda: dict(app.main.js("[...document.querySelectorAll('.help .key-list li')].map((li) => [li.querySelector('span').innerText.trim(), li.querySelector('kbd')?.innerText.trim() ?? ''])"))
    app.wait(lambda: keys().get("Bold") == "Ctrl+U", "his own key")
    assert keys()["Italic"] == ""
    (app.graph / CONFIG).write_text('{:shortcuts {:editor/bold "mod+j"}}\n')
    app.wait(lambda: keys()["Bold"] == "Ctrl+J" and keys()["Italic"] == "Ctrl+I", "Help follows")


def test_copy_version_tells_when_clipboard_refuses(apps):
    app = start(apps, {JOURNAL: "- hello\n"})
    w = app.main
    open_help(app)
    w.click(".help [role=tab]", text="About")
    w.js("""(() => {
        window.writes = 0
        Object.defineProperty(navigator, 'clipboard', {value: {
            writeText: () => ++window.writes === 1 ? new Promise((_, no) => window.refuse = no) : Promise.resolve()
        }})
        const b = document.querySelector('.help .version button')
        b.click()
        b.click()
    })()""")
    assert w.js("window.writes") == 1
    assert "already in progress" in w.js("document.body.innerText")
    w.js("window.refuse(new Error())")
    app.wait(lambda: "Nothing was copied" in w.js("document.body.innerText"), "clipboard refusal", limit=3)
    assert "Copied" not in w.text(".help .version button")
    w.click(".help .version button")
    app.wait(lambda: "Copied" in w.text(".help .version button"), "retry after refusal")
    assert w.js("window.writes") == 2
