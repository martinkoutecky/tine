# Phase 0 — File Path Rebase Audit (`6d80d65f5` -> `ccc88dae1`)

Design base commit: `6d80d65f50d1360ebdc5f1993213264e7481d60b`
Current `origin/develop` (`HEAD`): `ccc88dae1`

## Verdict

No design inadequacy found. Every core `interface` and `W-interface` target file from Phases A, B, and C is still at its original path on `ccc88dae1`, all 6 external `invoke(` sites and `@tauri-apps/api/core` imports are still present, `copy_image_to_clipboard` is still the lone raw `#[tauri::command]` / `by_hand` entry, and all 6 `I7` source guards still scrape `#[tauri::command]`. Only caller paths (46 files moved by `W-actions`, `W-navigation`, `W-prefs`, and components landings) and 1 newly added test (`src/App.renderedSelectionComment.test.tsx`) need path rebasing, plus 2 pre-existing Phase B coordination items already landed on `develop` (`src/backend.ts` already imports `./actions/clipboardImage`; `src/publishedBackend.ts` already imports `./actions`). One new depcruise rule (`actions-clipboard-image-only` in `.dependency-cruiser.cjs:122`) names `^src/(?:backend|...)\\.ts$` and must be updated to `interface/backend` in Phase C.

Baseline measurements on `ccc88dae1`:
- `prod-lines.py`: `rust 152,480`, `window 103,248`, `total 255,728`
- `tine-burndown` (`specs/areas/unit-map.tsv`): `interface` Rust `away 1,755`, `unmapped 211`; `W-interface` `lines 2,342`, `away 2,342`, `bad_out 18`, `used_in 11`, `remaining 2,702`; `WINDOW TOTAL away 9,768`; `invoke files 11`; `public-api lines 11,413 in 17 crates`, `api-allow debt lines 1`
- `tine-deciders`: `interface` `deciders_left 8 (not_mapped 3, live_body 5, callers 8)` (3 K45 rows in `publishedGraph*.ts` added for `finish-B17`, preserved verbatim by moving those files; `IPC-version-admit` closed as duplicate of `pagehost PREVIEW-ADMITS`)

---

## 1. Phase A, B, C Core Files Named in Brief & Model

