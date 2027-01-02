# Trials of `glass` in real web views

`bin/build test -- tests/glass/run ENGINE [FILTER]` bundles the real `ui/src/surface/glass` with a stand-in for `near` (`page.ts`) and does to it what `trials.ts` says: words composed while rows come, go, move and change round them, Enter and arrows right behind a word, clicks, long lines. Each trial prints `ok` or what is wrong; `tests/glass/events RUN/ENGINE.json NAME` shows every event of a trial. From `perf/composition`, whose facts are in `subagent-tasks/notes/composition-facts.md`.

- `webkit`, `webkit-fcitx`, `chromium-ibus`: WebKitGTK (that of `tests/app/webkit`; `APP_WEBKIT=system`: this computer's) or Chromium with a real input method and keys from the X server. Only on this computer.
- `chromium`, `android`, `android-old`: Chromium by its test protocol; `android` writes through EditContext.
- `... run webkit time`: what a key costs, without the stand-in's part. `PIECE=1000` tries another length for the pieces of a long line (W10).

"composed right behind 日本" in `webkit` watches our repair of a fault in CodeMirror (`input.ts`, `readRightly`). To see whether a new version still needs it, take `readRightly` out of `glass.ts` and run that trial.
