"""Sound, film and remote players in their rows (03)."""
import math
import os
import pathlib
import shutil
import subprocess
import wave

import pytest
from tinekit import *

pytestmark = pytest.mark.needs("window")


def player(apps, text, repeats=1, **env):
    graph = pathlib.Path(apps.graph({JOURNAL: text + "\n- here\n"}))
    assets = graph / "assets"
    assets.mkdir(exist_ok=True)
    with wave.open(str(assets / "a.wav"), "wb") as out:
        out.setparams((1, 1, 8000, 0, "NONE", ""))
        sample = bytes(int(128 + 80 * math.sin(i / 5) * math.cos(i / 2000)) for i in range(96000))
        for _ in range(repeats):
            out.writeframes(sample)
    (assets / "bad.mp4").write_bytes(b"broken")
    if "film.webm" in text:
        movie(assets / "film.webm")
    app = boot(apps, graph, **env)
    app.wait(lambda: "here" in rows(app.main), "the note")
    return app


def write_here(w):
    in_text(w, "here", at=(.5, .5))
    w.press("End")


def measured(app, selector):
    app.wait(lambda: app.main.js(f"""(() => {{
      const panel = document.querySelector('{selector}')?.closest('.player');
      return !!panel && panel.offsetHeight > 26 && panel.closest('.slot').offsetHeight === panel.offsetHeight;
    }})()"""), "the editor has allowed the player its height")


def test_sound(apps):
    source = "hear ![](../assets/a.wav) now"
    app = player(apps, "- " + source)
    w = app.main
    app.wait(lambda: w.js("!!document.querySelector('.slot audio') || !!document.querySelector('.slot button')"), "a player")
    if not w.js("!!document.querySelector('.slot audio')"):
        assert "Open in the system" in w.js("document.querySelector('.slot').innerText")
        pytest.skip("WebKit refused WAV")
    w.js("(() => {window.track=document.querySelector('.slot audio'); return true;})()")
    app.wait(lambda: w.js("track.error || track.duration === 12"), "the WAV duration or codec error")
    if w.js("!!track.error"):
        assert "Open in the system" in w.js("document.querySelector('.slot').innerText")
        pytest.skip("WebKit refused WAV")
    w.click(".slot button", text="Larger player")
    app.wait(lambda: w.js("document.querySelector('.slot canvas')?.offsetWidth > 320"), "wave form")
    app.wait(lambda: w.js("document.querySelector('canvas').getContext('2d').getImageData(20,70,1,1).data[3] > 0"), "drawn sound")
    w.click(".slot button", text="+5")
    app.wait(lambda: w.js("track.currentTime >= 4.9"), "forward five seconds")
    w.click(".slot button", text="−5")
    app.wait(lambda: w.js("track.currentTime < .1"), "back five seconds")
    w.click(".slot audio", at=(0.095, 0.5))
    app.wait(lambda: w.js("!track.paused && track.currentTime > .1"), "playing")
    end_of(w, "now")
    w.click(".slot audio", at=(0.095, 0.5))
    app.wait(lambda: w.js("track.paused"), "stopped by a press")
    w.click(".slot audio", at=(0.095, 0.5))
    app.wait(lambda: w.js("!track.paused"), "playing again")
    app.type(" again")  # the press took no key from the note
    has(app, [source + " again", "here"])
    assert w.js("track.isConnected && !track.paused")
    w.click(".slot select")
    app.press("Down", "Return")
    app.wait(lambda: w.js("track.playbackRate > 1"), "faster")
    if folder := os.environ.get("PICTURES"):
        app.picture(pathlib.Path(folder, "sound.png"))


