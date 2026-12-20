# Phase 0 — Rebase of `batch/unit-weditor-home` file list on develop `ccc88dae1`

Design base: `6d80d65f50` (`weditor-home-model.md`).
Current develop HEAD: `ccc88dae1` (includes `batch/unit-wactions-home` `27c5909e8`, `batch/unit-wprefs-home` `eb83c0ba1`, `batch/unit-wnavigation-home` `53aa6d6e1`, `batch/step-wrender-components-owners` `4a8f83926`, `batch/unit-owner-home`, `batch/step-pagehost-move`, `batch/unit-pagehost3`, and `batch/step-find-occurrences`).

## Verdict

Pure path rebase + skipping steps already landed by the concurrent homes (all explicitly covered in `weditor-home-model.md` §5 and the lane prompt). No changed owner or broken design boundary requires redesign.

## Complete file map (Phases A, B, C)

### Phase A — Unify dual-engine editor owners & delete deciders

| Design path (`6d80d65f50`) | Current path (`ccc88dae1`) | Status | Notes |
|---|---|---|---|
| `src/editor/ClassicBlockEditor.tsx` | `src/editor/ClassicBlockEditor.tsx` | still there | Imports updated by `wactions-home`/`wprefs-home`/`wrender-components`; body unchanged. |
| `src/editor/Cm6BlockEditor.tsx` | `src/editor/Cm6BlockEditor.tsx` | still there | Imports updated + 2 CRLF normalization lines in `656f4721c` (keep those). |
| `src/editor/editorCompletions.ts` | `src/editor/editorCompletions.ts` | still there | `liveWriteTarget` import moved to `../query` (still dropped in Phase B). |
| `src/editor/cm6Commands.ts` | `src/editor/cm6Commands.ts` | still there | Unchanged. |
| `src/editor/cm6Structure.ts` | `src/editor/cm6Structure.ts` | still there | Imports updated by `27c5909e8`. |
| `src/editor/cm6Completions.tsx` | `src/editor/cm6Completions.tsx` | still there | Imports updated; `compose-completion-veto` still live at line 106. |
| `src/editor/cm6Formatting.tsx` | `src/editor/cm6Formatting.tsx` | still there | Imports updated by `27c5909e8`. |
| `src/editor/cm6Typing.ts` | `src/editor/cm6Typing.ts` | still there | Sole owner of `view.compositionStarted` + `composing \|\| ending` (untouched). |
| `src/editor/cm6Clipboard.ts` | `src/editor/cm6Clipboard.ts` | still there | Replaced by `src/editor/editorClipboard.ts` and deleted. |
| `src/editor/youtubeTimestampEdit.ts` | `src/editor/youtubeTimestampEdit.ts` | still there | Deleted (folded into `editorCompletions.ts`). |
| `src/editor/typingRules.guard.test.ts` | `src/editor/typingRules.guard.test.ts` | still there | Updated in `27c5909e8` for `src/actions/ctrlArrowAlias.ts`; strengthen per Phase A. |
| `src/editor/editorCommit.guard.test.ts` | `src/editor/editorCommit.guard.test.ts` | still there | Restore `src/render/propertySession.ts` path at line 26. |
| `src/editor/editorCommands.test.tsx` | `src/editor/editorCommands.test.tsx` | still there | Update path to `editor/editorClipboard.ts`. |
| `src/render/propertySession.ts` | `src/render/propertySession.ts` | still there | Reference target of `editorCommit.guard.test.ts`. |
| *(new)* `src/editor/editorClipboard.ts` | `src/editor/editorClipboard.ts` | new | Import `peekClipboardPayload`/`clearClipboardPayload` from `../document`, `normalizeClipboardText`/`readClipboardText` from `../actions`, `copyBlockLink` from `../actions/blockLinkCopy`, `autoEmbedVideoLinks` from `../prefs/state`. |
| *(new)* `src/editor/editorNavigation.ts` | `src/editor/editorNavigation.ts` | new | Also host `ctrlArrowCaret` moved from `src/editor/caretRows.ts` (added by `27c5909e8`, sole caller `ClassicBlockEditor.tsx`) so `caretRows.ts` & `leaf.ts` stay pure `windowRealm`-only under `editor-leaf-clean` (moves `isMac x1` entry in `src/PLATFORM_IDENTITY.txt` from `caretRows.ts` to `editorNavigation.ts`). |
| *(new)* `src/editor/SelectionToolbar.tsx` | `src/editor/SelectionToolbar.tsx` | new | Shared Solid component used by `ClassicBlockEditor.tsx` and `cm6Formatting.tsx`. |

