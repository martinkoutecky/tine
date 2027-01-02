# Timing the real app

`perf/run.py` starts the built app on a screen of its own (Xvfb), presses real keys and clicks (XTest), and reads the pixels of that screen from memory. A row's time runs from the key or click to the first picture that
looks as the result looks in the end; a blinking cursor (up to 3 pixels wide) does not count. WebKitWebDriver is used only to look: where on the screen a known text stands. Changes to text are also checked in the file.

    bin/build --before 'BUILD THE APP' timing -- perf/run.py --app perf/apps/tine.json --graph small      # 20 tries per row
    bin/build --before 'BUILD THE APP' timing -- perf/run.py --app perf/apps/tine.json --graph large
    perf/run.py --app perf/apps/tine.json --graph small --rows link,key --n 5 --dry                        # a quick look

The inspector needs the app started with `TINE_NEXT_INSPECT=1`; the runs that time the start look at pixels alone and are started without it. (Until 30 December WebKitWebDriver was used, which never got a session with Tine.)

On a busy machine, "slower than before?": `bin/build test -- perf/compare.py --old OLD.json --new NEW.json` runs both apps in turns and compares medians. Budgets (19 times in 20) can't be judged that way: with other work running, one and the same app's 95th went from 6 to 17 ms, its median only from 3 to 4.

`--help` explains the statuses. Results: one line per row, graph and run in `perf/results.jsonl`, with the revision. Graphs are made once into `scratch/perf/`: the generator of `fixtures/` with the page sizes of chapter 20
(`perf/graph.py`: 10,000 files, 650,000 blocks, 44 MB; 500 files, 2.3 MB) and a few pages whose texts the program knows. Today is the real date.

## What the app must offer to be measured
No marks at paint and no code of its own, only this:
1. It opens the graph whose folder is given on the command line (`perf/apps/tine.json` holds the command), shows today at the first start with a graph, and keeps all its state under `HOME` and the `XDG_*` folders.
2. `<html data-ready="complete">` once search, references and queries are complete. Needed for that one row only (`ui/src/surface/window.ts` sets it when the core says that all is read).
3. Text on the screen is text in the page (not a canvas), and a run of plain words stands in one text node.
   The `rename` row still clicks the title: renaming by the page's menu or command (on main since 30 December) needs that row changed. References of a much-used page that begin folded are timed from the click on "linked references".
4. The usual keys of Logseq: Tab, Shift+Tab, Alt+Shift+Down and Up, Ctrl+Up and Down (fold), Ctrl+Z, Ctrl+Enter (task), Ctrl+End, Ctrl+K (search box), Ctrl+F, `g j` outside a block (today), Escape. A page is renamed by a click on its title, new text, Enter.
If the app's way differs, change the row in `run.py`, not the app.

## Budgets for the old laptop
Here everything that computes is about 2.4 times faster than on an ordinary laptop of 2018 (Geekbench 6, single core: 2,671 for this Ryzen 5 8600G, 1,127 for an i5-8250U, by cpu-monkey.com); 2.5 is used. What doesn't depend on the
processor is left as it is: up to 17 ms of waiting for the next picture; 34 ms between two repeats of a held key; the pause before saving, with the flushes of a slower disk (600 ms); 400 ms of flushes in a rename.
So the budget here is `fixed + (budget - fixed) / 2.5`: 50 ms instead of 100, 90 instead of 200, 410 instead of 1,000, 610 instead of 1,500, and **6.7 ms of own work for a letter**. `tight` means: good here, too slow there. Memory is the same on both.
The factor comes from published benchmarks, not from a laptop; the first run on a real one should correct it.

## What it cannot tell
- There is no graphics card here and no real screen: the processor draws, and the picture is ready up to a frame earlier than an eye would see it. A laptop with a working GPU may draw faster than 2.5 times this.
- Only WebKitGTK on Linux; no phone, no input method, no scrolling, no idle processor time, nothing about freezes while a sync or an export runs.
- The disk's cache is warm: "start" is a cold app on a warm disk. A start after switching the computer on is slower.
- `memory` is taken after these rows, not after a working day.
- `key` is the app's own work as the page can see it (clock of 1 ms in WebKit). Drawing that WebKit does in other threads after the page has handed over the picture is only in `key-seen`.
- Operations on the long page happen near its top, which is the dearest place for everything below it, but not a test of its middle.

## What proves the tool
A stand-in app (`scratch/speed/standin`, not kept in Git) with typing, Tab, undo, task, links, references, completion, search and saving, on both graphs: 6 minutes for each with 20 tries. The same app slowed on purpose, 25 ms per key and 250 ms per
page, was reported `over` for the letter and the links. Moving, folding, Find and renaming it does not have: they came out as `not there`, so **those four rows have never yet seen a working feature** and must be looked at when it exists.
A failure leaves a picture in `scratch/perf/shots/`.