def test_large(apps):
    # More than one 4 MiB response. WebKit used to see the end of the first as EOF.
    app = player(apps, "- ![](../assets/a.wav)", repeats=60)
    w = app.main
    app.wait(lambda: w.js("document.querySelector('audio')?.duration === 720"), "all twelve minutes")
    w.click(".slot button", text="Larger player")
    app.wait(lambda: w.js("document.querySelector('canvas').getContext('2d').getImageData(790,70,1,1).data[3] > 0"), "drawn to the end")
    w.click(".slot canvas", at=(.95, .5))
    app.wait(lambda: w.js("document.querySelector('audio').currentTime > 670"), "past the first part")


def test_goes_on_playing_out_of_sight(apps):
    app = player(apps, "- ![](../assets/a.wav)\n" + "".join(f"- note {i}\n" for i in range(80)), repeats=10)
    w = app.main

    def scrolled(notches, seen, what):
        def there():
            if w.js(seen):
                return True
            w.wheel(notches, ".split .column")
        app.wait(there, what)

    # the app opens at the end of today
    top = "document.querySelector('.cm-scroller').scrollTop === 0"
    scrolled(-20, f"{top} && document.querySelector('.slot audio')?.duration === 120", "the recording")
    w.js("(() => {window.track = document.querySelector('audio'); return true;})()")
    w.click(".slot audio", at=(0.06, 0.5))
    app.wait(lambda: w.js("track.currentTime > .1"), "playing")
    away = "!!track.closest('.playing') && !track.closest('.slot')"
    scrolled(20, away, "at the foot of the window")
    end_of(w, w.js("""[...document.querySelectorAll('.cm-line')].find(l => { const y = l.getBoundingClientRect().top;
        return y > 200 && y < 400; }).textContent.trim()"""))
    app.type(" and there")
    app.wait(lambda: " and there" in app.read(JOURNAL), "written while it plays")
    then = w.js("track.currentTime")
    app.wait(lambda: w.js(f"!track.paused && track.currentTime > {then}"), "it goes on")
    scrolled(-20, f"{top} && !!track.closest('.slot') && !document.querySelector('.playing')", "back in its row")
    assert not w.js("track.paused")
    scrolled(20, away, "away again")
    w.click(".playing > div > button")
    app.wait(lambda: w.js("track.paused && !document.querySelector('.playing')"), "stopped")
    then = w.js("track.currentTime")
    scrolled(-20, f"{top} && document.querySelector('.slot audio')?.currentTime === {then}", "it stands where he stopped it")


def test_each_graph_has_its_own(apps, tmp_path):
    """one name, one way from the folder, two graphs in one process"""
    from test_graphs import make_graph, open_via_dialog
    text = "- ![](../assets/a.wav)\n- here\n"
    app = player(apps, text)
    beta = make_graph(tmp_path, "beta", {JOURNAL: text})
    (beta / "assets").mkdir()
    with wave.open(str(beta / "assets/a.wav"), "wb") as out:
        out.setparams((1, 1, 8000, 0, "NONE", ""))
        out.writeframes(bytes([128, 200]) * 100000)
    first = app.main
    second = app.new_window(lambda: open_via_dialog(app, first, beta, new_window=True))
    long = "document.querySelector('audio')?.duration"
    app.wait(lambda: first.js(long) == 12, "its own in the first")
    app.wait(lambda: second.js(long) == 25, "its own in the second")


def test_broken(apps):
    app = player(apps, "- ![](../assets/bad.mp4)")
    app.wait(lambda: app.main.js("document.querySelector('.slot button')?.textContent.includes('Open in the system') && !document.querySelector('.slot video')"), "system player")


def test_stills(apps):
    app = player(apps, '- {{youtube abcdefghijk}}\n- {{vimeo 12345}}\n- {{bilibili BV1234567890}}\n'
                       '- {{video https://www.loom.com/share/abcdef}}\n- <iframe src="https://example.org/"></iframe>')
    measured(app, ".screen")
    if folder := os.environ.get("PICTURES"):
        app.picture(pathlib.Path(folder, "stills.png"))
    assert app.main.js("!document.querySelector('iframe')")
    for site in ["YouTube", "Vimeo", "Bilibili", "Loom", "example.org"]:
        assert site in app.main.js("document.querySelector('.cm-content').innerText")


