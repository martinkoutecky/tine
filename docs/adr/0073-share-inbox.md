# 0073 — Share inbox for native capture

Status: Accepted (Martin 2026-10-10 (Rule 8 new persisted format: share-inbox); native-integrations batch, GH #608).

## Context
The iOS Share Extension, the "Add to Tine journal" App Intent, the Android
`ACTION_SEND` share target and the Android Quick Settings tile all hand Tine
text, a link or images while the app may not be running. OG (Logseq)
behaviour, approved by Martin: a shared item becomes a new block at the bottom
of today's journal (`frontend/mobile/intent.cljs`, `frontend/handler/quick_capture.cljs`).

Native code must never write graph files: graph writes go through the one
audited save path (temp + fsync + rename + base-revision guard + lock), and the
iOS extension runs in a separate process that cannot take the app's lock. The
item therefore has to wait somewhere durable until the app can write it.

No existing persisted format expresses this:
- the graph (pages, assets) is exactly what native code must not write;
- the draft store (ADR 0061) holds unsaved editor text of one page, per graph,
  inside the app; it has no resources and is not writable by a second process;
- device settings JSON is a single document rewritten by the app; a second
  writer (the extension) would race it, and binary resources do not belong in it;
- the launch checkpoint and Concord ledger are disposable caches; an inbox item
  is user data until ingested.

## Decision
One app-owned **share inbox** directory, never under a graph root:
iOS `<App Group group.page.tine.Tine>/share-inbox/` (falling back to the app's
Application Support when the App Group is not provisioned), Android
`<filesDir>/share-inbox/`. Desktop has none.

Layout, one directory per item:
- The shared envelope limit is `MAX_ITEM_BYTES = 1024 * 1024` (1 MiB), inclusive,
  measured on the exact UTF-8 JSON bytes, including escaping, metadata and resource
  descriptions. Rust's reader, Swift `maxItemBytes` and Kotlin
  `MAX_SHARE_ITEM_BYTES` agree on this limit (L7s4-02). Producers refuse larger
  envelopes before writing `item.json` or publishing; they never truncate or
  report success for a refused share. Threat: a valid but oversized share from
  another app that the bounded reader could not ingest. The format is unchanged.
- `<id>/item.json`: `{version: 1, source: "android"|"ios", created, text?, title?, url?, resources: [{file, name, type}]}`
  plus the resource files. `source` selects the producer's OG shaping path
  (src/shareShape.ts). Producers write `.tmp-<id>/`, sync every file and the
  directory, publish it with one directory rename and sync the inbox before
  they report success, so a partial item is never visible and a confirmed
  one survives power loss (Android `ShareIntake.kt` `InboxWriter`, iOS
  `ShareInbox.swift`, `F_FULLFSYNC`).
- `<id>/prepared.json`: `{graph, day, ordinal, destination, markdown, assets, armed, written}`, written by
  the app through `device_io::atomic_write` (src-tauri/src/share_inbox.rs)
  before each step that touches the graph:
  - `graph`: the canonical root of the graph the item is bound to;
  - `day`: the frozen label used for `{date}`;
  - `ordinal`, `destination`: the journal ordinal recorded before the first
    journal read and its `{path, proposed}` answer once selected;
  - `markdown`, `assets`: the shaped block and the asset files imported for
    it, recorded before any append (null/empty until then);
  - `armed`: `{before}`, recorded inside the admitted read the append uses,
    immediately before the insert: the day file's content revision (null
    when absent). Diagnostic only: recovery never compares content;
  - `written`: set once `watchCapture` witnesses Tine's own publication of the
    appended blocks, before the commit.
- `.trash-<id>/`: a committed item between its rename and its removal.
- `.committed-<id>`: an empty tombstone the commit writes durably before the
  item leaves; a listing removes it after 30 days. The Android producer
  reads it so a redelivered share occurrence is not published again.
- `.receiving-<id>` (Android): written durably by the producer before it
  copies a share, holding a short summary (the first 60 characters of the
  text, or "N images"); deleted once the item is published and its inbox
  sync succeeded, or the share is refused with a message. At the next start
  a leftover marker whose item or tombstone exists is deleted only after an
  inbox sync succeeds; one with neither (the process died mid-copy, or an
  unsynced rename was lost) shows "A share to Tine was interrupted and
  wasn't saved: <summary>. Please share it again." and is deleted only
  after that notice is shown, so a crash in between repeats the notice. An
  unreadable marker reports "a shared item" without affecting the others.
  The app's listing ignores it. Creating the inbox, or finding it existing,
  always syncs its parent directory before the first marker is written.
