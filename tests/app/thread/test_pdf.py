"""Reading a PDF (chapter 11, row 70): layout, search, outline, tone, place, outside, hostile files, and memory."""
import hashlib, json, os, pathlib, shutil, signal, struct, subprocess, time, zlib

import pytest
import x11

from inspector import Gone
from tinekit import *

pytestmark = pytest.mark.needs("window")


# --- Minimal pure-Python PDF generator for tests (no external libraries) ---

def _pdf_escape(text):
    return text.replace("\\", "\\\\").replace("(", "\\(").replace(")", "\\)")


def _build_pdf(objects, catalog_id=1, encrypt_id=None, file_id=None):
    out = bytearray(b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n")
    offsets = {}
    for oid in sorted(objects):
        offsets[oid] = len(out)
        out += f"{oid} 0 obj\n".encode()
        body = objects[oid]
        out += body if isinstance(body, (bytes, bytearray)) else body.encode()
        out += b"\nendobj\n"
    xref = len(out)
    max_id = max(objects) if objects else 0
    out += f"xref\n0 {max_id + 1}\n0000000000 65535 f \n".encode()
    for oid in range(1, max_id + 1):
        out += f"{offsets.get(oid, 0):010d} 00000 n \n".encode()
    trailer = f"<< /Size {max_id + 1} /Root {catalog_id} 0 R"
    if encrypt_id is not None:
        trailer += f" /Encrypt {encrypt_id} 0 R"
    if file_id is not None:
        trailer += f" /ID [<{file_id.hex()}><{file_id.hex()}>]"
    trailer += " >>"
    out += f"trailer\n{trailer}\nstartxref\n{xref}\n%%EOF\n".encode()
    return bytes(out)


def make_pdf(pages, *, outline=None, page_size=(612, 792), links=None, open_js=False):
    """Creates a small valid PDF with Helvetica text, optional outline, and optional link annotations."""
    w, h = page_size
    objs = {}
    font_id = 3
    objs[font_id] = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>"
    next_id = 4
    page_ids = []
    links = links or {}

    for idx, text in enumerate(pages):
        pid = next_id
        cid = next_id + 1
        next_id += 2
        page_ids.append(pid)
        if text:
            lines = text if isinstance(text, (list, tuple)) else [text]
            ops = [f"BT /F1 18 Tf 72 {h - 80} Td 24 TL"]
            for line in lines:
                ops.append(f"({_pdf_escape(line)}) Tj T*")
            ops.append("ET")
            stream = "\n".join(ops).encode()
        else:
            stream = b""
        objs[cid] = f"<< /Length {len(stream)} >>\nstream\n".encode() + stream + b"\nendstream"
        annots = []
        for link in links.get(idx + 1, []):
            aid = next_id
            next_id += 1
            rect = link.get("rect", (72, h - 140, 300, h - 100))
            rstr = f"[{rect[0]} {rect[1]} {rect[2]} {rect[3]}]"
            if "uri" in link:
                objs[aid] = f"<< /Type /Annot /Subtype /Link /Rect {rstr} /Border [0 0 0] /A << /S /URI /URI ({_pdf_escape(link['uri'])}) >> >>"
            elif "js" in link:
                objs[aid] = f"<< /Type /Annot /Subtype /Link /Rect {rstr} /Border [0 0 0] /A << /S /JavaScript /JS ({_pdf_escape(link['js'])}) >> >>"
            elif "page" in link:
                annots.append((aid, rect, link["page"]))
                continue
            annots.append((aid, None, None))
        page_annots_refs = []
        for aid, rect, dest_page in annots:
            if dest_page is not None:
                # Filled after all page_ids are assigned.
                objs[aid] = (rect, dest_page)
            page_annots_refs.append(f"{aid} 0 R")
        annots_str = f" /Annots [{' '.join(page_annots_refs)}]" if page_annots_refs else ""
        objs[pid] = (
            f"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] "
            f"/Resources << /Font << /F1 {font_id} 0 R >> >> /Contents {cid} 0 R{annots_str} >>"
        )

    # Resolve internal GoTo link annotations now that all page_ids exist.
    for oid, val in list(objs.items()):
        if isinstance(val, tuple):
            rect, dest_page = val
            target = page_ids[max(0, min(dest_page - 1, len(page_ids) - 1))]
            rstr = f"[{rect[0]} {rect[1]} {rect[2]} {rect[3]}]"
            objs[oid] = f"<< /Type /Annot /Subtype /Link /Rect {rstr} /Border [0 0 0] /Dest [{target} 0 R /Fit] >>"

    kids = " ".join(f"{pid} 0 R" for pid in page_ids)
    objs[2] = f"<< /Type /Pages /Kids [{kids}] /Count {len(page_ids)} >>"

    outline_ref = ""
    if outline:
        root_oid = next_id
        next_id += 1
        item_ids = [next_id + i for i in range(len(outline))]
        next_id += len(outline)
        for i, (title, target_page) in enumerate(outline):
            oid = item_ids[i]
            target = page_ids[max(0, min(target_page - 1, len(page_ids) - 1))]
            prev_s = f" /Prev {item_ids[i - 1]} 0 R" if i > 0 else ""
            next_s = f" /Next {item_ids[i + 1]} 0 R" if i + 1 < len(item_ids) else ""
            objs[oid] = f"<< /Title ({_pdf_escape(title)}) /Parent {root_oid} 0 R /Dest [{target} 0 R /Fit]{prev_s}{next_s} >>"
        objs[root_oid] = f"<< /Type /Outlines /First {item_ids[0]} 0 R /Last {item_ids[-1]} 0 R /Count {len(item_ids)} >>"
        outline_ref = f" /Outlines {root_oid} 0 R"

    js_ref = " /OpenAction << /S /JavaScript /JS (app.alert('pwn')) >>" if open_js else ""
    objs[1] = f"<< /Type /Catalog /Pages 2 0 R{outline_ref}{js_ref} >>"
    return _build_pdf(objs)


def make_rc4_pdf(text, user_pw="secret", owner_pw="owner"):
    """Minimal Standard RC4-40 encrypted PDF (V=1, R=2) readable by pdf.js with `user_pw`."""
    pad = bytes.fromhex("28bf4e5e4e758a4164004e56fffa01082e2e00b6d0683e802f0ca9fe6453697a")

    def rc4(key, data):
        s = list(range(256))
        j = 0
        for i in range(256):
            j = (j + s[i] + key[i % len(key)]) & 255
            s[i], s[j] = s[j], s[i]
        i = j = 0
        out = bytearray()
        for b in data:
            i = (i + 1) & 255
            j = (j + s[i]) & 255
            s[i], s[j] = s[j], s[i]
            out.append(b ^ s[(s[i] + s[j]) & 255])
        return bytes(out)

    def pad_pw(pw):
        return (pw.encode("latin1") + pad)[:32]

    file_id = b"\x01\x23\x45\x67\x89\xab\xcd\xef\xfe\xdc\xba\x98\x76\x54\x32\x10"
    p_val = -44
    o_key = hashlib.md5(pad_pw(owner_pw)).digest()[:5]
    o_val = rc4(o_key, pad_pw(user_pw))
    enc_key = hashlib.md5(pad_pw(user_pw) + o_val + struct.pack("<i", p_val) + file_id).digest()[:5]
    u_val = rc4(enc_key, pad)

    stream = f"BT /F1 18 Tf 72 700 Td ({_pdf_escape(text)}) Tj ET".encode()
    obj_key = hashlib.md5(enc_key + struct.pack("<IH", 5, 0)[:5]).digest()[:10]
    enc_stream = rc4(obj_key, stream)

    objs = {
        1: "<< /Type /Catalog /Pages 2 0 R >>",
        2: "<< /Type /Pages /Kids [4 0 R] /Count 1 >>",
        3: "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
        4: "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents 5 0 R >>",
        5: f"<< /Length {len(enc_stream)} >>\nstream\n".encode() + enc_stream + b"\nendstream",
        6: f"<< /Filter /Standard /V 1 /R 2 /O <{o_val.hex()}> /U <{u_val.hex()}> /P {p_val} >>",
    }
    return _build_pdf(objs, catalog_id=1, encrypt_id=6, file_id=file_id)


def make_hostile_count_pdf(dangling_kid=False):
    """Claims 100,000 pages in /Pages /Count with no real pages in the file."""
    kids = "[99 0 R]" if dangling_kid else "[]"
    return _build_pdf({1: "<< /Type /Catalog /Pages 2 0 R >>", 2: f"<< /Type /Pages /Kids {kids} /Count 100000 >>"})


def make_huge_page_count_pdf():
    """Tiny valid-structure PDF whose balanced /Pages tree declares 11,000 pages (over MAX_PAGES = 10,000)."""
    stream = b"BT /F1 18 Tf 72 720 Td (Repeated page) Tj ET"
    return _build_pdf({
        1: "<< /Type /Catalog /Pages 2 0 R >>",
        2: f"<< /Type /Pages /Kids [{' '.join(['7 0 R'] * 11)}] /Count 11000 >>",
        3: "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
        4: "<< /Type /Page /Parent 5 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents 8 0 R >>",
        5: f"<< /Type /Pages /Parent 6 0 R /Kids [{' '.join(['4 0 R'] * 10)}] /Count 10 >>",
        6: f"<< /Type /Pages /Parent 7 0 R /Kids [{' '.join(['5 0 R'] * 10)}] /Count 100 >>",
        7: f"<< /Type /Pages /Parent 2 0 R /Kids [{' '.join(['6 0 R'] * 10)}] /Count 1000 >>",
        8: f"<< /Length {len(stream)} >>\nstream\n".encode() + stream + b"\nendstream",
    })


def make_zero_page_pdf():
    return _build_pdf({1: "<< /Type /Catalog /Pages 2 0 R >>", 2: "<< /Type /Pages /Kids [] /Count 0 >>"})


def make_image_bomb_pdf():
    """Valid 1-page PDF containing a 30,000 x 30,000 image XObject compressed from zeros."""
    # 30,000 * 30,000 bytes of zeros compresses tiny via chunked zlib, or use 1-bit (3750 * 30000 = 112.5 MB -> ~110 KB compressed).
    comp = zlib.compressobj(level=1)
    row = b"\x00" * 3750
    chunks = [comp.compress(row * 1000) for _ in range(30)]
    chunks.append(comp.flush())
    img = b"".join(chunks)
    content = b"BT /F1 18 Tf 72 720 Td (Safe text around bomb) Tj ET\nq 200 0 0 200 72 400 cm /Im1 Do Q"
    objs = {
        1: "<< /Type /Catalog /Pages 2 0 R >>",
        2: "<< /Type /Pages /Kids [4 0 R] /Count 1 >>",
        3: "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
        4: "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> /XObject << /Im1 6 0 R >> >> /Contents 5 0 R >>",
        5: f"<< /Length {len(content)} >>\nstream\n".encode() + content + b"\nendstream",
        6: (
            f"<< /Type /XObject /Subtype /Image /Width 30000 /Height 30000 "
            f"/ColorSpace /DeviceGray /BitsPerComponent 1 /Filter /FlateDecode /Length {len(img)} >>\nstream\n"
        ).encode() + img + b"\nendstream",
    }
    return _build_pdf(objs)


def _deflated(height, row):
    """rows of a picture packed one by one: a large one needs little memory here"""
    pack = zlib.compressobj(level=1)
    return b"".join([pack.compress(row(y)) for y in range(height)] + [pack.flush()])


def _large_jpeg(width, height):
    """grey, white in its upper half and black below: a table of three signs, and a bit or two for each square of 8 x 8"""
    segment = lambda sign, data: bytes([255, sign]) + struct.pack(">H", len(data) + 2) + data
    across, down = (width + 7) // 8, (height + 7) // 8
    white, black = "10" + format(1016, "010b") + "0", "110" + format(2047 - 2032, "011b") + "0"
    half = across * (down // 2)
    bits = white + "00" * (half - 1) + black + "00" * (across * down - half - 1)
    bits += "1" * (-len(bits) % 8)
    packed = int(bits, 2).to_bytes(len(bits) // 8, "big").replace(b"\xff", b"\xff\x00")
    return (b"\xff\xd8" + segment(0xDB, b"\0" + b"\1" * 64) + segment(0xC0, struct.pack(">BHHB", 8, height, width, 1) + b"\1\x11\0")
            + segment(0xC4, b"\0" + bytes([1, 1, 1] + [0] * 13) + bytes([0, 10, 11])) + segment(0xC4, b"\x10" + bytes([1] + [0] * 15) + b"\0")
            + segment(0xDA, b"\1\1\0\0\x3f\0") + packed + b"\xff\xd9")


def make_scans_pdf(scans):
    """Pages of A3, each filled by one picture: (width, height, what else its dictionary says, its bytes)."""
    objs = {1: "<< /Type /Catalog /Pages 2 0 R >>"}
    for i, (width, height, says, data) in enumerate(scans):
        page, draws, picture = 3 + 3 * i, 4 + 3 * i, 5 + 3 * i
        content = b"q 842 0 0 1191 0 0 cm /Im Do Q"
        objs[page] = f"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 842 1191] /Resources << /XObject << /Im {picture} 0 R >> >> /Contents {draws} 0 R >>"
        objs[draws] = f"<< /Length {len(content)} >>\nstream\n".encode() + content + b"\nendstream"
        objs[picture] = f"<< /Type /XObject /Subtype /Image /Width {width} /Height {height} {says} /Length {len(data)} >>\nstream\n".encode() + data + b"\nendstream"
    pages = " ".join(f"{3 + 3 * i} 0 R" for i in range(len(scans)))
    objs[2] = f"<< /Type /Pages /Kids [{pages}] /Count {len(scans)} >>"
    return _build_pdf(objs)


def grey_at(reader, page, *spots):
    """how light the page is drawn there, 0 to 255; spots in shares of its width and height"""
    return reader.evaluate("""((page, spots) => {
      const drawn = document.querySelector(`.page[data-page-number="${page}"] canvas`);
      return drawn && spots.map(([x, y]) => [...drawn.getContext("2d").getImageData(x * drawn.width | 0, y * drawn.height | 0, 1, 1).data].slice(0, 3).reduce((a, b) => a + b) / 3 | 0);
    })(%d, %s)""" % (page, json.dumps(spots)))


def make_cyclic_outline_pdf():
    """PDF whose /Outlines tree contains a direct A -> B -> A cycle."""
    stream = b"BT /F1 18 Tf 72 720 Td (Cyclic outline page) Tj ET"
    objs = {
        1: "<< /Type /Catalog /Pages 2 0 R /Outlines 6 0 R >>",
        2: "<< /Type /Pages /Kids [4 0 R] /Count 1 >>",
        3: "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
        4: "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents 5 0 R >>",
        5: f"<< /Length {len(stream)} >>\nstream\n".encode() + stream + b"\nendstream",
        6: "<< /Type /Outlines /First 7 0 R /Last 8 0 R /Count 2 >>",
        7: "<< /Title (Loop A) /Parent 6 0 R /Next 8 0 R /First 8 0 R /Last 8 0 R /Dest [4 0 R /Fit] >>",
        8: "<< /Title (Loop B) /Parent 6 0 R /Prev 7 0 R /Next 7 0 R /First 7 0 R /Last 7 0 R /Dest [4 0 R /Fit] >>",
    }
    return _build_pdf(objs)


# --- Helpers for driving and inspecting PDF child webviews ---

def text_of(reader):
    """what stands on its pages; nothing, if it is just being closed"""
    try:
        return reader.evaluate("document.querySelector('.pdfViewer')?.textContent ?? ''") or ""
    except Gone:
        return ""


def pdf_pages(app):
    """Returns inspector Page handles for every open isolated `pdf.html` child webview."""
    app.inspector.pump()
    out = []
    for conn, targets in list(app.inspector.lists.items()):
        for tid, (kind, _title, url) in list(targets.items()):
            if kind == "WebPage" and "pdf.html" in url:
                out.append(app.inspector.page((conn, tid)))
    return out


def wait_pdf(app, count=1, limit=20.0):
    app.wait(lambda: len(pdf_pages(app)) >= count, f"{count} PDF reader webview(s)", limit=limit)
    return pdf_pages(app)


def wait_pdf_text(app, page, needle, limit=20.0):
    app.wait(
        lambda: needle in (page.evaluate("document.querySelector('.pdfViewer')?.textContent ?? ''") or ""),
        f"PDF text contains {needle!r}",
        limit=limit,
    )


def wait_pdf_page(app, page, wanted, limit=20.0):
    app.wait(
        lambda: page.evaluate("document.querySelector('.pdf-page-input')?.value") == str(wanted),
        f"PDF is on page {wanted}",
        limit=limit,
    )


def graph_snapshot(graph_dir):
    """Byte-for-byte snapshot of every file inside the graph folder (to prove reading writes nothing)."""
    snap = {}
    root = pathlib.Path(graph_dir)
    for p in sorted(root.rglob("*")):
        rel = p.relative_to(root).as_posix()
        if p.is_file():
            snap[rel] = hashlib.sha256(p.read_bytes()).hexdigest()
        elif p.is_dir():
            snap[rel + "/"] = "dir"
    return snap


def app_tree_rss_mb(root_pid):
    """Total RSS in MiB of `root_pid` and all its descendant processes (via /proc)."""
    children = {}
    rss = {}
    for entry in os.listdir("/proc"):
        if not entry.isdigit():
            continue
        pid = int(entry)
        try:
            status = pathlib.Path(f"/proc/{pid}/status").read_text()
        except OSError:
            continue
        ppid = 0
        vmrss = 0
        for line in status.splitlines():
            if line.startswith("PPid:"):
                ppid = int(line.split()[1])
            elif line.startswith("VmRSS:"):
                vmrss = int(line.split()[1])
        children.setdefault(ppid, []).append(pid)
        rss[pid] = vmrss
    total_kb = 0
    stack = [root_pid]
    seen = set()
    while stack:
        pid = stack.pop()
        if pid in seen:
            continue
        seen.add(pid)
        total_kb += rss.get(pid, 0)
        stack.extend(children.get(pid, []))
    return total_kb / 1024.0


def screenshot_mean_rgb(app, path, rect):
    """Reads mean RGB of `rect = (x0, y0, x1, y1)` from a real screenshot PNG."""
    app.picture(path)
    data = path.read_bytes()
    width, height = struct.unpack(">II", data[16:24])
    at, packed = 8, b""
    while at < len(data):
        length, kind = struct.unpack(">I4s", data[at:at + 8])
        if kind == b"IDAT":
            packed += data[at + 8:at + 8 + length]
        at += length + 12
    raw = zlib.decompress(packed)
    step = width * 3 + 1
    x0, y0, x1, y1 = [max(0, int(v)) for v in rect]
    x1, y1 = min(width, x1), min(height, y1)
    r = g = b = n = 0
    for y in range(y0, y1, 4):
        line = raw[y * step + 1:(y + 1) * step]
        for x in range(x0, x1, 4):
            off = x * 3
            r += line[off]
            g += line[off + 1]
            b += line[off + 2]
            n += 1
    return (r / n, g / n, b / n) if n else (0.0, 0.0, 0.0)


def open_graph(apps, files, assets=None, **env):
    graph = pathlib.Path(apps.graph(files))
    for rel, content in (assets or {}).items():
        p = graph / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_bytes(content)
    app = boot(apps, graph, **env)
    app.wait(lambda: rows(app.main), "today is shown")
    return app, graph


def click_pdf(app):
    """Real X11 click in the center of the visible PDF reader child webview so GTK gives it keyboard focus."""
    if app.main.js("document.hasFocus()"):
        app._sync_keys()
    else:
        app._keys_pending = False
    x, y = app.main.locate(".pdf-stage-host", at=(0.5, 0.5))
    app.screen.click(x, y)
    app._keys_pending = False


def click_note_end(app, text):
    """Real X11 click at the end of a note line (works even when focus is currently in a child PDF webview)."""
    app._keys_pending = False
    x, y = app.main.locate(".cm-content", text=text, at=(1, 0.5))
    app.screen.click(x, y)
    app.wait(lambda: app.main.js("document.hasFocus()"), "notes webview regained focus after clicking note")
    app.press("End")


# --- Tests ---

def test_a_page_that_dies_beside_a_reader(apps):
    """a letter that could not be saved yet is there when the page comes again, and one reader, not the old one over the new"""
    from test_queries import picture
    from test_windows import web_processes
    app, graph = open_graph(apps, {JOURNAL: "- ![Sample.pdf](../assets/Sample.pdf)\n- Notes\n"}, {"assets/Sample.pdf": make_pdf(["Chapter One intro"])})
    in_text(app.main, "Sample.pdf")
    wait_pdf_text(app, wait_pdf(app, 1)[0], "Chapter One intro")
    (graph / "journals").chmod(0o500)  # the save cannot happen, as on a full disk
    try:
        click_note_end(app, "Notes")
        app.type(" kept")
        app.wait(lambda: "Notes kept" in rows(app.main), "typed")
        time.sleep(1)  # the core has it within a moment; what it has not is what the notice speaks of
        before = web_processes(app)
        os.kill(min(before), signal.SIGKILL)  # the page's own, which came first; the reader's lives on
        app.wait(lambda: len(set(web_processes(app)) - set(before)) == 2, "the page and its reader, each in a new process", 20)
        app.wait(lambda: len(web_processes(app)) == 2, "and none of the old ones")
        app.main.page.again()
        app.wait(lambda: "Notes kept" in rows(app.main), "the letters are there")
        wait_pdf_text(app, wait_pdf(app, 1)[0], "Chapter One intro")
        assert len(pdf_pages(app)) == 1, "no second reader"
        picture(app, "again")
    finally:
        (graph / "journals").chmod(0o700)
    app.wait(lambda: "- Notes kept" in app.read(JOURNAL), "and are saved", 40)


def test_core_reading_search_outline_links_tone_and_untouched_graph(apps):
    """Opens beside notes, jumps to #page=N, searches, uses outline & internal links, guards external/JS links, switches tones, writes nothing to graph."""
    doc = make_pdf(
        [
            "Chapter One intro alpha-needle",
            "Chapter Two middle beta-needle",
            "Chapter Three target-page-three gamma-needle",
            "Chapter Four final alpha-needle",
            "",  # empty page with no text
        ],
        outline=[("Intro", 1), ("Middle", 2), ("Target Chapter", 3)],
        links={
            1: [
                {"page": 3, "rect": (72, 620, 260, 660)},
                {"uri": "https://example.invalid/from-pdf", "rect": (72, 560, 260, 600)},
                {"js": "window.__pwned = true", "rect": (72, 500, 260, 540)},
            ]
        },
        open_js=True,
    )
    app, graph = open_graph(
        apps,
        {
            JOURNAL: (
                "- ![Sample.pdf](../assets/Sample.pdf)\n"
                "- Jump [page three](../assets/Sample.pdf#page=3)\n"
                "- Notes row stay\n"
            )
        },
        {"assets/Sample.pdf": doc},
    )
    before = graph_snapshot(graph)

    # 1. Plain click on wide screen opens PDF beside the notes in split 2.
    in_text(app.main, "Sample.pdf")
    reader = wait_pdf(app, 1)[0]
    wait_pdf_text(app, reader, "Chapter One intro")
    assert app.main.js("document.querySelectorAll('.split').length") == 2
    assert reader.evaluate("Boolean(window.__pwned)") is False
    # Row 71 highlight slot exists between canvas and textLayer.
    app.wait(lambda: reader.evaluate("Boolean(document.querySelector('.page .tine-highlights'))"), "row 71 highlight slot")

    # 2. Clicking #page=3 link jumps already-open PDF to page 3.
    in_text(app.main, "page three")
    wait_pdf_page(app, reader, 3)
    wait_pdf_text(app, reader, "target-page-three")

    # 3. Outline opens and jumps to Chapter One.
    reader.evaluate("document.querySelector('.pdf-toolbar button').click()")
    app.wait(lambda: not reader.evaluate("document.querySelector('.pdf-outline').hidden"), "outline shown")
    app.wait(lambda: "Intro" in (reader.evaluate("document.querySelector('.pdf-outline').innerText") or ""), "outline items")
    reader.evaluate("[...document.querySelectorAll('.pdf-outline-item')].find(b => b.textContent === 'Intro').click()")
    wait_pdf_page(app, reader, 1)

    # 3b. Selecting text via pointer drag in the PDF's OwnTextLayer produces the exact passage.
    app.wait(lambda: reader.evaluate("(() => { const s = [...document.querySelectorAll('.textLayer.own span')].find(x => x.textContent.includes('Chapter One')); return Boolean(s && s.getBoundingClientRect().width > 20); })()"), "page 1 text layer laid out")
    selected = reader.evaluate("""(() => {
      const span = [...document.querySelectorAll('.textLayer.own span')].find(s => s.textContent.includes('Chapter One'));
      const rect = span.getBoundingClientRect();
      const y = rect.top + rect.height / 2;
      span.dispatchEvent(new MouseEvent('mousedown', { button: 0, detail: 1, clientX: rect.left + 1, clientY: y, bubbles: true, cancelable: true }));
      window.dispatchEvent(new MouseEvent('mousemove', { button: 0, clientX: rect.right - 1, clientY: y, bubbles: true }));
      window.dispatchEvent(new MouseEvent('mouseup', { button: 0, clientX: rect.right - 1, clientY: y, bubbles: true }));
      return getSelection()?.toString() ?? '';
    })()""")
    assert "Chapter One" in (selected or ""), f"expected selection, got {selected!r}"

    # 4. Search highlights matches, counts them, and keeps focus in the search field.
    reader.evaluate("document.querySelectorAll('.pdf-toolbar button')[document.querySelectorAll('.pdf-toolbar button').length - 1].click()")
    app.wait(lambda: not reader.evaluate("document.querySelector('.pdf-find-bar').hidden"), "find bar shown")
    reader.evaluate("(() => { const i = document.querySelector('.pdf-find-bar input'); i.focus(); i.value = 'alpha-needle'; i.dispatchEvent(new Event('input', { bubbles: true })); })()")
    app.wait(lambda: "of 2" in (reader.evaluate("document.querySelector('.pdf-find-count').textContent") or ""), "2 matches counted")
    assert reader.evaluate("document.activeElement === document.querySelector('.pdf-find-bar input')") is True

    # 5. External link inside PDF NEVER opens unasked: it triggers confirmation dialog in the notes window.
    app.wait(lambda: reader.evaluate("Boolean(document.querySelector('.annotationLayer a[data-external-url]'))"), "external link rendered")
    reader.evaluate("document.querySelector('.annotationLayer a[data-external-url]').click()")
    app.wait(lambda: "example.invalid/from-pdf" in (app.main.text(".layer.dialog") or ""), "external PDF link asks first")
    app.press("Escape")
    app.wait(lambda: not app.main.js("document.querySelector('.layer.dialog')"), "dialog closed")

    # 6. Zoom and rotate work cleanly.
    reader.evaluate("document.querySelector('button[aria-label=\"Zoom in\"]').click()")
    reader.evaluate("document.querySelector('button[aria-label=\"Rotate clockwise\"]').click()")
    app.wait(lambda: reader.evaluate("document.querySelector('.page .textLayer')?.getAttribute('data-main-rotation') === '90'"), "page rotated 90 deg")

    # 7. Light -> Warm -> Dark page tone changes actual rendered pixels on screen.
    app.wait(
        lambda: reader.evaluate("(() => { const c = document.querySelector('.page[data-page-number=\"1\"] canvas'); return Boolean(c && c.width > 0 && c.getBoundingClientRect().width > 50); })()"),
        "rotated page 1 canvas painted",
    )
    host_box = app.main.js("(() => { const r = document.querySelector('.pdf-stage-host').getBoundingClientRect(); return [r.left, r.top]; })()")
    canvas_box = reader.evaluate("(() => { const r = document.querySelector('.page[data-page-number=\"1\"] canvas').getBoundingClientRect(); return [r.left + 20, r.top + 20, r.right - 20, r.bottom - 20]; })()")
    wx, wy, _, _ = app.screen.geometry(app.main.xid)
    screen_rect = (
        wx + host_box[0] + canvas_box[0],
        wy + host_box[1] + canvas_box[1],
        wx + host_box[0] + canvas_box[2],
        wy + host_box[1] + canvas_box[3],
    )
    light_rgb = screenshot_mean_rgb(app, graph.parent / "pdf-light.png", screen_rect)
    reader.evaluate("document.querySelector('button[aria-label=\"Page colour\"]').click()")
    app.wait(lambda: reader.evaluate("document.documentElement.dataset.tone") == "Warm", "warm tone")
    app.wait(
        lambda: screenshot_mean_rgb(app, graph.parent / "pdf-warm.png", screen_rect)[2] < light_rgb[2] - 5,
        f"warm tone visibly warms blue channel (light={light_rgb})",
    )
    reader.evaluate("document.querySelector('button[aria-label=\"Page colour\"]').click()")
    app.wait(lambda: reader.evaluate("document.documentElement.dataset.tone") == "Dark", "dark tone")
    app.wait(
        lambda: screenshot_mean_rgb(app, graph.parent / "pdf-dark.png", screen_rect)[0] < light_rgb[0] - 80,
        f"dark tone visibly darkens page (light={light_rgb})",
    )

    # 8. Open a second view of the same PDF at an independent page without covering the note.
    reader.evaluate("[...document.querySelectorAll('.pdf-toolbar button')].find(b => (b.getAttribute('aria-label') || '').toLowerCase().includes('second view')).click()")
    both = wait_pdf(app, 2)
    second = [p for p in both if p.key != reader.key][0]
    wait_pdf_text(app, second, "Chapter")
    # Note in split 0 stays visible while both PDF views are open!
    assert "Notes row stay" in (app.main.text(".split .column") or "")
    second.evaluate("(() => { const i = document.querySelector('.pdf-page-input'); i.value = '4'; i.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); })()")
    wait_pdf_page(app, second, 4)
    wait_pdf_page(app, reader, 1)

    # 9. Closing the second view in the right sidebar keeps the first view open, and command palette works while PDF is open.
    app.main.js("document.querySelector('.side.right .parked header button[aria-label=\"Close\"], .side.right .parked header button:last-of-type')?.click()")
    app.wait(lambda: len(pdf_pages(app)) == 1, "second PDF view closed cleanly")
    in_text(app.main, "Notes row stay")
    app.press("ctrl+shift+p")
    app.wait(lambda: app.main.js("Boolean(document.querySelector('.layer .box input'))"), "command palette opens")
    app.press("Escape")
    app.wait(lambda: not app.main.js("document.querySelector('.layer')"), "command palette closes")

    # 10. Reading wrote NOTHING into the graph folder.
    assert graph_snapshot(graph) == before


def test_narrow_window_opens_in_place_and_back_returns(apps):
    """On a narrow screen (< 720px), a PDF opens in place and Back returns to the note."""
    doc = make_pdf(["Narrow mode page one"])
    app, _graph = open_graph(apps, {JOURNAL: "- ![Narrow.pdf](../assets/Narrow.pdf)\n- Keep note\n"}, {"assets/Narrow.pdf": doc})
    app.screen.place(app.main.xid, 0, 0, 640, 800)
    app.wait(lambda: app.main.js("document.querySelector('.shell')?.classList.contains('narrow')"), "narrow layout active")
    in_text(app.main, "Narrow.pdf")
    reader = wait_pdf(app, 1)[0]
    wait_pdf_text(app, reader, "Narrow mode page one")
    assert app.main.js("document.querySelectorAll('.split').length") == 1
    app.main.js("[...document.querySelectorAll('.split .head button')].find(b => /back/i.test(b.getAttribute('aria-label') || b.title || ''))?.click()")
    app.wait(lambda: len(pdf_pages(app)) == 0, "Back closed PDF reader")
    app.wait(lambda: "Keep note" in (app.main.text(".column") or ""), "Back returned to note")


def test_unapproved_assets_symlink_refused_until_allowed(apps):
    """A graph whose assets/ symlink points outside asks first and refuses PDFs until allowed."""
    ext_assets = pathlib.Path(apps.folder) / "ext-assets"
    ext_assets.mkdir(exist_ok=True)
    (ext_assets / "Linked.pdf").write_bytes(make_pdf(["Symlinked asset PDF"]))
    graph = pathlib.Path(apps.graph({JOURNAL: "- ![Linked.pdf](../assets/Linked.pdf)\n"}))
    (graph / "assets").symlink_to(ext_assets)
    app = boot(apps, graph)
    app.wait(lambda: rows(app.main), "today is shown")
    in_text(app.main, "Linked.pdf")
    app.wait(
        lambda: "must be allowed first" in (app.main.text(".pdf-placeholder") or ""),
        "unapproved assets symlink refused with clear reason",
    )
    assert len(pdf_pages(app)) == 0


def test_large_scans_are_shown_and_what_can_not_be_says_so(apps, tmp_path):
    """A3 at 600 dpi in one bit, as a picture, as a mask and in two colours, as a JPEG, and with a mask of its own, each black below
    the middle; one that would take 600 MB leaves a word on its page, and the program of this computer gets the file"""
    took = tmp_path / "took"
    (tmp_path / "xdg-open").write_text(f'#!/bin/sh\nprintf "%s\\n" "$@" >> {took}\n')
    (tmp_path / "xdg-open").chmod(0o755)
    wide, high = 7016, 9921
    bits = lambda above, below: _deflated(high, lambda y: (above if y < high // 2 else below) * (wide // 8))
    flate = "/Filter /FlateDecode /BitsPerComponent"
    scans = [
        (wide, high, f"/ColorSpace /DeviceGray {flate} 1", bits(b"\xff", b"\0")),
        (wide, high, f"/ImageMask true {flate} 1", bits(b"\xff", b"\0")),
        (wide, high, f"/ImageMask true /Decode [1 0] {flate} 1", bits(b"\0", b"\xff")),
        (wide, high, f"/ColorSpace [/Indexed /DeviceRGB 1 <000000FFFFFF>] {flate} 1", bits(b"\xff", b"\0")),
        (wide, high, "/ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /DCTDecode", _large_jpeg(wide, high)),
        (wide, high, f"/ColorSpace /DeviceGray {flate} 8 /Mask [255 255]", _deflated(high, lambda y: (b"\xff" if y < high // 2 else b"\0") * wide)),
        (72000, 72000, f"/ColorSpace /DeviceGray {flate} 1", _deflated(72, lambda _: bytes(9_000_000))),
    ]
    app, graph = open_graph(apps, {JOURNAL: "- [Scans](../assets/Scans.pdf)\n"}, {"assets/Scans.pdf": make_scans_pdf(scans)}, PATH=f"{tmp_path}:{os.environ['PATH']}", TINE_TEST_PDF_RENEW_MB=1_000_000)  # one reader all the time: it is asked again and again
    in_text(app.main, "Scans")
    wait_pdf(app, 1)

    class Reader:
        def evaluate(self, js):
            """in the page that is there now: past 700 MB, which these scans take, another comes in its place as soon as one rests"""
            for _ in range(5):
                try:
                    return wait_pdf(app, 1)[-1].evaluate(js)
                except Gone:
                    time.sleep(0.2)
            raise Gone("the PDF")

    reader = Reader()
    says = lambda page: reader.evaluate(f"document.querySelector('.page[data-page-number=\"{page}\"] .pdf-missing')?.innerText ?? ''")
    app.wait(lambda: reader.evaluate("document.querySelectorAll('.pdfViewer .page').length") == len(scans), "it is open")
    for page in range(1, len(scans)):
        reader.evaluate(f"(() => {{ const field = document.querySelector('.pdf-page-input'); field.value = '{page}'; field.dispatchEvent(new KeyboardEvent('keydown', {{ key: 'Enter' }})); }})()")
        app.wait(lambda: (grey := grey_at(reader, page, (0.5, 0.25), (0.5, 0.75))) and grey[0] == 255 and grey[1] < 3, f"page {page} is drawn", limit=60)
        assert says(page) == ""
    reader.evaluate("(() => { const field = document.querySelector('.pdf-page-input'); field.value = '7'; field.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter' })); })()")
    app.wait(lambda: "A picture on this page can’t be shown here." in says(7), "that is said on its page", limit=60)
    reader.evaluate("document.querySelector('.page[data-page-number=\"7\"] .pdf-missing button').click()")
    app.wait(lambda: took.exists() and took.read_text() == f"{graph}/assets/Scans.pdf\n", "another program is asked")


def test_undo_in_a_pdf_is_for_the_notes(apps):
    """Ctrl+Z and Ctrl+Y, as in Logseq, and the keyboard stays in the PDF; a field in it has an undo of its own"""
    app, _graph = open_graph(apps, {JOURNAL: "- [Paper](../assets/Paper.pdf)\n- my note\n", "logseq/config.edn": '{:shortcuts {:editor/undo ["mod+z" "meta+j"]}}'}, {"assets/Paper.pdf": make_pdf(["Side one"])})
    in_text(app.main, "Paper")
    reader = wait_pdf(app, 1)[0]
    wait_pdf_text(app, reader, "Side one")
    click_note_end(app, "my note")
    app.type(" goes on")
    app.wait(lambda: "my note goes on" in rows(app.main), "it is written")
    click_pdf(app)
    has = lambda: reader.evaluate("document.hasFocus()")
    app.wait(has, "the PDF has the keyboard")
    first = lambda: next(row for row in rows(app.main) if row.startswith("my note"))
    app.press("ctrl+z")
    app.wait(lambda: first() != "my note goes on", "it is undone in the note")
    app.wait(has, "the PDF has the keyboard again")
    app.press("ctrl+y")
    app.wait(lambda: first() == "my note goes on", "and done again")
    app.press("Super_L+j")
    app.wait(lambda: first() != "my note goes on", "by a key of his with Meta, too")
    app.press("ctrl+y")
    app.wait(lambda: first() == "my note goes on", "and done again")
    app.wait(has, "the PDF has the keyboard still")
    app.press("ctrl+f")
    app.type("side")
    app.wait(lambda: reader.evaluate("document.querySelector('.pdf-find-bar input').value") == "side", "it is searched for")
    for key, words in (("ctrl+z", ""), ("ctrl+z", ""), ("ctrl+y", "side"), ("ctrl+z", "")):  # once too often, too
        app.press(key)
        app.wait(lambda: reader.evaluate("document.querySelector('.pdf-find-bar input').value") == words, "the field undoes its own")
    time.sleep(0.3)
    assert first() == "my note goes on"


def test_place_remembered_across_close_reopen_and_restart(apps):
    """Remembered page/zoom survives closing & reopening from link AND full app restart."""
    doc = make_pdf([f"Remember page {i} marker-{i}" for i in range(1, 9)])
    app, graph = open_graph(apps, {JOURNAL: "- ![Book.pdf](../assets/Book.pdf)\n"}, {"assets/Book.pdf": doc})
    in_text(app.main, "Book.pdf")
    reader = wait_pdf(app, 1)[0]
    wait_pdf_text(app, reader, "marker-1")
    reader.evaluate("(() => { const i = document.querySelector('.pdf-page-input'); i.value = '5'; i.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); })()")
    wait_pdf_page(app, reader, 5)
    # Wait for debounced place persistence (250 ms reader + 300 ms frame).
    time.sleep(0.8)

    # Close the PDF split, then click the link again: should reopen at page 5 (Arrangement.pdfs).
    app.main.js("document.querySelectorAll('.split')[1].querySelector('.tab .close')?.click()")
    app.wait(lambda: len(pdf_pages(app)) == 0, "PDF closed")
    in_text(app.main, "Book.pdf")
    reader2 = wait_pdf(app, 1)[0]
    wait_pdf_page(app, reader2, 5)
    time.sleep(0.8)

    # Restart app: open PDF tab returns to page 5.
    home = app.home
    app.close()
    app.wait(lambda: app.proc.poll() is not None, "app exited")
    app2 = boot(apps, graph, home=home)
    reader3 = wait_pdf(app2, 1)[0]
    wait_pdf_page(app2, reader3, 5)


def test_outside_pdf_requires_consent_and_does_not_auto_read_after_restart(apps):
    """Outside PDF never reads until approved; Cancel reads nothing; after restart requires re-approval."""
    outside_dir = pathlib.Path(apps.folder) / "elsewhere"
    outside_dir.mkdir(exist_ok=True)
    outside_pdf = outside_dir / "Secret.pdf"
    outside_pdf.write_bytes(make_pdf(["Outside secret text"]))
    uri = outside_pdf.as_uri()

    app, graph = open_graph(
        apps,
        {
            JOURNAL: (
                f"- [External doc]({uri})\n"
                "- [Web pdf](https://example.invalid/remote.pdf)\n"
            )
        },
    )
    # Showing the page opens zero PDF readers.
    assert len(pdf_pages(app)) == 0

    # Clicking a web PDF link does NOT open Tine's PDF reader (routed to system browser).
    in_text(app.main, "Web pdf")
    time.sleep(0.4)
    assert len(pdf_pages(app)) == 0

    # Clicking asks first; Cancel reads nothing.
    in_text(app.main, "External doc")
    app.wait(lambda: "Secret.pdf" in (app.main.text(".layer.dialog") or ""), "outside PDF confirmation dialog")
    app.press("Escape")
    app.wait(lambda: not app.main.js("document.querySelector('.layer.dialog')"), "dialog cancelled")
    assert len(pdf_pages(app)) == 0

    # Clicking again and confirming opens it read-only.
    in_text(app.main, "External doc")
    app.wait(lambda: "Secret.pdf" in (app.main.text(".layer.dialog") or ""), "outside PDF confirmation dialog 2")
    app.click(".layer.dialog button", text="Open PDF")
    reader = wait_pdf(app, 1)[0]
    wait_pdf_text(app, reader, "Outside secret text")
    app.wait(lambda: "outside your graph" in (reader.evaluate("document.querySelector('.pdf-banner')?.innerText ?? ''") or ""), "read-only banner")
    time.sleep(0.7)

    # Restart app: tab stays, NO child PDF reader spawns until user clicks "Open this PDF" and confirms!
    home = app.home
    app.close()
    app.wait(lambda: app.proc.poll() is not None, "app exited")
    app2 = boot(apps, graph, home=home)
    app2.wait(lambda: "outside your graph" in (app2.main.text(".pdf-placeholder") or ""), "outside locked placeholder after restart")
    assert len(pdf_pages(app2)) == 0

    # Approving after restart loads it cleanly.
    app2.click(".pdf-placeholder button", text="Open this PDF")
    app2.wait(lambda: "Secret.pdf" in (app2.main.text(".layer.dialog") or ""), "re-approval dialog")
    app2.click(".layer.dialog button", text="Open PDF")
    reader2 = wait_pdf(app2, 1)[0]
    wait_pdf_text(app2, reader2, "Outside secret text")

    # Replacing an open approved outside PDF on disk shows the changed banner within 5s.
    outside_pdf.write_bytes(make_pdf(["Outside updated payload"]))
    app2.wait(lambda: "changed on disk" in (app2.main.text(".pdf-banner-host") or ""), "outside PDF change detected", limit=6.0)
    app2.click(".pdf-banner-host button", text="Reload")
    wait_pdf_text(app2, reader2, "Outside updated payload")


def test_hostile_and_empty_pdfs_stay_responsive(apps):
    """Truncated, 0-byte, 100k fake count, 30k picture, cyclic outline, locked, changed, deleted, missing."""
    good = make_pdf(["Healthy original text"])
    truncated = good[: len(good) // 2]
    ten_m = make_pdf(["Huge 10m page"], page_size=(28346, 28346))
    assets = {
        "assets/truncated.pdf": truncated,
        "assets/empty_bytes.pdf": b"",
        "assets/zero_pages.pdf": make_zero_page_pdf(),
        "assets/fake_100k.pdf": make_hostile_count_pdf(dangling_kid=False),
        "assets/fake_100k_kid.pdf": make_hostile_count_pdf(dangling_kid=True),
        "assets/eleven_k_pages.pdf": make_huge_page_count_pdf(),
        "assets/ten_metres.pdf": ten_m,
        "assets/long_outline.pdf": make_pdf(["Long outline page"], outline=[(f"Part {i}", 1) for i in range(1, 10_051)]),
        "assets/image_bomb.pdf": make_image_bomb_pdf(),
        "assets/cyclic_outline.pdf": make_cyclic_outline_pdf(),
        "assets/locked.pdf": make_rc4_pdf("Unlocked secret payload", user_pw="secret"),
        "assets/live.pdf": make_pdf(["Version one text"]),
        "assets/no_outline.pdf": make_pdf(["Just plain text"]),
    }
    journal = "\n".join(
        [
            "- [missing](../assets/missing.pdf)",
            "- [truncated](../assets/truncated.pdf)",
            "- [zero_bytes](../assets/empty_bytes.pdf)",
            "- [zero_pages](../assets/zero_pages.pdf)",
            "- [fake_100k](../assets/fake_100k.pdf)",
            "- [fake_100k_kid](../assets/fake_100k_kid.pdf)",
            "- [eleven_k_pages](../assets/eleven_k_pages.pdf)",
            "- [ten_metres](../assets/ten_metres.pdf)",
            "- [very_large](../assets/very_large.pdf)",
            "- [long_outline](../assets/long_outline.pdf)",
            "- [image_bomb](../assets/image_bomb.pdf)",
            "- [cyclic_outline](../assets/cyclic_outline.pdf)",
            "- [locked](../assets/locked.pdf)",
            "- [live](../assets/live.pdf)",
            "- [no_outline](../assets/no_outline.pdf)",
        ]
    ) + "\n"
    app, graph = open_graph(apps, {JOURNAL: journal}, assets)
    # 1.5 GB, of which all but the ends is a hole
    head, tail = make_pdf(["Very large file"]).split(b"xref\n0 ", 1)
    with open(graph / "assets/very_large.pdf", "wb") as f:
        f.write(head + b"0 0 0\n")  # as something else would stand there; a hole alone is one long space, which is read to its end
        f.seek(3 << 29)
        f.write(b"xref\n0 " + tail.replace(b"startxref\n%d" % len(head), b"startxref\n%d" % (3 << 29)))

    # Missing file -> host placeholder with typed reason.
    in_text(app.main, "missing")
    app.wait(lambda: "could not be found" in (app.main.text(".pdf-placeholder") or ""), "missing PDF message")

    def open_and_expect_reason(label, reason):
        def says(page):
            try:
                return page.evaluate("document.querySelector('.pdf-state p')?.dataset.reason")
            except Gone:
                return None  # the one before, which is just closing

        in_text(app.main, label)
        app.wait(
            lambda: any(says(p) == reason for p in pdf_pages(app)),
            f"{label} reports reason {reason}",
        )

    open_and_expect_reason("truncated", "damaged")
    open_and_expect_reason("zero_bytes", "damaged")
    open_and_expect_reason("zero_pages", "empty")
    open_and_expect_reason("fake_100k", "empty")
    open_and_expect_reason("fake_100k_kid", "damaged")

    # Nothing refuses a whole PDF that can be read: of many pages the first are shown, and a large page is drawn smaller.
    def opened(label, needle):
        in_text(app.main, label)
        app.wait(lambda: any(needle in text_of(p) for p in pdf_pages(app)), f"{label} is shown", limit=60)
        return next(p for p in pdf_pages(app) if needle in text_of(p))

    many = opened("eleven_k_pages", "Repeated page")
    app.wait(lambda: "This PDF has 11,000 pages. The first 10,000 are shown here." in many.evaluate("document.querySelector('.pdf-banner').innerText"), "it says that it is cut")
    assert many.evaluate("document.querySelectorAll('.pdfViewer .page').length") == 10000
    metres = opened("ten_metres", "Huge 10m page")
    app.wait(lambda: metres.evaluate("Boolean(document.querySelector('.page canvas'))"), "it is drawn")
    assert metres.evaluate("document.querySelector('.page').offsetWidth") <= 8300

    opened("very_large", "Very large file")
    long = opened("long_outline", "Long outline page")
    app.wait(lambda: "The outline goes on" in long.evaluate("document.querySelector('.pdf-outline').textContent"), "it says that the outline is cut", limit=30)
    assert long.evaluate("document.querySelectorAll('.pdf-outline-item').length") == 10000

    # 30,000 x 30,000 pixels, 3.6 GB if they were written out: drawn smaller, and the memory does not blow up.
    before_bomb_mb = app_tree_rss_mb(app.pid)
    in_text(app.main, "image_bomb")
    app.wait(
        lambda: any("Safe text around bomb" in text_of(p) for p in pdf_pages(app)),
        "image bomb page renders text without blowing up",
    )
    after_bomb_mb = app_tree_rss_mb(app.pid)
    assert after_bomb_mb - before_bomb_mb < 600.0, (  # it lies in 113 MB in the file, there twice while it is unpacked, and is drawn from 56
        f"RSS exploded on image bomb: before={before_bomb_mb:.1f} MB, after={after_bomb_mb:.1f} MB"
    )

    # Cyclic outline: opens outline cleanly without hanging or infinite recursion.
    in_text(app.main, "cyclic_outline")
    app.wait(
        lambda: any("Cyclic outline page" in text_of(p) for p in pdf_pages(app)),
        "cyclic outline PDF loaded",
    )
    cyc_page = [p for p in pdf_pages(app) if "Cyclic outline page" in text_of(p)][0]
    cyc_page.evaluate("document.querySelector('.pdf-toolbar button').click()")
    app.wait(lambda: "Loop A" in (cyc_page.evaluate("document.querySelector('.pdf-outline')?.innerText ?? ''") or ""), "cyclic outline rendered safely")

    # No-outline PDF: shows explicit empty-outline state.
    in_text(app.main, "no_outline")
    app.wait(
        lambda: any("Just plain text" in text_of(p) for p in pdf_pages(app)),
        "no_outline loaded",
    )
    no_out = [p for p in pdf_pages(app) if "Just plain text" in text_of(p)][0]
    no_out.evaluate("document.querySelector('.pdf-toolbar button').click()")
    app.wait(lambda: "no outline" in (no_out.evaluate("document.querySelector('.pdf-outline')?.innerText ?? ''") or "").lower(), "no outline message")

    # Locked PDF: wrong password says so, right password unlocks it.
    open_and_expect_reason("locked", "locked")
    locked_page = [p for p in pdf_pages(app) if p.evaluate("document.querySelector('.pdf-state p')?.dataset.reason") == "locked"][0]
    locked_page.evaluate("(() => { const i = document.querySelector('.pdf-state input'); i.value = 'wrong'; document.querySelector('.pdf-state form').requestSubmit(); })()")
    app.wait(lambda: locked_page.evaluate("document.querySelector('.pdf-state p')?.dataset.reason") == "wrongPassword", "wrong password reported")
    locked_page.evaluate("(() => { const i = document.querySelector('.pdf-state input'); i.value = 'secret'; document.querySelector('.pdf-state form').requestSubmit(); })()")
    wait_pdf_text(app, locked_page, "Unlocked secret payload")

    # Changed and deleted while open: old view stays with banner, Reload loads new content, deletion shows removed banner.
    in_text(app.main, "live")
    app.wait(
        lambda: any("Version one text" in text_of(p) for p in pdf_pages(app)),
        "live PDF version 1 loaded",
    )
    live_page = [p for p in pdf_pages(app) if "Version one text" in text_of(p)][0]
    (graph / "assets/live.pdf").write_bytes(make_pdf(["Version two updated text"]))
    app.wait(lambda: "changed on disk" in (app.main.text(".pdf-banner-host") or ""), "changed banner shown")
    # Old content is NOT swapped under the user before Reload.
    assert "Version one text" in (live_page.evaluate("document.querySelector('.pdfViewer')?.textContent ?? ''") or "")
    app.click(".pdf-banner-host button", text="Reload")
    wait_pdf_text(app, live_page, "Version two updated text")
    (graph / "assets/live.pdf").unlink()
    app.wait(lambda: "no longer on disk" in (app.main.text(".pdf-banner-host") or ""), "removed banner shown")


def test_five_hundred_pages_speed_and_memory_returned_on_close(apps):
    """500-page PDF jumps sharply, searches across all 500 pages, and returns memory when closed."""
    pages = [f"Chapter {i // 25 + 1} Page {i} body text token-{i:04d} commonterm" for i in range(1, 501)]
    big_pdf = make_pdf(pages, outline=[(f"Part {k}", (k - 1) * 50 + 1) for k in range(1, 11)])
    app, _graph = open_graph(apps, {JOURNAL: "- ![Big500.pdf](../assets/Big500.pdf)\n"}, {"assets/Big500.pdf": big_pdf})
    baseline_mb = app_tree_rss_mb(app.pid)

    t0 = time.monotonic()
    in_text(app.main, "Big500.pdf")
    reader = wait_pdf(app, 1)[0]
    wait_pdf_text(app, reader, "token-0001")
    open_sec = time.monotonic() - t0
    assert open_sec < 10.0, f"500-page PDF took {open_sec:.2f}s to open"

    # Jump to page 500 sharply.
    reader.evaluate("(() => { const i = document.querySelector('.pdf-page-input'); i.value = '500'; i.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); })()")
    wait_pdf_page(app, reader, 500)
    wait_pdf_text(app, reader, "token-0500")

    # Search for a token on page 250 across all 500 pages.
    reader.evaluate("document.querySelectorAll('.pdf-toolbar button')[document.querySelectorAll('.pdf-toolbar button').length - 1].click()")
    reader.evaluate("(() => { const i = document.querySelector('.pdf-find-bar input'); i.focus(); i.value = 'token-0250'; i.dispatchEvent(new Event('input', { bubbles: true })); })()")
    app.wait(lambda: "1 of 1" in (reader.evaluate("document.querySelector('.pdf-find-count').textContent") or ""), "found token on page 250", limit=25.0)
    open_mb = app_tree_rss_mb(app.pid)

    # Close PDF tab -> child WebKitWebProcess exits and RSS returns near baseline.
    app.main.js("document.querySelectorAll('.split')[1].querySelector('.tab .close')?.click()")
    app.wait(lambda: len(pdf_pages(app)) == 0, "500-page PDF closed")
    app.wait(
        lambda: app_tree_rss_mb(app.pid) <= baseline_mb + max(35.0, (open_mb - baseline_mb) * 0.35),
        f"memory returned near baseline (baseline={baseline_mb:.1f} MB, open={open_mb:.1f} MB, now={app_tree_rss_mb(app.pid):.1f} MB)",
        limit=15.0,
    )


def test_research_fixture_graph_and_org_link(apps):
    """Opens Attention.pdf (Markdown) and Field study (v2).pdf (Org) from fixtures/graphs/research."""
    fixture = pathlib.Path(__file__).resolve().parents[3] / "fixtures/graphs/research"
    work = pathlib.Path(apps.folder) / "research-copy"
    shutil.copytree(fixture, work)
    app = boot(apps, work)
    app.wait(lambda: app.main.js("Boolean(document.querySelector('.title'))"), "fixture opened")

    # Open Reading notes and click Attention.pdf#page=2
    app.press("ctrl+k")
    app.type("Reading notes")
    app.press("Enter")
    app.wait(lambda: "page two" in (app.main.text(".column") or ""), "Reading notes opened")
    in_text(app.main, "page two")
    reader = wait_pdf(app, 1)[0]
    wait_pdf_page(app, reader, 2)
    app.wait(lambda: reader.evaluate("Boolean(document.querySelector('.page[data-page-number=\"2\"] canvas'))"), "Attention page 2 painted")
    if folder := os.environ.get("PICTURES"):
        app.picture(pathlib.Path(folder, "pdf-research.png"))

    # Also open the Org page linking Field study (v2).pdf (with spaces and parentheses).
    app.press("ctrl+k")
    app.type("hls__Field study (v2)")
    app.press("Enter")
    app.wait(lambda: "Field study (v2).pdf" in (app.main.text(".column") or ""), "Org page opened")
    in_text(app.main, "Field study (v2).pdf")
    app.wait(lambda: any("Field study" in (p.evaluate("document.title") or "") for p in pdf_pages(app)), "Org PDF opened")


def test_paste_pdf_attaches_and_opens(apps):
    """Pasting a PDF file attaches it to assets/ and clicking its link opens it in the reader."""
    src = pathlib.Path(apps.folder) / "Pasted Paper.pdf"
    src.write_bytes(make_pdf(["Freshly pasted PDF body"]))
    app, graph = open_graph(apps, {JOURNAL: "- see \n- after\n"})
    end_of(app.main, "see")
    app._sync_keys()
    app.screen.set_clipboard({"text/uri-list": src.as_uri() + "\r\n", "text/plain": str(src)})
    app.press("ctrl+v")
    app.wait(lambda: (graph / "assets/Pasted Paper.pdf").is_file(), "PDF copied to assets/")
    app.wait(lambda: "Pasted Paper" in (app.main.text(".column") or ""), "PDF link inserted")
    # Move cursor off the block so the pasted Markdown link renders as a clickable link.
    in_text(app.main, "after")
    in_text(app.main, "Pasted Paper")
    reader = wait_pdf(app, 1)[0]
    wait_pdf_text(app, reader, "Freshly pasted PDF body")


def test_focus_returns_to_note_for_find_and_after_close_with_real_keys(apps):
    """Clicking back into a note gives Ctrl+F/Ctrl+G to the note; closing a focused reader gives real keys back to the note."""
    doc = make_pdf(["PDF alpha-hit page one", "PDF alpha-hit page two"])
    app, _graph = open_graph(
        apps,
        {
            JOURNAL: (
                "- ![FocusDoc.pdf](../assets/FocusDoc.pdf)\n"
                "- note-alpha first occurrence\n"
                "- note-alpha second occurrence\n"
                "- edit-here\n"
            )
        },
        {"assets/FocusDoc.pdf": doc},
    )
    in_text(app.main, "FocusDoc.pdf")
    reader = wait_pdf(app, 1)[0]
    wait_pdf_text(app, reader, "PDF alpha-hit")

    # 1. Real X11 click into the PDF gives it focus: real Ctrl+F opens the PDF find bar.
    click_pdf(app)
    app.wait(lambda: reader.evaluate("document.hasFocus()"), "PDF child webview has focus")
    app.press("ctrl+f")
    app.wait(lambda: not reader.evaluate("document.querySelector('.pdf-find-bar').hidden"), "PDF find bar opens when PDF has focus")
    assert not app.main.js("Boolean(document.querySelector('.find-bar'))")
    app.press("Escape")
    app.wait(lambda: reader.evaluate("document.querySelector('.pdf-find-bar').hidden"), "PDF find bar closes")

    # 2. Real click back into the note: Ctrl+F and Ctrl+G go to the NOTE, never to the PDF.
    click_note_end(app, "edit-here")
    app.press("ctrl+f")
    app.wait(lambda: app.main.js("Boolean(document.querySelector('.find-bar'))"), "note find bar opens after clicking back into note")
    assert reader.evaluate("document.querySelector('.pdf-find-bar').hidden") is True
    app.type("note-alpha")
    app.wait(lambda: "of 2" in (app.main.text(".find-bar output") or ""), "note find counts 2 matches")
    app.press("ctrl+g")
    app.wait(lambda: "2 of 2" in (app.main.text(".find-bar output") or ""), "Ctrl+G steps note find, not PDF")
    assert reader.evaluate("document.querySelector('.pdf-find-bar').hidden") is True
    app.press("Escape")
    app.wait(lambda: not app.main.js("Boolean(document.querySelector('.find-bar'))"), "note find bar closed")

    # 3. Real click back into the PDF, then close it with real Ctrl+W, then type WITHOUT clicking: keys land in the note.
    click_note_end(app, "edit-here")
    click_pdf(app)
    app.wait(lambda: reader.evaluate("document.hasFocus()"), "PDF child webview has focus before close")
    app.press("ctrl+w")
    app.wait(lambda: len(pdf_pages(app)) == 0, "Ctrl+W closed focused PDF")
    app.type(" after-close")
    app.wait(lambda: any("edit-here after-close" in r for r in rows(app.main)), "real keys land in note immediately after closing focused reader")


def test_renewal_respects_real_focus(apps):
    """700 MB renewal never steals focus from a user typing in a note, and keeps focus if the PDF itself had focus."""
    doc = make_pdf([f"Renew page {i} content" for i in range(1, 6)])
    app, _graph = open_graph(
        apps,
        {JOURNAL: "- ![Renew.pdf](../assets/Renew.pdf)\n- keep-typing\n"},
        {"assets/Renew.pdf": doc},
        TINE_TEST_PDF_RENEW_MB=1,
    )
    in_text(app.main, "Renew.pdf")
    reader1 = wait_pdf(app, 1)[0]
    wait_pdf_text(app, reader1, "Renew page 1")

    # Focus the PDF first (the old bug left `focusedId` stuck on it!), then click back into the note.
    click_pdf(app)
    app.wait(lambda: reader1.evaluate("document.hasFocus()"), "PDF focused")
    click_note_end(app, "keep-typing")

    # Trigger calm rest on the PDF so renewal fires while the user is focused in the note.
    time.sleep(5.2)
    reader1.evaluate("document.querySelector('.pdf-container').scrollTop = 24")
    app.wait(
        lambda: (ps := pdf_pages(app)) and len(ps) == 1 and ps[0].key != reader1.key,
        "PDF renewed into a fresh child webview",
        limit=20.0,
    )
    reader2 = pdf_pages(app)[0]
    wait_pdf_text(app, reader2, "Renew page")

    # Type immediately WITHOUT clicking: renewal must NOT have stolen focus from the note.
    app.type(" still-in-note")
    app.wait(lambda: any("keep-typing still-in-note" in r for r in rows(app.main)), "renewal kept focus in note")

    # Now focus the renewed PDF and trigger a second renewal: the new PDF MUST keep focus.
    click_pdf(app)
    app.wait(lambda: reader2.evaluate("document.hasFocus()"), "renewed PDF focused")
    time.sleep(5.2)
    reader2.evaluate("document.querySelector('.pdf-container').scrollTop = 48")
    app.wait(
        lambda: (ps := pdf_pages(app)) and len(ps) == 1 and ps[0].key != reader2.key,
        "PDF renewed a second time while focused",
        limit=20.0,
    )
    reader3 = pdf_pages(app)[0]
    wait_pdf_text(app, reader3, "Renew page")
    app.press("ctrl+f")
    app.wait(lambda: not reader3.evaluate("document.querySelector('.pdf-find-bar').hidden"), "renewed PDF kept focus for real Ctrl+F")


def test_a_reader_is_renewed_only_when_its_page_is_drawn_and_once(apps):
    """A page that takes long is drawn to its end before another reader takes its place; that one is not renewed for the same place
    again, whatever it weighs; and who goes on meanwhile stays where he went"""
    side, small = 48000, 800
    flate = "/ColorSpace /DeviceGray /Filter /FlateDecode /BitsPerComponent 1"
    row = bytes(side // 8 * (side // 80))
    slow = (side, side, flate, _deflated(80, lambda _: row))
    quick = (small, small, flate, _deflated(small, lambda _: bytes(small // 8)))
    app, _graph = open_graph(apps, {JOURNAL: "- [Scans](../assets/Scans.pdf)\n"}, {"assets/Scans.pdf": make_scans_pdf([quick] * 4 + [slow, quick, quick, slow])}, TINE_TEST_PDF_RENEW_MB=1)
    in_text(app.main, "Scans")
    first = wait_pdf(app, 1)[0]
    goes = lambda reader, page: reader.evaluate(f"(() => {{ const field = document.querySelector('.pdf-page-input'); field.value = '{page}'; field.dispatchEvent(new KeyboardEvent('keydown', {{ key: 'Enter' }})); }})()")
    is_drawn = lambda reader, page: grey_at(reader, page, (0.5, 0.5)) == [0]
    app.wait(lambda: is_drawn(first, 1), "it is open")
    seen = lambda: {page.key for page in pdf_pages(app)}
    time.sleep(5.2)  # so often is asked how much it weighs
    assert seen() == {first.key}, "at the place where it was opened a new one would be the same"
    goes(first, 5)

    def draws_alone():
        readers = seen()
        if is_drawn(first, 5):
            return True
        assert readers == {first.key}, "another one is begun while it draws"

    app.wait(draws_alone, "it is drawn to its end", limit=60)
    app.wait(lambda: first.key not in seen() and len(seen()) == 1, "then it is renewed", limit=60)
    second = pdf_pages(app)[0]
    assert is_drawn(second, 5)
    until = time.monotonic() + 12
    while time.monotonic() < until:
        assert seen() == {second.key}, "once"
        time.sleep(0.1)
    goes(second, 8)
    app.wait(lambda: is_drawn(second, 8), "drawn to its end", limit=60)
    app.wait(lambda: len(seen()) == 2, "a third one is begun", limit=60)
    goes(second, 1)
    app.wait(lambda: seen() == {second.key}, "he has gone on: it is given up")
    wait_pdf_page(app, second, 1)


def test_keys_from_focused_reader_arrive_in_order_without_dropping_letters(apps):
    """Non-reader shortcuts go through app/hand.rs in pressed order: letters right after Ctrl+K arrive, and non-listed shortcuts work."""
    doc = make_pdf(["Ordered keys PDF text"])
    app, _graph = open_graph(
        apps,
        {
            JOURNAL: "- ![Keys.pdf](../assets/Keys.pdf)\n- note-body\n",
            "pages/TargetPage.md": "- Target page content\n",
        },
        {"assets/Keys.pdf": doc},
    )
    in_text(app.main, "Keys.pdf")
    reader = wait_pdf(app, 1)[0]
    wait_pdf_text(app, reader, "Ordered keys PDF text")

    # 1. Click PDF, then send Ctrl+K immediately followed by "TargetPage" with ZERO delay in between.
    click_pdf(app)
    app.wait(lambda: reader.evaluate("document.hasFocus()"), "PDF has focus")
    app.press("ctrl+k")
    app.type("TargetPage")
    app.wait(
        lambda: app.main.js("document.querySelector('.layer .box input')?.value") == "TargetPage",
        "all letters typed right after Ctrl+K arrived in quick search",
    )
    app.press("Escape")
    app.wait(lambda: not app.main.js("Boolean(document.querySelector('.layer'))"), "quick search closed")

    # 2. A shortcut NOT in the old 13-key list (Ctrl+Shift+A: open tab list) works from a focused reader.
    click_pdf(app)
    app.wait(lambda: reader.evaluate("document.hasFocus()"), "PDF has focus for tab list")
    app.press("ctrl+shift+a")
    app.wait(lambda: app.main.js("Boolean(document.querySelector('.layer .box input'))"), "Ctrl+Shift+A opened tab list from focused PDF")
    app.press("Escape")
    app.wait(lambda: not app.main.js("Boolean(document.querySelector('.layer'))"), "tab list closed")

    # 3. F6 switches to the note split and real typing immediately lands in the note.
    click_note_end(app, "note-body")
    click_pdf(app)
    app.wait(lambda: reader.evaluate("document.hasFocus()"), "PDF has focus for F6")
    app.press("F6")
    app.type(" via-f6")
    app.wait(lambda: any("note-body via-f6" in r for r in rows(app.main)), "F6 switched from PDF to note and kept typing")


def test_reader_capabilities_refuse_notes_commands(apps):
    """Tauri capabilities enforce default-deny: reader webviews cannot invoke notes commands, and notes cannot invoke reader commands."""
    doc = make_pdf(["Capabilities PDF"])
    app, _graph = open_graph(apps, {JOURNAL: "- ![Cap.pdf](../assets/Cap.pdf)\n"}, {"assets/Cap.pdf": doc})
    in_text(app.main, "Cap.pdf")
    reader = wait_pdf(app, 1)[0]
    wait_pdf_text(app, reader, "Capabilities PDF")

    def invoke_result(page, cmd, args):
        page.evaluate("window.__aclOut = null")
        page.evaluate(
            f"window.__TAURI_INTERNALS__.invoke({json.dumps(cmd)}, {json.dumps(args)})"
            ".then(() => { window.__aclOut = 'ALLOWED'; }, (e) => { window.__aclOut = String(e); })"
        )
        app.wait(lambda: page.evaluate("window.__aclOut !== null"), f"invoke {cmd} settled")
        return page.evaluate("window.__aclOut")

    for cmd, args in [
        ("said", {"messages": []}),
        ("clipboard", {"selected": False}),
        ("last_cut", {}),
        ("reader_open", {"id": "pdf-999", "bounds": {"x": 0, "y": 0, "width": 10, "height": 10}, "behind": None}),
        ("asks", {"what": "Copy"}),
        ("plugin:window|close", {}),
    ]:
        err = invoke_result(reader, cmd, args)
        assert err != "ALLOWED", f"reader was allowed to invoke {cmd}"
        assert "not allowed" in err.lower() or "permission" in err.lower(), f"expected Tauri ACL refusal for {cmd}, got {err!r}"

    for cmd, args in [
        ("from_reader", {"message": "Sharp"}),
    ]:
        err = invoke_result(app.main._page, cmd, args)
        assert err != "ALLOWED", f"notes window was allowed to invoke {cmd}"
        assert "not allowed" in err.lower() or "permission" in err.lower(), f"expected Tauri ACL refusal for {cmd}, got {err!r}"


def test_click_back_and_forth_ten_times_keeps_every_word_and_closes_cleanly(apps):
    """Part 31 #1: 10 real click-back-and-forth cycles never drop words, never trigger bogus IM notices, and close fast."""
    doc = make_pdf(["Click back trial page one", "Click back trial page two"])
    app, graph = open_graph(
        apps,
        {JOURNAL: "- ![Trial.pdf](../assets/Trial.pdf)\n- start-row\n"},
        {"assets/Trial.pdf": doc},
    )
    in_text(app.main, "Trial.pdf")
    reader = wait_pdf(app, 1)[0]
    wait_pdf_text(app, reader, "Click back trial page one")

    anchor = "start-row"
    for i in range(10):
        click_pdf(app)
        app.wait(lambda: reader.evaluate("document.hasFocus()"), f"round {i}: PDF has focus")
        time.sleep(0.15)
        click_note_end(app, anchor)
        token = f"kept{i}"
        app.press("Return")
        app.type(token)
        app.wait(lambda t=token: any(t in r for r in rows(app.main)), f"round {i}: {token!r} arrived in note")
        assert "input method" not in (app.main.text(".notices") or "").lower(), f"round {i}: bogus IM notice appeared"
        anchor = token

    # Wait for all 10 words to flush to the journal file on disk.
    journal_file = graph / JOURNAL
    app.wait(
        lambda: all(f"kept{i}" in journal_file.read_text() for i in range(10)),
        "all 10 typed words saved to journal file",
        limit=10.0,
    )
    # Closing the window must finish promptly (never hang 20s waiting on a lost sign).
    t0 = time.monotonic()
    app.close()
    app.wait(lambda: app.proc.poll() is not None, "window closed cleanly after 10 click-backs", limit=8.0)
    assert time.monotonic() - t0 < 8.0


def test_part31_locked_focus_internal_links_rotate_clamp_alt_left_and_rapid_f6(apps):
    """Part 31 #2-#6, #8, #10, #11: locked focus, internal links, rotate page, clamp 9999, Alt+Left, rapid F6, copy menu, 1-row bar."""
    doc_a = make_pdf(
        [f"BookA page {i} text-a-{i}" for i in range(1, 9)],
        links={1: [{"page": 4, "rect": (72, 680, 320, 735)}]},
    )
    doc_b = make_pdf(["BookB page one text-b-1"])
    locked = make_rc4_pdf("Top secret unlocked body", user_pw="pass123")
    app, _graph = open_graph(
        apps,
        {
            JOURNAL: (
                "- [OpenLocked](../assets/Locked.pdf)\n"
                "- [OpenBookA](../assets/BookA.pdf)\n"
                "- [OpenBookB](../assets/BookB.pdf)\n"
                "- safe-note\n"
            )
        },
        {
            "assets/Locked.pdf": locked,
            "assets/BookA.pdf": doc_a,
            "assets/BookB.pdf": doc_b,
        },
    )

    # 1. Part 31 #2: Locked PDF opened beside note must NOT focus its password box while note has focus.
    in_text(app.main, "OpenLocked")
    locked_view = wait_pdf(app, 1)[0]
    app.wait(lambda: locked_view.evaluate("document.querySelector('.pdf-state p')?.dataset.reason") == "locked", "locked prompt shown")
    assert locked_view.evaluate("document.activeElement?.tagName") != "INPUT", "password input must not look focused while note has focus"
    click_note_end(app, "safe-note")
    app.type(" plain-note")
    app.wait(lambda: any("safe-note plain-note" in r for r in rows(app.main)), "typing stays safely in note")
    # Pressing F6 gives focus to the locked PDF and focuses its password box; typing unlocks it without leaking to the note.
    app.press("F6")
    app.wait(lambda: locked_view.evaluate("document.hasFocus() && document.activeElement?.type === 'password'"), "F6 focused password box")
    app.type("pass123")
    app.press("Return")
    wait_pdf_text(app, locked_view, "Top secret unlocked body")
    assert not any("pass123" in r for r in rows(app.main)), "password leaked into note"

    # 2. Part 31 #5, #6, #8, #10, #11 on BookA: 1-row toolbar, no tooltips, internal link click, rotate keeps page, 9999 clamps, copy menu.
    click_note_end(app, "safe-note plain-note")
    in_text(app.main, "OpenBookA")
    app.wait(lambda: any("text-a-1" in text_of(p) for p in pdf_pages(app)), "BookA opened")
    book_a = [p for p in pdf_pages(app) if "text-a-1" in text_of(p)][0]

    # Single-row toolbar that fits beside a note without clipping, and no hanging `title` tooltips.
    bar_metrics = book_a.evaluate("(() => { const b = document.querySelector('.pdf-toolbar'); return { h: b.getBoundingClientRect().height, sw: b.scrollWidth, cw: b.clientWidth }; })()")
    assert bar_metrics["h"] < 46, f"toolbar wrapped onto multiple rows: {bar_metrics}"
    assert bar_metrics["sw"] <= bar_metrics["cw"] + 2, f"toolbar clipped buttons horizontally: {bar_metrics}"
    assert book_a.evaluate("[...document.querySelectorAll('.pdf-toolbar button')].every(b => !b.hasAttribute('title'))") is True

    # Internal link on page 1 sits ABOVE .textLayer.own and clicking it jumps to page 4.
    app.wait(lambda: book_a.evaluate("Boolean(document.querySelector('.page[data-page-number=\"1\"] .annotationLayer a'))"), "internal link rendered")
    hit = book_a.evaluate("""(() => {
      const a = document.querySelector('.page[data-page-number="1"] .annotationLayer a');
      const r = a.getBoundingClientRect();
      const top = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
      return top ? { tag: top.tagName, inAnnot: Boolean(top.closest('.annotationLayer')), cx: r.left + r.width / 2, cy: r.top + r.height / 2 } : null;
    })()""")
    assert hit and hit["inAnnot"], f"internal PDF link covered by text layer: {hit!r}"
    host_box = app.main.js("(() => { const r = document.querySelector('.pdf-stage-host').getBoundingClientRect(); return [r.left, r.top]; })()")
    wx, wy, _, _ = app.screen.geometry(app.main.xid)
    app.screen.click(int(wx + host_box[0] + hit["cx"]), int(wy + host_box[1] + hit["cy"]))
    wait_pdf_page(app, book_a, 4)

    # Rotate on page 5 of 8 keeps page 5 across 90 -> 180 -> 270 -> 360.
    book_a.evaluate("(() => { const i = document.querySelector('.pdf-page-input'); i.value = '5'; i.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); })()")
    wait_pdf_page(app, book_a, 5)
    for deg in ("90", "180", "270", "0"):
        book_a.evaluate("document.querySelector('button[aria-label=\"Rotate clockwise\"]').click()")
        app.wait(lambda d=deg: book_a.evaluate("document.querySelector('.page[data-page-number=\"5\"] .textLayer')?.getAttribute('data-main-rotation')") == d, f"rotated to {deg}")
        wait_pdf_page(app, book_a, 5)

    # Page 9999 clamps BOTH the view AND the page input box to "8".
    book_a.evaluate("(() => { const i = document.querySelector('.pdf-page-input'); i.focus(); i.value = '9999'; i.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); })()")
    wait_pdf_page(app, book_a, 8)
    assert book_a.evaluate("document.querySelector('.pdf-page-input').value") == "8"

    # Right-click context menu offers Copy when text is selected.
    app.wait(lambda: book_a.evaluate("Boolean([...document.querySelectorAll('.page[data-page-number=\"8\"] .textLayer.own span')].find(x => x.textContent.includes('BookA')))"), "page 8 text layer rendered")
    book_a.evaluate("""(() => {
      const s = [...document.querySelectorAll('.page[data-page-number="8"] .textLayer.own span')].find(x => x.textContent.includes('BookA'));
      const r = document.createRange();
      r.selectNodeContents(s);
      const sel = getSelection();
      sel.removeAllRanges();
      sel.addRange(r);
      const box = s.getBoundingClientRect();
      s.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: box.left + 10, clientY: box.top + 5 }));
    })()""")
    app.wait(lambda: not book_a.evaluate("document.querySelector('.pdf-context-menu').hidden"), "Copy context menu shown")
    assert "Copy" in (book_a.evaluate("document.querySelector('.pdf-context-menu').textContent") or "")
    book_a.evaluate("document.querySelector('.pdf-context-menu button').click()")
    app.wait(lambda: book_a.evaluate("document.querySelector('.pdf-context-menu').hidden"), "Copy context menu closed")

    # 3. Part 31 #4: Alt+Left from BookB back to BookA keeps keyboard focus in BookA.
    click_note_end(app, "safe-note plain-note")
    in_text(app.main, "OpenBookB")
    app.wait(lambda: any("text-b-1" in text_of(p) for p in pdf_pages(app)), "BookB opened")
    click_pdf(app)
    app.wait(lambda: any(p.evaluate("document.hasFocus()") for p in pdf_pages(app)), "BookB has focus")
    app.press("alt+Left")
    app.wait(lambda: any("text-a-" in text_of(p) for p in pdf_pages(app)), "Alt+Left returned to BookA")
    book_a2 = [p for p in pdf_pages(app) if "text-a-" in text_of(p)][0]
    app.wait(lambda: book_a2.evaluate("document.hasFocus()"), "Alt+Left kept keyboard focus in BookA")
    app.press("ctrl+f")
    app.wait(lambda: not book_a2.evaluate("document.querySelector('.pdf-find-bar').hidden"), "Ctrl+F opened BookA find bar after Alt+Left")
    app.press("Escape")

    # 4. Part 31 #3: Rapid double-F6 (<0.15s) returns focus to the note without dropping typed words.
    click_note_end(app, "safe-note plain-note")
    for k in range(4):
        app.press("F6")
        time.sleep(0.12)
        app.press("F6")
        word = f"f6ok{k}"
        app.type(f" {word}")
        app.wait(lambda w=word: any(w in r for r in rows(app.main)), f"rapid double-F6 round {k} kept {word!r} in note")


def test_a_key_is_for_the_pdf_in_the_side_bar_when_that_has_the_keyboard(apps):
    """F6 leads from it back to the note, Ctrl+W closes it and no tab, and what is typed then stands in the note"""
    app, _graph = open_graph(apps, {JOURNAL: "- [Paper](../assets/Paper.pdf)\n- my note\n"}, {"assets/Paper.pdf": make_pdf(["Side one", "Side two"])})
    in_text(app.main, "Paper")
    wait_pdf_text(app, wait_pdf(app, 1)[0], "Side one")
    first = pdf_pages(app)[0].key
    pdf_pages(app)[0].evaluate("[...document.querySelectorAll('.pdf-toolbar button')].find(b => b.getAttribute('aria-label').startsWith('Open a second')).click()")
    app.wait(lambda: len(pdf_pages(app)) == 2 and app.main.js("Boolean(document.querySelector('.parked .pdf-stage-host'))"), "the second one is in the side bar")
    side = next(p for p in pdf_pages(app) if p.key != first)
    wait_pdf_text(app, side, "Side one")
    where = lambda: (app.main.js("[document.querySelectorAll('.tab, [role=tab]').length, document.querySelectorAll('.parked').length]"), len(pdf_pages(app)))
    before = where()

    def into_side():
        click_note_end(app, "my note")
        app.screen.click(*app.main.locate(".parked .pdf-stage-host", at=(0.5, 0.6)))
        app.wait(lambda: side.evaluate("document.hasFocus()"), "the PDF in the side bar has the keyboard")

    into_side()
    app.press("F6")
    app.type(" one")
    app.wait(lambda: "my note one" in rows(app.main), "F6 leads back to the note")
    into_side()
    app.press("ctrl+w")
    app.type(" two")
    app.wait(lambda: "my note one two" in rows(app.main), "the word is in the note")
    app.wait(lambda: len(pdf_pages(app)) == 1, "it is closed")
    assert pdf_pages(app)[0].key == first
    after = where()
    assert after[0] == [before[0][0], before[0][1] - 1], (before, after)


def test_back_from_a_link_inside_the_pdf(apps):
    """Alt+Left leads to where the link was, Alt+Right to where it led, and only then the tab's own past; the keyboard stays"""
    links = {1: [{"page": 5, "rect": (72, 680, 320, 735)}]}
    files = {"assets/A.pdf": make_pdf([f"A page {i}" for i in range(1, 9)], links=links), "assets/B.pdf": make_pdf(["B page one"])}
    app, _graph = open_graph(apps, {JOURNAL: "- [OpenB](../assets/B.pdf)\n- [OpenA](../assets/A.pdf)\n- note\n"}, files)
    in_text(app.main, "OpenB")
    wait_pdf_text(app, wait_pdf(app, 1)[0], "B page one")
    in_text(app.main, "OpenA")
    is_a = lambda p: "A page" in text_of(p)
    app.wait(lambda: any(map(is_a, pdf_pages(app))), "A is open")
    a = next(filter(is_a, pdf_pages(app)))
    click_pdf(app)
    app.wait(lambda: a.evaluate("document.hasFocus()"), "A has the keyboard")

    def is_on(page):
        wait_pdf_page(app, a, page)
        app.wait(lambda: a.evaluate("document.hasFocus()"), "the PDF has the keyboard (again)")
        time.sleep(0.3)  # the reader has told the page which ways there are; nobody presses the next key within that

    for _ in range(2):
        app.wait(lambda: a.evaluate("Boolean(document.querySelector('.page[data-page-number=\"1\"] .annotationLayer a'))"), "the link is drawn")
        a.evaluate("document.querySelector('.page[data-page-number=\"1\"] .annotationLayer a').click()")
        is_on(5)
        app.press("alt+Left")
        is_on(1)
        app.press("alt+Right")
        is_on(5)
        app.press("alt+Left")
        is_on(1)
    app.press("alt+Left")
    app.wait(lambda: any("B page" in text_of(p) for p in pdf_pages(app)), "then the PDF before")


def test_the_pdf_follows_its_box_when_something_above_it_moves_it(apps):
    app, _graph = open_graph(apps, {JOURNAL: "- [Paper](../assets/Paper.pdf)\n- see [[Other]]\n", "pages/Other.md": "- a\n- b\n- c\n- d\n"}, {"assets/Paper.pdf": make_pdf(["Side one"])})
    in_text(app.main, "Paper")
    wait_pdf_text(app, wait_pdf(app, 1)[0], "Side one")
    first = pdf_pages(app)[0].key
    pdf_pages(app)[0].evaluate("[...document.querySelectorAll('.pdf-toolbar button')].find(b => b.getAttribute('aria-label').startsWith('Open a second')).click()")
    app.wait(lambda: len(pdf_pages(app)) == 2, "the second one is in the side bar")
    side = next(p for p in pdf_pages(app) if p.key != first)
    wait_pdf_text(app, side, "Side one")
    in_text(app.main, "Other", mods=("shift",))
    app.wait(lambda: app.main.js("document.querySelectorAll('.parked').length") == 2, "a page stands above it")
    top = lambda: app.main.js("document.querySelector('.parked .pdf-stage-host').getBoundingClientRect().top")
    side.evaluate("(window.__at = null, document.addEventListener('mousemove', (e) => window.__at = e.clientY))")

    def stands_there():
        x, y = app.main.locate(".parked .pdf-stage-host", at=(0.5, 0.5))
        app.screen.move(x, y)
        app.screen.move(x + 3, y)
        time.sleep(0.2)
        height = app.main.js("document.querySelector('.parked .pdf-stage-host').getBoundingClientRect().height")
        at = side.evaluate("window.__at")
        return at is not None and abs(at - height / 2) < 4

    app.wait(stands_there, "the PDF lies over its box")
    was = top()
    for what in ("folded", "open again"):
        app.main.js("document.querySelector('.parked-name').click()")
        app.wait(lambda: abs(top() - was) > 10, f"the page above is {what}, and the box moves")
        was = top()
        app.wait(stands_there, f"{what}: the PDF has followed")


def test_the_questions_at_closing_come_with_a_pdf_open(apps):
    """the page hangs, and the window goes by his word; a page can't be saved, and to go back brings the window (N13, chapter 12)"""
    from test_crash import asks
    from test_windows import HANGS, answers_the_box

    app, graph = open_graph(apps, {JOURNAL: "- [Paper](../assets/Paper.pdf)\n- my note\n"}, {"assets/Paper.pdf": make_pdf(["Side one"])})
    folder = graph / "journals"

    def opens():
        in_text(app.main, "Paper")
        wait_pdf_text(app, wait_pdf(app, 1)[0], "Side one")

    opens()
    click_note_end(app, "my note")
    folder.chmod(0o500)
    try:
        app.type(" x")
        app.wait(lambda: "my note x" in rows(app.main), "it is there")
        app.main.close()
        app.wait(lambda: asks(app), "it asks before it ends")
        app.press("Return")
        app.wait(lambda: len(app.windows()) == 1 and not asks(app), "the window is there again")
        app.wait(lambda: "my note x" in rows(app.main), "with what was not saved")
    finally:
        folder.chmod(0o700)
    app.wait(lambda: "my note x" in app.read(JOURNAL), "now it is saved")
    if not pdf_pages(app):
        opens()
    app.main.js(HANGS)
    time.sleep(0.5)  # it does now
    app.main.close()
    time.sleep(1)
    answers_the_box(app, "shift+Tab", "Return")
    assert app.exit(20) == 0


def test_a_dialog_stands_in_the_middle_of_the_window(apps):
    """not in what a PDF beside it leaves free, where its right side was cut off; the PDF goes and comes back, with the keyboard if it had it"""
    app, _graph = open_graph(apps, {JOURNAL: "- [Paper](../assets/Paper.pdf)\n- my note\n"}, {"assets/Paper.pdf": make_pdf(["Sheet 1"])})
    in_text(app.main, "Paper")
    reader = wait_pdf(app, 1)[0]
    wait_pdf_text(app, reader, "Sheet 1")
    shown = lambda: reader.evaluate("document.visibilityState")
    app.wait(lambda: shown() == "visible", "the PDF is beside the note")
    click_note_end(app, "my note")
    for key in ("F1", "ctrl+comma"):
        app.press(key)
        app.wait(lambda: app.main.js("!!document.querySelector('.layer.dialog > .box')"), key)
        left, right, wide, needs, window = app.main.js("""(() => { const b = document.querySelector('.layer.dialog > .box'), r = b.getBoundingClientRect();
          return [r.left, innerWidth - r.right, b.clientWidth, b.scrollWidth, innerWidth]; })()""")
        assert abs(left - right) < 2 and left >= 8 and needs <= wide, (key, left, right, wide, needs, window)
        app.wait(lambda: shown() == "hidden", "the PDF would lie over it")
        app.press("Escape")
        app.wait(lambda: shown() == "visible", "it is back")
    app.press("ctrl+f")
    bar = """(() => { const a = document.querySelector('.find-bar')?.getBoundingClientRect(), b = document.querySelector('.pdf-view, .pdf-host')?.getBoundingClientRect();
      return a && b ? [a.right <= b.left || a.left >= b.right, a.width > 200] : null; })()"""
    app.wait(lambda: app.main.js(bar) == [True, True], "the bar that searches the notes stands beside the PDF")
    time.sleep(0.5)
    assert shown() == "visible"
    app.press("Escape")
    app.type("!")
    app.wait(lambda: "my note!" in app.read(JOURNAL), "one goes on writing")


def test_two_pdfs_in_two_splits(apps):
    """each lies over its own half, F6 goes from one to the other, and a key is for the one that has the keyboard"""
    app, _graph = open_graph(apps, {JOURNAL: "- [Paper](../assets/Paper.pdf)\n- my note\n"}, {"assets/Paper.pdf": make_pdf([f"Sheet {i}" for i in range(1, 6)])})
    in_text(app.main, "Paper")
    wait_pdf_text(app, wait_pdf(app, 1)[0], "Sheet 1")
    first = pdf_pages(app)[0]
    click_note_end(app, "my note")
    app.press("ctrl+w")
    app.wait(lambda: "my note" not in app.main.js("document.body.innerText"), "the note is closed")
    first.evaluate("[...document.querySelectorAll('.pdf-toolbar button')].find(b => b.getAttribute('aria-label').startsWith('Open a second')).click()")
    app.wait(lambda: len(pdf_pages(app)) == 2, "there are two")
    second = next(p for p in pdf_pages(app) if p.key != first.key)
    wait_pdf_text(app, second, "Sheet 1")
    boxes = lambda: app.main.js("[...document.querySelectorAll('.pdf-stage-host')].map(h => (({left, right, width}) => [left, right, width])(h.getBoundingClientRect()))")
    app.wait(lambda: len(boxes()) == 2 and boxes()[0][1] <= boxes()[1][0] + 1 and min(b[2] for b in boxes()) > 200, "side by side")
    has = lambda p: p.evaluate("document.hasFocus()")
    app.screen.click(*app.main.locate(".pdf-stage-host", nth=0, at=(0.5, 0.6)))
    app.wait(lambda: has(first) != has(second), "one of them has the keyboard")
    one, other = (first, second) if has(first) else (second, first)
    for there in (other, one, other):
        app.press("F6")
        app.wait(lambda: has(there), "F6 goes to the other")
    app.press("ctrl+End")
    wait_pdf_page(app, other, 5)
    assert one.evaluate("document.querySelector('.pdf-page-input').value") == "1"
    app.press("ctrl+w")
    app.wait(lambda: len(pdf_pages(app)) == 1, "the one with the keyboard is closed")
    assert pdf_pages(app)[0].key == one.key


def test_a_pdf_hears_the_keys_that_the_user_chose(apps):
    """one table of keys for the notes and the PDF, also on a keyboard without Latin letters; what is typed in Find goes on there"""
    config = {"logseq/config.edn": '{:shortcuts {:go/electron-jump-to-the-next "mod+j" :pdf/zoom-in "alt+i"}}\n'}
    text = {JOURNAL: "- [Paper](../assets/Paper.pdf)\n- my note\n"}
    app, _graph = open_graph(apps, {**text, **config}, {"assets/Paper.pdf": make_pdf(["alpha one", "alpha two"])})
    in_text(app.main, "Paper")
    reader = wait_pdf(app, 1)[0]
    wait_pdf_text(app, reader, "alpha one")
    click_pdf(app)
    app.wait(lambda: reader.evaluate("document.hasFocus()"), "the PDF has the keyboard")
    zoom = lambda: int(reader.evaluate("document.querySelector('.pdf-zoom-readout').textContent").rstrip("%"))
    was = zoom()
    app.press("alt+i")
    app.wait(lambda: zoom() > was, "his own key makes it larger")
    larger = zoom()
    app.press("ctrl+minus")
    app.wait(lambda: zoom() < larger, "and Ctrl+- smaller")
    found = lambda: reader.evaluate("document.querySelector('.pdf-find-bar').hidden ? '' : document.querySelector('.pdf-find-bar').textContent + '|' + document.querySelector('.pdf-find-bar input').value")
    app.press("ctrl+f")
    app.type("alph")
    app.wait(lambda: "|alph" in found() and "of 2" in found().replace("/", "of"), "it finds two")
    first = found()
    app.press("ctrl+j")
    app.wait(lambda: found() != first, "his own key goes to the next")
    app.type("a")
    app.wait(lambda: found().endswith("|alpha"), "he is still in the field")
    app.press("Escape")
    app.wait(lambda: found() == "", "it is closed")
    app.screen.layout("ru")
    for key, down in ((37, True), (41, True), (41, False), (37, False)):  # Ctrl and the key of F
        app.screen._key(key, down)
    x11.L.XSync(app.screen.x.d, 0)
    app.wait(lambda: found() != "", "Find opens")
    assert rows(app.main)[1] == "my note"


def test_a_pdf_speaks_the_language_of_the_window(apps):
    """a language chosen while a PDF is open holds in it at once, and in the next one"""
    from test_settings import press, show

    app, _graph = open_graph(apps, {JOURNAL: "- [Paper](../assets/Paper.pdf)\n"}, {"assets/Paper.pdf": make_pdf(["alpha one"])})
    in_text(app.main, "Paper")
    reader = wait_pdf(app, 1)[0]
    wait_pdf_text(app, reader, "alpha one")
    lang = lambda p: p.evaluate("document.documentElement.lang")
    assert lang(reader) == "en"
    show(app, app.main)
    press(app.main, "Language", "简体中文")
    app.wait(lambda: lang(reader) == "zh-CN", "the open one")
    app.press("Escape")
    reader.evaluate("[...document.querySelectorAll('.pdf-toolbar button')].at(-2).click()")
    app.wait(lambda: len(pdf_pages(app)) == 2, "another one")
    app.wait(lambda: all(lang(p) == "zh-CN" for p in pdf_pages(app)), "and the next")


def test_what_is_typed_right_behind_a_command_goes_where_it_leads(apps):
    """no key is lost between the note, the PDF and its field, however fast one types"""
    app, _graph = open_graph(apps, {JOURNAL: "- [Paper](../assets/Paper.pdf)\n- my note\n"}, {"assets/Paper.pdf": make_pdf(["alpha one", "alpha two"])})
    in_text(app.main, "Paper")
    reader = wait_pdf(app, 1)[0]
    wait_pdf_text(app, reader, "alpha one")
    click_note_end(app, "my note")
    field = lambda: reader.evaluate("document.querySelector('.pdf-find-bar input').value")
    note = "my note"
    for n in range(12):
        app.press("F6", "ctrl+f", "ctrl+a")
        app.type(f"alpha{n}")
        app.press("F6")
        app.type("x")
        note += "x"
        app.wait(lambda: note in rows(app.main), f"{n}: the letter behind F6 is in the note")
        app.wait(lambda: field() == f"alpha{n}", f"{n}: and the word in the field")


def test_a_link_to_a_page_opened_in_another_tab_leaves_the_first_reader_where_it_is(apps):
    sheets = make_pdf([f"Sheet {i}" for i in range(1, 9)])
    app, _graph = open_graph(apps, {JOURNAL: "- [Paper](../assets/Paper.pdf)\n- [Fifth](../assets/Paper.pdf#page=5)\n- [Third](../assets/Paper.pdf#page=3)\n- my note\n"}, {"assets/Paper.pdf": sheets})
    w = app.main
    in_text(w, "Paper")
    first = wait_pdf(app, 1)[0]
    wait_pdf_text(app, first, "Sheet 1")
    in_text(w, "Fifth", button=2)
    in_text(w, "Third", button=2)
    app.wait(lambda: w.js("document.querySelectorAll('.split:first-of-type [role=tab]').length") == 3, "two tabs more")
    time.sleep(1)
    assert first.evaluate("document.querySelector('.pdf-page-input').value") == "1"
    goes_to = lambda nth: w.js(f"document.querySelectorAll('.split:first-of-type [role=tab]')[{nth}].click()")  # a reader has the focus
    # the same file twice: each tab leads to its own page of it
    for nth, page in ((1, 5), (2, 3)):
        before = {p.key for p in pdf_pages(app)}
        goes_to(nth)
        app.wait(lambda: any(p.key not in before for p in pdf_pages(app)), "a reader of its own")
        wait_pdf_page(app, next(p for p in pdf_pages(app) if p.key not in before), page)
    assert first.evaluate("document.querySelector('.pdf-page-input').value") == "1"
    # and one that is open already goes there
    goes_to(0)
    in_text(w, "Fifth")
    wait_pdf_page(app, first, 5)
