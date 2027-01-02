"""Take a piece along: blocks, page, query or references, as Text, Markdown, Org, OPML or HTML (chapter 15, row 87)."""
from html.parser import HTMLParser
import os, pathlib, time
import xml.etree.ElementTree as ET

import pytest

from tinekit import *
from test_habits import set_to
from test_rename import command

pytestmark = pytest.mark.needs("window")

REF_ID = "6a3f0c1e-8701-4c2b-9d5a-7e10b2c48701"
EMB_ID = "6a3f0c1e-8702-4c2b-9d5a-7e10b2c48702"
CYC_ID = "6a3f0c1e-8703-4c2b-9d5a-7e10b2c48703"
SECRET_ID = "6a3f0c1e-8704-4c2b-9d5a-7e10b2c48704"

PREVIEW = "document.querySelector('[role=dialog] pre')?.textContent ?? ''"
DIALOG_TEXT = "document.querySelector('[role=dialog]')?.innerText ?? ''"


class SafeHtmlCheck(HTMLParser):
    def __init__(self):
        super().__init__()
        self.tags = []
        self.bad = []
        self.words = []

    def handle_starttag(self, tag, attrs):
        t = tag.lower()
        self.tags.append(t)
        if t in ("script", "iframe", "object", "embed", "style"):
            self.bad.append(f"tag:{t}")
        for k, v in attrs:
            kl = k.lower()
            if kl.startswith("on"):
                self.bad.append(f"attr:{kl}")
            if kl in ("href", "src") and v:
                vl = v.strip().lower()
                if vl.startswith(("javascript:", "vbscript:", "data:", "file:")):
                    self.bad.append(f"url:{kl}={v}")

    def handle_data(self, data):
        self.words.append(data)


def parse_html(text):
    p = SafeHtmlCheck()
    p.feed(text)
    p.close()
    return p


def wait_preview(app, pred, what):
    app.wait(lambda: pred(app.main.js(PREVIEW)), what)
    return app.main.js(PREVIEW)


def pick_format(app, w, label):
    w.click("[role=dialog] .take-formats button", text=label)


def set_check(app, w, label, want):
    cur = w.js(f"""(() => {{
        const l = [...document.querySelectorAll('[role=dialog] label')].find(x => x.innerText.includes({label!r}));
        const cb = l?.querySelector('input[type=checkbox]');
        return cb ? cb.checked : null;
    }})()""")
    assert cur is not None, f"checkbox {label!r} not found"
    if cur != want:
        w.click("[role=dialog] label", text=label)


def choose_save(app, chosen):
    w = app.main
    w.click("[role=dialog] button", text="Save")
    app.wait(lambda: any(win.title == "Save" and app.screen.active() == win.xid for win in app.windows()), "save chooser")
    app.press("ctrl+a")
    app.type(str(chosen))
    app.press("Return")


