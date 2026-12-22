# 0070. A dumb launch checkpoint serves the last published generation at launch

- **Status:** Accepted (Martin, 2026-10-02). The design is SPEC-storage §7.6;
  Martin set the persisted memos and the write cadence on the same day.
- **Date:** 2026-10-02
- **Unit cost:** no per-edit write. Each checkpoint rewrites the whole dump,
  memos and lazily built indexes included (`FORMAT` 3):
  - g13k (13,000 pages): 121.2 MiB raw (127,075,709 B), 20.7 MiB on disk
    (21,705,612 B), written in 773 ms;
  - Ellis's graph: 96.1 MiB raw (100,738,102 B), 29.4 MiB on disk
    (30,864,978 B), written in 693 ms;
  - the anonymized real graph (1,075 pages): 4.7 MiB raw (4,940,055 B),
    1.09 MiB on disk (1,142,584 B), written in 35 ms.

  These are release builds measured by
  `crates/tine-store/examples/checkpoint_launch_bench.rs` after Ctrl-K, one
  full-text search and one backlinks read, so the memos and indexes hold what
  a short session builds. Byte counts are identical across runs and were
  measured on FORMAT 3. The write times are the median of 3 on the FORMAT 2
  build of the same body (FORMAT 3 changed only the header); the FORMAT 3
  rerun ran at load average 70 and its timings are not usable. Warm Ready on
  that build: g13k 998 ms, Ellis 753 ms, anonymized 48 ms. FORMAT 1, which
  wrote no memos, was 20,452,145 B and 1,109,631 B for g13k and the
  anonymized graph. Each checkpoint writes 1 file (plus its temporary
  sibling, renamed over it). Transport bytes are 0, because the checkpoint is
  never synced. Removing a graph from the known-graphs list deletes its
  checkpoint.

  **Frequency bound** (Martin, 2026-10-02): a checkpoint is due 60 s after the
  last dirtying publication (`IDLE`), but never sooner than 5 min after the
  previous write (`MIN_INTERVAL`); continuous editing still gets one within
  10 min of the change (`MAX_AGE`). That is at most 12 writes an hour: about
  260 MB/hour on g13k, 370 MB/hour on Ellis's graph and 13.7 MB/hour on
  the anonymized graph in the worst case (bursts of edits each followed by a
  minute's pause). Continuous editing gives 6 an hour. The one exception is
  a store that launched cold (no checkpoint loaded): its first checkpoint is due 5 s after its last
  publication (`FIRST_IDLE`), so the next launch is warm; that is one extra
  write per cold launch. A launch with no external changes writes nothing
  unless the session builds lazy state the checkpoint lacks (below).

  **Read-only sessions** (Martin, 2026-10-02): a lazily built index or memo
  counts as a change on the same cadence. A session that only reads
  typically writes one extra checkpoint, once its Ctrl-K, backlinks and
  queries have built what the loaded checkpoint lacked; each later write
  needs new lazy state (another index built, a memo that grew) and still
  obeys `IDLE` and `MIN_INTERVAL`, so the 12-an-hour bound holds. A session
  whose lazy state the checkpoint already holds writes nothing. The idle
  publisher looks every `LAZY_POLL` (30 s): a few lock reads, no build, no
  I/O.

## Context

GH #623: launch rebuilt every parsed page and index from the files on each
start. On g13k a cold launch takes 2.8 s to Ready; Ellis's graph took 23 s.
SPEC-storage §7.6 (Martin, 2026-10-02) fixes the remedy: a deliberately dumb
dump of the whole published generation, loaded whole and reconciled by a full
stat diff. There is no partial load, no lazy load and no incremental persisted
index.

## Decision

Development follow-up (HB4 / HI1 / HJ6, L10-06; FORMAT 19): the block-id index
is exact and eager, including every runtime uuid and authored `id` property,
with all owning page slots in ascending order. The checkpoint writer derives
its serialized keys from the captured pages in the structural id space that
`assign_doc_runtime_ids` assigns on load. It performs that work off the store
writer; the loader decodes the index directly and never reconstructs it from
the block forest. Runtime UUIDs are stored as one packed 16-byte-id buffer per
page slot, with exact authored ids alongside. The writer borrows documents and
their cached projections; it neither clones page forests nor builds a temporary
owner tree. Cold construction sorts borrowed ids once and consumes unique
entries in a linear AVL build alongside the other independent index workers.
Decoding keeps canonical lowercase UUIDs as u128 keys in a separate persistent
AVL with inline entries, without allocating a string or entry Arc per id.
Other spellings keep exact string keys. The writer and loader share namespace
and structural-child derivation. Live publications replace only changed pages' ids.
Dangling references require no page walk, and a moved id retains its surviving
owner across a warm launch. Invalid owner slots decline the whole checkpoint,
as any other mismatch does. The disposable cache remains postcard+zstd with
the same guarded atomic replace and idle cadence. Measurements and the I-25
unit-cost line are recorded in the exact-block-index implementation receipts.

Measured 2026-10-25 against og `8796c6316`, using the existing release
`checkpoint_launch_bench` (open → Ready; cold means no checkpoint), with
seven interleaved trials per binary and mode, excluding warmups. Every Rust
benchmark process ran under a 2 GiB address-space cap. The source graph was
read only; both fixtures were copies under the worktree's ignored artifacts.
The second fixture retains the 1,075 source files and adds unchanged copies
with distinct filenames to reach 13,000. It is **not** the historical g13k
fixture measured above, whose location was not supplied.

| Fixture | Warm median, ms (before → after) | Cold median, ms | Checkpoint bytes | Checkpoint write median, ms |
| --- | --- | --- | --- | --- |
| Anonymized, 1,075 pages | 47.7 → 51.3 (+3.7) | 98.9 → 100.3 (+1.4) | 1,410,073 → 1,668,484 (+258,411) | 43.1 → 43.9 (+0.8) |
| Derived, 13,000 files | 563.0 → 579.1 (+16.1) | 922.8 → 939.2 (+16.5) | 8,729,252 → 11,705,012 (+2,975,760) | 447.7 → 477.3 (+29.6) |

Raw postcard size grew by 256,316 B and 3,087,551 B respectively. On the 13k
fixture that is 17.41 raw / 16.78 compressed bytes per distinct held id, versus
r0's 40.05 / 22.88. The r2 compact index retains 15,687,904 allocator-usable
live heap bytes (14.96 MiB, 88.4 B/id) for 177,374 ids, versus r1's
27,040,016 B (25.79 MiB, 152.4 B/id), a 42.0% reduction using the same probe
under the 2 GiB cap. Live allocations fall from 533,020 to 178,272. Raw wire
size is unchanged from r1; both binaries load each other's FORMAT 19 caches.
The same run interleaves og, r1 and r2: r2 warms 10.9 ms faster than r1 on
13k, with cold launch 59.6 ms slower; all og-relative launch/write budgets
are met. Checkpoint writer-held capture is 4.5 → 6.9 ms and 61.0 → 67.3 ms;
load-id derivation and encoding run after capture. Historical g13k acceptance
remains unverified. The index adds zero bytes or files per edit;
the checkpoint is rewritten only on the existing cadence, one file per write.

- **Where:** app data `launch-checkpoints/<graph-id>.bin`, keyed like the
  session and draft files (`settings::session_id`), never under the graph root.
  The app-data directory is Tauri's `app_data_dir` (`graph::checkpoint_app_data`,
  as `concord_ledger::attach` uses) on all five shipped targets: Linux,
  Windows, macOS, iOS and Android, with no platform branch. The first revision
  used the `dirs` crate, which has no Android arm (it resolves
  `$HOME/.local/share`, outside the app sandbox), so mobile launches kept no
  checkpoint. Checked with `cargo check -p tine -p tine-store` for
  `aarch64-linux-android` and `aarch64-apple-ios` (fake C compiler and SDK
  root; not run on a device). Unit tests keep none.