def test_paste(apps):
    from test_files import clip
    app = player(apps, "- first")
    write_here(app.main)
    url = "https://youtu.be/abcd1234567"
    clip(app, text_plain=url)
    app.press("ctrl+v")
    has(app, ["first", "here{{video " + url + "}}"])
    app.press("ctrl+z")
    has(app, ["first", "here"])
    app.type("x")
    has(app, ["first", "herex"])
    from test_settings import show, look, press
    w = app.main
    show(app, w, "video players")
    setting = "Video players on paste"
    app.wait(lambda: setting in look(w), "the paste setting")
    press(w, setting)
    app.wait(lambda: look(w).get(setting) == "false", "plain address")
    w.press("Escape")
    end_of(w, "herex")
    clip(app, text_plain=url)
    app.press("ctrl+v")
    has(app, ["first", "herex" + url])


@pytest.fixture
def site():
    from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
    import threading
    seen = []

    class Site(BaseHTTPRequestHandler):
        def do_GET(self):
            seen.append(self.path.split("?")[0])
            self.send_response(200)
            self.send_header("Content-Type", "text/html")
            self.end_headers()
            if self.path.startswith("/embed/"):
                self.wfile.write(b"""<script>
                addEventListener('message', e => {
                  const call = JSON.parse(e.data);
                  if (call.event === 'listening') parent.postMessage(JSON.stringify({
                    event:'infoDelivery',info:{playerState:1,currentTime:37.5}}),'*');
                  if (call.func === 'seekTo') new Image().src='/jump/'+call.args[0];
                });
                </script>""")
            elif self.path == "/page":
                self.wfile.write(b"""<script>
                (async () => {
                  let parentBlocked=false, fileBlocked=false, commandBlocked=false;
                  try { void parent.document.body; } catch { parentBlocked=true; }
                  try { await window.__TAURI_INTERNALS__.invoke('last_cut'); } catch { commandBlocked=true; }
                  try { const r=await fetch('FILE'); fileBlocked=!r.ok; } catch { fileBlocked=true; }
                  let streamBlocked=false;
                  try { const r=await fetch('STREAM'); streamBlocked=!r.ok; } catch { streamBlocked=true; }
                  try { top.location.href='/escaped'; } catch {}
                  const blocked=!window.open('/popup');
                  new Image().src='/result/'+[parentBlocked,commandBlocked,fileBlocked,streamBlocked,blocked].join(',');
                })();
                </script>""".replace(b"FILE", self.server.asset.encode()).replace(b"STREAM", self.server.stream.encode()))

    with ThreadingHTTPServer(("127.0.0.1", 0), Site) as server:
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            yield server, seen
        finally:
            server.shutdown()
            thread.join()


def test_isolated(apps, site):
    server, seen = site
    frame = '<iframe src="https://player.invalid/page"></iframe>'
    audio = "![](../assets/a.wav)"
    app = player(apps, f"- {frame}\n- {audio}", TINE_TEST_PLAYER=server.server_port)
    measured(app, "audio")
    server.stream = app.wait(lambda: app.main.js("document.querySelector('audio')?.currentSrc"), "local stream")
    # A real, versioned address. The child has no file access even with the whole address.
    from test_pictures import version
    import urllib.error, urllib.request
    for origin in [None, "http://127.0.0.1:%d" % server.server_port, "https://example.org"]:  # a page in his browser, another program
        with pytest.raises(urllib.error.HTTPError):
            urllib.request.urlopen(urllib.request.Request(server.stream, headers={"Origin": origin} if origin else {}))
    server.asset = "tine-file://localhost/assets/a.wav?" + version(pathlib.Path(app.graph, "assets/a.wav"))
    measured(app, ".screen")
    assert not seen
    app.main.click(".slot button", text="player.invalid")
    app.wait(lambda: any(p.startswith("/result/") for p in seen), "sandbox report")
    assert seen == ["/page", "/result/true,true,true,true,true"]
    write_here(app.main)
    app.type("!")
    has(app, [frame, audio, "here!"])