| Old path (`6d80d65f5`) | New path (`ccc88dae1`) | Status | Notes |
|---|---|---|---|
| `crates/tine-interface-macros/src/lib.rs` | `crates/tine-interface-macros/src/lib.rs` | still there | unchanged since base |
| `crates/tine-interface/src/lib.rs` | `crates/tine-interface/src/lib.rs` | still there | unchanged since base |
| `crates/tine-interface/src/command_types.rs` | `crates/tine-interface/src/command_types.rs` | still there | unchanged since base |
| `crates/tine-ops/src/pages_refusal.rs` | `crates/tine-ops/src/pages_refusal.rs` | still there | updated for `tine_pagehost::host_write`; `RewriteBlocked` struct intact |
| `src-tauri/src/platform.rs` | `src-tauri/src/platform.rs` | still there | `copy_image_to_clipboard` still raw `#[tauri::command]` at line 605 |
| `src-tauri/src/lib.rs` | `src-tauri/src/lib.rs` | still there | added `get_spellcheck_languages` and `page_unsaved`; `copy_image_to_clipboard` still in `by_hand` |
| `src-tauri/src/flight.rs` | `src-tauri/src/flight.rs` | still there | unchanged since base |
| `src-tauri/src/flight/page_open.rs` | `src-tauri/src/flight/page_open.rs` | still there | unchanged since base |
| `src-tauri/src/flight/editor_focus.rs` | `src-tauri/src/flight/editor_focus.rs` | still there | unchanged since base |
| `src-tauri/src/capture_receipts.rs` | `src-tauri/src/capture_receipts.rs` | still there | unchanged since base |
| `src-tauri/src/command_surface.rs` | `src-tauri/src/command_surface.rs` | still there | unchanged since base |
| `src-tauri/src/load_wait_guard_tests.rs` | `src-tauri/src/load_wait_guard_tests.rs` | still there | added `"page_unsaved"` in `ordered_writes_match_the_frontend_ordered_lane`; still scrapes `#[tauri::command]` |
| `src-tauri/src/commands.rs` | `src-tauri/src/commands.rs` | still there | `I7` guard still at line 571 |
| `src-tauri/src/watcher.rs` | `src-tauri/src/watcher.rs` | still there | `I7` guard still at line 863 |
| `scripts/check-devtools-detach.mjs` | `scripts/check-devtools-detach.mjs` | still there | unchanged since base; still scrapes `#[tauri::command]` |
| `src/nativeReadWorkers.guard.test.ts` | `src/nativeReadWorkers.guard.test.ts` | still there | unchanged since base; still scrapes `#[tauri::command]` |
| `src/assetBinding.guard.test.ts` | `src/assetBinding.guard.test.ts` | still there | unchanged since base; still scrapes `#[tauri::command]` |
| `src/ipc.gen.ts` | `src/ipc.gen.ts` | still there | regenerated with `get_spellcheck_languages` & `page_unsaved`; regenerate fresh in Phase A |
| `src/backendTypes.ts` | `src/backendTypes.ts` | still there | deleted in Phase A |
| `src/types.ts` | `src/types.ts` | still there | `RewriteBlocked` mirror still present |
| `src/update.ts` | `src/update.ts` | still there | `UpdaterFailureStage`/`UpdaterFailureCause` mirror still present; updated `updateSettings` import to `./prefs/state` |
| `src/backend.ts` | `src/backend.ts` | still there | already imports `./actions/clipboardImage`; moved to `src/interface/backend.ts` in Phase C |
| `src/backendInterface.ts` | `src/backendInterface.ts` | still there | deleted in Phase B |
| `src/backendMembers.test.support.ts` | `src/backendMembers.test.support.ts` | still there | unchanged since base |
| `src/App.tsx` | `src/App.tsx` | still there | shared with `batch/unit-weditor-home`; still has `addPluginListener` (L638) and `invoke` (L769) |
| `src/capture.tsx` | `src/capture.tsx` | still there | shared with `batch/unit-weditor-home`; still has `invoke` (L209) |
| `src/main.tsx` | `src/main.tsx` | still there | shared with `batch/unit-weditor-home`; import lines only |
| `src/editorController.ts` | `src/editorController.ts` | still there | shared with `batch/unit-weditor-home`; import lines only |
| `src/navigation/appQuit.ts` | `src/navigation/appQuit.ts` | still there | still imports `invoke` from `@tauri-apps/api/core` |
| `src/query/QueryWorkspace.tsx` | `src/query/QueryWorkspace.tsx` | still there | still dynamically imports `@tauri-apps/api/core` (L320) |
| `src/benchEvents.ts` | `src/benchEvents.ts` | still there | still dynamically imports `@tauri-apps/api/core` (L14) |
| `src/workspaceWindows.ts` | `src/workspaceWindows.ts` | still there | still imports `@tauri-apps/api/core` (L42-48) |
| `src/ui.ts` | `src/ui.ts` | still there | still imports `isTauri` from `@tauri-apps/api/core` (L4) |
| `src/browserCore.ts` | `src/browserCore.ts` | still there | moved to `src/interface/browserCore.ts` in Phase C |
| `src/browserCoreError.ts` | `src/browserCoreError.ts` | still there | moved to `src/interface/browserCoreError.ts` in Phase C |
| `src/browserMock.ts` | `src/browserMock.ts` | still there | moved to `src/interface/browserMock.ts` in Phase C |
| `src/browserPlatform.ts` | `src/browserPlatform.ts` | still there | moved to `src/interface/browserPlatform.ts` in Phase C |
| `src/coalescedRead.ts` | `src/coalescedRead.ts` | still there | moved to `src/interface/coalescedRead.ts` in Phase C |
| `src/mock.ts` | `src/mock.ts` | still there | added `getSpellcheckLanguages`; moved to `src/interface/mock.ts` in Phase C |
| `src/mockCaptureReceipts.ts` | `src/mockCaptureReceipts.ts` | still there | moved to `src/interface/mockCaptureReceipts.ts` in Phase C |
| `src/mockConflicts.ts` | `src/mockConflicts.ts` | still there | moved to `src/interface/mockConflicts.ts` in Phase C |
| `src/mockGit.ts` | `src/mockGit.ts` | still there | moved to `src/interface/mockGit.ts` in Phase C |
| `src/mockGraph.ts` | `src/mockGraph.ts` | still there | moved to `src/interface/mockGraph.ts` in Phase C |
| `src/mockJournalFiles.ts` | `src/mockJournalFiles.ts` | still there | moved to `src/interface/mockJournalFiles.ts` in Phase C |
| `src/mockPageHost.ts` | `src/mockPageHost.ts` | still there | updated with `path` & `pageUnsaved`; moved to `src/interface/mockPageHost.ts` in Phase C |
| `src/mockQuickShare.ts` | `src/mockQuickShare.ts` | still there | moved to `src/interface/mockQuickShare.ts` in Phase C |
| `src/mockScrollFixtures.ts` | `src/mockScrollFixtures.ts` | still there | moved to `src/interface/mockScrollFixtures.ts` in Phase C |
| `src/publishedBackend.ts` | `src/publishedBackend.ts` | still there | already imports `./actions` for clipboard; added `getSpellcheckLanguages` & `pageUnsaved`; moved to `src/interface/publishedBackend.ts` in Phase C |
| `src/publishedGraph.worker.ts` | `src/publishedGraph.worker.ts` | still there | moved to `src/interface/publishedGraph.worker.ts` in Phase C |
| `src/publishedGraphRpc.ts` | `src/publishedGraphRpc.ts` | still there | moved to `src/interface/publishedGraphRpc.ts` in Phase C |
| `src/publishedGraphWorker.ts` | `src/publishedGraphWorker.ts` | still there | moved to `src/interface/publishedGraphWorker.ts` in Phase C |
| `src/resourceRead.ts` | `src/resourceRead.ts` | still there | moved to `src/interface/resourceRead.ts` in Phase C |
| `src/slowBackend.ts` | `src/slowBackend.ts` | still there | moved to `src/interface/slowBackend.ts` in Phase C |
| `src/orderedWrites.ts` | `src/orderedWrites.ts` | still there | moved to `src/interface/orderedWrites.ts` in Phase C |
| `src/refreshReads.ts` | `src/refreshReads.ts` | still there | moved to `src/interface/refreshReads.ts` in Phase C |
| `src/graphForwards.ts` | `src/graphForwards.ts` | still there | moved to `src/interface/graphForwards.ts` in Phase C |
| `src/queryPrintRefusal.ts` | `src/queryPrintRefusal.ts` | still there | moved to `src/interface/queryPrintRefusal.ts` in Phase C |
| `src/render/wasmBytes.ts` | `src/render/wasmBytes.ts` | still there | moved to `src/interface/wasmBytes.ts` in Phase C |
| `src/surface.test.ts` | `src/surface.test.ts` | still there | `MODULES` now includes `src/actions`, `src/navigation`, `src/prefs` |
| `vite.config.ts` | `vite.config.ts` | still there | unchanged since base |
| `crates/tine-core/tests/fixtures/structural-recognizers.json` | `crates/tine-core/tests/fixtures/structural-recognizers.json` | still there | unchanged since base |
| `src/i18n/literals-baseline.json` | `src/i18n/literals-baseline.json` | still there | updated by landed homes; update moved W-interface keys in Phase C |
| `.dependency-cruiser.cjs` | `.dependency-cruiser.cjs` | still there | added `actions`, `navigation`, `prefs` rules; update `actions-clipboard-image-only` (`backend` -> `interface/backend`) + add `interface-index-only` and `tauri-core-interface-only` |
| `scripts/window-boundaries.test.mjs` | `scripts/window-boundaries.test.mjs` | still there | added `actions`, `navigation`, `prefs` tests; add `interface` boundary tests |
| `src/clipboardImage.ts` | `src/actions/clipboardImage.ts` | moved | `W-actions` landing (`27c5909e8`); `src/backend.ts` already imports `./actions/clipboardImage` (becomes `../actions/clipboardImage` in Phase C) |
| `src/clipboard.ts` | `src/actions/clipboard.ts` | moved | `W-actions` landing (`27c5909e8`); `src/publishedBackend.ts` already imports `./actions` (becomes `../actions` in Phase C) |
| `src/prefs.ts` | `src/prefs/index.ts` | moved | `W-prefs` landing; `src/mock.ts` and `src/publishedBackend.ts` already import `./prefs` (becomes `../prefs` in Phase C) |
| `src/Namespace.test.ts` | `src/references/view/Namespace.test.ts` | moved | already in `src/references/view/` |