- **Format:** magic `TINECKPT` and `FORMAT` (u32), then a postcard header:
  - the lsdoc tag;
  - the canonical graph root;
  - the config key (below);
  - the raw and payload lengths;
  - the payload SHA-256.

  After the header comes the zstd-compressed postcard body:
  - the published `GraphState`: parsed pages, entry list, the explicit,
    reference-candidate, alias, real-name, icon and block-ref indexes, the
    exact block-id owners in load-time runtime-id space, the
    observed mtimes and content revisions;
  - the claimants and name tables;
  - every path's stamp as recorded when its bytes were read;
  - the racy set;
  - the generation's derived half, each part in whatever state it was in:
    the lazily built referenced-name, alias and block-ref-count
    indexes; the query index slot (built or seeded); and the memos (the
    derived-result cache and the query memo).

  Not written: the graph-level find-entry cache, which belongs to no
  generation, and each query plan's compiled patterns, which are rebuilt from
  its filter at load. After the launch diff, the loaded memos and indexes are
  carried or dropped by exactly the rules a publication applies in memory
  (`ReadSnapshot::capture`, `carry_memos_from`); loading adds no
  invalidation rule.

  `FORMAT` covers parser, config and index semantics, not the app version. A
  golden image test fails on any change to the body encoding.
- **Config key** (Martin, 2026-10-02: config by meaning, not bytes;
  `FORMAT` 3): the SHA-256 of exactly the config fields the build and index
  path reads, by parsed value (`Config::build_key`): `journals_dir`,
  `pages_dir`, `hidden`, `hidden_parse_failed_closed`,
  `block_hidden_properties`, `separated_by_commas`,
  `ignored_page_references_keywords`, `property_pages_enabled`,
  `property_pages_excludelist`, `favorites_page`,
  `journal_file_name_format`, `journal_page_title_format`,
  `preferred_format`, `file_name_format` and
  `enable_search_remove_accents`. A config edited while Tine was closed falls
  back to the full build only when it moves one of these; an edit to any other
  setting (UI, workflow, shortcuts, macros, favorites, logbook) keeps the
  checkpoint. The key is computed from the config the store opened with, which
  is the revision the launch diff compares the config file against, so a
  checkpoint loaded under it reconciles as one built under it. Completeness is
  enforced, not asserted: `Config::build_key` (tine-config) destructures
  `Config` without `..`, so a new field does not compile until classified, and
  `checkpoint_config_key_tests::the_config_key_is_exactly_what_the_build_reads`
  parses tine-store and every tine-core and tine-config function given a
  `Config` (with the `Config` methods they call) and fails when a field bound
  `_` is read there or a keyed field is read nowhere. The one exemption,
  `GraphMeta::from_config` (display settings returned by `Store::open`), is
  pinned by `graph_meta_stays_out_of_the_generation`.
  `checkpoint_tests::a_config_edit_while_closed_rebuilds_only_for_a_setting_the_build_reads`
  edits each of the 30 fields while closed and checks the outcome and that the
  reconciled graph equals a fresh build under the new config (byte for byte
  from a cold checkpoint, by answers from a warm one). Boundary: a value the
  app derives from config and passes in a request is part of that request,
  not of the generation.
