# Tests in the real app

Drives a Tauri app on Linux: its own screen (Xvfb and openbox), real keys, clicks, drags and pastes through the X server, and the page read through WebKit's remote inspector. It knows nothing of the app inside.

    tests/app/run                    # builds probe/ and runs the driver's own tests, through bin/build
    tests/app/run -k drag -x         # pytest arguments
    REPEAT=10 tests/app/run -q       # 10 times in a row, stops at the first failure; more in pieces, when nobody waits

## Which WebKit

`tests/app/webkit` alone says it: that of Debian 13 on a fixed day, unpacked into `.toolchain/` (0.8 GB, fetched once on each computer, about 20 s, signatures checked). Only the app has it; the screen, the input methods and the command line are this computer's. Each run ends with the line `with WebKitGTK ...`, and `scratch/join/window.jsonl` and `beside.jsonl` have it as `webkit`. `APP_WEBKIT=system` before a command takes this computer's own (2.50.6, which computes wrongly now and then): once for a build that goes out (`bin/release`), and for everything that measures time.

## On Wayland

    APP_SCREEN=wayland TINE_BIN=/path/tine-next tests/app/thread/run tests/app/thread/test_czech.py

`APP_SCREEN=wayland` puts each app on a screen of Plasma's own compositor (KWin of Debian 13, fetched as above into a folder of its own, 1 GB with the rest) instead of Xvfb and openbox: `wayland.py` has the same hands and eyes as `x11.py`. All of it once for each build that somebody gets, and not in the trains: `APP_SCREEN=wayland TINE_BIN=... tests/app/thread/run 1` to `8`.

- Keys and the mouse go in where KWin takes them from a real keyboard and mouse. What a key means is said by KWin's layout: `app.screen.layout("cz", "qwerty")`; `conf["screen"] = {"scale": 1.5, "input_method": "unikey"}` for a scale and for fcitx5.
- Only there: `thread/test_wayland.py` (an input method that the compositor stands between, other real programs, two scales). Only on X: `thread/test_composition.py` and `test_order.py` (ibus as X gives it).
- Not there: a real touch pad, a graphics card, the portals of Plasma, a newer KWin than 6.3.6.

## The short run of a train

A train that changes the window runs some of these tests beside its Rust tests, on the second computer: `bin/join` asks, `bin/window` runs, and **`short.py` alone says which**, by what changed. A new file of `thread/` gets its row there (or a reason not to run) in time: runs name it until then. A renamed test needs its new name there, else the run is red. A test joins the short run after ten runs in a row under load; one that fails by chance moves to `UNSTEADY` with what was seen. A red test names the folder with its picture and log (`scratch/join/train/target/window-failures/`). Each run writes a line into `scratch/join/window.jsonl`: what it took, what was red, and whether nothing else was (`nothing_else_red`: what the Rust tests would have let through).

## Tine itself: `thread/`

    tests/app/thread/run 1           # builds Tine and runs the first part: compositions, command line; each part about 3 minutes
    tests/app/thread/run 2           # windows, other programs
    tests/app/thread/run 3           # crashes, runs by chance
    tests/app/thread/run 4           # keys that wait for a late answer, blocks moved by key
    tests/app/thread/run 8           # every command in every kind of place (test_everywhere.py): half an hour
    SEEDS=0:20 STEPS=20 tests/app/thread/run tests/app/thread/test_lived.py   # days by chance: a window that has lived shows the same as one just opened
    tests/app/thread/run -k s001     # one situation of situations.md, by its number
    tests/app/thread/run tests/app/thread/test_windows.py -k tab     # one file, one test

`thread/tinekit.py` has what the tests of Tine share: `start(apps, "- one\n")` (an app with this journal today), `rows(window)` (the lines one sees), `has(app, [...])` (what stands in the file, as an outline), `end_of(window, "text")` (cursor there), `write` (as another program would), `cli` (the command line), `notices`. The switches of a debug build are in `NEEDS.md`. A test that needs something the program doesn't offer yet is skipped and says so (`offers.py`).

`TINE_BIN=/path/tine-next` before the command runs a program that is built already; the file must lie outside this folder. The driver below is the same for all apps.

## A test

```python
TINE = {"cmd": ["/path/to/tine-next", "{graph}"],                       # {graph}: the folder
        "ready": "document.querySelector('[data-ready]')"}        # JavaScript, true once a person could begin; 'env': {} and 'before': [] too

def test_typed_text_is_in_the_file(apps):                          # the fixture of conftest.py
    app = apps.start(TINE, apps.graph({"pages/a.md": "- one\n"}))
    app.click(text="one", at=(1, 0.5))                             # right edge of the word; or a CSS selector
    app.press("Enter")
    app.type("two ž")
    app.wait(lambda: app.read("pages/a.md") == "- one\n- two ž\n", "the file has it")
```

The app must be a build with developer tools (a debug build, or `tauri/devtools`): without them there is no inspector.

## What there is

| | |
|---|---|
| start | `apps.start(conf, graph, home=None, ready=True)`, `apps.graph({path: text})`, `apps.home()` (share one between two processes of one user) |
| windows | `app.main`, `app.windows()`, `app.new_window(lambda: app.press("ctrl+n"))`, `window.title`, `window.activate()`, `window.close()`, `app.screen.place(window.xid, x, y, w, h)` |
| hands | `press("ctrl+shift+k", "Enter")`, `type(text)`, `click(..., nth=, button=, count=, mods=)`, `drag(a, b)`, `wheel(notches)`, `paste(text, html=)`, `app.copy(text, selection="PRIMARY")`, `app.screen.hold("shift", True)` |
| eyes | `text(selector)`, `value(selector)`, `focus()` (element, caret, selection), `js(expression)`, `app.clipboard()`, `app.picture(path)`, `app.log()`, `window.page.console` |
| waiting | `app.wait(condition, "what", limit=20)`; `app.settle()` before saying that something did not happen |
| files | `app.read(name)`, `app.files()`, `with app.frozen(): ...` (all processes stopped) |
| end | `app.close()` (every window's close button, answers the exit code), `app.kill()` (SIGKILL), `app.kill(everything=False)`, `app.exit()` |

On a window, `press`, `type`, `click` bring that window to the front first. On the app, `press` and `type` go wherever the focus is; `click` and the eyes mean the first window.

## Rules that keep tests from flaking

- WebKit queues mouse and keys apart: left alone, keys overtake the click before them. So `click`, `drag` and `wheel` return only when the page has been given the event, and a mouse action, a change of window or `copy` after keys first sends the Pause key and waits until the page has it. Hands that bypass the driver (`app.screen.*`) get none of this.
- Wait for a condition, never for a time. Input is under way when a call returns: what it causes is waited for, not asserted.
- "Nothing happens" is only shown after `settle()` (which covers the window and its page, not the app's background work: for that, wait for a sign the app gives).
- Read only through the driver. `js()` is for reading; a test that changes the page through it tests something else.

## When a test fails

`scratch/app-failures/NAME-TIME-xxx/appN/` holds `screen.png`, `pageN.txt`, `pageN.html`, `consoleN.txt`, `app.log`, `actions.txt` (what the driver did), `notes.txt` (windows, focus, caret) and a copy of the graph. The test's report names the folder. The next test that fails removes folders older than a day; what is to stay is copied elsewhere.

While a test runs, its things are in `scratch/app-runs/run-xxx/`. A second process (`reaper.py`) kills every process of the run and removes that folder when the run ends in any way, including `kill -9`.