- `.rejected-<id>/`: an item that could not be read, kept, never deleted.

Ingest (src/shareIngest.ts) runs at launch, on resume and on the native
`inboxChanged` event, one item at a time. The document owner receives the
native listing and gives ingest a view with the operation id, recorded
ordinal if any, coarse state and unrendered content. A listing's
`appendToDay(ordinal, id, content)` looks up recovery by id within that
listing and refuses an ordinal that differs from intake's recorded one.
For a fresh item, the owner fixes the day from one clock sample at append
start. Label-only items use their stored label.

The owner uses the existing inbox protocol to update the recovery record.
It returns a write receipt, a pending message, or a refusal. A fresh Android
append can reveal its block by passing the opaque receipt to the navigation
door. The partition needs one inbox listing and adds no reads or writes.
Loss-free comes first, then no
duplicates (losing a shared item is worse than one rare duplicate). The
states, each durable in `prepared.json` before the next step (review round 2):
1. bound: record the graph and selected day, then record its physical file
   or vacant proposal once the day read succeeds;
2. shaped: import the item's files into that graph (once; the names are
   recorded) and record the shaped block (OG transcription, src/shareShape.ts);
3. armed: inside `writeOwned`, the shared capture writer records the admitted
   journal's revision, then inserts the block and starts the audited save
   without yielding. A page that changed meanwhile and is still the day's
   file takes the block as it now stands: the armed revision is recorded, not
   compared. If the page now holds another file, nothing is inserted and the
   next ingestion pass asks the day owner again;
4. written: recorded once `watchCapture` witnesses Tine's own publication of the appended blocks;
5. commit: tombstone, then remove the item.

Recovery never acknowledges an item on content equality:
- `written`: commit the item. A later edit or removal of the block is the user's;
- recorded graph is not the bound one: keep the item silently until that
  graph is bound (no toast, no import, no write into another graph);
- an unwritten item re-asks the day owner for the recorded ordinal and goes
  to the file that holds that day now: the recorded path, or the one file
  another writer made, renamed or left for the day since. A changed path is
  recorded, and the block shaped for it, before the append. When the recorded
  file still holds the day but is no longer the day's first answer (the file
  the day opens), nothing is guessed: the item stays pending and the message
  names both. Otherwise the item goes to the file the day opens, also when a
  second file holds the day.
- within one process, `watchCapture` tracks the block ids from the item's
  append. When a send's projection folds a captured root into the pre-block,
  that send holds the root only if the pre-block begins with its contributed
  text as whole lines. Equal text from another source or elsewhere in the
  pre-block gives no credit. Use disk ends an unproved watch.
  Observed own publication authorizes writing the marker and
  acknowledging the item without another append; while unproved, the item
  remains pending for that binding without a second insert.
A failed write keeps the item and shows an error toast.

