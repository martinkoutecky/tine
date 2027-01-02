"""Pictures of the graph, in the text (chapter 03)."""
import json, os, pathlib, struct, zlib

import pytest

from tinekit import *

pytestmark = pytest.mark.needs("window")

PICTURES = """Array.from(document.querySelectorAll('.cm-content .slot'), s => { const p = s.querySelector('img');
  return p ? [p.naturalWidth, p.naturalHeight, Math.round(s.getBoundingClientRect().height)] : s.innerText })"""


def png(width, height, colour=(200, 60, 40)):
    def part(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    lines = (b"\0" + bytes(colour) * width) * height
    head = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + part(b"IHDR", head) + part(b"IDAT", zlib.compress(lines)) + part(b"IEND", b"")


def version(path):
    """as it stands in the address of a file"""
    stat = path.stat()
    return f"{stat.st_size}-{stat.st_mtime_ns}"


def with_pictures(apps, journal, pictures):
    graph = pathlib.Path(apps.graph({JOURNAL: journal}))
    for name, data in pictures.items():
        path = graph / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
    app = boot(apps, graph)
    app.wait(lambda: rows(app.main), "today is shown")
    return app


def on_the_screen(app, colour, count):
    """so many points of the real screen have this colour: what the page says of itself is no proof"""
    def points():
        path = pathlib.Path(app.graph).parent / "screen.png"
        app.picture(path)
        data = path.read_bytes()
        width, height = struct.unpack(">II", data[16:24])
        at, packed = 8, b""
        while at < len(data):
            length, kind = struct.unpack(">I4s", data[at:at + 8])
            packed += data[at + 8:at + 8 + length] if kind == b"IDAT" else b""
            at += length + 12
        raw, step = zlib.decompress(packed), width * 3 + 1
        assert len(raw) == step * height
        lines = [raw[y * step + 1:(y + 1) * step] for y in range(height)]
        return sum(line[x:x + 3] == bytes(colour) for line in lines for x in range(0, width * 3, 3))

    app.wait(lambda: abs(points() - count) <= count * 0.02, f"{count} points of {colour} on the screen")


def pictures(app, wanted):
    expect(app, lambda: app.main.js(PICTURES), wanted, "the pictures")


def test_a_picture_among_the_words(apps):
    source = "see ![the plan](../assets/in/a%20b.png) today"
    app = with_pictures(apps, f"- {source}\n- second\n", {"assets/in/a b.png": png(300, 200)})
    pictures(app, [[300, 200, 200]])
    on_the_screen(app, (200, 60, 40), 300 * 200)
    if folder := os.environ.get("PICTURES"):
        app.picture(pathlib.Path(folder, "picture.png"))
    end_of(app.main, "second")
    app.type(" row")
    pictures(app, [[300, 200, 200]])
    end_of(app.main, "today")
    app.type(" and here")  # beside it the picture stays
    pictures(app, [[300, 200, 200]])
    has(app, [f"{source} and here", "second row"])
    app.press("ctrl+z")
    pictures(app, [[300, 200, 200]])


def test_as_large_as_the_text_says(apps):
    said = ['{:width 150}', '{:height 50, :width 600}', '{:height 50}', '{:width "50%"}', '{:width 5000}']
    app = with_pictures(apps, "".join(f"- ![](../assets/a.png){size}\n" for size in said) + "- last\n", {"assets/a.png": png(300, 200)})
    sizes = """(() => { const all = [...document.querySelectorAll('.cm-content .slot img')].map(p => p.getBoundingClientRect());
      const room = document.querySelector('.cm-content .slot').parentElement; const style = getComputedStyle(room);
      const wide = room.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
      return all.map(({ width, height }, i) => [i < 3 ? Math.round(width) : Math.round(100 * width / wide), Math.round(100 * width / height)]) })()"""
    expect(app, lambda: app.main.js(sizes), [[150, 150], [600, 150], [75, 150], [50, 150], [100, 150]], "width, or part of the row, and shape")
    if folder := os.environ.get("PICTURES"):
        app.picture(pathlib.Path(folder, "sizes.png"))


def test_the_text_of_a_picture_can_be_changed(apps):
    app = with_pictures(apps, "- ![](../assets/a.png)\n- second\n", {"assets/a.png": png(300, 200), "assets/ab.png": png(100, 50)})
    pictures(app, [[300, 200, 200]])
    end_of(app.main, "second")
    app.press("Up", "End")
    pictures(app, [])
    app.press(*["Left"] * 5)
    app.type("b")
    app.press("Down")
    pictures(app, [[100, 50, 50]])
    has(app, ["![](../assets/ab.png)", "second"])


def test_a_drawing(apps):
    """an SVG is drawn, and nothing in it runs"""
    drawing = """<svg xmlns='http://www.w3.org/2000/svg' width='120' height='80'><rect id='r' width='120' height='80' fill='rgb(20,140,90)'/>
      <script>document.getElementById('r').setAttribute('fill', 'rgb(200,60,40)')</script></svg>"""
    app = with_pictures(apps, "- ![plan](../assets/plan.drawio.svg)\n- last\n", {"assets/plan.drawio.svg": drawing.encode()})
    pictures(app, [[120, 80, 80]])  # before the click: the rows below it move down when it comes
    end_of(app.main, "last")
    pictures(app, [[120, 80, 80]])
    on_the_screen(app, (20, 140, 90), 120 * 80)


def test_what_is_no_picture_of_the_graph_is_not_shown(apps):
    outside = "- ![out](../assets/out.png)\n- ![none](../assets/none.png)\n- ![](../assets/broken.png)\n- ![up](../assets/../../secret.png)\n- ![page](../assets/a.html)\n- last\n"
    graph = pathlib.Path(apps.graph({JOURNAL: outside}))
    (graph / "assets").mkdir(exist_ok=True)
    (graph.parent / "secret.png").write_bytes(png(30, 20))
    (graph / "assets/out.png").symlink_to("../../secret.png")
    (graph / "assets/broken.png").write_bytes(b"no picture")
    (graph / "assets/a.html").write_text("<p>a page")
    app = boot(apps, graph)
    pictures(app, ["out", "none", "broken.png", "up"])
    where = {way: (graph / way).resolve() for way in ["assets/a.html", "pages/a.md", "../secret.png", "assets/../../secret.png"]}
    versions = {way: version(path) if path.exists() else "1-1" for way, path in where.items()}
    app.main.js("""window.asked = {}; for (const way of ['assets/a.html', 'pages/a.md', '../secret.png', 'assets/../../secret.png']) {
      const i = new Image(); i.onload = () => { asked[way] = 'shown' }; i.onerror = () => { asked[way] = 'no' };
      i.src = 'tine-file://localhost/' + encodeURIComponent(way) + '?' + versions[way] }""".replace("versions", json.dumps(versions)))
    app.wait(lambda: len(app.main.js("window.asked")) == 4, "all have an answer")
    assert set(app.main.js("window.asked").values()) == {"no"}


def test_a_picture_that_another_program_changes(apps):
    """it shows anew by itself, wherever it is shown; one that comes later appears, one that goes is missed"""
    app = with_pictures(apps, "- ![a](../assets/a.png)\n- ![a](../assets/a.png)\n- ![b](../assets/b.png)\n- last\n", {"assets/a.png": png(300, 200)})
    pictures(app, [[300, 200, 200], [300, 200, 200], "b"])
    assets = pathlib.Path(app.graph) / "assets"
    (assets / "new").write_bytes(png(120, 90, (20, 140, 90)))
    os.replace(assets / "new", assets / "a.png")  # as a program does that saves safely
    pictures(app, [[120, 90, 90], [120, 90, 90], "b"])
    on_the_screen(app, (20, 140, 90), 2 * 120 * 90)
    (assets / "a.png").write_bytes(png(60, 40))  # and as others do, into the old file
    pictures(app, [[60, 40, 40], [60, 40, 40], "b"])
    (assets / "b.png").write_bytes(png(50, 30))
    pictures(app, [[60, 40, 40], [60, 40, 40], [50, 30, 30]])
    os.unlink(assets / "a.png")
    pictures(app, ["a", "a", [50, 30, 30]])


def test_a_file_in_parts(apps):
    """what a player or a reader asks of an address: any part, and never one of another version"""
    film = bytes(range(256)) * 64
    app = with_pictures(apps, "- first\n", {"assets/film.mp4": film})
    address = "tine-file://localhost/assets%2Ffilm.mp4?" + version(pathlib.Path(app.graph) / "assets/film.mp4")

    def ask(name, address, range_):
        app.main.js(f"""window.part = null; (async () => {{ const a = await fetch({json.dumps(address)}, {{ headers: {json.dumps({"range": range_} if range_ else {})} }});
          window.part = {{ of: {json.dumps(name)}, status: a.status, range: a.headers.get('content-range'), bytes: [...new Uint8Array(await a.arrayBuffer())] }} }})().catch(e => window.part = {{ of: {json.dumps(name)}, failed: `${{e}}` }})""")
        app.wait(lambda: app.main.js("window.part?.of") == name, name)
        answer = app.main.js("window.part")
        assert "failed" not in answer, answer
        return answer["status"], answer["range"], bytes(answer["bytes"])

    size = len(film)
    assert ask("a part", address, "bytes=300-309") == (206, f"bytes 300-309/{size}", film[300:310])
    assert ask("the end", address, "bytes=-5") == (206, f"bytes {size - 5}-{size - 1}/{size}", film[-5:])
    assert ask("beyond", address, f"bytes={size}-") == (416, f"bytes */{size}", b"")
    assert ask("whole", address, None) == (200, None, film)
    (pathlib.Path(app.graph) / "assets/film.mp4").write_bytes(film[:4000])
    assert ask("changed", address, "bytes=300-309")[0] == 404


def test_a_file_is_brought(apps):
    """bytes from the window into the graph: whole, under a free name, or not at all"""
    app = with_pictures(apps, "- first\n", {"assets/a b.bin": b"mine"})
    assets = pathlib.Path(app.graph) / "assets"
    bring = """window.brought = null; (async () => {
      const piece = (number, bytes, headers) => __TAURI_INTERNALS__.invoke('bring', new Uint8Array(bytes).buffer, { headers: { 'tine-number': `${number}`, ...headers } });
      const name = { 'tine-name': encodeURIComponent('%s') }, last = { 'tine-last': '1' };
      window.brought = await (async () => { %s })() })().catch(e => window.brought = { failed: `${e}` })"""

    def brought(name, how):
        app.main.js(bring % (name, how))
        app.wait(lambda: app.main.js("window.brought") is not None, "an answer")
        return app.main.js("window.brought")

    big = "Array.from({ length: 1 << 20 }, (_, i) => i % 251)"
    assert brought("a b.bin", f"await piece(1, {big}, name); await piece(1, {big}, {{}}); return piece(1, [1, 2, 3], last)") == "assets/a b_2.bin"
    million = bytes(i % 251 for i in range(1 << 20))
    assert (assets / "a b_2.bin").read_bytes() == million * 2 + b"\1\2\3"
    assert (assets / "a b.bin").read_bytes() == b"mine"
    assert brought("empty ž.txt", "return piece(2, [], { ...name, ...last })") == "assets/empty ž.txt"
    assert (assets / "empty ž.txt").read_bytes() == b""
    # a page that dies in the middle leaves nothing, and stands in nobody's way
    assert brought("half.bin", f"return [await piece(3, {big}, name)]") == [None]
    app.main.js("(window.isOld = true, location.reload())")
    app.wait(lambda: app.main.js("!window.isOld") and rows(app.main), "the page is there again")
    assert brought("next.bin", "return piece(1, [7], { ...name, ...last })") == "assets/next.bin"
    assert sorted(p.name for p in assets.iterdir()) == ["a b.bin", "a b_2.bin", "empty ž.txt", "next.bin"]