---

## 2. Moved Caller Paths (46 files from `prototype.patch` + 1 newly added test)

| Old path (`6d80d65f5`) | New path (`ccc88dae1`) | Status |
|---|---|---|
| `src/assetSettings.ts` | `src/prefs/assetSettings.ts` | moved |
| `src/carry.ts` | `src/actions/carry.ts` | moved |
| `src/clipboard.ts` | `src/actions/clipboard.ts` | moved |
| `src/components/AboutTab.tsx` | `src/prefs/view/AboutTab.tsx` | moved |
| `src/components/AssetsSettings.tsx` | `src/prefs/view/AssetsSettings.tsx` | moved |
| `src/components/ContextMenu.tsx` | `src/actions/ContextMenu.tsx` | moved |
| `src/components/DiagnosticsTab.tsx` | `src/prefs/view/DiagnosticsTab.tsx` | moved |
| `src/components/GitAutocommitSetting.tsx` | `src/prefs/view/GitAutocommitSetting.tsx` | moved |
| `src/components/GraphFolderSetting.tsx` | `src/prefs/view/GraphFolderSetting.tsx` | moved |
| `src/components/HomePageSetting.tsx` | `src/prefs/view/HomePageSetting.tsx` | moved |
| `src/components/JournalFilenamePanel.tsx` | `src/prefs/view/JournalFilenamePanel.tsx` | moved |
| `src/components/JournalTemplateField.tsx` | `src/prefs/view/JournalTemplateField.tsx` | moved |
| `src/components/RightSidebar.tsx` | `src/navigation/RightSidebar.tsx` | moved |
| `src/components/Settings.tsx` | `src/prefs/view/Settings.tsx` | moved |
| `src/components/Sidebar.tsx` | `src/navigation/Sidebar.tsx` | moved |
| `src/components/ThemeSettings.tsx` | `src/prefs/view/ThemeSettings.tsx` | moved |
| `src/components/TraySettings.tsx` | `src/prefs/view/TraySettings.tsx` | moved |
| `src/components/blockLinkCopy.ts` | `src/actions/blockLinkCopy.ts` | moved |
| `src/components/pageLoadRecovery.tsx` | `src/navigation/pinnedPathRecovery.ts` | moved |
| `src/contentWidth.ts` | `src/prefs/contentWidth.ts` | moved |
| `src/copySettings.ts` | `src/prefs/copySettings.ts` | moved |
| `src/cssEditor.ts` | `src/prefs/cssEditor.ts` | moved |
| `src/deepLinkNavigation.ts` | `src/navigation/deepLinkNavigation.ts` | moved |
| `src/editor/linkDefault.test.ts` | `src/prefs/linkDefault.test.ts` | moved |
| `src/editor/linkDefault.ts` | `src/prefs/linkDefault.ts` | moved |
| `src/graphPreferences.ts` | `src/prefs/graphPreferences.ts` | moved |
| `src/homePage.ts` | `src/navigation/homePage.ts` | moved |
| `src/hoverPreviewSettings.ts` | `src/prefs/hoverPreviewSettings.ts` | moved |
| `src/keybindings.ts` | `src/actions/keybindings.ts` | moved |
| `src/linkSchemeSettings.ts` | `src/prefs/linkSchemeSettings.ts` | moved |
| `src/localFileSettings.ts` | `src/prefs/localFileSettings.ts` | moved |
| `src/mediaEditorSettings.ts` | `src/prefs/mediaEditorSettings.ts` | moved |
| `src/navSettings.ts` | `src/prefs/navSettings.ts` | moved |
| `src/noteLayoutSetting.ts` | `src/prefs/noteLayoutSetting.ts` | moved |
| `src/pasteSettings.ts` | `src/prefs/pasteSettings.ts` | moved |
| `src/refCompletionSettings.ts` | `src/prefs/refCompletionSettings.ts` | moved |
| `src/settingsLayout.ts` | `src/prefs/settingsLayout.ts` | moved |
| `src/smoothScroll.ts` | `src/prefs/smoothScroll.ts` | moved |
| `src/spellcheckSettings.ts` | `src/prefs/spellcheckSettings.ts` | moved |
| `src/styleKnobs.ts` | `src/prefs/styleKnobs.ts` | moved |
| `src/themeGallery.ts` | `src/prefs/themeGallery.ts` | moved |
| `src/themes/manager.test.ts` | `src/prefs/themes/manager.test.ts` | moved |
| `src/themes/manager.ts` | `src/prefs/themes/manager.ts` | moved |
| `src/toolbarChoice.ts` | `src/prefs/toolbarChoice.ts` | moved |
| `src/updateSettings.ts` | `src/prefs/updateSettings.ts` | moved |
| `src/zoom.ts` | `src/prefs/zoom.ts` | moved |
| *(new since base)* | `src/App.renderedSelectionComment.test.tsx` | new |

---

## 3. Already-Completed Coordination Items (Skipped / Adjusted)

1. `src/backend.ts` already imports `./actions/clipboardImage` (Phase C updates to `../actions/clipboardImage`, plus `.dependency-cruiser.cjs` `actions-clipboard-image-only` updated from `backend` to `interface/backend`).
2. `src/publishedBackend.ts` already imports `./actions` for `writeClipboardTextStrict` (Phase B deduplicates the two dynamic imports into one helper; Phase C updates path to `../actions`).
3. `src/mock.ts`, `src/mockPageHost.ts`, `src/publishedBackend.ts`, `src-tauri/src/lib.rs`, `src-tauri/src/load_wait_guard_tests.rs`, and `src/ipc.gen.ts` include two post-base commands (`get_spellcheck_languages` and `page_unsaved`); preserved throughout Phases A–C and reflected when regenerating `src/ipc.gen.ts`.