### Phase B — Clean `W-editor` / `W-actions` / `W-render` boundary

| Design path (`6d80d65f50`) | Current path (`ccc88dae1`) | Status | Notes |
|---|---|---|---|
| `src/editor/blockDrag.ts` | `src/editor/blockDrag.ts` | still there | Move to `src/actions/blockDropPosition.ts` (avoids colliding with `src/actions/blockDrag.ts` from `27c5909e8`). |
| `src/editor/blockDrag.test.ts` | `src/editor/blockDrag.test.ts` | still there | Move to `src/actions/blockDropPosition.test.ts`. |
| `src/editor/plainPasteMenu.ts` | `src/editor/plainPasteMenu.ts` | still there | Move to `src/actions/plainPasteMenu.ts`; update internal import to `./editorCommandBridge` / `./index`. |
| `src/editor/plainPasteMenu.test.tsx` | `src/editor/plainPasteMenu.test.tsx` | still there | Move to `src/actions/plainPasteMenu.test.tsx`. |
| `src/editor/renderedSelectionDelete.ts` | `src/editor/renderedSelectionDelete.ts` | still there | Move to `src/actions/renderedSelectionDelete.ts`. |
| `src/editor/renderedSelection.ts` | `src/editor/renderedSelection.ts` | still there | Move to `src/actions/renderedSelection.ts`; imports `SELECTION_ACTIONS`/`SelectionAction` from `../editor` (Phase C). |
| `src/editor/nearestLink.ts` | `src/editor/nearestLink.ts` | still there | Move to `src/actions/nearestLink.ts`. |
| `src/editor/nearestLink.test.ts` | `src/editor/nearestLink.test.ts` | still there | Move to `src/actions/nearestLink.test.ts`. |
| `src/actions/blockGestures.ts` | `src/actions/blockGestures.ts` | still there | Import `./blockDropPosition` and `../editor/leaf`. |
| `src/keybindings.ts` | `src/actions/keybindings.ts` | moved (`27c5909e8`) | Already inside `src/actions/`: import `./plainPasteMenu` and `./renderedSelectionDelete` directly; **drop `actions-keybindings-helpers-only`**. |
| *(split from keybindings)* | `src/actions/dispatch.ts` | new caller (`27c5909e8`) | Imports `openRenderedSelectionInEditor`/`swallowHeldHandoffRepeat` from `../editor/renderedSelectionDelete` -> update to `./renderedSelectionDelete`. |
| `src/components/RenderedSelectionToolbar.tsx` | `src/actions/RenderedSelectionToolbar.tsx` | moved (`4a8f83926`) | Already inside `src/actions/`: import `./renderedSelection` directly and `selectionActionLabel`/`SelectionAction`/`trackSelectionToolbarHeight` from `../editor`; **drop `actions-rendered-selection-only`**. |
| `src/followLink.ts` | `src/navigation/followLink.ts` | moved (`53aa6d6e1`) | Import `../actions/nearestLink`; **update `actions-nearest-link-only`** to allow `^src/navigation/followLink\.ts$` (and list `nearestLink` in `actions-index-only` `to.pathNot`). |
| `src/components/renderedSelectionDelete.test.tsx` | `src/components/renderedSelectionDelete.test.tsx` | still there | Update import to `../actions/renderedSelectionDelete`. |
| `src/render/shown.guard.test.ts` | `src/render/shown.guard.test.ts` | still there | Update `renderedSelection.ts` path to `src/actions/renderedSelection.ts`. |
| `src/cmConformanceFileNames.test.ts` | `src/cmConformanceFileNames.test.ts` | still there | Update `nearestLink` import to `./actions/nearestLink`. |
| `src/ogDupd1.guard.test.ts` | `src/ogDupd1.guard.test.ts` | still there | Update `nearestLink.ts` path to `src/actions/nearestLink.ts`. |
| `src/ogDupal1.guard.test.ts` | `src/ogDupal1.guard.test.ts` | still there | Update `nearestLink.ts` path to `src/actions/nearestLink.ts`. |
| `tests/ui-regressions/catalog.json` | `tests/ui-regressions/catalog.json` | still there | Update moved test paths (`blockDropPosition.test.ts`, `plainPasteMenu.test.tsx`, `nearestLink.test.ts`). |
| `src/actions/sheetViewSlash.ts` | `src/actions/sheetViewSlash.ts` | still there | Move to `src/editor/sheetViewSlash.ts`; delete old path. |
| `src/actions/selectionToolbarPlacement.ts` | `src/actions/selectionToolbarPlacement.ts` | still there | Move to `src/editor/selectionToolbarPlacement.ts`; delete old path. |
| `src/actions/textareaPrimarySelection.ts` | `src/actions/textareaPrimarySelection.ts` | still there | Move to `src/editor/textareaPrimarySelection.ts`; delete old path. |
| `src/actions/press.ts` | `src/actions/press.ts` | still there | Remove `takePreviewPress` (inlined into `src/editor/cm6PreviewWidget.tsx`). |
| `src/editor/cm6PreviewWidget.tsx` | `src/editor/cm6PreviewWidget.tsx` | still there | Inline private `takePreviewPress`; drop `../actions` import. |
| `src/actions/index.ts` & `src/actions/SURFACE.txt` | `src/actions/index.ts` & `src/actions/SURFACE.txt` | still there | Prune the 6 removed exports (`156 -> 150`; was `139 -> 133` before `wactions-home` added 17). |
| `src/main.tsx` | `src/main.tsx` | still there | **Shared with `batch/unit-interface-home` (import lines only)**: move `installTextareaPrimarySelectionGuard` from `./actions` to `./editor`. |
| `src/capture.tsx` | `src/capture.tsx` | still there | **Shared with `batch/unit-interface-home` (import lines only)**: move `installTextareaPrimarySelectionGuard` from `./actions` to `./editor`. |
| `src/tests/captureApp.ts` | `src/tests/captureApp.ts` | still there | Update `vi.importActual("../actions/textareaPrimarySelection")` -> `"../editor/textareaPrimarySelection"`. |
| `src/render/Block.sheetSlash.test.tsx` | `src/render/Block.sheetSlash.test.tsx` | still there | Update import to `../editor/sheetViewSlash`. |
| `src/textareaPrimarySelection.test.tsx` | `src/textareaPrimarySelection.test.tsx` | still there | Update import to `./editor/textareaPrimarySelection`. |
| `src/editor/MobileKeyboardToolbar.tsx` | `src/editor/MobileKeyboardToolbar.tsx` | **already done** (`27c5909e8`) | Already imports `redo, undo` from `../document` with zero `keybindings` import. **Skipped.** |
| `src/editor/autocomplete.ts` | `src/editor/autocomplete.ts` | still there | Switch `Format` type import from `../render/ast` to `type PropFormat as Format` from `../text`. |
| `src/editor/commitExit.ts` | `src/editor/commitExit.ts` | still there | Switch `Format` type import to `../text`; merge duplicate imports. |
| `src/editor/planning.ts` | `src/editor/planning.ts` | still there | Switch `Format` type import to `../text`. |
| `src/components/queryResultIdentity.ts` | `src/query/queryResultIdentity.ts` | moved (`4a8f83926`) | `editorCompletions.ts` imports `type liveWriteTarget` from `../query`; replace with `(() => string | null) | undefined` as planned. |
| `src/editor/editorCommands.ts` | `src/editor/editorCommands.ts` | still there | Merge duplicate imports. |
| `src/editor/cm6SheetKeys.ts` | `src/editor/cm6SheetKeys.ts` | still there | Merge duplicate imports. |

