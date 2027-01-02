# Trials: composing, Enter and moving about, in one editor for a column and in one per block

`bin/build test -- perf/composition/run ENGINE [FILTER]` prints one line per trial whose name matches FILTER (a regular expression; without one an engine takes ten minutes, so give parts); all events go to `scratch/composition/out/ENGINE.json` (`RESULTS=name` for another folder than `out`). `ENGINE` is one of
- `chromium`, `android` (Android's user agent, so that CodeMirror uses EditContext), `android-old` (the same without EditContext): Playwright's Chromium, input by its test protocol;
- `chromium-ibus`, `webkit`, `webkit-fcitx`: a window under Xvfb, keys by XTest, and a real input method: ibus with anthy (Japanese) and with `words.py` (composes every English word as a phone does), or fcitx5 with anthy; `all`: every one.

`bin/build timing -- perf/composition/run chromium time` (or `webkit time`) measures a key in long lines. FILTER examples: `"^1 remove"`, `"2 button"`, `"3 word"`, `"4 arrows 0 ms block"`, `"5 none"`. `REPEAT=5` does the chosen trials five times.
CodeMirror's fault with a word composed behind the same word: `bin/build test -- perf/composition/run webkit "^1e right behind 日本 column ja"`; today it says `WORD WRONG "trip to 日本日本本 end"`, repaired it says `word whole`.
`HOST=scratch/build/runs/N/out/composition-host PREEDIT=on … run webkit` uses a real Tauri window (`tauri-host/`, build line in its `Cargo.toml`) instead of WebKitGTK's MiniBrowser.

`page.js`: the page and the three ways (column, block, over); `trials.mjs`: what is done and what is expected; `drive.mjs`: engines and keys; `input-methods.sh`: fetches Debian's packages to `scratch/ime/` once, installs nothing.
Results: `subagent-tasks/notes/composition-facts.md`.