def test_page_all_formats_options_copy_save_and_safety(apps):
    config = '{:macros {"hi" "Hello **$1**!"}}'
    garden = (
        "topic:: botany\n"
        "filters:: {\"Ada\" true}\n\n"
        f"- Main **plan** with [[Work/Plans/Spring]] and #herb\n"
        f"  id:: {SECRET_ID}\n"
        f"  collapsed:: true\n"
        f"  status:: active\n"
        f"  :LOGBOOK:\n  CLOCK: [2026-12-10 Thu 09:00:00]--[2026-12-10 Thu 09:30:00] =>  00:30:00\n  :END:\n"
        f"\t- Child sees (({REF_ID})) and [named]((({REF_ID})))\n"
        f"\t\t- Deep formula $a < b$ and {{{{hi Ada}}}}\n"
        f"\t- Comment note\n"
        f"\t  tine.quote:: plan\n"
        f"\t  tine.author:: Bob\n"
        f"\t  tine.date:: 2026-11-07T13:37Z\n"
        f"- {{{{embed (({EMB_ID}))}}}}\n"
        f"- Code block:\n"
        f"  ```py\n"
        f"  if a < b and [[keep]]:\n"
        f"      print('x')\n"
        f"  ```\n"
        f"- Picture ![leaf](../assets/leaf.png) and <script>window.__take_xss=1</script><img src=x onerror=\"window.__take_xss=2\"> and [bad](javascript:alert(1))\n"
    )
    files = {
        "logseq/config.edn": config,
        JOURNAL: "- Go to [[Garden]]\n",
        "pages/Garden.md": garden,
        "pages/Source.md": f"- Referenced words\n  id:: {REF_ID}\n- Embedded parent\n  id:: {EMB_ID}\n\t- Embedded child\n",
        "pages/Work___Plans___Spring.md": "- spring note\n",
        "assets/leaf.png": "",
    }
    home = apps.home()
    app = boot(apps, apps.graph(files), home=home)
    w = app.main
    # Turn on short page names to confirm export still keeps full names (Q-short-names)
    set_to(app, "Links show only the end of a long name")
    w.click(".mark.PageLink", text="Garden")
    app.wait(lambda: "Main plan with Spring and #herb" in own_rows(w), "Garden open with short names")
    command(w, "Export page")
    md = wait_preview(app, lambda t: "Main **plan**" in t, "Markdown preview")

    # No XSS ran in the look before
    assert w.js("window.__take_xss ?? null") is None

    # Every word present, full name kept, refs/embeds/macros expanded, code & formula intact, no IDs/hidden/paths
    dialog = w.js(DIALOG_TEXT)
    assert "One row was collapsed" in dialog and "Pictures stay behind" in dialog
    # The keys begin where Enter copies
    assert w.js("document.activeElement?.innerText") == "Copy"
    w.press("Return")
    expect(app, app.clipboard, md, "Enter copies")
    app.wait(lambda: "Copied to the clipboard" in w.js(DIALOG_TEXT), "said so")

    for must in ("topic:: botany", "Main **plan**", "[[Work/Plans/Spring]]", "#herb", "status:: active",
                 "Referenced words", "named", "$a < b$", "Hello **Ada**!", "Embedded parent", "Embedded child",
                 "if a < b and [[keep]]:", "leaf"):
        assert must in md, f"missing {must!r} in Markdown:\n{md}"
    for forbid in (SECRET_ID, REF_ID, EMB_ID, "collapsed::", "filters::", "LOGBOOK", "CLOCK:",
                   "Comment note", "tine.quote", "tine.author", str(app.graph), str(home.folder)):
        assert forbid not in md, f"leaked {forbid!r} in Markdown:\n{md}"

    if folder := os.environ.get("PICTURES"):
        w.settle()
        pathlib.Path(folder).mkdir(parents=True, exist_ok=True)
        app.picture(pathlib.Path(folder, "take-dialog.png"))

    # Toggle comments on: comment appears marked with author and date
    set_check(app, w, "comments", True)
    md_c = wait_preview(app, lambda t: "Comment note" in t, "comments included")
    assert "Bob" in md_c and "2026-11-07" in md_c
    set_check(app, w, "comments", False)
    wait_preview(app, lambda t: "Comment note" not in t, "comments excluded again")

    # Drop brackets, emphasis, tags, property lines
    set_check(app, w, "brackets", True)
    set_check(app, w, "emphasis", True)
    set_check(app, w, "tags", True)
    set_check(app, w, "property", True)
    stripped = wait_preview(app, lambda t: "[[Work/Plans/Spring]]" not in t and "status::" not in t, "stripped options")
    assert "Work/Plans/Spring" in stripped and "Main plan" in stripped and "#herb" not in stripped and "topic::" not in stripped
    assert "if a < b and [[keep]]:" in stripped, "code stayed untouched"
    assert "$a < b$" in stripped, "formula stayed pasteable"
    for label in ("brackets", "emphasis", "tags", "property"):
        set_check(app, w, label, False)
    wait_preview(app, lambda t: "[[Work/Plans/Spring]]" in t, "restored options")

    # Depth limit: 1 = top-level only, 0 = empty, blank = all
    depth = "[role=dialog] input[inputmode=numeric]"
    w.click(depth)
    w.type("1")
    d1 = wait_preview(app, lambda t: "Child sees" not in t and "Main **plan**" in t, "depth 1")
    assert "Embedded child" not in d1
    w.click(depth)
    w.press("ctrl+a")
    w.type("0")
    app.wait(lambda: not w.js(PREVIEW) and w.js("document.querySelector('[role=dialog] button.yes')?.getAttribute('aria-disabled') === 'true'"), "depth 0 is empty")
    w.click(depth)
    w.press("ctrl+a", "BackSpace")
    wait_preview(app, lambda t: "Deep formula" in t, "depth unlimited again")

    # Text format
    pick_format(app, w, "Text")
    txt = wait_preview(app, lambda t: "Main plan with Work/Plans/Spring" in t and "**plan**" not in t, "Text preview")
    assert "Referenced words" in txt and "$a < b$" in txt and SECRET_ID not in txt

    # Org format
    pick_format(app, w, "Org")
    org = wait_preview(app, lambda t: "* Main *plan*" in t, "Org preview")
    assert "** Child sees" in org and "#+BEGIN_SRC py" in org

    # OPML format: parsed by external XML parser
    pick_format(app, w, "OPML")
    opml = wait_preview(app, lambda t: "<opml" in t, "OPML preview")
    root = ET.fromstring(opml)
    assert root.tag == "opml"
    outlines = root.findall(".//outline")
    assert len(outlines) >= 4
    joined_opml = "\n".join(el.attrib.get("text", "") for el in outlines)
    assert "Main plan" in joined_opml and "Referenced words" in joined_opml and "Embedded child" in joined_opml
    assert SECRET_ID not in opml

    # HTML format: parsed by external HTML parser, safe, no XSS
    pick_format(app, w, "HTML")
    html = wait_preview(app, lambda t: "<!DOCTYPE html>" in t, "HTML preview")
    assert w.js("window.__take_xss ?? null") is None, "HTML from note never runs in preview"
    parsed = parse_html(html)
    assert not parsed.bad, f"unsafe HTML: {parsed.bad}\n{html}"
    assert "<strong>plan</strong>" in html
    assert "&lt;script&gt;" in html
    assert SECRET_ID not in html and str(app.graph) not in html

    # Copy to clipboard & Save to file outside graph
    w.click("[role=dialog] button.yes")
    expect(app, app.clipboard, txt, "HTML has the clean text beside it")
    as_html = app.clipboard("text/html")
    assert "<strong>plan</strong>" in as_html and "Referenced words" in as_html
    out_file = home.folder / "exported-garden.html"
    choose_save(app, out_file)
    app.wait(out_file.exists, "saved export file")
    assert out_file.read_text() == html
    w.press("Escape")
    assert app.read("pages/Garden.md") == garden, "export never modifies the note"