### Phase C — Close `src/editor/` behind `editor-index-only` and `src/editor/leaf.ts`

| Design path (`6d80d65f50`) | Current path (`ccc88dae1`) | Status | Notes |
|---|---|---|---|
| `src/editor/caretRows.ts` | `src/editor/caretRows.ts` | still there | Move `ctrlArrowCaret` (added by `27c5909e8`) into `src/editor/editorNavigation.ts` so `caretRows.ts` imports only `../windowRealm` (keeps `editor-leaf-clean` pure). |
| `src/editor/scrollAnchor.ts` | `src/editor/scrollAnchor.ts` | still there | Imports only `../windowRealm`. |
| *(new)* `src/editor/leaf.ts` | `src/editor/leaf.ts` | new | Exports `moveCaretRow`, `textareaCaretPoints` (`./caretRows`) and `captureEditorScrollAnchor` (`./scrollAnchor`). |
| `src/editor/index.ts` & `src/editor/SURFACE.txt` | `src/editor/index.ts` & `src/editor/SURFACE.txt` | still there | Widen `5 -> 18` sorted, justified exports. |
| `src/editor/linkDefault.ts` | `src/prefs/linkDefault.ts` | **gone / moved** (`eb83c0ba1`) | Owned by `src/prefs/`; **drop temporary `editor-link-default-only`** and omit `linkDefault` from `editor-index-only` `to.pathNot`. |
| `src/App.tsx` | `src/App.tsx` | still there | **Shared with `batch/unit-interface-home`**: zero changes needed (`linkDefault` already in `src/prefs/`). |
| `src/components/Settings.tsx` | `src/prefs/view/Settings.tsx` | moved (`eb83c0ba1`) | Zero changes needed (`linkDefault` already in `src/prefs/`). |
| `src/editor/FormulaEditor.tsx` | `src/editor/FormulaEditor.tsx` | still there | Tighten `editor-formula-overlays-only` (drop `^src/editor/` exemption). |
| `src/components/WindowOverlays.tsx` | `src/components/WindowOverlays.tsx` | still there | Sole allowed importer of `FormulaEditor.tsx`. |
| `src/debug.ts` | `src/debug.ts` | still there | Dynamic `import("./editor/imeTrace")` -> `import("./editor").then((e) => e.recordImeTrace())`. |
| `src/graph.ts` | `src/graph.ts` | still there | `./editor/templateVars` -> `./editor`. |
| `src/journalSlash.ts` | `src/journalSlash.ts` | still there | `./editor/autocomplete` -> `./editor`. |
| `src/references/view/QuickSwitcher.tsx` | `src/references/view/QuickSwitcher.tsx` | still there | `../../editor/autocomplete` -> `../../editor`. |
| `src/components/DatePicker.tsx` | `src/components/DatePicker.tsx` | still there | `../editor/restoreMovedSelection` -> `../editor`. |
| `src/editorController.ts` | `src/editorController.ts` | still there | **Shared with `batch/unit-interface-home` (import lines only)**: `./editor/scrollAnchor` -> `./editor/leaf`. |
| `src/ctrlArrowAlias.ts` | `src/actions/ctrlArrowAlias.ts` | moved (`27c5909e8`) | No longer imports `caretRows` (`ctrlArrowCaret` moved in `27c5909e8`). **Skipped.** |
| `src/testSetup.render.ts` | `src/testSetup.render.ts` | still there | Unchanged (exempted by `^src/testSetup\.`). |
| `.dependency-cruiser.cjs` | `.dependency-cruiser.cjs` | still there | Add `editor-index-only` (without `linkDefault`), `editor-leaf-clean`, `editor-no-actions-keybindings` (targeting `^src/actions/keybindings\.ts$`), tighten `editor-formula-overlays-only`, add `actions-nearest-link-only` for `^src/navigation/followLink\.ts$`. |
| `scripts/window-boundaries.test.mjs` | `scripts/window-boundaries.test.mjs` | still there | Update editor boundary test & add tests for all new/updated rules. |

## Baseline metrics on `ccc88dae1`

- `prod-lines.py`: `rust 152480 window 103248 total 255728`
- `tine-burndown`: `W-editor lines 7837, away 0, bad_out 115, used_in 17, remaining 2300`; `window mod editor deep_in 16`; `W-actions lines 6952, away 339, bad_out 11, used_in 13, remaining 559`; `WINDOW TOTAL lines 93160, away 9768, bad_out 427, used_in 277, remaining 18308`, `deep imports total: 104`.
- `tine-deciders --unit W-editor`: `deciders_left 9, live_body 8, witness_gone 0, breaches 115, callers 10, no_step 2`.
- `tine-deletes-check`: 2 promised rows still present (`compose-completion-veto`, `classic-language-commit`).
