# og persisted-format census (batch 5b)

The pinned count is **36 durable layouts** in `scripts/lib/og-enforcement.mjs`.
Several rows share a low-level writer. A format means a byte layout or durable
directory convention, not each JSON key or filename. Temporary files used for
atomic publication have the same payload as their final name.

| Format | Where it is written | Writer evidence |
|---|---|---|
| Page Markdown | configured pages and journals directories, `.md` | `crates/tine-engine/src/transaction.rs` `PagePlan::save_page` (renders); `crates/tine-pagehost/src/page_host/production.rs` `page_temp`, `page_publish` (writes) |
| Page Org | configured pages and journals directories, `.org` | `crates/tine-engine/src/transaction.rs` `PagePlan::save_page`; `crates/tine-pagehost/src/page_host/production.rs` `page_temp`, `page_publish`; `crates/tine-text/src/org.rs` |
| Graph configuration EDN | `logseq/config.edn` | `crates/tine-store/src/store.rs` `Store::create_graph`; `crates/tine-ops/src/config.rs` (`update`, `config_after_rename`) |
| Graph link identity | `logseq/tine-graph-id`, one UUID + LF (37 ASCII bytes), created when the app opens a graph without one (not in a Git repository with a remote: there after Tine's first good sync cycle), by Copy link or by `tine page current` | `crates/tine-engine/src/link_identity.rs::ensure_link_identity`, through the existing guarded `Transaction::create` (ADR 0071; Martin 2026-10-04, D-20261113-PG) |
| Graph stylesheet | `logseq/custom.css` | `crates/tine-ops/src/custom_css.rs::ensure_custom_css` creates a missing file, only, through the guarded `Transaction::create` (GH #610, Settings > Edit custom.css); `read_graph_stylesheet` in the same file reads it and `save_graph_stylesheet` saves the in-app editor's text |
| Graph assets | configured assets directory, original binary bytes | `crates/tine-ops/src/assets.rs` `save_asset`, `import_asset`, `import_asset_file` |
| Asset sidecar EDN | assets `*.edn`, including PDF metadata | `crates/tine-ops/src/pdf_graph.rs` `write_highlights` |
| Asset trash | `logseq/.recycle` and, for older deletions, `logseq/.tine-trash/assets/` | `crates/tine-ops/src/assets.rs` `trash_asset`; `crates/tine-store/src/model/write_rules.rs` `trash_file` |
| Graph trash | `logseq/.recycle` and, for older deletions, `logseq/.tine-trash`, retired page/config bytes; entries in `.recycle` are `<stamp>__[<reason>__]<path>` (the graph path with `_` for `/`), a long name's stem cut to fit 255 bytes (`atomic_file.rs::prefixed_name`, C3Y) | `crates/tine-store/src/model/write_rules.rs` `trash_file`; `crates/tine-engine/src/transaction.rs`, `transaction/move_file.rs`; `crates/tine-pagehost/src/page_host/production.rs` `trash_move` |
| Case-move temporary entry (GS1) | `logseq/.tine-respell/<graph-relative path>`, the whole page bytes while a two-step case-only move runs on a provider that keeps the old case (Android shared storage); per device, never staged by git, pulled or indexed; empty folders removed at launch | `crates/tine-engine/src/transaction/move_file.rs::respell_through_temporary`, `PagePlan::complete_case_moves` (run first in `page_host/binding_launch.rs::launch`); trash name `<stamp>__respell__<path>` (flattened as above) when the name is taken |
| Device settings JSON | app data `tine-settings.json` | `src-tauri/src/settings.rs:18`, `:84`; `src-tauri/src/device_io.rs:149` |
| Graphs of this device | app data `tine-settings.json`, key `graphs`: `[{"key","place","id","folder"}]`; `key` is the path the graph had when its entry was made (`<path>//<id>` when another graph has that one, `<path>//<id>//<folder>` for a second copy; builds between releases wrote `<path>//<n>`), never changes and names every store and setting of the graph; `place` is its folder now, empty once another graph is there; `id` is its `logseq/tine-graph-id`; `folder` is the file system's number of the folder, null where there is no lasting one. Unknown fields, and an entry that is not understood, are kept as they are; without the list a graph has the names made from its path | `crates/tine-owner/src/register.rs` `arrive`, in the settings write of an open or a move |
| Graph move records | app data `tine-settings.json`, key `graph_moves`: `[{"from","graph","stage"}]`, an absolute path and the graph's `key`; `{"copying":{"copy"}}` = `from` is still the graph and the hidden folder `copy` beside the target (`.tine-moving-<uuid>`) may be partial; `{"moved":{"sha256","dated"}}` = done and `from` waits for the user to delete it, written together with the graph's new `place`; `sha256` is one digest of every name and byte that was copied, `dated` up to 16 files of the copy as `[path, length, date]`; offered only while a `dated` file is untouched in the graph and done only while `from` has that digest; `{"deleting":{"aside","copied"}}` = `from` is or is about to be renamed to the hidden `aside`, whole, and goes back; `{"left":{"copied","marks"}}` = `from` is that hidden folder and files in it are deleted, `marks` is 16 hex digits for each name and its bytes that it held, and only the user's next press deletes more. A record goes when its old folder is gone or opened again. A Tine that does not know the key keeps it | `src-tauri/src/graph_move.rs` `record`, read by `resume` at each Android graph open |
| Seen git baseline JSON | app data `seen-git/<session-id>.json`: version 1, first-open commit/time and per-page path/seen commit/time; null commit is an unborn empty-tree baseline; disposable, never in a graph (D-20261028-SG, ADR 0079) | `crates/tine-owner/src/seen.rs` `save` via `tine_files::atomic_file::atomic_write`; initialization once, then leave/mark only when baseline differs; 0 per edit |
| Graph session JSON | app data `sessions/<graph-id>.json` (legacy `tine-session.json`) | `src-tauri/src/settings.rs:329`, `:347`, `:526`, `:544` |
| Workspace registry JSON | app data `sessions/<graph-id>-workspaces.json` | `src-tauri/src/settings.rs:361`, `:425`, `:442`, `:479` |
| Backup page copy | schema-2 snapshot `journals/`, `pages/` (configured roots only), original Markdown/Org bytes; no longer written since og-B, still listed and restored | `src-tauri/src/backup/restore.rs` `read_verified_dir_files` (read) |
| Backup configuration copy | snapshot `logseq/config.edn`: a schema-2/3 directory file (no longer written since og-backup-zip, still listed and restored) or a schema-5 zip entry | `src-tauri/src/backup.rs` `capture` → `archive::write_archive` |
| Backup asset copy | snapshot assets `*.edn` sidecars, original bytes, in a schema-2/3 directory (read only) or a schema-5 zip entry under `assets/` whatever the assets target | `src-tauri/src/backup.rs` `read_store_area(Area::Assets)` → `archive::write_archive` |
| Backup manifest JSON | schema 5: the zip's last entry `tine-backup.json`, fields `schema`, `writer`, `root`, `journals_dir`, `pages_dir`, `graph_text_policy`, `files: [{path, len, sha256}]`, `complete` and a canonical-JSON SHA-256 `checksum` (ADR 0074); schemas 2/3: `snapshot.json` with `graph_text_policy` {version 2, `hidden`, `hidden_parse_failed_closed`} and `writer: "og"` (master's wire format, ADR 0062), still read, no longer written | `src-tauri/src/backup/archive.rs` `encode_manifest`, `parse_manifest`; `src-tauri/src/backup.rs` `read_manifest` (schemas 2/3) |
| Backup graph-text copy | every file in the graph-text scope (`Area::Graph`), original Markdown/Org bytes: a schema-5 zip entry at its graph-relative path, or a schema-3 directory's `graph/<graph-relative path>` (read only) (ADR 0062) | `src-tauri/src/backup.rs` `read_store_area(Area::Graph)` → `archive::write_archive` |
| Backup zip snapshot | app data `backups/<graph-id>.zips/<name>.zip` (schema 5): stored or raw-Deflate entries, UTF-8 name flag for non-ASCII names, version needed 10/20 (45 on the ZIP64 end record), ZIP64 count-only (the end-record pair for 65,535 or more entries; sizes and offsets stay below 4 GiB under the limits), manifest last; `.partial-<name>.zip` while written; the namespace's 0-byte `lock` file (ADR 0074, Martin 2026-10-11 "for now do full zips") | `src-tauri/src/backup/archive.rs` `write_archive`; `src-tauri/src/backup.rs` `publish_zip`; `crates/tine-files/src/file_lock.rs` |
| PDF highlights EDN | PDF `*.edn` sidecar and generated `hls__` notes page | `crates/tine-ops/src/pdf_graph.rs` `write_highlights`; `src-tauri/src/commands.rs` `write_highlights` |
| Published site | export HTML/CSS/assets under publish destination | `crates/tine-store/src/publish.rs` `Store::publish`; `crates/tine-render/src/render.rs` `publish_graph`, `publish_query.rs` |
| Restore recovery | retired files under `logseq/.recycle/<id>` (schema-3 whole-graph text under `<id>/graph/<graph-relative path>`) and `assets/.tine-restore-recovery/<id>` | `crates/tine-pagehost/src/restore.rs` `restore`, `reserve`, `move_if_present` (retirement rename, copy fallback), `retire_extras` |
| Plugin package | app data package `manifest.json` and `plugin.wasm` | `src-tauri/src/plugins.rs:420`, `:422` |
| Desktop launcher | Linux icon and `.desktop` entry | `src-tauri/src/linux_window_identity.rs:80`, `:138`, `:147` |
| Debug log | optional `tine-debug.log` or `TINE_DEBUG_LOG` | `src-tauri/src/debug.rs:27`, `:36`, `:66` |
| Diagnostic history JSONL | app data `diagnostics/history.jsonl`, fixed-shape events, ≤ 1 MiB (ADR 0058) | `src-tauri/src/flight_store.rs` `write_history` |
| Diagnostic session marker | app data `diagnostics/session-active` and `diagnostics/process.lock`, empty files (ADR 0058) | `src-tauri/src/flight_store.rs` `set_session_active`, `open` |
| Diagnostic report JSON | a user-chosen file from Settings → Help & diagnostics → Save report (ADR 0058) | `src-tauri/src/flight_store.rs` `save_report` |
| Concord base ledger | app data `concord-ledger-og/<graph-id>/` (never master's `concord-ledger/`, whose layout differs; og never reads, prunes or writes it): per page `pages/<sha(path)>/index.json` + ≤ 2 text blobs, per sync copy `pins/<sha(path)>.{json,blob}`; disposable, never under the graph root (ADR 0056) | `crates/tine-pagehost/src/concord_ledger.rs` `LedgerFiles::write` (via `tine_files::atomic_file::atomic_write`) |
| Kept texts | app data `kept-text/<graph key id>/<name>.json`, and `kept-text/device/<name>.json` for texts of no graph (Quick Capture, the CSS for every graph): one text typed into a box that waits for its button, `{"version":1,"rev","place","text","at"}`; `rev` names this state of the text and its place; `place` is the window's (`src/keptText.ts` `KeptPlace`: a capture or custom CSS) and is not read in Rust; a file of another version is listed with its text and never written; one whose text cannot be read stays and is named (ADR 0084) | `src-tauri/src/kept_text.rs` |
| Draft store JSON | app data `drafts/<graph-id>.v1.json`, unsaved drafts of pages that could not be saved, ≤ 64 records and 8 MiB, enforced on read (a file past either bound is set aside) and on write (ADR 0061) | `src-tauri/src/drafts.rs` `write_unlocked`, `bounded_records` |
| Launch checkpoint | app data `launch-checkpoints/<graph-id>.bin`: magic `TINECKPT`, format version, a postcard header (lsdoc tag, graph root, config key of the build-read settings, lengths, SHA-256) and a zstd postcard dump of the whole published generation with per-file stamps; disposable, never under the graph root, any mismatch or damage means a full build (ADR 0070) | `crates/tine-store/src/store/checkpoint.rs` `Publisher::write_once` (via `atomic_file::atomic_write`) |
| Share inbox | app-owned `share-inbox/` (iOS App Group container, Android `filesDir`), never under a graph root: per item `<id>/item.json` + resource files (native producers, published by one directory rename from `.tmp-<id>/`) and `<id>/prepared.json` (bound graph, frozen day, shaped block, imported assets, armed revision, written flag); removed after ingest, leaving an empty `.committed-<id>` tombstone pruned after 30 days (Android redelivery check); Android also keeps a `.receiving-<id>` summary marker only while copying a share (a leftover one is reported at the next start, then deleted); unreadable items kept as `.rejected-<id>/` (ADR 0073; Martin 2026-10-10 (Rule 8 new persisted format: share-inbox)) | `src-tauri/src/share_inbox.rs` `prepare` and `commit` (tombstone), both via `device_io::atomic_write`; producers `src-tauri/ios-app/Shared/ShareInbox.swift`, Android `ShareIntake.kt` (`InboxWriter`, `deliver`) via `NativeIntegrationsPlugin.kt` |
| Quick share records JSON | app data `quick-shares.json`: `{"v":1,"shares":[{"share_id","state","account_id","login","gist_id"?,"created_at","title","pages","key"}]}`, this device's shares with each link's key (secret), owner-only 0600 from creation, rewritten whole; never in a graph, not synced (ADR 0076) | `src-tauri/src/quick_share/records.rs` `Records::update_shares` → `crates/tine-files/src/atomic_file.rs` `atomic_write_private` |
| Quick share account JSON | app data `quick-share-account.json`: `{"v":1,"login","account_id","token","scopes","connected_at"}`, the GitHub OAuth token (secret), owner-only 0600 from creation; deleted on Disconnect (ADR 0076) | `src-tauri/src/quick_share/records.rs` `Records::store_account` → `atomic_write_private` |
| Git credentials JSON | app data `git-credentials.json`: `{"v":1,"accounts":[{"origin","username","token","signed_in_at"}]}`, one HTTPS token (secret) per remote origin `https://host[:port]`, owner-only 0600 from creation, rewritten whole; deleted with the last Sign out; never in a graph, the repository config or the webview settings; an unreadable or newer file reads as signed out (ADR 0078 §5; **pending Martin: GIT-CRED, ADR 0078 open question 2**) | `crates/tine-owner/src/git_sync/credentials.rs` `Tokens::write` → `crates/tine-files/src/atomic_file.rs` `atomic_write_private` |
| Git way-out ref | in the graph's Git repository, `refs/tine/way-out`: names the commit an unfinished way out goes to (both sides joined); means nothing unless `HEAD` is that commit's first parent, deleted when it is finished; never pushed (ADR 0078 §4). `.git/tine-ignore-rules/` exists only while ignore rules are compared; one left by a crash is replaced | `crates/tine-owner/src/git_way_out.rs` `begin`, `under_rules` |

Opening a graph PDF reads its existing primary or active legacy sidecar without
creating, rewriting or moving graph files. The first highlight or annotation
creates the necessary sidecar and notes page through the existing guarded writer.
Reader page and zoom changes use the existing pane routes in the graph session
JSON, rather than writing the PDF sidecar; existing sidecar view state still loads.

The graph session JSON may carry `workspaceId`, the ID of the workspace that
produced it. On startup, a matching live session is fresher than the registry's
parked snapshot. If the session is missing or its `workspaceId` differs from the
registry's `activeId`, the registry's active workspace snapshot wins only when
no live route or session intent changed since the session read. An intervening
live edit wins instead, and the skipped recovery is reported to the user. This
resolves a crash after the registry switch was published but before its
scheduled session save without replacing newer live work.

The draft store holds a page's editor draft only while that page's edits cannot
be saved (a conflict or a failed save); an ordinary save never writes it. Its
`live-conflict` record kind is the Concord live-draft capsule (og 21a): the
same record plus `base_rev` / `observed_rev`, a record in this store rather
than a second store, with the envelope still `version: 1` (no new format; ADR
0061 amendment).
Restore recovery contains the original file bytes, not a new syntax.

The count test pins the vocabulary and compares low-level writer-site counts
against `2d0349368` to catch uncensused new writes. A caller may still route a
new name through an existing generic writer, so review of store entry points
remains necessary. New formats require an ADR and Martin's approval under
OG-RULES Rule 8; their writer sites are listed in `APPROVED_WRITER_SITES`.

The experiment build's one-time config seed (`src-tauri/src/experiment_config_seed.rs`,
temporary, `docs/app-identity.md`) adds **no format**. It copies census files
byte for byte (device settings, graph sessions, workspace registry, plugin packages, the
webview's own store) from the released Tine's app-data dir into the experiment's. Its
writer sites are approved in `APPROVED_WRITER_SITES`. The same document classifies each
app-data entry the released Tine writes as read as-is or master-only.

Graph link identity costs one tiny file per graph written once, zero bytes/files per ordinary 1- or 60-block edit and zero transport. Opening and browsing only read it; a copied graph shares it, with a device-local choice remembered in the existing settings JSON. Existing malformed identity is preserved and reported.

Quick share's records (ADR 0076) cost no graph bytes. The share's in-graph
trace is the `tine.share:: <login>/<gist_id>` property on its export definition
(`tine.share:: pending/<record id>` while its upload is unconfirmed),
an ordinary page edit through the guarded save (no new format: a block property
in Page Markdown/Org). `prepare`'s private build graph holds the selected pages
in memory (`WholeGraph::subgraph`) and writes nothing.