def test_blocks_query_references_and_edge_cases(apps):
    files = {
        JOURNAL: (
            "- Alpha\n\t- Beta\n- Gamma\n"
            "- {{query (task TODO)}}\n"
            "  tine.view:: table\n"
            "  tine.columns:: title; cost\n"
            "- {{query (nonsense x)}}\n"
        ),
        "pages/Tasks.md": "- TODO Buy seeds\n  cost:: 12\n- Link to [[RefTarget]] here\n",
        "pages/RefTarget.md": "- Own line\n",
        "pages/EmptyPage.md": "",
        "pages/Loop.md": f"- Loop start\n  id:: {CYC_ID}\n\t- {{{{embed (({CYC_ID}))}}}}\n",
    }
    app = start(apps, files)
    w = app.main

    # Block export from bullet menu: includes children, excludes sibling Gamma
    in_text(w, "Alpha")
    w.press("Escape")
    command(w, "Export selection")
    blk = wait_preview(app, lambda t: "Alpha" in t and "Beta" in t, "block preview")
    assert "Gamma" not in blk
    w.press("Escape")

    # Query table export preserves chosen columns
    app.wait(lambda: "Buy seeds" in w.js("document.body.innerText"), "query table ready")
    w.click(".query .query-name", button=3)
    w.click("[role=menu]", text="Export")
    q_md = wait_preview(app, lambda t: "Buy seeds" in t and "12" in t, "query table preview")
    assert "| title | cost |" in q_md
    w.press("Escape")

    # Unrunnable query reports why, never empty
    app.wait(lambda: w.js("document.querySelector('.query .problem') !== null"), "unrunnable query problem shown")
    w.click(".query:has(.problem) .query-name", button=3)
    w.click("[role=menu]", text="Export")
    bad_q = wait_preview(app, lambda t: "Query could not run" in t, "unrunnable query preview")
    assert "nonsense" in bad_q
    w.press("Escape")

    # Navigate to RefTarget to check Linked References export
    w.press("Escape")
    w.press("ctrl+k")
    w.type("RefTarget")
    w.press("Return")
    app.wait(lambda: "Link to" in w.js("document.body.innerText"), "linked reference shown")
    w.click(".references .take")
    ref_md = wait_preview(app, lambda t: "Link to" in t, "references export preview")
    assert "Tasks" in ref_md
    w.press("Escape")

    # Empty page shows empty message and disables Copy
    w.press("ctrl+k")
    w.type("EmptyPage")
    w.press("Return")
    command(w, "Export page")
    app.wait(lambda: w.js("document.querySelector('[role=dialog] button.yes')?.getAttribute('aria-disabled') === 'true'") is True, "empty page disables copy")
    w.press("Escape")

    # Cyclic embed stops cleanly and says so
    w.press("ctrl+k")
    w.type("Loop")
    w.press("Return")
    command(w, "Export page")
    cyc = wait_preview(app, lambda t: "Loop start" in t, "cycle preview")
    assert CYC_ID not in cyc
    w.press("Escape")


def test_a_file_gets_what_was_chosen_last(apps):
    """saved and copied in the same moment as another choice, before any answer can be there: never what was chosen before"""
    app = start(apps, {JOURNAL: "- first\n- Main **plan**\n"})
    w = app.main
    command(w, "Export this page")
    wait_preview(app, lambda t: "Main **plan**" in t, "Markdown preview")
    of = lambda selector, text: f"[...document.querySelectorAll('[role=dialog] {selector}')].find(e => e.innerText.trim() === '{text}').click();"
    chooser = lambda: any(win.title == "Save" and app.screen.active() == win.xid for win in app.windows())

    def asks():
        if not chooser():
            w.js(of("button", "Save"))
            time.sleep(0.3)
        return chooser()

    w.js(of(".take-formats button", "HTML") + of("button", "Save"))
    app.wait(asks, "save chooser")
    out = app.home.folder / "garden-export"
    app.press("ctrl+a")
    app.type(str(out))
    app.press("Return")
    app.wait(out.exists, "saved export file")
    assert "<strong>plan</strong>" in out.read_text()
    w.js(of(".take-formats button", "Markdown") + of("button", "Copy"))
    time.sleep(0.5)
    assert "<strong>" not in (app.clipboard() or "")
    app.wait(lambda: w.js("document.querySelector('[role=dialog] button.yes').getAttribute('aria-disabled')") == "false", "it can be copied")
    w.js(of("button", "Copy"))
    app.wait(lambda: (app.clipboard() or "").startswith("- first\n- Main **plan**"), "copied")
