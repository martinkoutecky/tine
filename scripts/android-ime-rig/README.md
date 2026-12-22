# Android keyboard rig

Types into the real Tine app, in a real Android WebView, the way a keyboard does (GH #767), leaves the block, and compares the Markdown file. It is evidence for people working on the editor. No gate runs it, and nothing here is part of the shipped app.

| File | What it is |
|---|---|
| `keyboard/` | A test keyboard: an `InputMethodService` that replays `InputConnection` calls sent by `adb shell am broadcast`. `build.sh OUT.apk` builds it with the SDK tools, without Gradle. |
| `sequences.json` | The sequences. |
| `model.mjs`, `model.test.mjs` | Reading sequences, what the calls should do to a text, verdicts. `node --test scripts/android-ime-rig/model.test.mjs` |
| `page.mjs` | What the driver asks the page. |
| `run.mjs` | The driver, for any booted emulator. |
| `ci.sh`, `.github/workflows/android-ime-rig.yml` | The hosted run: pushes to `rig/android-ime*`, or by hand. |

## Run it

```bash
export ANDROID_SDK_ROOT=...            # platform android-35, build-tools 35.0.0; adb on PATH; Node.js 22
bash scripts/android-ime-rig/keyboard/build.sh /tmp/keyboard.apk
node scripts/android-ime-rig/run.mjs --self-test --keyboard /tmp/keyboard.apk --out /tmp/self
node scripts/android-ime-rig/run.mjs --keyboard /tmp/keyboard.apk --apk TINE_X86_64_DEBUG.apk --out /tmp/rig \
  --only long-open,commit-chunks --exits tapBlock,enterKey
```

`--editor classic` uses the old text box as a control. `--slow 6` stretches every wait for an emulator without KVM. `--sequences FILE` (repeatable) replays other files. `--serial` picks a device. **Use an emulator**: the rig replaces the app's settings file and the folder `Documents/tine-ime-rig`.

`--self-test` plays the sequences into a bare WebView page with a `textarea` and a `contenteditable`. If it fails, the fault is in the rig or the WebView, not in Tine.

Exits: `tapBlock`, `tapBlank`, `enterKey` (a key event), `enterCommit` (`finishComposingText`, then `commitText("\n")`), `back` (one press: hides the keyboard), `background`, `forceStop` (two seconds after the last call).

The exit comes about a second after the last call (a screenshot is taken in between), and `late` steps about 300 ms after the exit plus `adb`'s own delay. Faster races than that are not covered.

## Verdicts

- **OK**: the file holds what was entered.
- **UNSAVED**: the file does not, but the app still shows it.
- **LOST**: text is missing from both.
- **WRONG**: nothing is missing, but the page differs, for example doubled text or an Enter that did not split.
- **OBSERVED-…**: the sequence has `late` steps, played after the exit, and no `expect`. Where that text belongs is undecided, so it does not count as a failure.
- **RIG-ERROR**: the rig could not do its part; the case says nothing about Tine.

Exit code: 0 all saved, 1 text lost or changed, 2 at least one RIG-ERROR.

Every case has a folder with `file.md`, `events.txt` (the DOM and EditContext events the page saw), `keyboard.txt` (each call, its result, and when Android started and finished input), `logcat.txt`, screenshots and `result.json`. `device.txt` names the WebView version.

## Sequences

A file is an array, or `{"sequences": [...]}`. Fields: `name`, `note`, `start` (the block's text; the caret is at its end), `grow` (compositions set 150 ms apart), `steps`, `late`, `expect` (the block's text afterwards; needed when a step presses a key), and `neverFinish`.

A step is `{"op": "commitText", "text": "x"}`, `{"call": "commitText", "args": ["x"]}` or `["commitText", "x"]`. Operations: `setComposingText`, `commitText`, `finishComposingText`, `setComposingRegion`, `setSelection`, `deleteSurroundingText`, `performEditorAction`, `sendKeyEvent`, `beginBatchEdit`, `endBatchEdit`, `getTextBeforeCursor`, `hide`, `delay`, `neverFinish`, `paste` (sets the clipboard, then pastes). `["exit"]` marks where the block is left; steps after it are `late`.

Files with `"format": "voice-input sequences v1"` (`sequences-voice-input.json`, from the fix's design) also load. Their open compositions run as `neverFinish: true`, and their `blocks` field is ignored: the rig always puts its own block above and below.

**"Never finished" has three meanings.** Android's `InputMethodService` itself calls `finishComposingText` when the keyboard hides and when input ends. `neverFinish: true` skips both, `"hide"` skips only the first, and without the field both happen, whatever the recogniser did.

## What voice keyboards do

Read in public source on 2026-12-22, not observed on a device. Gboard, Samsung and Doubao (the keyboard in the report) are closed; nothing here describes them.

| Keyboard (commit) | Partial results | Final result | Keyboard hides or loses the field |
|---|---|---|---|
| FUTO Voice Input (`cfdd4098`) | `setComposingText` | `commitText` | no finish call on hide |
| FUTO Keyboard (`1749202f`), default | `commitText`; corrections are a batch of `deleteSurroundingText` and `commitText` | the same | framework finish |
| FUTO Keyboard, fallback | `setComposingText` | `commitText` | commits the last partial |
| Sayboard (`0f1ee184`) | `setComposingText` | `commitText` per utterance | no finish call on hide; a late `commitText` |
| Kõnele (`0f16fe09`) | `setComposingText` in a batch | `commitText` in a batch | framework finish |
| whisperIME (`e12b224c`) | none | `commitText` | framework finish; a late result can still commit |
| Transcribro (`c5f159e2`) | `commitText` per chunk | none | neither finish call |
| Dictate (`3a2dd37b`), live preview | batches of `finishComposingText`, `commitText`, `setComposingRegion` | delete and commit the differing tail | framework finish |

AOSP LatinIME and HeliBoard (`10638635`) do not dictate; the microphone key switches to another keyboard. While typing they compose, and after a caret move they reopen a word with `setComposingRegion`.