Producers save a share whole or refuse it with a message: at most 32 files,
none over 64 MiB, enforced while collecting (iOS checks a file's size before
reading it). Android accepts only `content:` images from another app's
provider and decodes and validates the whole intent before any work. Each
Android share intent is one occurrence: its first receipt stamps a random id
on the intent (`page.tine.app.SHARE_OCCURRENCE`, carried across process
death in the Activity's saved state), and the item is named by it. Every
delivery of that intent (fresh, restored, from Recents) checks for `<id>` or
`.committed-<id>`: if either exists, the inbox is synced and the arrival
announced; otherwise the item is (re)published with the full barrier order.
One delivery per occurrence runs at a time; equal content shared twice is
two occurrences and two items. A redelivery whose files can no longer be
read (the sender's grant ended) is refused with a toast naming the file.

Routes stay open-only (ADR 0071): `tine://today`, `tine://search[?q=]`,
`tine://capture` and graph-less `tine://page/<name>` (current graph) open or
focus; `capture` starts editing an empty bottom block of today's journal. A day that
is still missing gets its daily template first, as it does for a share or Quick
Capture; otherwise nothing is written until the user types.

## Refusal table
The threat model is `specs/notes/2026-08-07-trust-model-and-threat-model-decision.md`.
Every refusal keeps the item; none refuses to open the graph.

| Refusal | In-scope threat | Outcome |
|---|---|---|
| `item.json` undecodable, over 1 MiB, unknown version, a resource name that is not a plain file name, a missing resource, more than 32 resources, or no text, link or file | producer interrupted by crash/power loss on a file system without atomic directory rename; disk error | moved to `.rejected-<id>/`, user told |
| `prepared.json` undecodable or over 4 MiB | disk error (the write is atomic) | moved aside likewise; re-preparing could duplicate a landed append |
| `.tmp-<id>/` older than 24 h | producer crashed mid-write; the user saw no confirmation | swept |
| item bound to another graph (`prepared.graph`) | honest graph switch between a write and its commit | kept silently; ingested when that graph is bound again |
| The recorded file still holds the day, but the day opens another file | external edit, sync delivery or another writer | item stays pending, the append writes nothing and the message names both files |
| Android share whose stream is not a `content:` URI, or one Tine's own package provides | another app (malformed or hostile) asks the exported share target to copy a file only Tine can read | whole share refused, user told |
| Android share with a malformed `EXTRA_STREAM` (another Parcelable, null entry, unparcel failure) | malformed input from another app | whole share refused, user told; no crash |
| share with more than 32 files, a file over 64 MiB, an unreadable file or a non-image file (both platforms); iOS: a second different web link or an unsupported attachment | provider error; content Tine does not store | whole share refused, user told; never saved in part |
| producer write, file or staging-directory sync, or rename fails | disk error, full disk | nothing published, user told |
| producer's inbox sync fails after the publishing rename | disk error | Android: retried once; if it fails again the user is told the share may not be saved and to share it again if it does not appear, and the `.receiving-<id>` marker is kept. The visible item is still ingested normally, but ingestion is not guaranteed if another crash or power loss discards the unsynced rename first; a lost item is then reported at the next start from its marker. iOS: the item is visible and is ingested; not reported as unsaved |
| item id not `[A-Za-z0-9_-]{1,64}` | malformed producer output | ignored by prepare/commit; listing never yields it |

## Unit cost
Per share: one item directory with `item.json` (71 bytes of envelope plus
the text/title/URL; a 5-character text share is 86 bytes), the resource files
at their original size, and five normal writes to one `prepared.json`
(day, destination, shaped, armed, written). The ordinal and destination add 84 bytes
for an existing `journals/2026_11_09.md` in compact JSON, with the same
overhead on a one-block or a 60-block journal. The inbox has 2 + resources
files, all removed after
ingest, plus one empty `.committed-<id>` tombstone (0 bytes, one file) kept
30 days, and on Android one `.receiving-<id>` marker (the summary, at most
about 64 bytes) that exists only while a share is copied. The graph
receives what OG writes:
one appended block on the item's journal day (the existing whole-page save
cost on 1- and 60-block journal pages) and one asset file per image.
Ordinary edits on 1- and 60-block pages add zero inbox bytes, files or
transport. The inbox is device-local and never synced. The envelope was
measured on 2026-10-10. The destination overhead was measured on 2026-12-05
by serializing the new fields as compact JSON, including their separators.

## Consequences
Nothing can lose an item. What can duplicate one:
- an append to an existing claimant can repeat when the app is killed
  after the journal flush reached disk and before `written` did. This
  includes a failed flush whose block autosave later wrote before exit.
  An append that created the day's file repeats in the same way: that file
  holds the day;
- Android: a share intent the system relaunches from Recents after its
  Activity finished, or after a reboot, comes back without its stamped
  occurrence id (the saved state is gone) and is published again; one whose
  files can no longer be read is refused with a message instead;
- Android: a redelivery more than 30 days after its commit (the tombstone
  was pruned);
- an item interrupted between importing its files and recording them is
  re-imported on retry, leaving orphan asset files (no duplicate block).
Other effects:
- an item bound to a graph the user no longer opens waits in the inbox
  until that graph is opened again; it is not moved to the current graph;
- after the app stores the ordinal, retries select that day;
- Android: a share delivered to a running Activity (`onNewIntent`) whose
  process dies mid-copy is not redelivered by the system and is not saved;
  the next start reports it from its `.receiving-<id>` marker, naming it;
- Apple provisioning needs the App Group on the app and extension App IDs.