- **Write:** one publisher thread per store (`tine-checkpoint`, registered in
  `tests/i21_owners.rs`). Two things mark the generation dirty: a
  publication that changes it (except a save that only folds or unfolds
  blocks, GH #623 item 3: it changes no index or memo, and the next launch
  diff rereads the folded file by its stamp —
  `fold_save_tests::a_fold_rebuilds_nothing_and_survives_a_warm_relaunch`),
  and lazily built state the last write or load
  lacked (`LazyMarks`: one bit per lazily built slot the checkpoint writes,
  plus each memo's entry and byte counts; the idle thread compares every
  `LAZY_POLL`, and a write or a skip that waits for the next publication
  records what it saw). `checkpoint_config_key_tests::lazy_marks_cover_every_lazy_slot_the_checkpoint_writes`
  keeps the marks in step with what capture writes. A memo that churns back
  to the same counts is missed, which costs a less warm launch, never a wrong
  answer. The thread waits for `IDLE` of quiet and `MIN_INTERVAL` since its
  last write, or for `MAX_AGE` of dirtiness (see the frequency bound). A store
  that launched cold waits only `FIRST_IDLE` for its first write; loading a
  checkpoint clears that (`Signal::loaded`). It takes the writer briefly to capture the immutable published generation, then
  encodes and writes off the writer and UI threads. The write uses
  `atomic_file::atomic_write_with_check`: temp, fsync, rename, directory sync.
  A generation that is not Ready, not yet published, or holds unreadable files
  is skipped and retried after the next idle period. Rescan
  (`Store::rebuild_graph`) stays a forced full rebuild and requests a
  checkpoint afterwards.
