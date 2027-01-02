"""Print and PDF (chapter 15, row 88): whole page, light on white, choices, 2,000 blocks, 2 MB block, unsaved refusal."""
import os, pathlib, re, shutil, struct, subprocess, tempfile, unicodedata, zlib

import pytest

try:
    import fitz
except ImportError:
    fitz = None

from tinekit import *
from test_habits import set_to
from test_rename import command

pytestmark = pytest.mark.needs("window")

REF_ID = "6a3f0c1e-8801-4c2b-9d5a-7e10b2c48801"
EMB_ID = "6a3f0c1e-8802-4c2b-9d5a-7e10b2c48802"
SECRET_ID = "6a3f0c1e-8803-4c2b-9d5a-7e10b2c48803"
HUGE_ID = "6a3f0c1e-8804-4c2b-9d5a-7e10b2c48804"


def png(width, height, colour=(220, 40, 180)):
    def part(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    lines = (b"\0" + bytes(colour) * width) * height
    head = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + part(b"IHDR", head) + part(b"IDAT", zlib.compress(lines)) + part(b"IEND", b"")


def choose_pdf_path(app, chosen, words="Save as PDF"):
    w = app.main
    w.click("[role=dialog] button", text=words)
    app.wait(lambda: any("PDF" in win.title or win.title == "Save" for win in app.windows() if app.screen.active() == win.xid), "pdf save chooser")
    app.press("ctrl+a")
    app.type(str(chosen))
    app.press("Return")


def _has_ja_font():
    if not shutil.which("fc-list"):
        return False
    out = subprocess.run(["fc-list", ":lang=ja"], capture_output=True, text=True).stdout
    return bool(out.strip())


def _read_pdf_stdlib(path):
    """Minimal fallback for bare containers lacking fitz/pdftotext/pypdf: extracts ToUnicode + literal Tj text."""
    raw = pathlib.Path(path).read_bytes()
    streams = []
    for m in re.finditer(rb"stream\r?\n(.*?)\r?\nendstream", raw, re.S):
        data = m.group(1)
        try:
            data = zlib.decompress(data)
        except zlib.error:
            pass
        streams.append(data)
    cmap = {}
    for s in streams:
        if b"beginbfchar" in s or b"beginbfrange" in s:
            for a, b in re.findall(rb"<([0-9A-Fa-f]+)>\s*<([0-9A-Fa-f]+)>", s):
                try:
                    cmap[bytes.fromhex(a.decode())] = bytes.fromhex(b.decode()).decode("utf-16-be")
                except Exception:
                    pass
    pages = []
    for s in streams:
        if b"BT" not in s or b"Tj" not in s and b"TJ" not in s:
            continue
        chunks = []
        for tok in re.finditer(rb"\(([^()\\]*(?:\\.[^()\\]*)*)\)\s*Tj|<([0-9A-Fa-f]+)>\s*Tj|\[(.*?)\]\s*TJ", s, re.S):
            if tok.group(1) is not None:
                chunks.append(tok.group(1).decode("latin1"))
            elif tok.group(2) is not None:
                hx = bytes.fromhex(tok.group(2).decode())
                for step in (2, 1):
                    if len(hx) % step == 0 and all(hx[i:i + step] in cmap for i in range(0, len(hx), step)):
                        chunks.append("".join(cmap[hx[i:i + step]] for i in range(0, len(hx), step)))
                        break
            elif tok.group(3) is not None:
                for p in re.finditer(rb"\(([^()\\]*(?:\\.[^()\\]*)*)\)|<([0-9A-Fa-f]+)>", tok.group(3)):
                    if p.group(1) is not None:
                        chunks.append(p.group(1).decode("latin1"))
                    elif p.group(2) is not None:
                        hx = bytes.fromhex(p.group(2).decode())
                        for step in (2, 1):
                            if len(hx) % step == 0 and all(hx[i:i + step] in cmap for i in range(0, len(hx), step)):
                                chunks.append("".join(cmap[hx[i:i + step]] for i in range(0, len(hx), step)))
                                break
        if chunks:
            pages.append("".join(chunks))
    return pages or [""]


def read_pdf(path):
    if fitz is not None:
        doc = fitz.open(path)
        pages = [page.get_text("text") for page in doc]
        doc.close()
        return pages
    if shutil.which("pdftotext"):
        raw = subprocess.check_output(["pdftotext", str(path), "-"], text=True)
        return [p for p in raw.split("\f") if p.strip() or len(raw.split("\f")) == 1]
    try:
        from pypdf import PdfReader
        return [page.extract_text() or "" for page in PdfReader(path).pages]
    except ImportError:
        return _read_pdf_stdlib(path)


def _can_render_pixels():
    return fitz is not None or bool(shutil.which("pdftoppm"))


def _render_rgb(path, dpi, first_only=False):
    if fitz is not None:
        doc = fitz.open(path)
        try:
            pages = [doc[0]] if first_only else list(doc)
            return [(p.get_pixmap(dpi=dpi, alpha=False).width, p.get_pixmap(dpi=dpi, alpha=False).height, p.get_pixmap(dpi=dpi, alpha=False).samples) for p in pages]
        finally:
            doc.close()
    from PIL import Image
    with tempfile.TemporaryDirectory() as td:
        cmd = ["pdftoppm", "-png", "-r", str(dpi)]
        if first_only:
            cmd += ["-f", "1", "-l", "1"]
        cmd += [str(path), os.path.join(td, "p")]
        subprocess.check_call(cmd)
        out = []
        for png_file in sorted(pathlib.Path(td).glob("p*.png")):
            im = Image.open(png_file).convert("RGB")
            out.append((im.width, im.height, im.tobytes()))
        return out


def render_pdf_pages(path, folder, prefix, limit=4):
    pathlib.Path(folder).mkdir(parents=True, exist_ok=True)
    written = []
    if fitz is not None:
        doc = fitz.open(path)
        for i in range(min(len(doc), limit)):
            pix = doc[i].get_pixmap(dpi=144)
            out = pathlib.Path(folder, f"{prefix}-p{i + 1}.png")
            pix.save(out)
            written.append(out)
        doc.close()
        return written
    if shutil.which("pdftoppm"):
        subprocess.check_call(["pdftoppm", "-png", "-r", "144", "-f", "1", "-l", str(limit), str(path), str(pathlib.Path(folder, prefix))])
        return sorted(pathlib.Path(folder).glob(f"{prefix}*.png"))
    return written


def has_colour(path, target, tolerance=25, min_pixels=400):
    tr, tg, tb = target
    for _, _, samples in _render_rgb(path, dpi=96):
        hits = 0
        for i in range(0, len(samples), 3):
            if abs(samples[i] - tr) <= tolerance and abs(samples[i + 1] - tg) <= tolerance and abs(samples[i + 2] - tb) <= tolerance:
                hits += 1
                if hits >= min_pixels:
                    return True
    return False


def page_is_white_paper(path):
    width, height, samples = _render_rgb(path, dpi=72, first_only=True)[0]
    total = width * height
    white = sum(1 for i in range(0, len(samples), 3) if samples[i] > 240 and samples[i + 1] > 240 and samples[i + 2] > 240)
    return white / max(total, 1) > 0.65


def test_print_rich_page_dark_mode_options_and_scripts(apps):
    config = '{:macros {"hi" "Hello **$1**!"}}'
    garden = (
        "topic:: botany\n"
        "tine.icon:: 🌱\n"
        "filters:: {\"Ada\" true}\n\n"
        f"- # Main **plan** with [[Work/Plans/Spring]] -> #herb\n"
        f"  id:: {SECRET_ID}\n"
        f"  collapsed:: true\n"
        f"  status:: active\n"
        f"  :LOGBOOK:\n  CLOCK: [2026-12-10 Thu 09:00:00]--[2026-12-10 Thu 09:30:00] =>  00:30:00\n  :END:\n"
        f"\t- Hidden under fold with (({REF_ID}))\n"
        f"\t\t- Formula $a^2 + b^2 = c^2$ and {{{{hi Ada}}}}\n"
        f"\t- Comment note\n"
        f"\t  tine.quote:: plan\n"
        f"\t  tine.author:: Bob\n"
        f"\t  tine.date:: 2026-11-07T13:37Z\n"
        f"\t\t- Reply text\n"
        f"\t\t  tine.author:: Eve\n"
        f"\t\t  tine.date:: 2026-11-08T10:00Z\n"
        f"- The capital is {{{{cloze PRAGUE}}}}\n"
        f"- $$\n  \\sum_{{i=1}}^{{n}} i = \\frac{{n(n+1)}}{{2}}\n  $$\n"
        f"- {{{{embed (({EMB_ID}))}}}}\n"
        f"- Czech: Příliš žluťoučký kůň úpěl ďábelské ódy\n"
        f"- Japanese: 日本語のノート作成\n"
        f"- \u200Fمرحبا بالعالم שלום עולם\n"
        f"- Code block:\n"
        f"  ```py\n"
        f"  if a < b and [[keep]]:\n"
        f"      print('ok')\n"
        f"  ```\n"
        f"- Calculator:\n"
        f"  ```calc\n"
        f"  0.1 + 0.2\n"
        f"  ```\n"
        f"- | Fruit | Count |\n  | --- | ---: |\n  | Apple | 12 |\n  | Pear | 7 |\n"
        f"- Picture ![leaf](../assets/leaf.png) and <script>window.__print_xss=1</script> and @@html: <b>UNSEEN_EXPORT</b>@@\n"
        f"- {{{{query (task TODO)}}}}\n"
        f"  tine.view:: table\n"
        f"  tine.columns:: title; cost\n"
        f"- {{{{query (nonsense x)}}}}\n"
    )
    files = {
        "logseq/config.edn": config,
        JOURNAL: "- Go to [[Garden]] and [[OrgNote]]\n",
        "pages/Garden.md": garden,
        "pages/Source.md": f"- Referenced words\n  id:: {REF_ID}\n- Embedded parent\n  id:: {EMB_ID}\n\t- Embedded child\n",
        "pages/Tasks.md": "- TODO Buy seeds\n  cost:: 42\n",
        "pages/Work___Plans___Spring.md": "- spring note\n",
        "pages/OrgNote.org": "#+title: OrgNote\n#+topic: tree\n\n* Top *bold* and /ital/\n:PROPERTIES:\n:id: 6a3f0c1e-8809-4c2b-9d5a-7e10b2c48809\n:kind: oak\n:END:\n** Sub item\n",
    }
    graph = pathlib.Path(apps.graph(files))
    (graph / "assets").mkdir(parents=True, exist_ok=True)
    (graph / "assets/leaf.png").write_bytes(png(160, 120, (220, 40, 180)))
    home = apps.home()
    app = boot(apps, graph, home=home)
    w = app.main

    # Switch to Dark mode and Short names to verify print is ALWAYS light on white paper and mirrors short names
    set_to(app, "Light or dark", "Dark")
    set_to(app, "Links show only the end of a long name")
    w.click(".mark.PageLink", text="Garden")
    app.wait(lambda: "Spring" in " ".join(own_rows(w)), "Garden open with short names")

    # Open Print dialog via Ctrl+P and save default PDF (as on the screen: folded, covered, comments off)
    w.press("ctrl+p")
    app.wait(lambda: w.js("document.querySelector('[role=dialog]')?.innerText?.includes('Save as PDF')"), "print dialog open")
    pdf1 = home.folder / "garden-default.pdf"
    choose_pdf_path(app, pdf1)
    app.wait(lambda: pdf1.exists() and pdf1.stat().st_size > 1000, "default pdf created", limit=30)
    app.wait(lambda: w.js("document.querySelector('[role=dialog]') === null"), "print dialog closed after done")

    assert w.js("window.__print_xss ?? null") is None, "script from note never ran"
    assert app.read("pages/Garden.md") == garden, "printing never modifies graph files"

    if folder := os.environ.get("PICTURES"):
        render_pdf_pages(pdf1, folder, "garden-default")

    pages1 = read_pdf(pdf1)
    text1 = unicodedata.normalize("NFKC", "\n".join(pages1))
    must_list = [
        "Garden", "botany", "Main plan", "Spring", "#herb", "active", "The capital is", "Embedded parent", "Embedded child",
        "Příliš žluťoučký kůň", "Japanese:", "مرحبا", "שלום",
        "if a < b and [[keep]]:", "0.3", "Fruit", "Apple", "12", "Pear",
        "Buy seeds", "42", "nonsense",
    ]
    if _has_ja_font():
        must_list.append("日本語")
    for must in must_list:
        assert must in text1, f"missing {must!r} in PDF:\n{text1}"
    assert "Work/Plans/Spring" not in text1, "short names on screen must stay short in print"
    for forbid in (SECRET_ID, REF_ID, EMB_ID, "collapsed::", "filters::", "LOGBOOK", "CLOCK:",
                   "Comment note", "Hidden under fold", "PRAGUE", "tine.quote", "tine.author", "UNSEEN_EXPORT", str(graph)):
        assert forbid not in text1, f"leaked {forbid!r} in PDF:\n{text1}"

    if _can_render_pixels():
        assert page_is_white_paper(pdf1), "PDF must be white paper in light colours even from Dark theme"
        assert has_colour(pdf1, (220, 40, 180), min_pixels=1500), "leaf.png picture must render at real size (not squished)"

    # Second PDF: folded blocks opened, comments along, Large text, Wide margins
    command(w, "Print / export to PDF")
    app.wait(lambda: w.js("document.querySelector('[role=dialog]')?.innerText?.includes('Save as PDF')"), "print dialog open again")
    w.click("[role=dialog] label", text="Open collapsed blocks")
    w.click("[role=dialog] label", text="comments")
    w.click("[role=dialog] button", text="Large")
    w.click("[role=dialog] button", text="Wide")
    pdf2 = home.folder / "garden-folded-comments.pdf"
    choose_pdf_path(app, pdf2)
    app.wait(lambda: pdf2.exists() and pdf2.stat().st_size > 1000, "second pdf created", limit=30)
    app.wait(lambda: w.js("document.querySelector('[role=dialog]') === null"), "second print dialog closed")

    pages2 = read_pdf(pdf2)
    text2 = "\n".join(pages2)
    for must in ("Hidden under fold", "Referenced words", "Hello Ada!"):
        assert must in text2, must
    assert "Comment note" in text2 and "Bob" in text2 and "Reply text" in text2 and "Eve" in text2

    if folder := os.environ.get("PICTURES"):
        render_pdf_pages(pdf2, folder, "garden-folded")

    # Org page prints cleanly without :id:
    w.press("ctrl+k")
    w.type("OrgNote")
    w.press("Return")
    app.wait(lambda: "Top bold" in " ".join(own_rows(w)), "OrgNote open")
    w.press("ctrl+p")
    pdf_org = home.folder / "orgnote.pdf"
    choose_pdf_path(app, pdf_org)
    app.wait(lambda: pdf_org.exists() and pdf_org.stat().st_size > 1000, "org pdf created", limit=30)
    org_text = "\n".join(read_pdf(pdf_org))
    assert "Top bold and ital" in org_text and "Sub item" in org_text and "oak" in org_text
    assert "6a3f0c1e-8809" not in org_text


def test_a_query_says_on_paper_how_many_it_found(apps):
    files = {
        JOURNAL: "- [[Ask]]\n",
        "pages/Ask.md": "- {{query (task TODO) {:title \"Open\"}}}\n- {{query (task DONE) {:title \"Past\"}}}\n  collapsed:: true\n- {{query (task NOW) {:title \"Chores\"}}}\n  tine.view:: table\n",
        "pages/Work.md": "- TODO milk\n- TODO bread\n- TODO salt\n- NOW rest\n" + "- DONE old thing\n" * 1234,
    }
    home = apps.home()
    app = boot(apps, apps.graph(files), home=home)
    w = app.main
    w.click(".mark.PageLink", text="Ask")
    shown = "[...document.querySelectorAll('header.query .count')].map((one) => one.textContent)"
    app.wait(lambda: w.js(shown) == ["3 results", "1,234 results", "1 result"], "the window says how many")
    w.press("ctrl+p")
    pdf = home.folder / "ask.pdf"
    choose_pdf_path(app, pdf)
    app.wait(lambda: pdf.exists() and pdf.stat().st_size > 1000, "pdf written", limit=30)
    if folder := os.environ.get("PICTURES"):
        app.picture(pathlib.Path(folder, "ask-window.png"))
        render_pdf_pages(pdf, folder, "ask")
    said = "".join("".join(read_pdf(pdf)).split())
    for must in ("Open3results", "Past1,234results", "Chores1result"):
        assert must in said, f"missing {must!r} in PDF:\n{said}"
    assert "oldthing" not in said, "a folded query keeps its results to itself"


def test_print_2000_blocks_and_typing_meanwhile(apps):
    lines = [f"- Row {i:04d} content item" for i in range(1, 2001)]
    files = {JOURNAL: "- [[BigPage]]\n", "pages/BigPage.md": "\n".join(lines) + "\n"}
    home = apps.home()
    app = boot(apps, apps.graph(files), home=home)
    w = app.main
    w.click(".mark.PageLink", text="BigPage")
    app.wait(lambda: any("Row 0001" in r for r in own_rows(w)), "BigPage open")

    w.press("ctrl+p")
    pdf = home.folder / "big-2000.pdf"
    choose_pdf_path(app, pdf)
    # Type into the page right away while the background print runs: main window must stay responsive and keep typed text
    app.wait(lambda: w.js("document.querySelector('[role=dialog]') === null") or pdf.exists(), "dialog closed or done", limit=30)
    in_text(w, "Row 0001")
    w.press("End")
    w.type(" TYPED_LATER")
    app.wait(lambda: "TYPED_LATER" in app.read("pages/BigPage.md"), "typing saved cleanly")
    app.wait(lambda: pdf.exists() and pdf.stat().st_size > 5000, "2000-block pdf written", limit=60)

    pages = read_pdf(pdf)
    all_text = "\n".join(pages)
    assert len(pages) >= 10, f"expected multi-page PDF for 2000 blocks, got {len(pages)}"
    assert "Row 0001 content item" in all_text
    assert "Row 1000 content item" in all_text
    assert "Row 2000 content item" in all_text


def test_a_table_wider_than_the_paper_is_whole(apps):
    row = lambda say: "| " + " | ".join(say(i) for i in range(24)) + " |"
    files = {JOURNAL: "- [[Wide]]\n", "pages/Wide.md": f"- {row(lambda i: f'Column {i}')}\n  |{'---|' * 24}\n  {row(lambda i: f'cell{i}end')}\n" + "".join("\t" * i + f"- level{i}end\n" for i in range(45))}
    home = apps.home()
    app = boot(apps, apps.graph(files), home=home)
    app.main.click(".mark.PageLink", text="Wide")
    app.wait(lambda: app.main.js("document.body.innerText.includes('cell0end')"), "Wide open")
    app.main.press("ctrl+p")
    pdf = home.folder / "wide.pdf"
    choose_pdf_path(app, pdf)
    app.wait(lambda: pdf.exists() and pdf.stat().st_size > 1000, "wide pdf", limit=30)
    said = "".join("".join(read_pdf(pdf)).split())
    assert [i for i in range(24) if f"cell{i}end" not in said] == []
    assert [i for i in range(45) if f"level{i}end" not in said] == [], "a deep outline is not cut off either"


def test_the_words_of_a_table_that_was_made_smaller_stay_whole(apps):
    row = lambda say: "| " + " | ".join(say(i) for i in range(10)) + " |"
    home = apps.home()
    app = boot(apps, apps.graph({JOURNAL: f"- {row(lambda i: f'Scheduling{i}')}\n  |{'---|' * 10}\n  {row(lambda i: f'some words{i}')}\n"}), home=home)
    app.wait(lambda: app.main.js("document.body.innerText.includes('Scheduling9')"), "the table")
    app.main.press("ctrl+p")
    pdf = home.folder / "smaller.pdf"
    choose_pdf_path(app, pdf)
    app.wait(lambda: pdf.exists() and pdf.stat().st_size > 1000, "the pdf", limit=30)
    said = "\n".join(read_pdf(pdf))
    assert [i for i in range(10) if f"Scheduling{i}" not in said] == [], said


def test_print_2mb_block_s173(apps):
    # S173: single block of ~2 MB must print whole without truncation and without leaking hidden id::
    chunk = "alpha beta gamma delta epsilon zeta eta theta iota kappa.\n"
    middle = chunk * (2_050_000 // len(chunk))
    half = len(middle) // 2
    body = f"START_2MB_MARK {middle[:half]} MID_2MB_MARK {middle[half:]} END_2MB_MARK"
    huge = f"- {body.replace(chr(10), chr(10) + '  ')}\n  id:: {HUGE_ID}\n"
    files = {JOURNAL: "- [[HugeBlock]]\n", "pages/HugeBlock.md": huge}
    home = apps.home()
    app = boot(apps, apps.graph(files), home=home)
    w = app.main
    w.click(".mark.PageLink", text="HugeBlock")
    app.wait(lambda: any("START_2MB_MARK" in r for r in own_rows(w)), "HugeBlock open", limit=30)

    w.press("ctrl+p")
    pdf = home.folder / "huge-2mb.pdf"
    choose_pdf_path(app, pdf)
    app.wait(lambda: pdf.exists() and pdf.stat().st_size > 10_000, "2MB pdf written", limit=90)

    pages = read_pdf(pdf)
    all_text = "\n".join(pages)
    assert "START_2MB_MARK" in all_text and "MID_2MB_MARK" in all_text and "END_2MB_MARK" in all_text
    assert HUGE_ID not in all_text


def test_print_unsaved_refused_empty_and_printer_dialog(apps):
    files = {
        JOURNAL: "- [[Locked]] and [[EmptyPage]]\n",
        "pages/Locked.md": "- original line\n",
        "pages/EmptyPage.md": "",
    }
    graph = pathlib.Path(apps.graph(files))
    home = apps.home()
    app = boot(apps, graph, home=home)
    w = app.main

    # Empty page refuses cleanly
    w.click(".mark.PageLink", text="EmptyPage")
    app.wait(lambda: w.js("document.querySelector('.title')?.dataset?.title") == "EmptyPage", "EmptyPage open")
    w.press("ctrl+p")
    w.click("[role=dialog] button", text="Save as PDF")
    app.wait(lambda: "empty" in (w.text("[role=dialog] .problem") or "").lower(), "empty page message shown")
    assert w.js("document.querySelector('[role=dialog] .yes').disabled") is False, "can try again after refusal"
    w.press("Escape")

    # Unsaved change that cannot be saved refuses to print and creates no partial PDF (chapter 15 Promise)
    w.press("ctrl+k")
    w.type("Locked")
    w.press("Return")
    app.wait(lambda: any("original line" in r for r in own_rows(w)), "Locked open")
    pages_dir = graph / "pages"
    os.chmod(pages_dir, 0o555)
    try:
        in_text(w, "original line")
        w.press("End")
        w.type(" unsaved edit")
        time.sleep(4)  # the first try to save it has failed by then; the window tells of it only after a minute
        w.press("ctrl+p")
        w.click("[role=dialog] button", text="Save as PDF")
        app.wait(lambda: "unsaved" in (w.text("[role=dialog] .problem") or "").lower(), "unsaved refusal shown", limit=15)
        assert not list(home.folder.glob("*.pdf")), "no partial PDF created when page could not be saved"
        w.press("Escape")
    finally:
        os.chmod(pages_dir, 0o755)

    # Clicking Print opens the native GTK Print dialog and Escape cancels cleanly
    app.wait(lambda: "unsaved edit" in app.read("pages/Locked.md"), "Locked saved after chmod")
    w.press("ctrl+p")
    w.click("[role=dialog] button", text="Print")
    app.wait(lambda: any("Print" in win.title and win.xid != app.main.xid for win in app.windows()), "native print dialog opened", limit=20)
    app.press("Escape")
    app.wait(lambda: not any("Print" in win.title and win.xid != app.main.xid for win in app.windows()), "native print dialog closed", limit=10)