def test_a_recording_on_the_web(apps, site):
    """Its bare address stands there with its name, and is fetched when it is pressed."""
    server, seen = site
    address = "https://player.invalid/a%20talk.mp3"
    app = player(apps, f"- {address}", TINE_TEST_PLAYER=server.server_port)
    measured(app, ".screen")
    assert not seen
    app.main.click(".slot button", text="a talk.mp3")
    app.wait(lambda: "/a%20talk.mp3" in seen, "the recording is fetched")
    write_here(app.main)
    app.type("!")
    has(app, [address, "here!"])


def test_timestamp(apps, site):
    from test_where import command
    server, seen = site
    movie, stamp = "{{youtube abcd1234567}}", "{{youtube-timestamp 12}}"
    app = player(apps, f"- {movie}\n- {stamp}", TINE_TEST_PLAYER=server.server_port)
    w = app.main
    measured(app, ".screen")
    assert not seen
    w.click(".slot button", text="YouTube")
    app.wait(lambda: "/embed/abcd1234567" in seen, "the player loaded")
    write_here(w)
    command(app, w, "youtube timestamp", "Insert YouTube timestamp")
    has(app, [movie, stamp, "here{{youtube-timestamp 37}}"])
    app.press("ctrl+z")
    has(app, [movie, stamp, "here"])
    app.type("!")
    has(app, [movie, stamp, "here!"])
    w.click(".slot button", text="0:12")
    app.wait(lambda: "/jump/12" in seen, "the video seeks")


def movie(path):
    if shutil.which("ffmpeg"):
        subprocess.run(["ffmpeg", "-loglevel", "error", "-f", "lavfi", "-i", "color=red:s=320x180:d=2",
                        "-threads", "1", str(path)], check=True)
        return
    # WebKitGTK also brings GStreamer on machines without ffmpeg or gst-launch.
    import ctypes as c
    try:
        gst = c.CDLL("libgstreamer-1.0.so.0")
    except OSError:
        pytest.skip("no encoder")
    gst.gst_init(None, None)
    for call in [gst.gst_parse_launch, gst.gst_element_get_bus, gst.gst_bus_timed_pop_filtered]:
        call.restype = c.c_void_p
    pipeline = f'videotestsrc num-buffers=20 pattern=red ! video/x-raw,width=320,height=180 ! vp8enc threads=1 ! webmmux ! filesink location="{path}"'
    error = c.c_void_p()
    pipe = c.c_void_p(gst.gst_parse_launch(pipeline.encode(), c.byref(error)))
    if error or not pipe:
        pytest.skip("no WebM encoder")
    bus = c.c_void_p(gst.gst_element_get_bus(pipe))
    try:
        gst.gst_element_set_state(pipe, 4)
        assert gst.gst_bus_timed_pop_filtered(bus, c.c_uint64(5_000_000_000), 1)
    finally:
        gst.gst_element_set_state(pipe, 1)
        gst.gst_object_unref(bus)
        gst.gst_object_unref(pipe)


def test_movie(apps):
    source = 'see ![](../assets/film.webm){:width 320} today'
    app = player(apps, "- " + source)
    w = app.main
    app.wait(lambda: w.js("document.querySelector('video')?.videoWidth === 320"), "WebM frame")
    measured(app, "video")
    write_here(w)
    w.drag(".slot .grip", {"selector": ".slot", "at": (0.5, 0.95)})
    app.wait(lambda: '%"}' in app.read(JOURNAL), "width is written")
    assert w.js("document.querySelector('video').offsetWidth < 220")
    app.press("ctrl+z")
    has(app, [source, "here"])
    app.type("!")
    has(app, [source, "here!"])