- **Load:** after the current config is read, the loader validates the
  checkpoint fully before anything is served, in this order:
  1. magic and format;
  2. header;
  3. parser tag;
  4. root;
  5. config key;
  6. lengths;
  7. checksum;
  8. decode, including baseline coverage of every physical page row, list
     entry, claimant and path-to-name entry (GH #905). A cached path with no
     recorded stamp cannot be reconciled by the launch diff; decline the whole
     checkpoint with `decode` and rebuild from files. This also recovers an
     older checkpoint retaining an already-removed claimant. No graph file is
     changed to repair the cache, and no format change is needed.

  Any failure is a fallback token in diagnostics and today's full build. It is
  never a refusal or a migration. If the checkpoint is good, the loaded state
  is installed and served with readiness Loading. The launch diff then runs
  against the stored stamps and rereads every changed, new, missing or racy
  path. Ready follows when that diff completes.
  A launch diff (warm or cold) that leaves a path racy schedules one follow-up
  full diff about 2 s later (`watch::RACY_FOLLOW_UP`, storage spec §5.4), run
  by the watcher, which settles it; the follow-up schedules none. It is what
  sees a rewrite no notification reported (a sync service writing to a
  network or FUSE mount):
  `checkpoint_tests::a_launch_diff_that_leaves_a_path_racy_runs_one_follow_up_diff`.
- **Stale window:** page opens read the disk and take their base revision from
  it, so no save is based on checkpoint state. Before Ready a page open takes
  neither the writer nor the launch: a page a file claims (by file name or
  `title::`) opens from the file listing, and another name, an alias included,
  is looked up in the served view, the checkpoint before Ready
  (GH #623 BR3, `store/page_open_tests.rs`). A save made in that window is a
  changed stamp to the launch diff, so it survives the load
  (`an_edit_saved_while_a_checkpoint_is_served_is_reconciled`). Graph-wide destructive operations
  wait for Ready in these ways:
  - Store transactions and restore take the writer. The launch holds the
    writer from serving until Ready.
  - The window's page rename, merge and delete, the orphan-asset trash and
    the CLI's block and page delete plan on `Store::plan_view`, whose stat
    walk of graph text waits for Ready.
  - Before a transaction takes the writer, its wait for reference
    publication reads through the crate-internal `whole_graph_reconciled`,
    which waits for Ready. The orphan-asset trash check then runs under the
    writer, where the served-but-unreconciled state cannot be observed.
  - The orphan-asset *listing* reads `whole_graph_reconciled`, so it waits
    for Ready too. It only offers candidates; each trash is re-checked by
    `check_orphan_asset` under the writer.

  2026-12-22: `whole_graph_reconciled` is gone; a read that must not answer from
  the checkpoint uses `Store::view(Purpose::Lookup)` or `Store::plan_view`, which
  wait for the launch diff.

  Every other graph-wide read may answer from the served checkpoint before
  Ready. The host opts in through `OpenOptions::launch_checkpoint`, a file in
  its app-data directory, never under the graph root.

## Refusals and threat scenarios

The checkpoint never refuses an operation. Each validation check falls back to
the full build:

| Check | In-scope scenario |
|---|---|
| Length or checksum | Torn or interrupted write, crash or power loss mid-write, disk error |
| Magic, format or parser tag | Another Tine build's checkpoint, after an upgrade or downgrade |
| Root | A moved or restored graph whose id collides |
| Config key | `config.edn` edited while Tine was closed in a setting the build reads, by an external editor or a sync delivery |
| Racy stamp | An external-editor race within the timestamp granule |

## Consequences

- **Measured** (release build, median of 3, on copies of the graphs):

  | Graph | Launch | Ready | First page read | RSS after Ready |
  |---|---|---|---|---|
  | g13k | cold | 2793 ms | 197 ms | 560 MiB |
  | g13k | warm | 1037 ms (served at 950 ms) | 154 ms | 517 MiB |
  | Anonymized | cold | 136 ms | 7 ms | 28.5 MiB |
  | Anonymized | warm | 53 ms | 12 ms | 24.1 MiB |

- **Memos are persisted** (Martin, 2026-10-02: reach the warm state as fast
  as possible). A backlinks read answered before the checkpoint is answered
  from the loaded memo after a warm launch: 42.4 ms → 0.1 ms on g13k, 1.8 ms →
  0.0 ms on the anonymized graph (FORMAT 1 vs 2, median of 3). A read nobody
  asked before the checkpoint costs what it costs cold.
- **Ctrl-K has no cache outside the generation.** An earlier revision of this
  ADR said block search used the find-entry cache; that was wrong. The Quick
  Switcher's search (`Store::search`, `run_graph_search`) reads only the
  published generation: page names through the page list, the alias and
  referenced-name indexes and the query index, block text through each
  block's projection (visible and folded text). The projection is written
  with its block, and the lazily built indexes are written since `FORMAT` 2,
  so a Ctrl-K asked before the checkpoint is warm after the launch: first
  Ctrl-K after a cold launch 344 ms (g13k), 377 ms (Ellis), 13.5 ms
  (anonymized); after a warm launch 127 ms, 94 ms, 7.8 ms, equal to a repeat
  of the same search in a running app (124 ms, 89 ms, 7.7 ms), which is the
  scan itself. The find-entry cache resolves a page name to its file for page
  opens; it is graph-level and not written. A lazy index built by a read
  makes a checkpoint due (see Read-only sessions above), so a session that
  only reads still leaves its first Ctrl-K warm for the next launch. Warm Ready did not move measurably
  (1028 ms vs 1063 ms on g13k; load 935 ms vs 970 ms).
  `checkpoint_tests::a_warm_checkpoint_loads_warm_and_answers_as_a_fresh_build`
  and the reload differential in `derived_cache_fuzz_tests` check that loaded
  memos answer as a fresh build after closed edits.
- **R5 is accepted.** A same-size rewrite that keeps the old mtime is not
  caught by the stat diff when the platform also reports an unchanged ctime and
  the stamp was outside the racy window. Examples are a sync client that
  preserves mtimes on a filesystem without ctime, or a rewrite inside one
  timestamp granule. That page's graph-wide answers stay stale until Rescan,
  but opening the page reads the disk. Tests:
  `checkpoint_tests::r5_an_unseen_rewrite_is_served_until_rescan_but_page_reads_see_disk`
  and `a_same_size_same_mtime_rewrite_is_caught_by_ctime`.
- **First page open does not wait for the launch diff.** A page open takes
  neither the writer nor the launch (see "Stale window" above): it parses the
  file directly. A page a file claims (by file name or `title::`) opens from
  the file listing; another name, an alias included, is looked up in the
  served view, the checkpoint before Ready.
- **Disk use.** About 20 MB of app data for a 13k-page graph. Removing a graph
  from Tine (`forget_known_graph`) deletes its checkpoint, best-effort: a
  failure is ignored and never fails the removal
  (`graph::forget_launch_checkpoint`).
