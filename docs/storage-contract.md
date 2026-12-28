# Development plain-file storage contract

The graph files are the durable record. A save compares the caller's revision with
the current file, then publishes whole bytes through a synced temporary file.
A create uses a no-replace rename (where the file system refuses the flag, an
absence check then a rename); replacing an existing page exchanges the
temporary with the page after the final guard and keeps what it displaced (on
Linux, Android, macOS and iOS where the file system honours the exchange; an
ordinary rename elsewhere). Where the rename is used, another local writer can
replace that file between the final comparison and rename; mandatory cross-process
locks are outside this plain-file contract. The editor retains unsaved content
on every refusal and offers conflict resolution or retry.

Every such write takes one recipe, `PreparedWrite` in
`crates/tine-files/src/atomic_file.rs`: a same-directory temporary file
`.{name}.{pid}.{seq}{tag}.tmp` (tag `""` for a replacing write, `.new`,
`.private` (owner-only from creation), `.restore`, `.capture` or `.displaced`; a long name's
stem is cut so the temporary fits whenever the name does, except the `.displaced`
name, which is never cut) is written and
fsynced; a write over a base then makes its final comparison
(`PreparedWrite::publish_if`: the target read up to one byte past the base,
then compared) after the temporary is durable, immediately before the page
host's containment check and the rename, with nothing else between; the file is
put into place and its directory is fsynced. A create is a no-replace rename
where the file system honours the flag (where it refuses it, an absence check
then a rename, see the rename table below). A replace moves the temporary,
without replacing, to its `.displaced` name and atomically exchanges that name
with the page (`renameat2` `RENAME_EXCHANGE` on Linux and Android,
`renameatx_np` `RENAME_SWAP` on macOS and iOS); the displaced name then holds
whatever the page held at the exchange, which is read the same bounded way and
compared with the base: equal, it is removed; a different regular file is
moved without replacing to a visible conflict copy beside the page,
`{stem} (Tine conflicted copy YYYY-MM-DD HH-MM-SS){ext}` (UTC; ` 2` to ` 9`
appended when taken), whose name carries the page's whole file name, so the
conflict list's sync-copy rule names that page as its winner. A symlink, FIFO,
socket or device node there is removed, as the ordinary rename would have
replaced it. A directory there is put back: exchanged back to the page path,
then Tine's own temporary is removed from the displaced name; the answer is
the ordinary rename's error over a directory, and a failed exchange back is an
error too. So another program's write landing between the start of the comparison
and the exchange is kept in that copy and the save still counts as done. Where
the file system refuses the exchange (remembered per device for the process),
when a `.displaced` or copy name holding the page's whole file name cannot be
made (a cut name would pair the copy with another page), and on Windows, the replace is an ordinary rename and a write landing in that
window is still overwritten (the R1 window). A crash between the move and
the exchange, or after it, leaves the displaced name in place; one before the
move leaves the temporary under its own name.

**A page save is done only when the page's file holds what Tine wrote.** After
the file is in place the page host reads it back once and compares the bytes with
the bytes it wrote; after the directory sync it checks that the path still holds
that file, unchanged. That file is known by a stamp taken after the bytes were
read, and **a stamp made with bytes is always of a file as long as they are**: for
another length `stamp.rs` (`FileStamp::of`, `with_bytes`) gives none, to the read
back or anyone else. A read that gives no stamp, or
during which the file's modification time
moved, says nothing about the text, whatever it read: another program may have
written behind the bytes, or be rewriting the same text. The file is then read
once more, and that read's bytes decide; if it gives no stamp either, the save is
not done. If the time moved in that read too, the
stamp taken after its bytes may be another program's, so it vouches only
together with them: the check after the directory sync then reads the path and
compares its text as well. A file system that moves the time in every read thus
cannot keep a save from ending, and no save ends on a stamp whose text was not
compared. Another program's version there, written in place or put there
as a new file, ends the save as not done:
- nothing is written over that version, and the page keeps the user's text,
  which gets a recovery copy;
- the next read of the file (the watcher's, or the retry's comparison) makes the
  page an ordinary conflict between the two. Text typed meanwhile is part of the
  user's side; a page in conflict is not saved again, so there is one question;
- exactly the same bytes are the save, whoever wrote them last;
- **the text the page held before the save is overwritten without a question**,
  also where another program put it back on purpose (a revert, a sync client
  restoring its version). A file that returns to the text the user typed on is
  never a conflict, at this moment as at any other: the save runs again and puts
  the user's text there. The other program's text is the one from before the save;
- a write Tine makes without showing the page (a rename's linking pages, a
  capture, a date shift) is told "not written yet". Its text waits as that page's
  conflict, also after a restart; a rename keeps the old page until its new page
  and linking pages are saved or their conflicts answered, then ends.

Not covered: the ordinary rename's window above (Windows, and file systems
without an exchange), where the other version is overwritten before the read back
can see it; a version that lands after the last check, which is an ordinary
outside change; a write in place that keeps the size within one tick of the file
system's clock after the bytes were read, or sets the modification time back to
what it was before the stamp is taken; a program that is still rewriting the same text when the last read ends, which
leaves the save undone (it runs again; text typed before that meets Tine's own
text as a conflict, as after any save that could not be confirmed); and a kill between the read back and
the recovery copy, which is text not yet recorded, as before any save.

**What an interrupted save leaves is evidence of a text, never of a page's
state.** It can only add an offer: it never blocks a save, wins over a record
that has its name, names, creates or removes a page. When the page host starts
for a graph, it takes, by its kind, each `.displaced` name the graph's open
listing saw (every folder it lists for pages: the pages and journals folders,
`logseq/` and the graph's other folders, but no hidden, excluded or symlinked
one), with no listing of its own, once the draft records launch recovers are
durable and before any page is published. A regular file holding exactly the
base or the bytes of a record recovered for that page (the interrupted save's
own), or what the page itself holds, is removed; any other regular file becomes
such a conflict copy, dated as the file is; a directory moves back to its
page's name when nothing stands there, anything else stays. It takes a page
save's unpublished temporary (tag `""`) by the same rule with these
differences, because that file is Tine's own and a crash can cut it off:
- one that is empty, or a beginning of one of those texts, is removed too (a
  deletion at the end of a page is all that this can undo); zero bytes and a
  part of a character at its end are not text: a copy is made without them,
  and a file that has nothing new without them stays hidden;
- it is taken only when its name is a page file's and is certainly not cut
  (under 97 bytes; a cut name could be another page's), so a settings file's
  is never;
- it is left alone while its writer may still run: when this host does not own
  the draft records or could not make them durable, or when the pid in its name
  is a running process of this machine (Windows cannot tell).

A page whose file is gone does not come back: its text is a conflict copy
without a page, which the conflict list names as its own text and file name do
(title first) and offers to keep as a page or to discard. The kept page is the
page it is kept as: it passes the collision checks of every new page for that
name, and a title in the copy that names another page is changed to it, so it
never becomes a second file of a page. What stays hidden, as
before: cut names, the other tags, and a draft record's own temporary, since
nothing tells an old one from today's. Proof:
`page_host/binding_crash_tests.rs` (a process killed at each step),
`page_host/binding_attack_tests.rs`, `atomic_file_swap_tests.rs`
(`an_unpublished_file_is_offered_only_for_a_text_nothing_holds`,
`a_running_writers_file_is_not_taken`,
`a_name_that_may_be_cut_is_not_read_as_a_page`).

One temporary file, two fsyncs and one rename per create, whether the source is bytes or a
byte-capped open file (on Windows a graph folder's rename is write-through and
its directory is not flushed). Restore creates each file through this same
create. A streamed create's stage uses the fixed form `.tine-{kind}-{unique}.tmp`
instead, as do temp files left by an earlier restore (matched by its `.tine-`
prefix and `.tmp` suffix alone). The watchers read the first
form through one parser (`parse_temp_name`), the second through
`is_fixed_temp_name`, and skip both: the rename onto the real name is the
change.

Live conflict review uses the revision the editor loaded or last proved
published as its disk ancestor. A host acknowledgment takes custody of input;
it does not advance that ancestor before publication. The existing publication
wait returns the host's actual own-publication revision and version, including
when a newer save covers a skipped version. Each receipt carries the key's
current graph-relative path at that check. After a journal move, navigation waits
for the receiver's accepted version and opens that path. Overlapping replies install that
evidence on the same loaded instance without regressing an installed disk
revision, including reloads whose parsed content is identical. A new disk token in
the host's mail (one that differs from the previous mail's) that names a taken
revision's bytes proves the oldest pending revision with those bytes too, so an
older save stays the ancestor when only a newer save's wait runs; a repeated
token is the host's retained observation and proves nothing. A wait's witness
proves the newest pending revision at or below the version it published,
whenever the wait started. The review compares the open
draft with the file as it is now (`live_conflict_diff`; `base_rev` names the
revision the editor loaded, `conflict_rev` the file's bytes). The window reads it
again only when the host takes newer input of that page or sees its file change;
nothing on another page reads or copies it. Reading it has the host look at a
file change its watcher missed, so an equal file ends the conflict (GH #1090).
Pending
revisions are kept only until such a proof or an install. The wait keeps
its bounded timeout and session checks and does O(requested pages) bookkeeping;
it adds no file reads or IPC calls. Review is
three-way when the optional Concord ledger still holds the ancestor's bytes;
otherwise it keeps both sides for a two-way review.

A failed config read opens the graph read-only: existing files remain readable,
and transactions reject mutations before disk steps. `Store::config().problem`
supplies the graph restriction separately from a page's Org round-trip flag.
Graph-open replies and live config publications carry that same problem: the
window shows one config notice and gates editing on every loaded page, including
Markdown. Settings read failures use the same catalog explanation as the write
guard. Repairing `config.edn` externally clears the graph restriction and its
notice on the next watcher publication, without reopening; an unsafe Org file
retains its own restriction. Setup never throws over the config failure.

Watcher read failures preserve the last good page while external editors and
sync clients deliver bytes (GH #543). A revision mismatch, short read, or
metadata change during a read is retried; a failure on a stamp still within
the existing two-second racy window is retried quietly. Notify mode uses the
same racy follow-up as polling, even if no further event arrives. Once the
stamp settles, a persistent failure is listed with its graph-relative filename
and read reason in the **Some page files couldn't be read** notice; the rest
of the graph remains available.

Quiet retries still record uncertainty for storage guards: an unreadable
file that could own a new page's name refuses that create, and an incomplete
asset-reference inventory cannot authorize orphan trash. Delaying an automatic
notice never turns an unsettled read into proof that writing or deleting is safe.

Invalid input (the 64 MiB parse cap, invalid UTF-8,
excessive outline depth or an isolated parser failure) are terminal for that
observed file stamp. The watcher records them once and skips further byte
reads, parsing and publications while size, mtime, file identity and change
time remain unchanged. A changed stamp or explicit byte refresh/rebuild
retries them, removing repaired files from the unreadable list. Permission
denied and other settled I/O failures retry on the next event or existing
poll/focus cadence, without renewing the racy follow-up timer or republishing
an unchanged error. A denied open reads no bytes; retrying it makes access
repairs observable even on platforms where permission changes do not change
the file stamp. Only reads still in flux schedule the racy follow-up. A full
walk's file-level metadata error retains that file's last good page just as a
directory error retains its pages. The short/growing-read classification is
watcher-only: save staging and post-write publication retain their revision
comparison and conflict behavior when an external delivery changes length. These
refusals contain malformed imports, incomplete sync delivery and unavailable
filesystem access; they never write or replace the refused file.

Asset trash rechecks references in the latest published graph under the Store
writer lock, including external/sync arrivals already published by the watcher.
An incomplete graph view cannot prove orphan-ness and refuses trash. External
arrivals not yet published, and changes after the final check by another process,
remain a window the Store writer cannot exclude. Both the unused-asset inventory
and the trash guard include block and preamble references from physical page
files set aside by duplicate-day journal presentation. These files use the same
bounded parser and asset-reference collector as indexed pages; a failed read or
analysis refuses the inventory and trash, naming the file. After parsing a
set-aside file, the inventory verifies the open descriptor's length and metadata
and the live path's metadata and file identity. A replacement refuses the decision
even if length and mtime match; an observable in-place change also refuses it.
Stamp-invisible in-place writes and changes after this final observation can
still race the move. Only set-aside files are read and parsed again; they are
not added to backlinks or query indexes.

Which files a note keeps alive combines two answers, and neither removes a
name the other gives. The first is the collector's own
(`crates/tine-names/src/asset_refs.rs`, `collect_asset_refs`): parser-accepted
link targets split after `assets/` under raw and percent-decoded spellings,
plus the deliberately loose plaintext mentions of `assets/` (property values,
raw HTML and Hiccup, code), which may keep extra files but never drop one.
The second is the one link-target owner
(`crates/tine-names/src/link/target.rs`), asked for every Markdown link and
image embed, Org link and `img` macro URL the parser reports; its attachment
is added (a folder literally written `assets`, in any case, the name after it
decoded once), with its first folder. The third is one generous widening
rule (`widen_one`) over every destination the parser reports (links, macro
arguments split at both Rust's and ECMAScript's whitespace), every
`file-path` property the parser reads (Markdown properties, Org drawers and
directives, any key case), and every `assets` mention in the text, in its
percent-decoded views, in the attribute values the HTML sanitizer keeps and in
Hiccup strings: the text after the first `assets/`, after the first and the
last `assets` folder and after the `assets` folder of the path with `..`
applied (any case, `/`, `\` or `%5C`), raw, decoded once and decoded
leniently, with and without a `?`/`#` suffix, normalized, with its first
folder, and for a parsed destination or pointer its basename, dotted or not (a
bare `x.pdf`, a relative image, an extensionless file). The orphan list and
the trash recheck call a directory entry live when the set holds it as
written or holds its non-empty live key (`is_live`; `live_key` is the
file-name fold the store's leaf identity uses, coarser than any volume's
equivalence), so membership is a superset of the exact match and the added
names can only keep a file off the unused list. Until the reader asks the same owner, the collector's own
answer stays the base, so no change to the owner can make a shown file unused.
Export does not ask the owner yet: it copies the collector's own answer (the
decoded spelling, without folder markers), until a later step makes export
and the reader ask the owner together.

The guard and the inventory answer parsed pages from an in-memory
asset-reference index of the published view (per page, the names the same
collector finds, with a per-name page count), never persisted or checkpointed.
A view builds it on first use with one walk of its pages, before the trash takes
the Store writer, and each later publication carries it by the files it changed,
so a trash holds the writer for a lookup plus the set-aside files' reads, not a
walk of the graph (cost-model audit 2026-11-02, row 9a; D-10). The set of
set-aside files is carried the same way. The answer protects exactly what the
full scan protected; tine-store's own unit tests (`cfg(test)`) compare the index with a full scan on every use; other builds do not.

Printing a page (and its sheet inputs) reads the printed page through
`Store::page`, which publishes an external edit already on disk, and resolves
embeds, block references and queries from the last published view, which the
watcher keeps current. It runs no graph-wide stamp refresh: an external edit to
an embedded page that the watcher has not yet published prints as before it.
A print waits for the launch diff and never prints from the launch checkpoint.

`Store::read_is_current` compares a streaming descriptor with a fresh validated
open using the existing cross-platform file-identity primitive, O(1). Verification
uses it after hashing and requires successful metadata reads; a displaced
file makes the report incomplete. An external replacement after that check is
still possible; verification does not lock external editors for a whole scan.

The store discovers regular `.md`, `.markdown`, and `.org` pages (case insensitive
extensions) throughout the graph, except
hidden and reserved folders such as `assets/`, `publish/`, and `node_modules/`.
The graph-relative file path remains the write identity. A native path under
the graph is spelled with forward slashes between components. On Unix, a
backslash within a component is part of the name: an external asset change
event names such a file with its backslash. The store refuses a path containing a literal backslash as a
guarded save or move target. An ordinary page's
nonempty preamble `title::` (or Org title directive) is its logical name;
without one, the configured filename decoder supplies the name. A file whose
title cannot be read (the title reader panics on malformed imported
Markdown/Org) keeps its decoded filename name and is listed as unreadable;
it never stops the initial load or another page's lookup (GH #644). The same
holds for a page whose parse, or any block or page-property projection the
graph indexes read, panics (og-gh644 F1): every such parse runs inside that
page's isolation (the load's per-page parse, and `cache_upsert` for a sync,
rescan, page open or own save), so the page is listed as unreadable, a page
open answers `StoreError::Unparseable` for it alone, and the writer lock is
never unwound through. Cold, warm, direct-path and supplied/held-byte page reads
validate the same block and page-property projections (`prime_projections`);
a cold read parses only its already-read page bytes, without warming the graph.
A matching save revision does not authorize replacing unreadable bytes: save
serialization validates the projections of its already-parsed base and refuses
`ReadOnly` before admission if they panic, in both cache states. Repairing the
file makes its next read eligible again. Such a failure retires that page's row only: the page
cache, the other pages' rows and other reported errors stay, and nothing else
is read again. A panic in a pure graph-wide index stage after the parses, in a
publication that builds every index and so names no page (the initial cold
load, a failed load's retry, a Settings rescan, a config edit), is narrowed to
its rows (`model/index_probe.rs`, on the failure path only, under the writer:
at most `PROBE_BUILDS` = 64 builds over halving subsets, which names one bad
row in any graph and two up to 2^15 rows; one bad page of a generated 10k
graph costs 28): each row that
panics built without the rest is retired and listed unreadable, keeps its name
and opens, and the rest publish. A panic no row reproduces, that only a
combination of rows gives, that every one of several rows gives, that the build
without the blamed rows still gives, or that needs more probes than the budget
is no bad file: it ends the load `Failed` (`refresh()` retries) rather than
leaving it `Loading`, with no page blamed or kept out and the writer usable.
The panics a probe provokes are caught where they are thrown
(`tine_base::diag_line::ContainedPanics`): the app keeps them for its periodic
diagnostics flush instead of syncing its crash history once per panic. A publication that patches the indexes with
named pages (a watcher or rescan sync, an own or host save, a page open, a
checkpoint launch's diff) contains the same stage per page, a held page and a
journal day's file included: each named page is patched alone to find the one
that panics, its row is retired and listed as unreadable, and the rest publish.
That row stays out for those bytes: reading or republishing them installs and
publishes nothing, so one containment is one publication. Other bytes install
it again; a rebuilt cache forgets it, so a Settings rescan gives every such page
another try. A page no host holds (a held page's owner's next bytes or
release reread it, so it costs a focus nothing) also gets three retries of the same bytes per
revision, one per `refresh()` (window focus, rescan; never a watcher tick): a
read, a parse and a one-row index build under the writer, which publish nothing
unless they pass (`model/derived_contained.rs`). A panic its bytes do not explain
therefore keeps a good page out only until the next focus, and a page that really
panics costs nothing after its third try. A save's guarded write has landed by
then and stays `Saved`. Only a panic that neither a named page nor a row explains
fails the graph (a checkpoint launch's diff and a config write during the load
too), and the retry patches those files. A held page whose owner's bytes do not
parse or decode has no row and is listed unreadable until its owner's next bytes
or its release (the save stays `Saved`). Bytes of a page no host holds that a
publication may not parse (undecodable, over the size or depth cap) cost that
file alone: its row goes and it is listed, and nothing else is read again. A
rename refuses while a page listed
unreadable may hold a name it renames (refusal table). A transaction whose preflight parse panics is refused
(`transaction.rs::prepare_steps::ReadOnly`), and a host rename treats that
page as unwritable (F3). Name lookup,
the published inventory, references, and direct page reads use that one
effective name. A file named for a logical page wins over a second file that
claims the same name through `title::`. Editing a title rekeys the published
name without moving the file; a view of the renamed page stays as it is, with
its open editor. A window holds one working copy of a file: a read that calls a
loaded file by another name is made again once the window's text is in the file,
and then the loaded page takes the file's name. New page filenames use a reversible, injective
Windows-safe codec; existing noncanonical paths remain pinned.

The feed and an explicit journal-day open select the physical claimant by
ordinal. A body read returns the day from the same observation as the save
revision. A vanished claimant or one whose bytes now claim another day is
unavailable until the next publication. Upcoming rows use the indexed claim
and check its path once without reading its body. A row can retain its vacant
proposal while the watcher takes in a file delivered under another filename.

On an index miss the live store checks the bounded set of accepted filenames
in the journals and pages directories. A vacant proposal reaches the page
host with its ordinal. The host checks it again before taking custody and
before its first guarded save. A title-only claim at an arbitrary path can
arrive before the watcher discovers it and form a same-day conflict. Each
file keeps its bytes.
Likewise, installing a host no-file response uses its proposed path only to
choose the editor format, and adopts no new physical owner. An existing owner
survives a no-file response after external deletion.
A routed load refused by the working-set gate retries when that owner becomes
replaceable, including a host close still in flight after leaving a feed edit.
The retry belongs to that route and graph; leaving either cancels it. Reads and
exact-path checks run again, and unsaved or conflicted owners remain protected.

File revisions are unordered content hashes: they prove byte equality and
guard saves, never the age of a frontend answer. Working-set reads capture a
local admission generation before issuance and compare each returned page's
generation immediately before installation, including a queued reference
commit. Taking local input into host custody, installing host content or a
read, receiving an own or external publication, releasing a host page,
rekeying an identity, and retiring/evicting a loaded page invalidate earlier
reads. A still-owned stale read retries once; a second stale answer installs
nothing. Graph/route retirement cancels the retry. Satellite, routed, single
and feed admission (including retained days and pagination) use this same
owner. The check includes a feed's synthesized today placeholder even when
the backend returned no day for it. A routed load that exhausts its retry
still shows a matching current
loaded copy, preserving its physical-file and kind checks. Generations live
only while reads are outstanding; no hash ordering,
persisted state or protocol field is added. A later return to identical bytes
(A → B → A) is admitted normally.
Native publication keys are carried unchanged; raw page names use Rust's
normalization once.

Own publications deliver their existing changed-page summary keys to loaded,
unheld pages through the document publication consumer. It reads each loaded
physical owner once, shares the ordinary reload/dirty/draft gate, and retains
own origin across a deferral so the outside-change prompt does not intercept
the app's own result. Held pages receive host mail. Unloaded pages cause no
page read, feed restart or loaded-page render. Dispatch visits the changed
keys only, using the working-set membership index; feature writers issue no
synthetic watcher notifications after a merge or resolution.
When the loaded physical owner is gone, the consumer retires its replaceable
copy and uses the ordinary removal/navigation/feed handling to resolve any
survivor. Retirement rechecks the input/draft gate after the read; a hold
defers the same publication until release. A different file returned for an
exact-path read cannot replace or retire the loaded owner.
During a graph rewrite, own-publication text and removal handling defer through
the same gate until the rewrite has refreshed the working set and navigation
(or failed). Every release of the freeze (rename, graph open, backup restore,
root recovery) replays the deferred work and waiters. Replay resolves the current loaded owner and route, so a rename's
vanished old path cannot navigate away before its renamed identity is followed.
An own publication deferred for a physical path applies only while that path
still owns the loaded name. It retains its original UI snapshot, so removal
cannot navigate a pane the reader has since moved, including to a same-named file.
Cold Capture may seed a working-set page before the parser is initialized.
Admission initializes the parser before capturing a read. Publication-key
lookup initializes and derives the loaded names' native keys once if needed;
subsequent membership updates carry those keys without normalizing unchanged
names again.

A pinned route whose file is temporarily missing during sync retries when its
page's publication changes. While the exact path remains missing, silent reads
probe it after 3 seconds, then double the delay after each completed probe
(6, 12, 24, 48, then at most 60 seconds). A publication resets this backoff.
A byte-identical replacement or a missed OS event need not publish a content
change (GH #863); every read, the probe's included, observes the file fresh,
through its owner when held (A-H1), so the first read after a missed event
opens the file. A file that exists but cannot be read is shown as that read
error and retried the same way, never as missing. Probes preserve the visible
refusal and only trigger the full loader when path, name and kind match (an
unreadable file's first probe that reads it triggers it). Each probe finishes before the next
delay starts; no graph scan, repeated toast or flight event is added. Opening
the page, leaving the route/graph or retiring the surface cancels the retry.
Every load retains the same path and identity checks; a same-name sibling is
never substituted for the selected physical file.

Several files claiming one name (including duplicate journal days) are an
invalid graph state (D-20261019-ZY2, narrowed by AL1); alias equivalence is
unchanged. `WholeGraph::resolve` and `inventory` retain the competing file ids
as `Resolved::Existing::others`; journal conflicts also feed the existing
duplicate-day resolution queue. Unrelated names remain usable. The fixed
claimant order is shared live and fresh: ordinary pages before journals on
the same literal key, then unsigned UTF-8 graph-relative path order within a
kind (D-20261107-OWN2). Only the opening claimant supplies aliases, blocks,
references, queries, counts and filename namespace parents. All physical twins
remain parsed for mutation checks and asset safety, and stay available in
conflict reporting. Adding, removing or retitling a claimant updates both the
old and new active contributions, including an unchanged sibling and a held
file's last published bytes. A promoted journal whose parse or projection panics is isolated as one
unreadable file, just as at launch; unrelated indexed pages and later writer
operations remain available. Each event visits only the affected day buckets,
never a graph walk.
Every reader of "which file owns this name" takes that order's winner (CM step
2, I-12): `resolve`, the inventory, `page_named` (also while loading), the
real-name table behind Linked References (`RealPageOwners::get`; the persisted
claimant tree retains all physical entries), and the duplicate-day keeper. A name only aliases
claim opens its first declarer by relative path (AL2/CI4,
`AliasRelation::owner_path`), each owner listed once.
Icons follow the winning ordinary claimant, including absence of an icon;
page-slot allocation and config rebuild order cannot change the answer.

Page and journal deletion is idempotent after external removal (GH #620).
When the supplied displayed path no longer claims the requested name, deletion
succeeds without writing only if the refreshed inventory has no file claimant
and a fresh store read confirms that path is absent. A live file whose title
changed, a replacement claimant at another path, and ambiguous twins still
refuse; ordinary deletion rereads the revision and uses recoverable trash.
An external recreation after the absence read is left untouched. Proof:
`crates/tine-ops/tests/page_delete_missing.rs` and the native
`scripts/e2e-page-file-identity.mjs` menu/watcher journey.

A confirmed delete from a view with no file expects the name to stay
unclaimed. A file created or delivered by sync while the prompt was open,
or a file that has since taken the name, leaves that file and its bytes in
place. A new unique claimant returns `Stale`; multiple claimants return the
existing ambiguity refusal. The same planning view checks this expectation
before the host receives a trash request.

One file of several claiming a name is deleted by its graph-relative path and
the revision the window loaded (`pages::delete_page_file`, GH #978; a menu
given that file's path offers it for a file in the page name conflict queue).
A menu given only the name uses the name operation, which refuses duplicate
claimants. Exact-file deletion skips name resolution and claimant ordering, and
the host's deletion is bound to the bytes it read like a delete by name. Only
that file moves to trash; the remaining claimants are not written, and the
next published answer has one claimant fewer. Refusals: a path that is not a
page file of the graph (in-scope threat: a frontend defect or web content
passing a path), and bytes whose revision differs from the loaded one (in-scope
threat: an external editor, a sync delivery or another honest instance changed
the file after the window read it, so the delete would trash text the user has
not seen). A file already gone succeeds without a write. A delete by name
still refuses twins. Proof:
`crates/tine-graph-features/tests/page_delete_twin.rs` and the
`scripts/e2e-page-file-identity.mjs` twin step.

**Every other file Tine writes into the graph counts as written only when it
holds what Tine wrote.** One function answers that for pages and all other files:
`read_back` in `crates/tine-store/src/model/read_back.rs`, by the rule for a page
save above (a second read if the first proves nothing, then the bytes decide).
The page host asks it for a page, the transaction (`publish_final_files`) for any
other file, a restore for the files its closing observation finds different, and a
new graph for its first files. No caller compares by itself. The bytes are read
once, as before; a copied stream is compared by its revision, 64 KiB at a time.

When another program's version stands there, it is left as it is and published as
an outside change, and the transaction returns `TxOutcome::Overtaken`, which
`tx_error` tells as an error naming the file. Exactly the same bytes are the
write, whoever wrote them last. A failed read stays `PublicationIncomplete`, also
where the file kept changing in both reads. By file:

| File | Writer | Another version at the read back |
| --- | --- | --- |
| `logseq/custom.css` | `tine-ops` `custom_css.rs` | error; the editor keeps the text, its draft and the revision it was opened with |
| PDF highlights (`assets/*.edn`) | `pdf_graph.rs` | merged into the other version and written again |
| area image of a highlight | `pdf_graph.rs` | error; theirs stays, the image is made again by the same action |
| `logseq/config.edn` | `tine-ops` `config.rs` | the setting is put into the other version; a config that is gone is an error, never a new file with one setting |
| attachments (paste, import, capture) | `assets.rs` | theirs keeps the name, Tine's goes under the next free one |
| the graph's link identity | `link_identity.rs` | the other program's identity is used |
| the Guide's images | `guide.rs` | theirs stays, as if it had been there before |
| `.gitignore` | `git_ignore_setup.rs` | error; the same click tries again |
| git pull, files that are no pages | `git_pull.rs` | theirs stays as this device's change; the pull finishes and its result names the file |
| backup restore, every file | `tine-pagehost` `restore.rs` | theirs stays; the restore finishes the others and its message names the file |
| a new graph's first files | `Store::create_graph` | creating the graph fails, naming the file |
| pages, journals, templates, a pulled page | page host | as for a page save above |

Not asked, since the name is unique and Tine's own, or the file is moved and not
written: recovery copies and the trash under `logseq/.recycle`, a conflict copy, a
renamed attachment, an exported folder. A version that lands after the read, or
is renamed into place while Tine still reads its own file, is a later outside
change, which the watcher reads. A kill between the write and its read back
leaves what a kill right after the write left before: one whole version in the file, Tine's or
the other one, and no message.

After applying a transaction, the store reads each final file before declaring
its publication complete. A failed read or revision check returns
`TxOutcome::PublicationIncomplete` with graph-relative file locations; disk
steps may already have landed. An apply failure keeps any publication errors in
`TxOutcome::NotCommitted`. A transaction carries rollback failures in
`undo_failed` and omitted final-state files in `publication_errors`, both as
graph-relative locations, and its caller tells the user which files need
inspection. Page saves are the page host's single-file renames (STEP3 §3.2),
which have no multi-file rollback; a failed one keeps the input in custody.

The page host revalidates each graph path at the actual I/O boundary, using
the store's bounded ancestor containment check: before reads, directory and
temporary-file creation, and again immediately before publication or trash.
One read comes before its check: a write's final comparison
(`PreparedWrite::publish_if`) reads the target up to one byte past its base and
only compares those bytes; the containment check then runs before the rename,
so a relinked folder can be read for that comparison but is never written.
Trash destinations and directory syncs use the same boundary. Recovered draft
registration checks containment before resolving a disk spelling; an unsafe or
uncheckable target keeps its logical key and draft, and its I/O fails untouched.
An honest folder move followed by a symlink replacement (audit L8-01) detected
at these boundaries cannot redirect queued input or a recovered draft outside the graph. Uncheckable
paths fail for retry; paths proved outside refuse access. Path identity remains
an assumption between the final check and the OS call: the accepted R1 window
also includes a folder retarget in those microseconds.

Graph-root identity (L9-01/L9-02): a live
`Graph` and an isolated native host adapter bind the root directory's physical
identity at open/attach. The shared graph write-target guard checks that witness;
external-assets writes also check the graph binding. Linux compares device/inode
and statx birth time when both sides supply one; macOS/iOS compare device/inode
(APFS/HFS+ birth time moves back when an earlier mtime is set). No directory
descriptor is retained by either the root binding or a directory-creation plan.
A failed mkdir that created nothing leaves no plan after the attempt; Discard,
Close and host quiescence retain no graph-directory handles (Linux regression).
These mechanisms do not pin a volume against eject/unmount. Because
nothing pins the root inode, filesystems that reissue inode numbers after
eviction (SMB/CIFS, FUSE without stable numbers; a failed statfs counts too),
classified once at open by statfs, compare device and birth time only. A
delete/recreate at the same path that reuses the inode (and birth time, if
available), or any same-device replacement on those filesystems without birth
time, is a residual identity window.
Windows compares volume and full file id with delete-sharing opens where the
file system answers FileIdInfo. Where it refuses that call as unsupported
(FAT32/exFAT, Samba shares, WSL's `\\wsl.localhost` share; GH #973), Windows
compares the older call's volume serial and that a directory is still there, but
not its file index: nothing pins the root, and as with SMB/FUSE inode numbers
there is no evidence the index survives eviction. Where neither call answers,
Windows is vanish-only like Android: it checks that a directory is still there
(basic attributes from the handle, else by path), and where even that cannot be
asked, only that the folder still opens. Same-volume replacement at the same path is
not detected on those file systems. Android
uses the approved vanish-only fallback until shared-storage FUSE identity is
device-verified: same-path directory replacement is not detected there.
Missing roots, and replaced roots on identity-checking targets, fail as `GraphRootMoved`, which
the host reports as an I/O failure and keeps the input available for its ordinary
device draft. It does not change the persisted canonical-path identity.
For an already open page, a failed physical target lookup does not refuse
otherwise valid input before admission when the root witness proves detachment:
serialization uses the validated page id and host comparison bytes, preserving
the content firewalls. The guarded save then fails into ordinary draft custody.
A bound root retains its existing target/symlink admission checks. This fallback
adds a root probe only to failed target lookups, with no successful-edit I/O.
Graph directory creation takes an existing graph/approved-assets bound, never
creates that bound, and creates missing descendants one level at a time.
For a missing chain only (REG-M2-DIRCREATE-BOUND), every platform rechecks the
graph's original open-time root binding and the actual parent's canonical
containment immediately before each path-based `create_dir`. Each new entry
queues its parent for sync, with process-local identity witnesses for both the
created entry and that parent. Before each path-based sync the same checks run,
and both identities are checked before and after sync using RootBinding's
existing platform policy (REG-M3-SYNC-AFTER-PARENT-LOSS).
The graph adapter retains a failed plan across Discard, page Close and retries
while it has recorded parent debt or missing components. Re-planning after an
explicit non-durable result replaces stale witnesses with current-chain
obligations: existing entries record parent debt; missing components owe it
once created or encountered as AlreadyExists after restoration. A refusal
before the first replacement mkdir cannot dispose of that plan. Only a
successful finish or an empty pair of obligation queues permits removal;
closing the adapter also ends this process-local custody. This is not a
persistent debt journal or retention by the one-shot helpers.
No plan holds directory handles or requires read access to ancestors merely
to create a folder. A stable,
contained replacement parent first reports the old creation non-durable. The
next attempt re-plans the target and syncs the entire current directory chain,
including existing replacement entries. It does not acknowledge detached debt
or loop forever on its stale witness. A missing ancestor detected at the
pre-mkdir check or mkdir also requests this re-plan, even while descendants
remain to be created or a previous re-plan is interrupted. The failed attempt
retains its current queues; a retry requesting re-planning constructs both
replacement queues before installing them. Retaining a missing component
ensures that restoration of an earlier ancestor still records and pays its
parent sync. Once interference ends, a stable contained chain can complete
through the original identity and containment guards. Re-planning
still uses the original root binding and checks containment; restoring the
original identity also allows a retry after a containment refusal.
Detected root detachment fails as `GraphRootMoved`; an outside parent or an
inspection/filesystem error fails as I/O. Input stays in host/device-draft
custody. The two M2 plan-to-finish schedules leave the replacement root/outside
target untouched on identity-checking test filesystems. Existing directories
add zero creation binding/containment probes. An ordinary existing-page save
adds one post-sync file metadata probe, independent of page size.
Linux/macOS/iOS retain their existing stat/statfs identity policy, Windows its
delete-sharing `FILE_ID_INFO` policy (with the fallbacks above), and Android its vanish-only policy: no
new directory inode comparison is imposed on shared storage. Android cannot detect a
same-path replacement root; relaxed SMB/FUSE identities also retain the limits
above. A directory-sync `NotFound` is a real error, never `Unsupported`.
The other Unix directory-fsync tolerances, strict app-data sync and Windows's
existing no-op directory sync are unchanged. App-data creation binds its chosen
existing ancestor for that attempt; graph callers supply the binding from open.
These boundaries are tested against the model, not proven for native directories.
Residuals on Linux/macOS/iOS/Android and Windows: the identity and containment
probes are sequential, so swaps between probes also remain possible. An ancestor
replaced by an outside symlink/reparse redirect, or moved, after its last relevant check can redirect
the path-based create outside the bound. Retained-debt checks detect a changed
entry/parent under the platform identity policy; a swap and restoration between
the sequential probes can still evade them. Entry-witness capture immediately
after mkdir can itself race with substitution. Neither identity nor containment
checking is atomic with creation or sync. Windows retains this check-then-`CreateDirectoryW`
window as well. Initial open-time binding capture can itself race with root
replacement, and weak identities may not distinguish it. There is no fresh
creation-time root capture that substitutes for the original graph binding.
No full native no-escape or original-parent sync guarantee covers these windows.
Restore checks the same binding before reserving recovery and before moving or
creating each file. It checks a file's folders on directory handles, then
creates the file through the shared no-replace create by path, so a folder
renamed or replaced after that check is followed by path; the create is still
no-replace, so it overwrites no file already there, except on storage that
refuses the exclusive rename (NFS, Android shared storage), where the shared
`no_replace` fallback (an absence check, then a plain rename) can overwrite a
file another program creates at the destination in between. ModelFs has Gone/Replaced epochs and
syscall-boundary root faults; native tests replay phase-boundary root moves.
Reopening also refuses to adopt a retiring Store whose binding is detached:
it waits for that host's draft-preserving stop, then captures a fresh witness.
The accepted final check-to-OS-call race for file publication remains; directory
creation's platform limits are above. This is not handle-relative
file publication or native power-cut proof. A normal existing-page host save adds six
root metadata probes, independent of text size: before directory creation,
temp creation, base read, publication, the publication stamp read and directory
sync, plus one file metadata probe after sync (seven path metadata/identity
probes versus six before M3, for both 1 and 60 blocks). The publication read
stamps its own handle twice: before its bytes, the watcher's own-write stamp
(GH #623), and after them (GH #811). The post-sync probe compares time, size,
identity and change time with the post-read stamp only, on Windows the file id
too; it reads and hashes no bytes, except where Windows gives no file id or the time moved in both reads (below). Reading can itself move a file's times. On Android shared storage with MediaProvider's FUSE passthrough,
a rename over a page leaves the replaced file's mtime on the new file, and the
read copies the backing file's times into the inode, so a pre-read witness
failed every replacement and its retry (GH #811). A change landing during the
read is still caught: a replacement (honest sync clients replace by rename)
gives the path another identity than the read's handle; an in-place write
changes the bytes read back, or, after them, the file's length (then there is no
stamp) or its modification time since the read's own metadata, and then a second read's
bytes decide. That second read runs for no ordinary save where reading moves no modification time; on
Android shared storage it runs when the reset below did not take. Where the time
moves in the second read too, the post-sync probe also reads and hashes the file
(`stamp.rs#with_bytes`), a third read. Unit cost (I-25): one handle `fstat` per page create or
replace, 0 bytes, 0 files and 0 transport bytes, for 1 and 60 blocks alike
(counted from the code: one `File::metadata` in
`read_back.rs#read_back`). A missing, unreadable, different or changed publication
witness returns Uncertain, retaining input risk for drafting/retry and watcher
reconciliation. The same flush pins a replaced page's mtime: every later
version keeps the first one's on the backing volume, and with passthrough on
the path too, so a sync client's rescan can miss a same-size edit (GH #811,
run 41181752203: 0 of 4 same-size saves moved it). On Android,
`atomic_file.rs#rename_replace` therefore sets the destination's mtime back to
the source's after the rename (`utimensat`, as rename(2) keeps it). It is best
effort: the rename has landed, so a failure leaves MediaProvider's mtime; the
storage diagnostics count successes and failures (`androidMtimeReset`,
process-wide). Unit cost (I-25), Android only, per replacing rename: one
`lstat` of the source (served from the FUSE attribute cache, which MediaProvider
never expires) and one `utimensat`, which is one FUSE SETATTR that MediaProvider
answers with its write-access check and a `utimensat` beneath; 0 bytes, 0 files,
0 transport bytes, for 1 and 60 blocks alike (counted from the code and the
kernel/MediaProvider source). This check also runs after
Unsupported sync and Windows's no-op sync; it adds no Windows directory flush.
Windows file stamps use creation time as their identity witness, not the full
directory FILE_ID_INFO. On a Windows disk it does not always tell two files apart.
Measured on a hosted Windows runner (`C:` and `D:`, both NTFS; three times each, all
alike), for a file with a copy of the modification time renamed over the page:

| Volume | The page was | Creation time at the path after it |
|---|---|---|
| `C:` | open | the replaced file's, also when that had stood there for 20 s |
| `C:` | closed | the new file's own; but a file written under a temporary name that was renamed away a moment before starts with the creation time of the file that had that name (after 20 s it did not) |
| `D:` | open or closed | the new file's own |

The file id at the path was the new file's own in every case, and a handle held on the
replaced file kept that file's id. On `C:` 8.3 names were on, on `D:` off; whether that is
the cause was not measured. So the stamp taken after the read also keeps the file id
(`FileIdInfo`: volume and 128-bit id), and this check asks it again, on the one open of
the path that reads the metadata. Looks at a page (the watcher, a page read) compare the stamp without the id, so on
Windows they can miss a file of the same size and time. No text is lost by it: the next save
compares the file's bytes before it replaces them, ends as a conflict and overwrites nothing
(`production_tests.rs#a_save_after_a_missed_replacement_is_a_conflict_and_overwrites_nothing`).
Where there are file ids, an in-place write between the read and this check that keeps the
size and puts the modification time back is not seen by it.

On a WSL folder the first read of a just renamed file
moves its creation time, which then equals its modification time, by handle and
by path (measured, GH #1033). So the two handle stamps are not compared with each
other (one handle names one file), and the watcher rereads each saved page once
there. The creation time then tells no more than the modification time, which any
program can set. So where Windows gives no file id (`FileIdInfo` fails, for
whatever reason: a WSL folder, FAT, some shares), the stamp taken after the read
also keeps the FNV-1a hash of the bytes read, and this check reads the page once more,
through a new open of its path, after the metadata agree. Other bytes, another length, a
failed open or a failed read are a changed page. Handles are not asked instead: on a WSL
folder a handle on a replaced file answers with the new file's index and change
time once anything on Windows opens the path (measured, 24 of 24), while its bytes
stay its own. A replacement with the same bytes, size and times counts as the same
page; no text is lost by it. Where file ids work, and off Windows, nothing is hashed or
read again. Unit cost: on Windows one handle query per publication, and where file ids work one more per check, with no open more (counted from the code);
without file ids also one hash of the bytes just read with each of these, and per check one
open and one read of the page (its bytes are transport on a network share), for 1 and 60
blocks alike, nothing written
(`production_tests.rs#gh1033_the_check_reads_the_page_once_and_only_without_file_ids`).
Publication-stamp capture after rename can itself race
with external substitution; weak/reused stamps and a substitution restored
between sync and the final probe remain residuals. Android's directory debt remains
vanish-only: same-path directory replacement with a surviving file stamp is not
detected. These are bounded checks tested against the model, not a proof of
original-parent flush or native power-loss durability.
Only the duplicate page-path check immediately before the directory-sync
guard was removed; the remaining boundaries can be separated by scheduling or
I/O and do not reuse a stale witness. Each Linux root check uses one
`std::fs::metadata` (statx, with std's stat fallback), Apple uses one stat;
Windows uses one identity open/query per root check. The final file probe uses
`symlink_metadata` and the existing per-platform watcher stamp producer.
The ignored `l9_measure_per_save_root_checks` test measures
the running platform: ~1.4 µs per check on Linux (statx); on hosted Windows
(run 40145619007) 20.2 µs per check, 121 µs for the six checks of a save.

Device state keeps its existing canonical-path keys and formats. An iOS-only
validated container-UUID rebase independently renames drafts, both legacy and
zip backup namespaces, sessions, notices, workspaces, v1 drafts and concord
ledgers before host attachment; the obsolete launch checkpoint is deleted.
Settings paths and asset-approval keys use the existing atomic settings door.
Only empty targets can be removed; nonempty namespaces never merge, and each
failed step is diagnosed without refusing the graph open. Relocation runs only
in the fresh-open arm after retirement waits. Any bound registry slot or
retiring host of either draft namespace skips the entire relocation.
Sealed zips stay
byte-for-byte unchanged; only iOS accepts their validated pre-rebase root.

After open, background orphan detection reads device draft namespaces and the
kept-text folders, and checks known old roots, without reading graph contents. Each
draft namespace needs one listing plus at most two listings of its known skeleton
subdirectories; the census is bounded by 3G+1 listings, with zero work per edit.
Every namespace but the open graph's that holds something is answered for once
(`root_identity::keepers`). Those that may be offered here (the graph's folder is
gone, or is this one, or its place is unknown and this folder has its id) get a
sticky per-open notice saying the graph may be moved or unavailable (for example,
a disconnected drive): Look at the texts / Recover into this graph / Not now. Dismissal is not persisted; the reminder can be ended for one namespace on
this device (below). Explicit recovery
stops the current host through the saved-stop barrier, holds both desktop owner
locks, renames only into a census-empty target, and relaunches ordinary draft
recovery. Base mismatches remain conflicts. A failed stop, uncheckable census,
held old lock or unavailable current owner lease refuses recovery, keeping drafts.
On all five targets, registry slots and HostRetirement entries also exclude both
namespaces. Only the current target slot under its saved-stop barrier is exempt;
another slot at the same path is not. A completed rename with a failed parent
sync reports “moved, durability not witnessed”, rebinds the relaunched host and
warns the user to keep it open; it is distinct from a rename that did not happen.

**Texts of other graphs** (`root_identity_elsewhere.rs`). A graph is here when there
is a folder where it was last called and the register says that this graph is in it
(`Entry::is_here`, which asks `Folder::graph`); else it is not here, and neither is one
that Tine cannot name. On iOS a graph not opened since the app got a new container
counts as not here. "Unsaved work" lists what graphs that are not here keep, and what
the open graph is offered: page texts (the newest of a page first) and box texts,
whole, and every file or folder that cannot be read, by name, without hiding the
others. They are never opened, saved or removed from there: nothing in Tine deletes
another graph's texts, and with its folder back they are with it. All graphs says how
many graphs that are not here keep texts; that and the notice read no text. The list
reads the texts when it opens. A graph that is here and is not the open one is not
listed; its texts wait for it. A group that the notice offers has a checkbox for the
reminder: off, its namespace is in `kept_texts_not_reminded` in the device settings
and no graph gets a notice for it; the list and All graphs do not change.

Linux and macOS use the existing account owner namespace; Windows now uses
SHGetKnownFolderPath(FOLDERID_LocalAppData)/tine-owners, independent of the
environment and app identifier, with the existing exclusive LockFileEx lock.
Its owners directory is created with a current-user protected
DACL. New lock files also have an explicit private protected DACL; existing files
keep theirs. Existing inherited or unprotected directory DACLs also pass when safe.
Every use checks current-user/SYSTEM/Administrators ownership, no reparse attributes, a
non-null DACL, and no explicit or inherited grants of write, delete, delete-child,
WRITE_DAC or WRITE_OWNER outside those principals (an inherit-only CREATOR OWNER
ACE is also safe). Unknown ACE types and unsafe
directories refuse `owner-unsafe`; their ACLs are never repaired in place.
Windows exposes a local-only, current-user pipe named by account SID and graph
hash, with first-instance squatting refusal after a 3 s retry under the owner lock
for draining predecessor handles, and a client-side security check before sending
graph data. Busy pipes wait within the caller's I/O deadline rather than reporting
no owner. Contention with serve follows the same custody-checked
handover, seal-before-unlock order and 60 s app-open bound as Unix; contention
with an app refuses through the translated app-owner error. Namespace/lock
errors keep editing available without a lease and display a persistent,
non-dismissible warning naming single-writer protection, command-line access,
the reason and a fix. It offers Retry now and diagnostic copying; Unix may
explicitly repair mode 0700 on an owned non-symlink owners directory, keeping
all existing lock inodes. Other access failures offer platform instructions;
Windows DACLs, foreign-owned directories and symlinks are never repaired by the
app. The app retries every 3 seconds after each attempt through the existing
handover (at most 60 seconds per attempt). A CLI owner that appeared since the
failure must yield and actually release its lock; timeout/refusal never grants
ownership. Acquisition clears the warning. Retries serialize per binding and
recheck the running host and revocation before attaching; a late claim is
released after a graph switch or adoption.

The account namespace remains deterministic and durable. Newly created Unix
state parents request mode 0700 without changing existing parents. Unix socket
length is checked at endpoint use, after lock discovery, so a long account home
cannot prevent exclusion. Endpoint bind failure retains the lease; the CLI
reports its endpoint limit separately. No `/tmp` or environment fallback splits
the lock namespace. **Limit (D-20261027-OF):** while a claim fails, two hosts may
overlap until claim/handover succeeds, including handover waits. Persistent
failure or refusal leaves this window unbounded. The graph stays editable with
the warning; revision guards and durable publication cannot supply missing
owner serialization. Proof: owner namespace/lease tests,
`src-tauri/src/owner_protection.rs` lifecycle tests, and
`scripts/e2e-owner-protection.mjs` (disposable account home, editable fallback,
permission repair, and automatic takeover of a CLI incumbent).
Single-instance forwarding
is not exclusion. iOS and Android retain
Unsupported: one process per app with per-app sandboxed app data. A five-target
guard pins desktop locks versus mobile sandbox exclusion, supplemented by the
in-process registry/retirement guard on every target. Stable and Beta
contend for the same graph lock on all desktop targets.

Backups from old locations are discovered only on opening Backups: a matching
basename namespace must have a newest manifest whose root no longer resolves.
Rows and confirmations name that old path and explain the graph may be moved
or unavailable (for example, a disconnected drive). Restore confirms it, verifies the original manifest
and checksums, takes a safety snapshot of the current graph and uses Store's
guarded restore. Explicit deletion removes recognized snapshots under their
namespace lock, retaining the lock inode so existing waiters cannot split owners.
The deletion confirmation warns these may be the only backups of a graph on a
disconnected drive. Recognized legacy snapshot directories are removed whole,
including foreign files inside them; unsupported recognized archives are also
removed. Unknown top-level entries are retained.

At an absent-to-present save only, the host uses the transaction's name claim
check, including published claimants, held files awaiting their first owner
publication, and bounded unreadable-owner probes. It also checks for the
physical alternate-extension twin (audit L8-02). The logical slot is the
filename name; unreadable-owner checks also take a structured save's proposed
preamble name. Raw creates keep their filename-only rule, and a move exempts
its own source. An admitted operation carries those original preconditions in
memory through save retries, keyed by its proposed bytes; newer input revokes
them and successful publication retires them. An arriving title
claimant or possible unreadable owner prevents publication, names that file in
the save notice, and leaves the proposed text in host/draft custody. Unrelated
unreadable files permit creation. Ordinary edits do no owner lookup. As with
transaction creation, external arrivals not yet published and arrivals after
the final check remain outside the admission witness.

I-25 (audit L8-01/L8-02): added persisted bytes per edit = 0 (1-block and
60-block pages), added files per edit = 0, transport bytes = 0. Counting the
shared containment API's metadata operations during an ordinary native save
gives 7 root resolutions, 7 ancestor `lstat` calls and 7 ancestor resolutions
for either page size (21 metadata API calls; platform-internal syscalls are
not counted). The existing one-temp write remains 8 and 480 bytes in that
fixture. Proof: `page_host/production_guard_tests.rs` `l8_01_metadata_cost_is_independent_of_page_size`.
Missing ancestors or transient inspection errors add bounded per-path probes;
only a creating save also pays the name lookup and the bounded unreadable-owner
probe. The held-file check reads at most one preamble per unindexed held key,
with no held-file preamble reads once those owners publish.

A held `WholeGraph` view does not wait for later writers. Acquiring the first
view with `whole_graph()` can wait for the initial parse; with a launch
checkpoint (ADR 0070) it answers from the checkpoint until the launch diff ends.
The block-id index is exact for its published generation: every runtime UUID
and parser-owned `id` property maps to all owning page slots in page order.
Saves and watcher publications remove a changed page's previous ids and add
its current ids. A missing id is dangling without a page scan; duplicate ids
resolve on the first owning page. Block previews use the same owner lookup.
Cold builds construct this index with the generation. The idle checkpoint
writer writes the exact index in the structural runtime-id space assigned
by `assign_doc_runtime_ids` at load, using the captured documents rather than
live editor ids. Runtime ids use 16-byte UUIDs grouped by owning page slot;
authored ids retain their exact spelling. The writer borrows cached projections
and derives structural ids without cloning documents or building a temporary
owner tree. Cold build sorts borrowed ids once and bulk-builds the persistent B+tree;
incremental publication keeps persistent updates over changed ids.
Resident canonical lowercase UUID keys use a separate u128-keyed persistent
B+tree with entries inside shared leaves; other spellings keep exact string keys.
The writer and loader share the page namespace and child-id derivation.
Warm launch decodes those rows without rebuilding the index
from blocks. A malformed owner slot declines the whole disposable checkpoint
and uses the normal full build. FORMAT 19 supersedes FORMAT 18 once. FORMAT 20 (GH #741 F2: a bare marker title before a LOGBOOK drawer parses as a task) supersedes 19 once; the body shape is unchanged. FORMAT 22 (D-20261102-CM4 CM-REFONLY: the referenced-name inventory also holds property-key, task-marker and priority pages, and no longer a block embed's uuid) supersedes the earlier formats once; the body shape is unchanged, and on the realistic 10k graph the file grows by 25,881 bytes (45,037,578 to 45,063,459, +0.06%). FORMAT 23 (CM step 2 batch 8: prose before a page's first block is a referencing block, so the reference indexes and cached backlink answers change for unchanged files) supersedes 22 once; the body shape is unchanged. FORMAT 24 (D-20261019-Q8, CM step 2 batch 9: a reference query matches the whole alias group and a date spelling names its journal, so memoized query answers change for unchanged files; a memo entry's byte charge now counts the plan's reference classes) supersedes 23 once; the body shape is unchanged and no field is added. FORMAT 25 (D-20261103-CMA CM-NAMES (1), CM step 2 batch 11: the file-name decoder gives OG's name for malformed percent escapes and empty triple-lowbar namespace parts, so persisted claimants, `name_by_path` and name-derived indexes change for unchanged files) supersedes 24 once; the body shape is unchanged and no field is added. None of 23, 24 or 25 has shipped beyond development builds, so a user upgrading from 22 rebuilds once. FORMAT 30 (REG-BARE-TASK-HIDDEN-ROWS, numbered 21 on the 0.9 Beta line: a bare marker title followed only by property, planning or LOGBOOK rows parses as a task) supersedes 29 once; the body shape is unchanged. FORMAT 31 (its review r6, numbered 22 on the 0.9 Beta line: block regions carry lsdoc's headline end where it is not the first line's end) supersedes 30 once; the body gains that one optional field.
FORMAT 32 discards older checkpoints once because native Org empty-header
classification and Ctrl-Z delimiter ownership change derived block and index
meaning for unchanged graph files. The checkpoint body schema is unchanged.
The graph opens through the existing cold build; the rebuilt checkpoint loads
on subsequent launches. `pre_native_header_checkpoints_rebuild_once_then_load`
checks the previous generation's rejection, the empty-header classification,
equality with a cold index, and the next launch's zero-parse load.

There is no additional per-edit file or byte write: the page save protocol
is unchanged. The checkpoint remains one postcard+zstd app-data file, rewritten
on the existing idle cadence (60 s quiet, at least 5 min between writes,
10 min maximum wait; first cold-build checkpoint after 5 s quiet).
The `host_edit_cost::an_ordinary_edit_is_one_guarded_save_with_no_draft`
fixture measures 10 bytes for one block and 541 bytes for 60 blocks per edit:
one page temporary file, two fsyncs and zero directory enumerations, with
zero additional checkpoint bytes or files per edit.

A disk-sourced name publication must confirm that its path still exists after
name discovery (GH #905). A late change or retired sidebar path whose file is
gone removes its old claim; the filename fallback used for proposed or
unreadable paths is never evidence of a physical file. A held page continues
to use its owner's published bytes under the existing ownership rule.

A checkpoint's stamp baseline must cover every physical cached page, list
entry, claimant and path-to-name entry (GH #905). Otherwise its launch diff
cannot retire an absent path; the loader declines the entire disposable cache
with `decode` and builds from the current files. An external move with a
complete baseline reconciles normally. This adds no persisted field or
per-edit work, and never deletes or overwrites a graph file to repair a cache.

`Store::view(Purpose::Lookup)` and `Store::plan_view` do not serve the checkpoint:
they wait for the launch diff, for graph-wide destructive operations, for a one-shot
lookup that missed in the checkpoint (a cold-start `tine://` link, GH #181) and for
command-line answers taken through the CLI's view door (`tine_owner::verbs::whole_graph`;
`tine journal` does not use it). The public operation
surface is 47 operations: the public methods of `Store` and the public functions
and methods that take one. `crates/tine-store/SURFACE.txt` budgets it per
concept and `crates/tine-store/tests/shallow_ratchet.rs` keeps this count true.
`InventoryScope::File(PageId)` extends the existing inventory question with
one file's name in the captured view (O(log P + C) for C name claimants,
no file reads or new index).
`WholeGraph::template_names()` lists names in the same page/preorder order as
`templates()`, including duplicates, in O(T + name bytes). Publication derives
a sparse tree of template-bearing page slots through the core template visitor
and patches changed pages. Checkpoint restore rebuilds it in memory; its format
is unchanged. The Settings picker uses a fallible off-UI graph read; Edit resolves
only the chosen name through the existing named-template lookup, and refreshes the
names when that definition is gone. Unit cost (I-25): no persisted bytes, files or
transport bytes per edit; an edit re-derives only the changed page's row. Resident,
on 64-bit: about 8 B per view, 96 B per template-bearing page and 24 B per template,
plus name bytes; pages without templates add nothing (estimate from the layout, not
measured).

`InventoryScope::JournalFilesBefore { before, limit }` lists the journal days
files claim in the captured view from the existing day index, as a bounded window
strictly below the cursor in descending day order, without sorting: O(log J)
to seek, then O(log P) per examined day for the existing slot lookup (P page
entries). The Journals feed merges these windows with referenced
days and continues past missing or unreadable bodies until the requested count
is filled. Referenced days retain the existing O(R log D + date-name alias
lookups) enumeration. Each candidate retains its ordinal through day selection,
including days that share a proposed filename under a short-year format. The first page still lists
the journals directory, which reports unreadable entries and shows files
no publication has named yet. Indexed windows carry the view's publication
revision. A live file-only window can render before reference completion and
carries no view revision. A journal file written outside the watcher reaches
later steps by the ordinary rescan (focus return, poll, `refresh`).
R5 adds prepared referrer text to the existing rewrite protocol, with no new persisted record.

Clone setup (D-20261031-GCL) shares GS1's existing Unicode candidate rule through
`file_kind::fold_entry_name`, so a folding volume refuses a colliding remote
tree before checkout. This pure name helper takes no Store or transaction and
does not add an operation to the count. Init uses the existing guarded non-page
transaction for `.gitignore` and existing autocommit staging; it writes no page
file. Clone writes only in its new, empty destination before binding the graph.
A git pull adds `PagePlan::replace_page_bytes` (ADR 0078 §4): a host
operation's revision-guarded raw-bytes page replacement, with the page input
checks of `create` and no round trip, since Tine serializes nothing.
SB2 diagnostics adds one memory-only operation to record a device-local draft
namespace adoption with a closed reason. The read-only `diagnostics()` snapshot
cannot capture moves performed by the app between report requests. Save
outcomes and draft writes/recoveries are counted at their existing host
boundaries; these counters add no per-save I/O or persisted record. The copyable
report exposes only counts and fixed tokens, never graph paths, page names or
content. The iOS comparison against the last remembered graph is distinct from
the exact previous-launch question, which remains unknown without a persisted
launch-by-launch container path.
GX4 S4 extends the existing mounted-reader registration operation with a typed
dependency parameter: an unlinked target, a resolved query/source, the registry,
or a conservative full dependency. The one lifetime-bound operation registers
or releases these in-memory readers and returns a refresh mode and publication
revision. It adds no storage operation, graph record or write. Publications use
the query memo's edit predicate; stale global plans conservatively fire until
renewed at the scheduled read, never rebuilding graph-wide inputs on publication.
The graph-command boundary guard lives at `crates/tine-store/tests/graph_command_boundary.rs`; the client path guard is
`crates/tine-store/tests/client_root_boundary.rs`.

Initial graph loading is not exposed as a state (the readiness probe
`is_graph_ready()` is a test-faults oracle). While the initial parse runs,
graph-wide answers block. After a failed initial parse, `page()` can read and
parse an existing file, but saves and observed edits do not publish a graph
generation; `whole_graph()` returns the load error. A successful
`refresh()` (at any `Depth`) retries the load and publishes a fresh
generation. A closed store is terminal.

An own save while the initial parse runs and no view exists yet (no launch
checkpoint served) waits for no whole-graph build (BqbeQ, D-20261019-B6). The
transaction or page-host publication commits, the page reads from its file at
once, and the publication is deferred: `TxOutcome::Committed` carries the
current revision and no `Change`. The launch pass takes the save in. Every
cache-generation move made while no cache exists is recorded with the paths it
moved (`model/derived_cold.rs`), and the pass re-derives exactly those paths,
and the pages a hold withheld from it, from their files before it installs
(`model/launch_patch.rs`). A move, hold or release that lands while the install
itself runs (a page host releasing an own create's hold) is patched in the same
way: the install's race checks hand the build back unchanged and the pass
re-derives again, within its bounded rounds, instead of building the graph a
second time. A move it cannot attribute to paths (a discarded
cache, a build-key config change, a duplicate journal day) declines the install,
and the Ready publication builds on demand as before. The Ready publication comes
first and its view holds each saved page once, with its last saved bytes; the
deferred changes follow in save order under the same writer hold, and the
Ready publication does not announce their files as outside writes. A
publication that does not wait while changes still do (a config write during
loading, which publishes a view early) publishes the waiting changes first, so
own changes keep save order; their files stay unannounced by the Ready
publication and the launch checkpoint stays declined. A watcher
observation in that window defers the same way: a page opened and closed while
the graph loads (a click into a block at first paint, then Escape) releases
its hold, and the release rereads the page's file, but its publication waits
for the first view instead of building the whole graph under the writer (card
hB0p3s). A deferred save or observation declines a launch checkpoint not yet
installed: the checkpoint lacks it, and the watcher's baseline already holds
its stamp, so no diff would correct it. The load worker asks the install's
race checks (a publication deferred or published, a page held, a cache built,
the store closed) before it reads the checkpoint and while it decodes it, and
stops at once on one, so a race costs the decode done before it plus a cold
launch, never the whole decode and then a cold launch. A config write or a config change never defers. If the load stops, the
deferred changes are dropped and the recovery's first view covers their
writes; a file that raced one, or raced any publication while the graph is
`Failed`, is remembered as racy so the recovery's diff hashes it, since a
delivery can keep an old modification time and its stamp no longer moves
(`store/load_panic_tests.rs` `a_raced_*`). The page host's `wait_published` means durable and indexed, as after
Ready; it does not wait for the Ready view. Proof:
`crates/tine-store/tests/hosted/store/loading_save_tests.rs` (for the release and
the race, `a_page_opened_and_closed_while_loading_builds_no_graph_under_the_writer`,
`a_page_opened_and_closed_before_a_launch_checkpoint_loads_costs_no_decode`),
`crates/tine-store/src/store/checkpoint_tests.rs`
`a_race_during_the_decode_stops_it`,
`crates/tine-store/tests/loading_own_save.rs`.

`Store::refresh(Depth)` is the one refresh door. `Depth::Stamps` trusts a file
whose modification time, length and identity are unchanged (the watcher's
depth and the focus-return rescan's), except that the GH #543 I/O-failure
retry also applies at this depth. Settled invalid-content refusals still skip
byte reads and parsing until their stamp changes; `Depth::Bytes` hashes every graph-text
file and publishes the ones whose bytes differ as ordinary external changes
(scenario: a sync client or restore tool rewrites a file and puts its stamp
back; a whole-graph export must not publish the stale document, while a
query publication, a quick share and the export sheet step outside print
stat-walk through `Store::plan_view`); `Depth::Rebuild` does
that and then re-parses every file through the cold-launch build (Settings
"Rescan graph"). `Store::plan_view` walks as `Depth::Stamps` over graph text
and `config.edn` only, with no asset or `logseq/custom.css` walk, then takes
the view a destructive plan reads (`PlanView`).

A successful explicit refresh waits for every held-page observation that its
walk forwards to the page host, including held pages whose owner has never
published, even when their disk stamps are unchanged. The host acknowledges
only after delivering the observation's index publication (or confirming unchanged bytes), so a
subsequent view includes those observations, including rename drafts recovered
on launch. The wait uses the existing held-read observation mechanism, outside
the store writer, with its shared 10 s bound (`OBSERVED_WAIT`); an observation I/O error or an
unfinished observation returns `LoadError::Failed`, and a closed store returns
`LoadError::Closed`. The host driver itself cannot wait for its own observation.
This adds no scan at open or refresh: `Store::open` still starts background
parsing, recovery still runs in the page host, and ordinary held views remain
snapshots of their published generation. Watcher ticks still forward without
waiting; explicit refreshes settle those pending reads too when their retry
baseline is encountered (REG-GH609-RECOVERY-VIEW).

A page delete and a rename-file-to-page take exactly one `Store::plan_view`
walk per operation, an orphan-asset trash one per attempt, before their plan; a page rename takes one per attempt,
inside its host operation's first plan call, after the flush: the attempt
plans from the published view, reuses that plan only if the walk published
nothing, and otherwise plans again (a refusal or an error is decided only
after a walk, so such an attempt may walk twice).
A replan inside the attempt after a `Changed` admission reads the newest
publication (`PlanView::latest`) without walking again: its window starts at the attempt's walk. The walk is the only proof that the plan sees an
external edit or a sync delivery the watcher has not published yet (debounce,
a Poll interval, a watch that installs but never fires). After the walk, an
edit to a page the plan reads or writes is refused by the commit's byte check,
a file appearing at a destination path by the no-replace rename and the
host's destination recheck, and any change the watcher publishes before the
host admits the operation by that admission (B2); each replans. Not seen: a
page that becomes a referrer, twin or claimant after the walk (a new file, or
an edit adding `[[Old]]` to a page the plan does not touch) and is not
published by admission. The rename completes and that page keeps `[[Old]]`.
That window runs from the walk through the rest of the plan call and the
host's path-lock wait (at most `OPERATION_WAIT`) to admission, as it did
before the walks were cut. Cost: O(P) stamps, no assets. Proof:
`crates/tine-ops/tests/page_op_walks.rs`,
`crates/tine-ops/src/pages_snapshot_tests.rs`
`a_referrer_delivered_after_the_plan_replans_the_rename` and
`delete_detects_an_external_twin_before_selecting_a_file`.

A page open never waits for the whole graph (GH #623 BR3). `Store::page_named`
is the one page-by-name door: while the graph is loading (initial parse
running, or a launch checkpoint served while its diff runs), `page()` and
`page_named()` parse the file from disk without taking the writer; a name only
the index can resolve (an alias, a `title::` page no file is named for) waits
for Ready. After a failed parse `page_named()` answers from the file-name
listing. A save made in that window survives the load: the initial parse or
launch diff sees its new stamp. After Ready, a page open reads only that page:
canonicality comes from the published name index (`Store::canonical_claim`),
never from rereading every page's preamble. Proof:
`crates/tine-store/tests/hosted/store/page_open_tests.rs`,
`crates/tine-graph-features/tests/br3_page_open_before_ready.rs`.

A page create, delete or rename, the first save of a day's journal included,
patches the published name index with the names it changed, and the live name
lookups (claimants for twin checks, the page list, the journal day index) adopt
that index: the next lookup or listing opens no other page file and lists no
directory (cost-model audit 2026-11-02 row 3). The day index patches every
journal file the capture took, whatever kind the publication gave it, so it
names what the page list names. A path read of a live file its name's
claimants lack, before the watcher publishes it, adds it only when no other
name can claim that file: a journal (its file name is its name) or a page
path the current page list does not list. Any other such read drops the
claimant memo, and the next lookup lists again. A read of a file a host holds
changes no memo: its owner's bytes name it, not the file ((G)). Name lists and
path reads outside the writer change a memo only at the generation and held
epoch they observed. Launch and rebuild prepare the inventory and classify
discovery errors before taking the cache write guard. One stamp check covers
the parsed rows, their name-only claims and the discovery errors. Parsed rows
supply their own names, including duplicate journal claimants. A rebuild
can reuse its reads across an ownership change at the same generation.
An unchanged release keeps the owner's observed name until the watcher
delivers any newer bytes. If the rebuild observed the file absent, release
retires its claim, parsed row and errors together. Rescan certifies a
replacement listing outside the writer if the installed generation is
superseded. A replacement walk whose stamp has moved leaves the current names
and errors intact. Each store serializes explicit Rescans from hash
reconciliation through publication. Page opens use the store writer as
usual. The first lookup of an absent name
of each kind after launch still lists once, because
the launch index does not vouch for files that arrived after it. Proof:
`crates/tine-store/tests/og_perf_publish.rs`,
`crates/tine-store/src/model/derived_tests.rs`
(`a_journal_only_the_capture_names_joins_the_day_index`,
`a_name_walk_during_a_release_keeps_the_released_page`,
`a_path_read_of_a_held_file_does_not_join_the_claimant_memo`),
`crates/tine-pagehost/src/page_host/recovery_tests.rs`
(`rebuild_keeps_the_name_of_a_page_released_before_publication`),
`crates/tine-store/src/watch/rebuild.rs`
(`overlapping_rescans_publish_consistent_views`,
`a_rejected_name_walk_cannot_restore_a_repaired_error`,
`releasing_an_owner_only_claim_removes_it_from_the_rebuilt_listing`,
`shutting_down_removes_an_owner_only_claim_from_the_rebuilt_listing`),
`crates/tine-store/tests/hosted/store/panic_isolation_tests.rs`
(`an_own_create_a_capture_missed_is_named_after_refresh`).

Which old block each block of a saved page continues decides only the white
space and line endings its lines keep. A save compares with the page the window
last sent, with the block ids that window still uses: the host keeps it while
it holds that version of the page (one document per held page that was saved).
Without one, as in the first save after an open, the ids are the page row's, or
those a fresh read gives. Proof
`crates/tine-pagehost/src/page_host/runtime_id_own_save_tests.rs`.

While a page host holds a page (STEP3 §5, amendment A-V4), its publication
consumer is the page's only index writer
(R13). Invariant (G) (A-H2): every installed row about a held page (its
cache document, revision, anchor, file time, error rows, listing entry and
claimants, and the published snapshot's roots) comes from the bytes that
writer last published, and its name and document come from those same bytes.
A held page's row is installed only from those bytes, and only their parse:
a Document the owner supplies contributes its runtime identities alone, and
only when its content is exactly that parse (R8). One held but not yet
published, published absent, or whose identity is unknown (B1) has no row,
with one exception (amended 2026-10-11, PERF-FIXES D4): a page open's hold
of a file that holds the bytes its installed row was derived from starts
with those bytes indexed as the owner's. The row stays and the open
publishes nothing. The host's Open read comes later: if the file changed in
between, that read's publication replaces the row, and until it applies the
row shows the file's previous state, as for any external change not yet
reconciled. A file that changed behind the index before the hold is held
unindexed until the owner publishes.
Every ownership change (hold, release, respelling, owner absence, a first
publication that fails) is one transition under the cache lock: it settles
every row whose authority it changes, the key's spellings and the colliding
entries that become unknown, with their error rows. The write section
publishes any remaining settled rows at its end, including host shutdown.
Transition callers leave publication to the section. A rename publishes
before reading its reply revision and the driver publishes before answering
a writer command. A contained work panic resumes after the section ends.
A section unwinding with a panic skips publication. After a failed load
publication waits for a successful refresh. Before the first view the
section defers the rows to that view. A release rereads the files it withheld,
and a released page's file unless its installed row is the revision the
watcher last observed there, unchanged since; a change the watcher observed
while the page was held always rereads (GH #623: a rename releases every
referrer).
After a rename completes, its receiver stays resolvable throughout the host's
handoff (`REG-RENAME-READ-AFTER-WRITE`). An applied move's receiver whose leaf
folds to its source's leaf stays held and published until that source is
evicted. Close and automatic cleanup both respect this order. The source's
eviction reaches the bridge in the same or an earlier delivery, so returning
the receiver never creates an unknown collision with its absent source.
The retained receiver remains a live host page: forwarded external edits,
including a genuine deletion, still publish normally. If the source stays
open or its cleanup keeps failing or stalls, the receiver stays host-owned
and observed for that lifetime; no timeout hands it back into an unknown
identity. The relation ends at source eviction or host stop, with no retained
orphan key after cleanup completes. Eviction checks use the existing folded-leaf
bucket, not a scan of registered keys; the move relation is process-local.
B1 and (G) are unchanged. The live proof is
`page_host::binding::tests::apply_tests::a_completed_move_stays_visible_when_the_receiver_closes_first`.
A disk disappearance never removes a held page's row; an owner's absent
publication does. One identity
rule (`Graph::identify`: the canonical existing parent, `Outside` when it
leaves the root, then the exact leaf; a folded collision is distinct only
when both names are listed apart and are different files) decides which held
key a path names, for the held map, the host and the watcher; one pass
resolves each parent and lists each directory once. A new entry whose
spelling is another entry's key gets a key of its own. Discovery, error and
build installs decide authority inside the installing critical section
(cache, then held, then the collection), so nothing decided before a
transition lands after it. A snapshot removal is named by its path
and the previous snapshot's name, with no file read. A launch checkpoint's
rows carry no owner provenance: while any page is held, the whole
checkpoint is declined and the launch builds. `page()` of a held page reads
no bytes of the file and installs nothing from it. It compares the file's
stamp, taken from the metadata its target check already reads, with the
stamp of the owner's last indexed observation, using the watcher's
Stamps-depth rule (time, size, identity, change time; a racy, missing or
retry stamp never matches; `watch::reconcile::unchanged`). On a match it
answers the bytes the owner last published; no file on both sides answers
`NotFound`, which is then a fresh absence. On a mismatch it hands the key to
the owner as a watcher notification does, due now even past a failed
observation's backoff, releases the writer, and waits at most `OBSERVED_WAIT`
for that observation to be indexed, found unchanged, or fail. It then answers
the owner's published bytes. An observation that finds the bytes the owner
holds makes its read's stamp the owner's observation (`Event::Confirmed`,
`watch::note_confirmed`), so after an own save or a same-bytes replacement one
owner read settles the stamp and later reads ask no one. A failed observation
answers its read error, never `NotFound`. At the bound, or once the host has
ended, it reads again without asking. Before the owner's first publication it
parses the file without publishing it. `page()` is never called on the host
driver's thread (a debug assertion). A journal day the index has no file for,
whose canonical title CM's real-name owner leaves unclaimed, first stats
the day's other accepted file names (its spellings at every numeric width
the parser reads, `JournalFormat::accepted_stems`, at most
`WIDTH_RENDERINGS_MAX` width renderings per pattern, times the graph-text
extensions) and reads a file the watcher has not observed before
resolving the name again: an unheld one through the watcher's exact-path
reconcile, a held one through its owner as `page()` reads it, whose read error
is the answer (GH #863). If the name still resolves absent (an owner before
its first publication, a file the watcher could not read, also on a later
lookup), and CM still leaves its canonical title unclaimed, that file's own
read or read error is the answer, and so is a stat error other than
not-found: never an empty day. So a creating save finds
a day delivered unobserved instead of making a duplicate. A journal masked
by an ordinary file stays absent through this probe. A write computed
from a page parses the bytes whose revision guards it (`Store::read` then
`Store::page_of`; A-V4b), never `page()`. With no host running nothing is
held and every path reads the file. Proof:
`crates/tine-pagehost/src/page_host/binding_tests.rs`
`v4_a_read_or_rebuild_never_indexes_a_held_page` and
`a_consumer_publication_names_the_bytes_it_publishes`,
`crates/tine-pagehost/src/page_host/binding_path_tests.rs` (GH #863: a missed
delivery, removal, unsaved input, two surfaces, own saves, twins, a failed
observation, racy stamps, the bound, the driver thread, an unindexed day),
`crates/tine-store/tests/held_open_cost.rs` (I-25: an unchanged held open reads
no file and asks no owner, also after one owner read confirmed an own save or a
same-bytes replacement),
`crates/tine-store/src/model/derived_tests.rs`,
`crates/tine-store/src/model/entry_identity_tests.rs`,
`crates/tine-store/src/model/held_index.rs` (the `review2_*` tests and the
seam guard),
`crates/tine-store/src/store/checkpoint_tests.rs`
`a_checkpoint_is_declined_whole_while_a_page_is_held`,
`crates/tine-ops/tests/page_rename_merge.rs`
`merge_keeps_edits_held_pages_have_not_indexed`.

A save that changes only blocks' `collapsed::` property (value `true`, `false`
or absent, decided by the parser, `model/collapse_only.rs`) publishes a
generation that inherits the alias list and every unaffected memo, and does
not mark the launch checkpoint dirty; the next launch diff rereads the folded
file by its stamp. Unit cost: one fold writes 1 page file (68 B for a
1-parent page, 1529 B for a 60-block page) with 2 fsyncs, no checkpoint
rewrite and no work proportional to the graph. Proof:
`crates/tine-store/tests/hosted/store/fold_save_tests.rs`.

The alias relation (the edge index that finds an alias class, the owner paths
of an alias key and the alias list) is one in-memory value per generation,
`query/alias_relation.rs`. A save that adds, drops or re-cases an alias,
renames an aliased page or deletes one patches that value for the pages the
save changed (`ReadSnapshot::alias_relation_after`, the same changed paths
`RealPageNames::capture` uses) and never walks the graph: classes are not
stored, they are a walk over the adjacency at read time, so a removal that
splits a class needs no repair. That holds only from a warm predecessor
relation (the previous generation's, already built or installed from the
checkpoint); the first alias read of a generation with no relation, such as
the first after a cold open without a checkpoint or after a rescan, builds it
and walks every page once. Unit cost (D-20261018-M2b/M2c), scoped to the
alias relation's page-row work: in memory only; no persisted record, file or
transport byte per edit. Pages the relation examined to serve the first alias
read after one edit from a warm relation, 10,000-page graph: 1 (2 for a
rename), where the former rebuild walked 10,000. The launch checkpoint keeps
the encoding and the meaning of the alias list and the owner map
(`FORMAT` unchanged); which lazy slots are occupied does change, since the
owner map is present whenever the relation is, so a checkpoint is not
byte-identical to one written before. Proof:
`crates/tine-store/tests/alias_edit_cost.rs`; the delta equals a rebuild after
every step of random edit sequences (`query/alias_relation.rs`
`delta_equals_rebuild_over_random_edit_sequences`,
`model/index_oracle_tests.rs` `random_alias_edits_equal_a_fresh_build`).

A page's alias group (the page header's rows, `InventoryScope::AliasGroup`,
D-20261019-AL2) is the class walk at read time; nothing is stored for it. The
owners of an alias key are read in plain text order of their graph-relative
paths, and every resolver opens the first (the owner rule); the stored owner
map and its checkpoint encoding are unchanged. Members retain their journal
kind through inventory projection. When a fileless day's canonical title is
claimed by an unrelated ordinary file, the string-only group wire carries an
unclaimed authored spelling of that day. The day appears once, never as its
unrelated ordinary claimant, and every spelling excludes its own day. Proof:
`crates/tine-store/tests/alias_groups.rs`.

What a `[[name]]` link opens has one answerer, `WholeGraph::link_target`
(`store/inventory.rs::link_target_in`; [conceptual model](conceptual-model/SPEC.md) §2.3, opening). A name
first takes the opening claimant of that literal name. In particular an
ordinary date-named file retains its own spelling (D-20261107-KD); another
accepted spelling can still name the day's journal. Without a literal file,
the graph's journal answerer (`JournalFormat::parse`: configured formats and
fixed fallbacks, D-20261102-JDL) tries that day's active journal, then the
alias owner. An active claimant always opens itself, including an empty or
blank file (D-20261106-R13-C4). Live entries never set the retired `empty_alias`
flag. Named routes, links and exact-path opens all retain that file. An
alias owned by a journal opens the journal. A name nothing claims or aliases is
a journal exactly when it parses as a day (`JournalFormat::absent_link_is_journal`,
exported to the frontend through wasm so the unknown-name fallback runs the same
code). `page_inventory` entries carry the answer as an optional
`link: {name, kind}`, sent only when it differs from the entry itself (most
entries carry nothing). The field is in-memory and derived per read: nothing is
persisted or checkpointed. An `inventoryDelta` entry carries it computed at the
delta's `rev` (a link depends on the key's alias owners, which travel in the
delta, and on file claims, whose change refetches). Reactive alternate-date
readers subscribe to both their literal bucket and the canonical journal
bucket they read, including a currently absent canonical row. Proof:
`src/pageIndex.test.ts`, `src/render/PageRef.workingSet.test.tsx`. Content changes alone do
not change name routing. Published `answers` v1 stores the lookup answers at
publication time (`docs/contracts/quick-share.md`). Existing snapshots retain
their stored redirects, including the former empty-alias answer; new snapshots
record real-file-first opening. The frozen reader never reclassifies old rows.
Proof: `crates/tine-store/tests/inventory_delta.rs`
`a_delta_keeps_the_link_answer_fresh`,
`real_file_opens_itself_even_when_empty_and_aliased`,
`real_file_opening_is_independent_of_content_and_alias_edits`, `src/cmConformanceNavigate.test.ts`.

Date-shaped alias endpoints use the configured journal interpretation even
without a real journal. The existing alias relation maintains only its
authored date endpoints by day alongside its raw rows. Component walks join
accepted spellings and those endpoints, excluding every literal ordinary
claim unless an explicit alias edge joins it (D-20261107-KD). Opening uses
the same date-endpoint buckets for direct declarers. Literal name/page query
leaves use the literal real claim first; reference leaves use the component.
FORMAT 28 invalidates retained reference/query answers once; the body schema
and graph files are unchanged. Live namespace rows carry their tree parent
candidate as `parent: {name, kind}` (`store/inventory.rs::tree_place`; SPEC
§Namespace tree): the typed page the last prefix with a nonempty page key other
than the row's own names, kept only when its folded page key has fewer
`/`-separated parts than the row's (empty parts count). It is a pure function
of the row's name, the real page owners and the journal format, so an
inventory delta carries only its own keys' rows and no other row's candidate
goes stale. A day whose title has a prefix with a nonempty page key carries
`namespace_day: true` (sent only when true). Tree, macro and hierarchy attach a
row below its candidate only when that typed row is listed (no alias); a row
without one is a top node, shown when it has a child or is a namespace day.
They never jump to an ancestor. Frozen published v1 rows omit both fields and
retain their previous readers. Proof: `crates/tine-store/tests/inventory_delta.rs`
`a_spaced_slash_day_keeps_its_folded_month_through_deltas`,
`a_date_normalised_prefix_names_its_day_through_deltas`,
`src/references/view/Namespace.inventory.test.tsx`.

An ordinary file claiming the configured canonical day title remains distinct
from the virtual journal named by another accepted spelling (SPEC §2.3).
Both typed inventory rows can have that displayed title. The virtual journal
retains an unclaimed opening spelling in its existing `link` field; entity
gestures preserve it while a literal link using the ordinary filename still
opens that file. Count panels distinguish `(kind,key)` in the same count walk.
A virtual journal has no physical self page to exclude from references or links.

Which references name a journal day (Linked References, `[[day]]` backlink
counts' needles) is every spelling the journal answerer accepts for that day:
the spellings it renders plus every explicitly referenced name it parses to the
day, read from the in-memory explicit-reference index. The fixed 64 ordered
shards are merged and joined to a sequential cursor over the resident authored
name table: O(E log 64 + V) merge work over E explicit keys and V spelling
rows, plus the existing active-referrer checks, without a per-digit-name
spelling-table lookup or a new index. Publication and checkpoint
representations are unchanged. Proof:
`query/reference_spelling_tests.rs::authored_spelling_sweep_does_no_per_name_tree_lookup`.

Every per-page index of a generation (this relation, the explicit-reference
index, the candidate signatures, the name keys and the rest) is patched by the
files its publication names plus every row the page cache changed since the
previous capture (`Graph::take_touched`), so a generation never lacks a
mutation its pages root contains. The rows no publication names come from a
host save while the graph is `Failed`, which publishes nothing; the recovery's
diff publishes only what it found. Proof:
`store/load_panic_tests.rs`
`a_save_while_a_rescan_failed_reaches_every_index_after_recovery` (fails if the
capture ignores `take_touched`). The mixed-sequence tests in
`page_host/binding_fresh_tests.rs` prove the indexes for the rows a publication
names; they do not reach this case.

## Page host binding (step 3b)

Every graph window binding runs a page host (step 3b P2b,
`src-tauri/src/graph.rs` `start_host`): the window's page edits, moves,
renames and deletions go through it, and its crash drafts live under
`<app data>/drafts-v2/<graph id>`, a name that stays when the folder moves
(`crates/tine-owner/src/register.rs`). One process runs one host per graph: a
graph opened again routes to the window already bound to it
(`load_graph_for_label` → `route_bound_root`). On desktop one app identity
runs one process (`tauri_plugin_single_instance`; on Linux it needs a D-Bus
session bus, and without one a second process starts); stable and Beta are two
identities with separate app data, so separate drafts, and their page saves
meet the base-revision guard like any other concurrent writer. No draft lock
exists. A host that cannot start fails the open and the Store closes; the
one such failure is a platform that names no app data directory (`start_host`).
Scenario: crash or power loss; with nowhere to write crash drafts, the
window's unsaved input could not survive one. Draft I/O failures (a full or
failing app-data disk) never fail the start: the graph opens with draft I/O
down and `draft_status` says why. Unit cost: none beyond the drafts below; sessions, the orphan
flag, the retirement map, a caller's reply slot and a running rename's order
are memory only.

Every page rename is planned as a `HostOp`, including one moved page.
Merge realization ([conceptual model](conceptual-model/SPEC.md) O6 and P4) uses the original physical
survivor and source bytes. Survivor header lines and both bodies retain their
bytes and terminators outside legal name spans. Nonclashing source properties
join the header; source titles, equal or differing property clashes and protected
header syntax remain in one leftover block between the bodies. A blank header line is
not a leftover line and is not carried over. A
leftover keeps each moved header line's bytes together on one line, ended by
that line's own terminator (else an inserted one). In Markdown, original
outline prefixes and whitespace-only remainders go on the leftover's title
line, so no moved byte starts a continuation line where it could open a block;
with none, the title is empty (or a leading blank original line) and the raw
text starts with a newline, so an old property cannot promote. A target
header's outline prefixes are positional: its j-th output header line takes
its j-th prefix (the first is the block's bullet), and prefixes left over are
leftover bytes. An ordinary unchanged save cannot
promote the old source title, including after earlier body roots are removed.
During merge, a childless first-root survivor header is realized as a native
preamble, with its protected outline prefix and any nonauthoritative title
retained in the leftover. Headers with children retain their body parent.
Source first-root header children remain beneath the inert leftover at their
original depth, before the remaining source roots, with their ordered origins.
Ordinary first-property page authoring retains its existing
promotion rule. This does not decide edits exposing a different, unguarded
property-only body (Q-SAVEAUTHOR), or closure under Logseq's own saves. Org
leftovers use a quote container so source directives cannot retitle the page
in Logseq. Alias fields form one survivor-first union after substitution,
deduplicated by exact parser-decoded names, keeping the first original spelling.
Still-distinct raw alternatives remain interpreted native leftover members.
The reader's property member parser
owns tokenization; wrappers, odd spacing and unknown remainders remain
protected text.
The merger reads both headers, places their lines and validates the survivor
through one parser view of page properties (`block_regions::page_properties`):
Markdown `key::` lines, Org `#+KEY:` directives and the Org head drawer; the
alias key a declaration may rewrite is the parser's key range, never a search
of its own. A source drawer's joining entries go into the survivor's drawer
before its `:END:`; with no target drawer, one source drawer opens the survivor
header, before any directive (in Logseq a directive before a drawer hides it).
A source drawer whose entries all join or independently satisfy alias
consumption has redundant complete delimiters. Only those delimiters may be
consumed; remaining source property fragments retain native block-property
ownership outside quotes. Every target physical frame stays in order, and new
non-alias joins enter its last physical segment.
When alias fields combine, complete parser-owned member tokens move into the
active field; their names are original pieces rather than inserted copies.
Protected duplicate wrapped members retain their property owner in the inert
leftover. Member selection also applies within the retained declaration:
duplicate encoded members and protected spacing relocate with their original
property owner; a native alias key assembles the active selected members.
The active field is the first declaration with members, survivor first; a
declaration whose value has none (wholly quoted, empty) is protected leftover
text. If neither input has members, all survivor memberless declarations stay
in place and source declarations become protected leftovers. A rebuilt active
field keeps its selected original declaration's terminator. A line ends at CRLF, LF
or a lone CR in both formats (mldoc `eol_chars`); the merger splits lines,
reads terminators and maps outline offsets through one owner
(`doc::physical_lines`, `doc::line_terminator`, with parsers reading the
same-length `org::lone_cr_to_lf` view), so lone-CR and mixed-ending pages merge
with every original terminator kept. A redundant alias line's LF or CRLF may be
consumed, as may its lone CR. Lines the merger inserts take the
survivor's line convention (`doc::line_convention`, shared with saves),
including Org's leftover frame. An empty Org headline uses the native codec's
round-tripping spelling with that convention.
An empty native Org preamble drawer is metadata with one header origin, even
without property entries; it is not promoted into a prose body row.
Preamble prose is already a separate visible body row in the reader.
The merger materializes it as an outline row, keeping target prose before target
outline bodies and source prose after the leftover and before source outline
bodies. Each such row has its single original body identity and query images;
it is not part of both the combined property header and the leftover.

Name rewrites retain original pieces in source order. Their only encoding
insertions are paired `[[` and `]]` around a changed semantic name; tag hashes
and existing wrappers remain protected originals. Merge relocation and approved
alias consumption have a separate complete-file trace. Native conformance
requires the frozen native combined admission, including individual stored
query identities and exact-output save observations for every retained file.
The observations include every descendant, the native first-root classifier,
serialization with the actual layout options, and an independent reparse.
Markdown requires nonpromotion and full document equality; Org additionally
requires byte-exact serialization. Historical descriptor comparisons do not
certify native layout or save closure.
Native occurrence kinds follow semantic property ownership across link/tag
encodings. A page-link node used solely to wrap its enclosing tag's identical
name is that same semantic site; separate declarations and different child
names retain their multiplicity. Conformance evidence also exports the concrete
scanner occurrences, so that projection remains inspectable.

Every changed rename/merge file has an ephemeral `TextTrace`: a complete
input partition, original/inserted output placements, the legal span
substitution, and explicit scoped alias consumption. The checker verifies
complete before/after coverage and retained-or-consumed multiplicity before
the host admits any writes. Only native alias syntax with a retained native
declaration witness, or an identical rendered alias-member token with a
retained member witness, can be consumed under the alias exception. Separately,
complete parser-owned source drawer markers can be consumed when all entries
join the native output header or independently satisfy alias consumption.
Target and retained day markers stay original. A failed certificate is a typed
`TextRealization` refusal. Malformed imported text or an external edit whose
layout cannot realize separate ordered bodies refuses the entire proposal;
the original files remain available to edit or merge manually. Merge bytes
use the existing prepared rewrite step under the revision guard, exact old
byte comparison, and Org/conflict-marker firewalls. A merge never falls back
to a reference-only rewrite when its prepared inputs differ. Certificates,
origins and unrealized-site reports create no durable record or transport.

The frozen [rename and merge domain](contracts/rename-merge-domain.md) defines
decoded-name first-spelling ownership, parser-owned quoted members, physical
target-frame preservation and every named prepublication refusal. Multiple
drawers and alternative spellings of one decoded alias are covered where the
complete native certificate passes. A title whose actual rewritten identity
disagrees with its namespace image refuses as `Q-TITLE`, including a stationary
namespace whose inner reference changes. A missing native member map remains
`F-LINK`; no guessed source coordinates are used.

Renames and confirmed merges rewrite bare `alias::` / `aliases::` members
(Org `#+alias:` / `#+aliases:` too) through the same reference scanner and
guarded save as links (D-20261105-CM13, deliberate OG difference). The
explicit-reference index includes declaring files even without another link.
The selected member's identifying spelling supplies one substitution for
aliases, links, tags, namespace files/titles and stored query arguments,
including retained referrers and fileless sources (CM-B4, SPEC §5.3).
Selecting Machine Learning through ML therefore sends B and B/x to
Machine Learning and Machine Learning/x everywhere. Making ML its own page
instead keeps ML as the destination spelling.
Renaming an alias-only name rewrites every declarer without choosing a source
owner, moving its contents, or creating a file for the alias (CM12). It has
no OwnPage answer. A redirecting empty alias target selects its unique
declaring owner through the shared CM11 selector and retains the empty file.
Same-key alias respelling is a rename. Ambiguous target owners still refuse.
Single-page selection refuses unsaved input only where the rewrite changes
it, and includes held referrers absent from the index. Admission checks that
selection's held buffers, versions, saved status, spellings and membership.
A failed save (disk error, conflict or external edit) can leave a window
holding text the host never received. Rewriting its file would create a
conflict. At admission the host also refuses writes to entries the caller
names by host key, checking each key and its current spelling against the
participants. An exact match between a key and a participant path also refuses.
One gap remains: in a case-only namespace move whose source and destination fold to one
spelling, the destination is not among the participants checked before the move, so a
window key naming that destination is caught only after the entries have moved.
An unchanged flush permits plan reuse only with identical held input and
unchanged graph revision/config after the attempt's walk (above); otherwise
selection runs again.
Read-only host planning retains its writer and path locks, with the same
`OPERATION_WAIT` bound on acquiring them. A timeout refuses before drafting.

**Rename order (option 2, SPEC-s3 s3.2).** While Tine runs, a host rename
publishes its destination first, then its rewritten referrers, then its
source's deletion. A referrer's save waits until the destination's own save
has published durably (directory sync) at the operation's version, and the
deletion waits for every other page (`page_host/order.rs`). Scenario: a disk
error (a full disk, an I/O error) keeps failing the destination's save; the
old file and every `[[Old]]` link keep resolving, and the rename finishes
once the write succeeds. Just before a save takes the source's file away, by the
trash or under text typed on the old page, it reads the destination's file once:
it must hold the text Tine last published there, else the source's file stays
(another program deleted or replaced the new page) and typed text is in conflict
with it (`SavePhase::Check`, `REG-OLD-PAGE-LAST-COPY`). While the destination is
not written yet, typed text is saved at once. No other save reads more.
An operation with moves writes one **operation draft** for all its pages, the
ordinary `TINEDRF2` envelope whose body is an escape byte `0x00`, tag `0`, the
ordered records and the zero-based `(destination, source)` record index pairs
(unchanged since 0.10.0-beta.2, which reads what this version writes). The
order itself lives in memory only.
- A stop saves nothing gated; the operation's draft carries those pages.
- **A start decides, and the running order does the writing** (ADR 0083,
  `page_host/settle.rs`, `REG-CUT-RENAME-LOSES-TEXT`). No function of a start
  writes, moves or removes a page. After the draft directory is synced, oldest
  operation first and before anything else can touch a page, it asks of every
  new page: does its file hold its text, or is its place as the operation found
  it? A place that cannot be read counts as "as it was"; the guarded save finds
  out.
  - Yes for all: the operation **runs again**, as if it had just been made: the
    same record, versions, order, guarded saves, new tries after a failed write
    and the same `Busy` for another operation on its pages. A new page is saved
    once more also when its file holds its text (its directory entry may not be
    on the disk yet); nothing else that was finished is done again. Text typed
    on a new page or a link page goes with the operation. An old page that was
    typed on stays beside the new one. The start decides nothing about a page
    another program changed: the running order meets it, so Tine asks and the
    old page's file stays until the answer, as without a crash.
  - No for one of them: the operation stops. The old pages and their links
    stand. A new page's text is dropped only while the old page still has its
    own text (`Host::keeps`, below); else it is that page's unsaved text. The
    record goes.

  A crash or power cut anywhere asks the same question at the next start.
  `DraftStatus::left` names the old pages that stay, and the window says so
  once (`graph-rename-left-pages`). One that another program changed is not
  among them while its rename goes on: Tine asks about it instead.
- **One record per page.** An operation that takes a page over (a rename, a
  merge, a deletion) takes it out of the older record (`absorb`), and its own
  record does not go before that. A record stays whole until each of its pages
  is done. A start writes no record anew: a page's version is the record's.
- **A page Tine makes without an old one** (a Git pull, a new page or journal,
  the Guide, a highlights page) is asked the same question for itself, in
  whichever operation: its place is as the operation found it, so it is an
  ordinary save of the running host; else its text waits. What was typed on the
  page since is its newest text and goes with it (`Scan::made`, `start_base`;
  `made_page_kill.rs`, `a_pull_killed_at_each_write_ends_with_all_of_its_pages`).
- **One recovered page.** Its file holds the text: done. Its file is as it was
  when the text was typed: saved. Changed: both are kept and Tine asks. No file,
  and no operation of Tine made the page: the text waits for the user, whether
  the page was never saved or was deleted elsewhere, and after every later start
  too. `UnsavedPage::page` carries that text, so "Unsaved work" names the page
  and offers "Keep as page" and "Throw away" without opening it. That holds as
  long as the text has no file, also while more input for it is on its way
  (`Holding::without_file`).
- **A Discard names the version it throws away.** For another version it is
  refused (`Stale`) and decides nothing; the window shows the question again.
  "Keep as page" and "Throw away" send the key and version of the listed entry
  (`page_discard` with `keep`) and hold only while that page has no file: else
  they are `Stale` too, and the list shows how it is now. The window sends the
  answer as a request of that page, open or not (`HostClient.decide`): its reply
  is awaited and counted, and a refusal is said once. "Keep as page" is
  refused by name when another file has the name or the day
  (`binding_listed_tests.rs`).
- **Giving up a new page** that was not written yet (Use Disk, or a Discard of
  its page) gives up the whole operation: the old pages and the link pages take
  their disk bytes again. Newer input typed into one of them stays. Another new
  page's text goes only while its old page still has its text: its file is there
  and holds the text recorded for the old page itself, and nothing newer waits
  there. The new page's text is not compared, since a rename or merge may change
  it. A start that stops a rename asks the same question of the same function
  (`Host::keeps`; `a_rename_stopped_or_given_up_leaves_only_the_old_pages`). From then on the
  operation owes nothing: whether a rename still runs is read from its running
  order (`Order::runs`), never from a page's text, so its record goes whatever is
  typed on its pages, and that text has a record of its own (`old_page_tests.rs`,
  `a_rename_given_up_stays_given_up_over_every_start`).
- **Text typed on the old page of a running rename or merge** ends that
  removal and is saved like any other text, also while the draft directory
  cannot be written, after the look above. No later start removes that page:
  its file is no longer as the operation found it. The old text stands on the
  new page.
- **Text typed on a page whose deletion is not finished** (by a deletion, a
  pull or another operation that moves no page) was typed on no file
  (`Page::submit`). The deleted text stands nowhere else, so its file is not
  replaced: the removal ends, both texts are kept and Tine asks, also after any
  number of starts. "Keep mine" copies the file into the trash first and is
  refused while that fails; "Use disk" leaves the file. "Keep mine" is checked
  as an edit of the file (header properties neither dropped nor moved into the
  outline) only where the text was not typed on no file. A start reads such a
  record as typed on an unknown text, so after it "Keep mine" is checked against
  the file again and can be refused. Until an answer the typed text stays on the
  page, unsaved, and typing goes on. While it runs, Tine names the unfinished
  deletion in the question; after a restart it no longer knows that (proof
  `crates/tine-ops/tests/attack_proof.rs`, `h_…`; model `ownTypedOnDeleted`,
  mutant `MTypedOnOld`).
- Tag `1` files, the decisions Tine wrote until December 2026, are read and
  never written. Each one, a damaged one included, stops its operation at the
  next start; the text typed over an endpoint is that page's record.
- **Assumed**, and what happens when it is false:

  | Taken for granted | When it is false |
  |---|---|
  | A new page of an operation (a rename, a pull, a page Tine made) that is not there was not written yet | It was deleted on another device between the crash and the start: it comes back once |
  | No other program writes in the instant between Tine's last look and its step (R1) | The old text is in the trash |
  | The disk keeps what it said it had saved | A page may be older after a power cut |
  | Home and Favorites were saved too | They may still name the old page |
  | A finished record can be removed | Tine asks once more about that page; no text is lost, and the answer ends it |
  | Tine lives until the record of a rename just given up is removed | The rename runs again at the next start, and "Use disk" gives it up again |
  | Somebody who types on an old page and then answers "Use disk" about that page's own new page gives the new page's text up | The typed text replaces the old one, and the old one is on no page |
  | A page that cannot be written becomes writable, or the user gives its text up | Another rename of that rename's pages stays `Busy` |
  | No other program puts back exactly the text you typed on, with a wrong date | The newer text is saved over it |
  | The first save of text typed on a new page of a running rename works, or Tine lives until the next try | The rename stops: the old page and its links stay, the typed text waits, Tine asks once; no text is lost |
  | After a crash in the middle of a block move | A block may stand on both pages |

- **Ownership (call 21).** The graph's owner lock is the only serializer of
  its draft namespace. One function answers whether a starting host owns it
  (`crates/tine-owner/src/lease.rs` `draft_ownership`): the desktop window and
  `tine serve` own it exactly when their claim holds the lock; mobile, with
  no command-line owner, always does. A host whose claim yields no lease (the
  lock call failed or is unsupported) starts with drafts unowned: it reads
  the namespace but never creates, writes, syncs or retires anything there,
  Retry cannot bring draft I/O up, and an operation that needs a draft refuses
  `DraftFailed`. Page saves are unchanged (their custody marker included).
- No chaining: an operation over any page of a running order waits until that
  order ends. A deletion answers `Waiting`. A rename waits up to
  `OPERATION_WAIT` (12 s) and is then refused `Busy`, changing nothing.
  Feature writers run as host operations too. Admission holds no caller-side
  reservation: it compares the planned bytes and context under the path locks.
  Admission is bounded by `OPERATION_WAIT`; the caller waits on a reply channel.
  The save-first flush retains its existing wait policy: a running rename
  bounds the wait, while other busy pages wait for their save.
- The caller of a rename whose unwritten new page is given up hears
  `Superseded`.
- A caller's wait ends `Uncertain`, never success, when its window session
  changes or the host fails, or when the operation makes no progress for
  `OPERATION_WAIT` (no answer, then no further page published), or when an
  ask in flight at its deadline has not finished within `ASK_GRACE`; the
  operation still completes once it can. The bound is on a stall, not on
  the operation: a rename that keeps publishing its referrers is waited for
  however many it has (a thousand on hosted Windows outlast it; Beta had
  no bound). Proof `binding_rename_tests.rs`
  `a_long_rename_that_keeps_publishing_is_waited_for`.
  Every caller exit removes its reply slot.
- The pages an operation applies for its caller (a single page's rename or
  a deletion) save without the edit debounce (400 ms, 1 s at most): the
  caller waits for their publication. A failed save's backoff still
  applies. A window Move is an ordinary edit and keeps the debounce. A
  window Submit skips it: the window already waited for the end of the
  typing burst (`client.ts` `SEND_DEBOUNCE_MS`, `SEND_MAX_WAIT_MS`), so the
  typing wait has one owner (PERF-FIXES D1). That wait is unacknowledged: a
  renderer crash or an OS kill of a foreground window loses up to 1 s of input
  the window has not sent, an accepted loss (`docs/storage-model/README.md`).
  Proof
  `progress_tests.rs`
  `a_caller_operations_pages_skip_the_debounce_but_not_a_failed_saves_backoff`,
  `a_window_move_keeps_the_debounce_and_a_submit_does_not`,
  `a_window_moves_pages_publish_400_ms_after_their_last_change`,
  `a_window_submit_saves_at_once_without_the_host_debounce`,
  `rename_cost.rs` `a_small_rename_is_not_floored_by_the_edit_debounce`.
Unit cost: none (memory only). Proof
`crates/tine-pagehost/src/page_host/binding_order_tests.rs`,
`crates/tine-ops/tests/retained_over_running_rename.rs`, the model's
`orderHolds` (`storage-s3.qnt` s3.2, mutants MDF, MRD, MPR).

**Ordinary edit unit cost (I-25, step 3b P2b).** An ordinary `page_submit`
applies in memory with no draft record (a submit is not at risk; only a
conflict, a failed save or a host operation drafts). One guarded save
publishes it: one temporary file of exactly the page's bytes (10/541 B on the
1-/60-block fixtures), renamed over the page, and two syncs (temp file and
directory). No app-data file, no directory walk, no transport bytes. Submits
answered before the save starts coalesce into that one save (five back-to-back
submits on the 60-block page: 1 file, 541 B, 2 syncs). Measured by
`crates/tine-store/tests/host_edit_cost.rs` with every host write, byte and
sync counted at the `HostIo` seam. A save also costs 2 whole-file reads and
3 parses (1 of the old source) per edit.

**Command-line block edit unit cost (I-25, card DuDHQ).** A `block.edit` of an
existing page's block is one request and one reply, and one host operation,
so it drafts: two files (the page's temporary file, and the draft carrying the
new and the old page; 216 B on a 1-block page, 2873 B on a 60-block one) and
five syncs (the page's temp file and directory; the draft's temp file,
directory and retirement). It reads the whole file 5 times, each owed above:
the owner's read (`PageHost::read`), the plan's staging, the host's admission,
the save's base guard and the publication read after the rename (GH #623).
It parses 4 times: the owner's parse of the bytes its
revision guards (A-V4b), the serializer's parse of the old source and its
round-trip parse of the new bytes, and the publication's row (R8). The owner
checks and answers from the serializer's parse, which the plan hands it
(`HostOp::saved`). It does not parse again. It reads a page's name once.
Transport bytes are unchanged. Proof
`src-tauri/src/owner/owner_tests/write_cost_tests.rs`
`a_block_edit_spends_its_lower_bound` (1-block, 60-block and 2 MiB pages).

**Sessions.** Every host launch and every `page_window_reloaded` draws a
process-unique session; the reload answers it with `next_id`, one past the
host's last admitted request. Every mutating page command (`page_open`,
`page_submit`, `page_move`, `page_discard`, `page_close`, `page_delete`)
carries the session and is not admitted under any other (`NotAdmitted`; a
delete answers `Refused`), so a command from an earlier window, owner
binding or host instance never applies. Mail carries the session it was
collected under, and the window drops mail of any other. A driver that ended
(a panic) answers `Failed`, which the window shows: saving has stopped. Proof
`crates/tine-pagehost/src/page_host/binding_stop_tests.rs`
(`a_submit_after_the_driver_ended_is_a_failure`) and
`crates/tine-pagehost/src/page_host/binding_tests.rs`
`e101_every_host_instance_and_reload_draws_a_fresh_session`.

**A version names one text.** A page can get another text while the user types:
a rename changes a link in it, Quick Capture or `tine` writes it, another
program's text is read. What was typed on the text before is joined with the one
the page has, and nobody is asked. (A file another program changed under text
that is still *unsaved* is a live conflict, below.)

1. **Only the host joins.** A window sends its text and the version it was typed
   on (`page_submit`). Threat: a rename or a second writer, and an answer that
   comes late; with two places that join, each can join onto the other's half and
   lose words.
2. **A window names a version only if it had the text of that version**: what it
   sent, or what it shows. Threat: an answer that comes while the user types on.
   A window that took the page's newer version with its own older text would tell
   the host that the user had removed what the other writer added.
3. **What was sent has a version of its own**, and the joined page, if it is
   another text, the next one. The answer names the first and brings the second
   (`MailAnswer::version`, `MailPage::version`). Threat: as 2.
4. **The window shows the joined page only when nothing newer is typed**, no word
   is being composed and no block is held; else it types on its own text and
   version. Threat: a push that takes a key away or breaks a word of an input
   method.
5. **The host keeps two texts of an open page**: the one the window types on, and
   the one on its way to it (`Named`). The next is sent only after the window says
   that it shows that one, or cannot (`page_shown`; a file in another encoding), or
   after a request that names it. Both go when the window closes the page or is
   loaded anew. Threat: a second change between the mail and the next key; without
   the text a version names, both texts would stand whole.
6. **Half a text is no side of a join.** While another program is still writing the
   file (`Timing::settled`, below), and the page's text is what was read of it, what
   the window sends is the page's text, a draft has it, and the changed file is asked
   about like any other. Threat: a program empties the file, or writes it in pieces;
   joined with the first piece, the rest of the page would count as removed.
7. **A page without a text, or with another program's merge marks, is no side of a
   join.** Deleted or renamed away (by a person or a sync service), it is asked
   about; with marks (a version control program's merge) it keeps its review.

A text that names no version (typed, captured or set before the page's first
answer, also where the host holds a text recovered after a crash), or one the host
has no text of, is a page *begun in two places*: what stands in both stands once,
everything else of both stays, the user's first. An open answered with the very
bytes the text was typed on gives it that version (`openGrants`). A block moved
between two pages needs the current version of both; else the move is refused and
both pages stay as they were.

*Condition:* a host has one window. With two, one can be shown a text the other's
half-read file is not joined with, and lines are missing from the page until the
program has finished (`twoWindows` in the model).

The join is `crates/tine-text/src/join.rs`; its only caller in the host is
`HostIo::join`. Where one side changed a stretch of blocks, its change is taken;
where both changed one block, their words are joined if a word nobody touched
stands between; else the block stands in both versions, the user's first. A block
that one side removed stays if the other changed it or wrote below it. An `id::`
stands once. Of these, and of text that ends under another bullet, the mail names
the blocks (`PageMail::look`), and the window tells it with one notice a page
(`src/shell/bothVersions.ts`) that changes no text and takes no focus. The user's
blocks keep the keys they have in the window, so its caret, folds, zoom and sidebar
cards stay with them, and no key is there twice (`page_parse::join_keys`). The rule
and its proofs are in `docs/block-text-model/lean/Join.lean`, the messages in
`docs/storage-model/quint/plain-join.qnt`; `scripts/check-join.sh` compares the code
with the rule. Cost: a submit on the page's current version is not joined and reads,
writes and flushes what it did; a join reads no file. On a 1 MB page where one side
changed little the join itself takes under 100 ms (`a_large_page_is_joined_in_time`);
both texts are read for it and the joined one is made as for a save, which on such a
page takes longer than the join. Proof:
`crates/tine-pagehost/src/page_host/binding_join_tests.rs`,
`crates/tine-text/tests/join_cases.rs`, `src/document/host/client.test.ts`.

**A file another program is still writing.** No save goes over a file until the
program that writes it has finished: until the file has stood still for 2 s, at
most 10 s after its first piece was seen. `Timing::settled` (`progress.rs`) is
the one place that says so, and every save asks it, a deletion and a rename's
saves too. Threat: a script, an editor or a sync service empties the page's file, or
appends to it, and writes it in several pieces. A save renames a new file into
place, so what the program writes afterwards goes into a file nobody sees.

- *What counts as another program's write:* the file's modification time or
  length is not the one Tine left at its own save or found at its last read
  (`HostIo::rewritten`). So a first piece equal to a text Tine knows counts too. The
  look is taken at each read and once more right before a save's rename: one more
  file metadata call per save, no read, write, flush or hash. A page nobody else
  writes never waits. A program that only sets a file's time makes one save wait 2 s.
- *A file that is gone is no text:* its removal starts no wait and ends one that runs;
  a program that writes the file anew starts one with its first piece, also an empty one.
- *While it waits,* the page has a draft from the first moment, also in a stop. If
  the file gets another text meanwhile, the page is a live conflict, below.
- *Only while a draft has its words.* Words that no draft has are in memory only, so
  their save waits for the program at most 1 s, about as long as typed text waits on any
  page (`Timing::held_until`). That is so when no draft can be made: the draft worker is
  occupied with another page's record, the page's draft fails, or the recovery folder
  is unavailable.
- *What waits for a save* outlasts it. The bound comes from the longest wait
  (`LONGEST_MS`): `OPERATION_WAIT` (12 s) is 2 s longer. It bounds a host operation (deletion, rename,
  merge), the window's flush for `tine` (`FLUSH_WAIT`) and an open of an overlapping
  graph. Quick Capture asks for 15 s, closing for 30 s; a switch and a restore have no
  bound of their own.
- *Assumed:* a program does not pause for more than 2 s inside a write, does not
  write for more than 10 s, and is not half way when the page is first opened; and a
  draft can be made within 1 s.
  Otherwise the rest of what it writes is lost.
- *Not seen:* a first piece of the same length as Tine's own save, written within the same
  step of the file system's clock (4 ms on Linux, up to 2 s on a FAT volume): neither the
  text nor the metadata tells it from that save.

Proof `crates/tine-pagehost/src/page_host/binding_writer_tests.rs`.

**Live conflicts (GH #875).** Every successful disk observation uses the host's
exact-byte read table: disk equal to the saved base clears the conflict while
retaining unsaved input; disk equal to the serialized editor buffer advances
the base and clears the conflict. The buffer equals the disk exactly when
Keep mine would leave the file byte for byte as it is (GH #1090,
`HostIo::keeps_file`, the serializer call Keep mine makes, laid out over that
file): other indentation, line endings, a missing last newline or a byte order
mark is the file's own layout. The page then holds the file's bytes at its
unchanged version, so the window's text, block ids and input in flight stand.
In the storage model, whose texts have no layout, that is the same text.
Blank lines between blocks or at the end and spaces at a line's end are not
layout: Keep mine writes other bytes, so the conflict stays and the review shows
them. Once the file held exactly the draft's text the draft was saved; what
another program writes afterwards is an ordinary change on disk. Differing versions retain both the conflict
and the editor buffer. A taken input that remains conflicted schedules one
fresh observation, even without another watcher event; the last observation
alone cannot authorize retirement. Failed reads keep the input and conflict
and use the existing observation retry/error path. Comparison is over the
save serializer's bytes (including Org), never the resolver's block similarity.
Every live conflict offers Keep mine and Use disk version, on the banner and in
the review; only that press drops the draft, as it is at the press: text typed
while the window still waits for the host's answer to an earlier save stays, and
the user is asked to choose again. A row choice the user made is sent only while
its row shows the two texts it was made for (`src/render/conflictChoices.ts`);
when one is lost, the next press of Apply sends nothing and says so.
The window's banner, page review and Conflicts overview follow the host's
state for all panes and journal feed pages. Retirement itself writes no page;
existing draft custody and guarded saves still complete normally. Unit cost:
one extra page read per taken conflicted input, no extra read for ordinary
edits, no new persisted record, 0 added bytes/files/transport bytes per edit
for both 1-block and 60-block pages. Proof: `page_host/driver_tests.rs`
`gh875_a_conflicted_submit_rechecks_exact_current_disk_bytes`,
`page_host/mutation_tests.rs`
`gh875_later_delivery_retires_only_exact_buffer_or_saved_base_matches`,
`page_host/binding_path_tests.rs`
`gh1090_a_conflict_ends_exactly_when_keep_mine_would_leave_the_file`,
`gh1090_typing_across_the_ending_saves_in_the_files_layout`, and
`scripts/e2e-beta-conflict-875.mjs`.

**Window close (Q-TS5, J6).** The window sends no `page_close` for a page
while the host owes it a save: a failed attempt (the notice), a conflict, or
any version the host took from this window that has not published. That last
is the client's one publication-debt predicate (`HostClient.owes`): a taken
version no true `page_wait` answer has discharged. Only true discharges it.
A refusal under a terminal notice (conflict, failed save, failed index
publication) answers `{refused: files}`: the current graph-relative files of
the needed keys whose own state refused, and only those, as the host spells
them now (a key is opaque and is never shown). A refused graph switch names
them (tine#1041). It
keeps the page while the notice stands.
A wait asked with `departure` (the window is leaving this graph for another)
first sets aside each need the host may leave to its draft: a settled
conflicted page at or past the needed version, asked without a block witness,
that no window is subscribed to, with nothing working on its key, no draft
vehicle of it still owed to the launch census, no surfaced draft error naming
it, and a durable draft that is exactly its text, base and version
(`Host::exact_copy`, the answer the host's own stop gives for a page at risk).
A window subscribes with `page_open`, which it sends when it first works on
the page: a block of it enters editing, a command changes it without an
editor (a task checkbox, a block id stamped for a copied reference, a move
that names it as an endpoint), the page is created, or the pages a window
has loaded are re-read after an explicit draft recovery. A page that is only
displayed is not subscribed. The subscription outlives that work while the
host owes the window a save (the window-close rule below), so a conflicted
page holds the switch from the moment a window first works on it until the
conflict is resolved. The
returned revisions say nothing about a key set aside; its draft stays on disk
and the next launch of the graph recovers and reports it. Only a switch to
another graph asks with `departure`: a refresh of the same graph, restore,
print, rename, window close and quit keep the full answer. What the departure
check adds to a wait step, per need: one scan of the request queue for the
key, one pass over the surfaced draft failures, and for an eligible key one
comparison of the draft with the page; no file I/O and no IPC. The needs it
does not set aside go through the publication and refusal checks as before.
Proof:
`page_host/binding_departure_tests.rs`, `scripts/e2e-gh1041-switch-draft.mjs`. Any other refusal answers false (a
failed call, a stale session, a host that ended); it keeps the page and asks
again after a pause. A new session
or the client's retirement ends the debt with the page; retirement settles a
pending wait false and asks no more. Every let-go path consults the predicate:
the close, working-set eviction (`unsettledPages`), the recovery panel and
close prompt (`unsavedDrafts`, state "Saving") and reload blocking
(`hostBlocksReload`). Natively, `page_wait` answers false once the driver has
ended, the host is down or its state is poisoned. A down host dropped its
pages, which would otherwise read as owing nothing. A driver that ends on a panic (a host bug) releases the store writer before
unwinding and the host's drop hands its pages back to the watcher, so the
Store's other writers and `Store::close` go on (s3b O6; proof
`binding_tests.rs` `a_driver_panic_mid_delivery_leaves_the_store_writable_and_closable`).
Retiring such a host is terminal on every stop path (window close, graph
switch, overlap release, app exit, `tine serve`): its stop answers `Ended`,
`PageHost::stop_finish` joins it and hands its pages back to the watcher, its
drafts stay on disk for the next host's recovery, and the Store closes, the
slot leaves the retirement and the owner lease is released. `Store::close`
never panics: it takes over a lock a panicked writer poisoned, and so does
every later close (the slot's and the Store's drops); proofs
`host_retirement.rs` `a_retirement_after_a_writer_panicked_closes_and_releases_the_root`
and `panic_isolation_tests.rs` `close_after_a_writer_panicked_completes_and_drops`. A reopen never adopts it: it ends that retirement itself and
starts a fresh host. A restore's stop over it aborts. Proofs
`host_retirement.rs` `r1_a_window_closed_after_a_driver_panic_retires_its_host_for_good`,
`r1_a_reopen_never_adopts_a_host_whose_driver_ended`,
`r1_a_graph_switch_after_a_driver_panic_retires_the_old_host_for_good` and
`binding_tests.rs` `an_ended_host_retires_for_good_and_hands_its_pages_back`. Proofs
`src/document/host/client.test.ts` "keeps a page open while a version the host
took from it is unpublished (J6)", "lets go when the session ends (J6)", the
B1/R3 cases beside them, `src/document/host/wiring.publicationDebt.test.ts`
(R1), the census `src/document/host/publicationDebt.guard.test.ts`, and
`crates/tine-pagehost/src/page_host/binding_tests.rs`
`wait_published_refuses_once_the_driver_ended_or_the_host_is_down`.

**Trash custody durability (A4, RO3 (a), Martin 2026-10-11).** A deletion
makes the trash *name* durable: the custody marker, then the move, then a sync
of `pages/` and each existing ancestor up to the graph root, then the source
directory. The ancestors are synced only until one deletion has synced them all
durably in this host's run while their modification times were at least 2 s old; after that, while no ancestor's device, inode, modification or
status-change time has changed (any entry added, removed or renamed in it moves
both; a tool can set mtime back but not ctime), a deletion syncs the trash
directory alone (GH3 step 2, Martin 2026-10-11 and 2026-10-21; ModelFs
`chain_witnessed`; proof
`page_host::production_tests::trash_ancestors_are_synced_once_per_incarnation`). On
Windows no custody marker file is written: after a crash a marker only makes
launch redo the deletion's trash sync, and a directory sync does no I/O there (D-20261021-GQ3; proof
`page_host::production_tests::without_marker_files_a_deletion_leaves_no_custody_file`). It does not sync the trashed file's data: Tine's own saves synced
those bytes already. Residual R-UNFLUSHED: bytes another program wrote into
the page without flushing them may be lost at a power cut after Tine deletes
the page, even though the trash name survives. That includes an unflushed
rewrite with the same text as Tine's last save (a sync tool redelivering it,
an editor re-saving an unchanged buffer): the other program's write replaced
Tine's bytes; they had no durability from
their writer either (ModelFs `cuts()`; proof
`page_host::production_tests::trashed_external_payload_is_named_durably_before_the_deletion_witness`).

**Trash collisions (K6).** A deletion's move into the trash never replaces
what is there. Only that no-replace move's own target-exists is a collision.
The host retires the unused custody marker and retries under a fresh name.
Any other `AlreadyExists`, such as a file where the trash directory belongs,
is an ordinary I/O failure. The third consecutive collision on one save job
fails the save, so a persistent collision goes through the failure bound
(backoff, then the save-error notice) and no retry loop runs uncounted.
Scenario: sync delivery or an external tool keeps the name or the directory
taken. Proof `page_host::production_tests`
`a_file_at_the_trash_directory_fails_the_delete_instead_of_colliding` and
`page_host::mutation_tests` `a_persistent_trash_collision_fails_the_save_on_the_third`.
Unit cost: none (one memory counter per job).

**Launch on failing draft I/O (B-Q1).** The host always starts. A drafts
directory that cannot be created, synced or listed leaves draft I/O down:
the launch recovers nothing and touches no vehicle (declared deviation M1
from `storage-s3.qnt:609-619`, whose launch reads every draft), saves
proceed, and moves, renames and deletes that need an operation draft fail
with a draft error. A vehicle whose quarantine fails stays in place and
untouched, named in the status. A census that cannot be synced keeps the
recovered buffers held and at risk and retires nothing (M2). Every page a
vehicle known on disk then names is cleanup debt, kept apart from the
recovered evidence until a re-probe syncs the census: no switch or stop
finishes over it, its key is not evicted, and a stop that needs it cleared
aborts at once naming the page (a restore never waits for draft I/O under
the restore lock; a retiring host's stop re-probes on each pass). Scenario:
power loss before the census sync leaves the copy unsynced, and closing
over it would let the next launch recover a stale copy over a newer or
restored file. M1 (an unlisted census) is unchanged. `load_graph`
replies with `draft_status` (`{unavailable, unreadable, unsaved, left}`; none with
no host). `unsaved` is the persistent indicator at each open (SPEC-s2 §4.11,
STEP3 §9): every page whose text is not on disk, by spelling, with
`recovered` (launch installed it from a draft and it is still at that
version), `conflict` (changed on disk) and `failing` (its save fails). The
host reads each recovered page's file once at launch, before any save of it:
a page whose file holds the recovered text already is not in `unsaved` (it is
saved again all the same, which finishes what the crash interrupted), and one
whose file changed since is in conflict there. The
window names recovered pages in a sticky notice ("Recovered unsaved edits …
Tine is saving them") and any other held page with why, as an error when one
needs the user; long lists give three names and a count. `page` holds the text of
a page that has no file, `left` the old pages a cut-off rename left standing.
**Recovered text is on screen first** (`src/document/host/wiring.ts`, `unshown`):
a window opens each page in `unsaved` as soon as that page loads, in any view; when
the host cannot give its text, the window asks again after 1 s. What is written into the page before
that (a key, a capture, a property's type) names no version, so the host joins it with the
recovered text ("A version names one text"). The window keeps the page open until that text is
in its file (`HostClient.owes`), so no later view reads the old file. Without this the page would go on showing its file. A page not in `unsaved`
costs no call. Wire-only; unit cost: one Open per listed page (nothing persisted).
Proof `src/document/host/wiring.heldText.test.ts`, `scripts/e2e-cut-off-work.mjs`,
`crates/tine-pagehost/src/page_host/binding_tests.rs`
`s9_draft_status_names_recovered_and_unsaved_pages`,
`src/graphDraftStatus.test.tsx`.

**Was the page saved after this record was made?** Two decisions need that
answer: whether a save may leave an older record behind, and whether a start may
save a record's text without asking. The presence of a record does not give it,
since a record may be impossible to replace or remove. The dates of the two
files do, and hold when the recovery folder takes no more writes:
- *At a write.* Each file is dated after the other one's date at that moment. A
  record is dated after the page files it names, and a page's save after every
  record of that page. The file system's own time normally is; where it is not
  (a clock set back, a page dated in the future, a coarse file system), the file
  gets the other's date plus 2 s before its flush. A copy of a record in another
  vehicle keeps the record's date.
- *At a start.* A record whose page still holds the record's base is saved
  without a question only if the page file is not dated after the record. If it
  is, that text was put there later (an undo that was saved, a page made again
  after a deletion), so the record is only offered, as a conflict: its base
  becomes unknown. The date is the later of the file's modification time and its
  creation time where the system keeps one, so a file another program replaced
  counts as later even when it kept an older modification time.
- *A page that has no file* cannot be dated: it was never saved, or it was
  saved and then deleted or renamed elsewhere. So a start never saves its text by
  itself, unless an operation of Tine made the page; the text waits ("Rename
  order", one recovered page). Hence a new page's first text gets a record before
  its save by the same rule as any other text.

So no save and no input waits for a record to be removed, or for one that cannot
be made. While the newest record of a page holds another text than the page, or
the text was typed before a slow save ended (a step over 1 s; input
admitted up to 0.5 s after it counts), or the save waits for another program, a due save first writes the page's record
(model `recordFirst`) and waits until it is durable or given up. It runs at once when
draft I/O is down or failing for that page, during a stop (unless it waits for
another program), and for a page held back by a rename. What is left of a draft write after its outcome is certain
(removing vehicles, retrying their sync, copying a retired operation's other
records) holds up only other draft writes, never a save or input. What needs a
record of its own fails or waits instead: a block moved between pages is refused
while an earlier cleanup has failed three times, and when its own record failed
and cannot be cleared either (the draft worker that holds the move is the only
one that answers it, once); and newer text on a renamed page's old
name waits while its rename's record is being replaced. There is no
lasting slow mode, and an ordinary save (no record, no slow step) keeps its two
fsyncs and gains no file access. While one disk step is itself blocked nothing
can be written.

What a wrong date does: a program that gives the page file a later date without
changing its text causes a question. One that puts the base text back into the
same file with an older modification time is not seen, and a recreated or
unlisted recovery folder has no record to date against; the start then acts as
if nothing was saved since. Proof `page_host/binding_crash_tests.rs`
`only_text_that_waited_behind_a_slow_save_is_recorded_first`,
`text_typed_during_a_slow_first_save_is_offered_again`,
`a_recovery_copy_older_than_the_page_is_not_offered`,
`a_page_saves_while_the_recovery_folder_cannot_be_synced`,
`a_page_saves_while_an_older_recovery_copy_cannot_be_removed`;
`page_host/binding_older_record_tests.rs`; `page_host/progress_tests.rs`
`a_page_without_a_file_is_recorded_before_its_save`,
`a_refused_move_is_answered_once_and_drops_no_later_input`;
`page_host/binding_attack_tests.rs`
`a_page_with_a_record_still_saves_when_records_cannot_be_written`.

`page_drafts_retry` re-probes draft I/O in the running host, keeping the
census and live input, and finishes the cleanup launch skipped. Vehicles
first listed by a Retry are not recovered into the running host: draft I/O
stays down and the status says they are recovered when Tine restarts (a
"Restart Tine" action is P2b UI). Proof
`crates/tine-pagehost/src/page_host/production_tests.rs` (`b_q1_*`).

**Retirement (plan v3 §3).** A released binding (window destroyed, window
switched graph, failed open or failed window creation) whose host runs is
not dropped: in the same registry-locked step it moves to `HostRetirement`,
so no opener sees its root unowned. The retirement ends the gone window's
session once (the model's `windowCrash`, `storage-s3.qnt:588-590`), lets
every admitted request apply with custody, then stops the host over that
watermark and closes the Store. A stop that cannot keep custody (a draft
failure) is aborted, the host keeps its pages, and the stop is retried with
backoff (1 s doubling to 30 s); there is no timeout. Reopening a retiring
root adopts its Store and host under a fresh binding (lease, background
work, mail retargeted to the new window; one driver per graph); the old
binding's late release finds a different lease and does nothing. The
adoption revokes the old binding under its host gate: a writer,
transaction or restore that captured it before and has not entered the
gate gets `stale-graph-binding`, never the no-host path on the adopted
Store, and one already inside finishes first. Lock order: registry, host
gate, retirement map, host state; nothing under the gate takes the registry
(`src-tauri/src/host_slot_guard_tests.rs`). Every exit is the
retirement waiter's (`exit_after_retirement`; scenario: quitting while a
host still holds unsaved input). Closing the last graph window first
unbinds its graph, retiring its host, and the window stays until the exit
(GH #28). The exit waits for every retirement, 30 s at most; past that Tine
never exits over the input (B-QA): it keeps the host and opens a window on
each graph still saving, which adopts its host and names the pages not on
disk and why (`unsaved` above; `b_qa_*`), before the closed window goes. The exit
is then decided under the open lock (`graph_load`): a graph bound or
adopted meanwhile, an open still inside its load, or any other graph
window, loaded or not, cancels it (`state::exit_when_unowned`; the guard
`state::tests::every_exit_goes_through_the_retirement_waiter`). Proof
`src-tauri/src/host_retirement.rs` tests,
`crates/tine-pagehost/src/page_host/binding_stop_tests.rs` (`an_orphan_stop_*`,
`retargeted_mail_reaches_the_adopting_window`).

**Restore gate (S8).** A backup restore holds the binding's host lock
across stop, file restore and relaunch: hosted writers, a retirement, an
adoption and another restore wait for its outcome. The reply carries the
relaunched host's session (`reloaded`) on success and on a partial restore
failure alike. Proof `src-tauri/src/backup/restore.rs`
`a_restore_holds_the_host_gate_until_one_fresh_host_runs`,
`a_retirement_waits_for_the_restore_it_raced`.

## Text that waits for a button (ADR 0084)

A Quick Capture and custom CSS are in no file of the user until their button is
pressed. They wait in Tine's app folder, one file each:
`<app data>/kept-text/<graph key id>/<name>.json`, or `kept-text/device/` for a text of no graph (`src-tauri/src/kept_text.rs`; the window's owner is
`src/keptText.ts`). They are never in the graph, and Tine never puts one on a
page or into a CSS file by itself. A comment reply, a formula and a query edited as
text wait for a button too and are not kept: they are lost with Tine
(`data-typed="waits"`, `src/typedBoxes.guard.test.ts`).

- **Written** through a private temporary file, fsync and rename, at the first
  key, then at most once a second while typing goes on, and at once when the box
  is left: Escape, Back, a click beside it, focus loss, a graph switch, a close. Quick
  Capture hides after that write, unless the user came back to it meanwhile. A
  kill loses at most the last second. A box writes only its own text; typing in blocks writes nothing here.
- **Removed** in two cases: thrown away with a visible button; or saved, for a
  capture once the graph window confirms that its page is. Killed between filing and
  that, the text is offered again at the next start: twice is chosen over lost.
- **Never overwritten unseen.** Every change of a text or of its place (a
  capture's title) is a new state, `rev`. A write and a removal name the states their window has seen, those included whose write was
  answered with an error. `kept_text.rs` alone compares them with the file: when it
  holds another state (another window or process), it stays and the new text gets
  its own file. One file lock, `kept-text.lock`, orders the steps of all processes.
- **Written means written.** Before a close or a graph switch goes on, every text is
  in its file as it stands then, also what was typed while an earlier write was
  under way; one that could not be written is named.
- **One name.** The file's name is the text's only name. A copy under another name
  is a text of its own.
- **One text per box.** A box takes one text when it is opened, the newest that waits
  for it, or begins one at the first key; until it is left, everything done there is
  done to that text. Saved or thrown away, the box shows what is saved, and
  another text for the same place comes with the next opening. What another window
  types on in the same text, or in its title, does not come into the open box either,
  and nothing done there ends it. A CSS text carries the revision of the file it was
  typed on, so an older one is refused as a conflict on a newer file. Something is
  typed there when the text differs from the file as it was read, and nothing else
  compares: brought back to an older version it is kept, made exactly the file it ends.
- **A draft an older Tine left in the settings** leaves them only when the store holds
  it. While the same draft, edited since, waits, it stays there.
- **Of its graph.** The folder is named by the graph's lasting key, so a renamed or
  moved graph keeps its texts and no other graph offers them. A graph copied to
  another disk is offered them with its unsaved pages ("Recover into this graph").
- **A capture is read back as it was**, block for block: `src/captureSeed.ts` writes and
  reads its text exactly, and reading it is no edit. Its attempt to be filed ends with it.
- **From another version of Tine.** A text whose format or kind of box this Tine does
  not know is listed with Copy and Throw away, stands in no box and is never
  written again.
- **Failures.** A full or read-only app folder: the text stays in the window,
  counts as unsaved, is tried again every 5 s, and holds a close and a graph
  switch by name; kept files, pages and the start are not touched. The graph window
  that closes asks the Quick Capture window too, also a hidden one; no answer within
  3 s counts as unsaved. A file that cannot move to a recovered graph's folder stays
  and is offered again; the pages do not wait for it. A file whose
  text cannot be read stays where it is and is named each time a graph is opened.

| Taken for granted | When it is false |
|---|---|
| Tine is not killed within a second of the last key | That second is lost |
| A new folder's name reaches the disk with its first file | After a power cut in that very second the graph's first kept text is lost |
| The app folder can be written when a filed or saved text's file is removed | The text is offered once more after the next start |
| Nobody restores an old copy of the app folder over the present one | Texts filed or saved since then are offered again |

Cost: per key O(waiting texts) in memory; at most one file write a second for the
box typed in; a listing of two folders when a graph is opened, when a box is,
and every 500 ms while "Unsaved work" is open.

## Memory graphs (browser core, export build)

A memory graph (`FileSource::Memory`) is only read; nothing writes it. `WholeGraph::from_files` answers what
`Store::open` answers on a case-sensitive POSIX directory holding exactly the given files: no links, no empty
directories, every file readable. A key is names joined by single `/`; a name is nonempty, at most 255 bytes, not
`.` or `..`, and holds no NUL or platform separator. Any other spelling, a key given twice, and a key that is also
another key's directory are refused (`InvalidInput`), never normalized. The layout check is the disk's
(`Graph::check_layout`): a configured directory whose spelling resolves under a file, or as a file when it ends in
`/` or `/.`, or with a name over 255 bytes, is refused; so is an `assets` file. Both sources read a path by one rule
over its names as Tine splits them, never as the platform normalizes it: each source locates the spelling (how many of
its names exist, and what is at the deepest existing prefix) and `spelled_kind` decides from that alone. A file
spelled as a directory, or a path whose deepest existing prefix is a file, is not a directory, so Windows (which
reports a path under a file as not found and drops a trailing `/` or `.`) refuses what Linux refuses. On Windows a name holding `:` (a drive-relative `C:` or an alternate data
stream) is refused before anything is probed; the spelling check refuses only a leading drive (`C:x`), and the
containment check would pass `x/C:`. The memory source locates in one tree walk. The disk builds the probed path once
(the root's own spelling, then the names after the platform separator) and probes it once: one `lstat`. Only after a
not-found answer does it look for the deepest existing prefix, by the one existing-prefix walk the write-target check
also reads (`tine_files::path_identity::deepest_existing`): the parent, then a binary search between it and the root
(a prefix of an existing path exists), each probe an `lstat` of one borrowed prefix of that path; an answer other than
found or not found is the answer, and a link or other special entry found there is read again following it. For
depth d that is at most ⌈log₂ d⌉ + 2 probes (one more for a link) of at most d components each, O(d log d) components
on every volume. The bound counts what
crosses the wire too, since an SMB open carries the whole share-relative path whatever API sends it, so no walk by
handles would cost less there. The
write-target check searches the names below the graph root the same way and, only when none exists, probes the root
and its ancestors nearest-first, so nothing above a root that exists is asked (a sandbox may deny it). Construction
and each lookup are one walk of the path's names (O(path bytes)); a parse read of a held file is a view of its bytes after the parse-input
checks, never a copy. Proof: `layouts_open_or_refuse_alike`, `from_files_refuses_paths_no_directory_holds`,
`a_deep_first_key_builds_in_linear_time`, `a_memory_parse_read_does_not_copy`, `backslash_names_open_alike`,
`config_problems_answer_alike_from_files`, `windows_answers_read_as_tine_reads_them`,
`memory_and_disk_name_the_same_kinds`, `a_lookup_visits_each_name_once`, `a_missing_suffix_costs_logarithmic_probes`.

An export's `WholeGraph::subgraph` can retain its serialized page sources.
The private graph and the snapshot share those bytes. The captured
`ConfigState::source` supplies the authored settings without another disk
read. Reopening the output sources with the reduced config checks the
reviewed page identities and generated home before a snapshot is published.

## Graph backups (og-backup-zip, ADR 0074)

Tine snapshots a graph at launch and before a rewrite the user asked for
(`pre-restore`, `pre-journal-rename`) into app data, outside every graph
(`src-tauri/src/backup.rs`). A launch is the app opening the graph or a
headless `tine serve` owning it (`launch_backup`, both wait until after
the binding's warm and a quiet turn, at most three minutes, one copy at a time
per process). Serve alone skips the snapshot if the newest backup zip is less
than six hours old (D-20261020-CF4), logging one line on stderr. It uses the
rotation's `scan` listing and newest-last `Record::order`: the UTC timestamp in
the zip's name, not its filesystem mtime. A future or invalid timestamp does
not suppress a snapshot; neither do legacy folders or partial zips. The app's
launch policy is unchanged. Serve starts its worker once its endpoint answers
and reports a failure on stderr (its start log) and in the diagnostic log.
Its stop cancels a copy that is still waiting or reading; one that has finished reading still
publishes, unreported. Serve joins the worker after releasing the lease, so it
never exits mid-publication (proofs
`serve_takes_the_apps_launch_backup_once_it_has_gone_quiet`,
`a_stop_during_the_quiet_wait_ends_serves_backup_before_it_returns`,
`a_headless_launch_backup_is_one_verified_zip_and_a_stop_cancels_it`,
`a_headless_restart_with_a_recent_zip_preserves_the_backup_slots`, and the
`serve_*backup*` age-boundary tests). The backups directory is private to the device:
only Tine writes it and no sync tool delivers into it. A hand edit there is
outside the threat model; verification still detects damage it causes.

**Format (schema 5).** Each snapshot is one zip,
`<app data>/backups/<graph-id>.zips/<name>.zip`. Every entry sits at its
graph-relative path: graph text at its path, asset `.edn` sidecars at
`assets/<rel>` whatever directory the assets area resolves to (an external
assets target included; restore writes them to the current target),
`logseq/config.edn`. The last entry is `tine-backup.json`: schema 5, root,
pages/journals directories, the graph-text policy (ADR 0062), `writer: "og"`, `complete: true`, every file's
`{path, len, sha256}`, and `checksum`, the SHA-256 of the other fields as
compact JSON with keys sorted recursively. Entries are stored or raw Deflate
(pure Rust `flate2`/`miniz_oxide`, no C codec), with no encryption, symlinks or
data descriptors. Version needed to extract is 10 (stored) or 20 (Deflate)
per entry and 45 on the ZIP64 end record; any other value is refused as
unsupported. ZIP64 is count-only: the end-record pair appears only for
65,535 or more entries; under these limits every size and offset stays
below 4 GiB, so an archive that needs ZIP64 for one is not accepted.
Limits, applied by the writer and the reader alike so that anything Tine
writes Tine can restore: 128 MiB per entry, 512 MiB decompressed in total
(payload entries; the manifest is capped separately at 64 MiB), 600 MiB
archive, 200,000 entries, 4,096-byte names. A graph over a limit fails its
snapshot and publishes nothing. Capture counts the per-entry, total and
entry limits while it reads, so it never holds more than the limit plus one
byte of the file that crosses it; that refusal is reported in its read phase
(`backup-failed:graph:FileTooLarge`, `assets:` or `config:`), and an archive
over its own limit as `archive:FileTooLarge`. Proof
`capture_refuses_at_the_aggregate_limits_while_reading`,
`an_unsupported_version_needed_is_refused`.
Entry paths are relative, `/`-separated, with no empty, `.` or `..`
component, NUL or backslash; on Windows also no drive, stream or reserved
device name and no trailing dot or space. Any zip tool opens a snapshot.
Proof `src-tauri/src/backup/tests.rs`
`a_launch_backup_is_one_zip_an_independent_reader_opens` (Python's
`zipfile`), `windows_expand_archive_opens_a_backup` (PowerShell
`Expand-Archive`, Windows only), `macos_ditto_opens_a_backup` (`ditto -x -k`,
macOS only), `src-tauri/src/backup/archive/tests.rs`. Android's file
apps are not covered by any test.

**Legacy.** Schema-2/3 snapshot directories in `<graph-id>/` stay listed,
restorable and counted by the keep-count. Tine no longer writes them and
never migrates them. Their manifest is read bounded (64 MiB).

**Names.** `<UTC YYYY-MM-DD_HH-MM-SS>[-<word>]*[-<k>]`, one grammar for both
namespaces (`backup/naming.rs`); anything else is unknown: never counted,
listed or deleted. Order is (stamp, numeric counter). A new name takes
`max(now, newest stamp)` and one above every counter of that second, of any
suffix, partial or namespace, so a same-second snapshot never collides
(base 02f4d9135 failed it with `AlreadyExists`) and a clock that moved back
never sorts a new snapshot first.

**Lock.** Writing, retention and restore's read hold one OS file lock on
`<graph-id>.zips/lock` (`crates/tine-files/src/file_lock.rs`: `flock` on Linux,
Android, macOS and iOS, `LockFileEx` on Windows), waiting at most 30 s.
Creating `<graph-id>.zips/` itself necessarily precedes taking the lock; it
is idempotent and writes no content.
Scenario: a concurrent honest instance backs up or prunes the same graph.
A launch snapshot that cannot take the lock within the wait is skipped (diag
`backup-busy`); a Settings prune that cannot is left for the next launch; any
other lock error fails the snapshot. Listing takes no lock. Proof
`concurrent_writers_serialize_on_the_namespace_lock` (threads, with and
without the no-replace flag) and
`two_processes_exclude_each_other_and_a_dead_writer_is_recovered` (two OS
processes: a holder paused before its rename makes the other's launch and
safety snapshot busy and its prune delete nothing; killed, its partial is
removed by the next holder).

**Publication.** Under the lock: scan the namespace (every recognized name,
partials included, is reserved), then remove `.partial-*` files, write
`.partial-<name>.zip` (`create_new`), sync it, rename it to `<name>.zip`
without replacing, then sync `<graph-id>.zips/`, `backups/` and the app-data
directory, on every publication. A zip is visible after the rename and
settled after that sync recipe; nothing infers the chain settled from an
earlier zip. A crash leaves either a partial (removed by the next writer,
never listed) or a complete zip. A failure before the rename removes the
partial; after it, the zip stays and the snapshot reports `publish-sync`.
Nothing is deleted on a failure. Proof
`a_publication_is_settled_after_its_rename_and_an_unchanged_launch_writes_nothing`,
`every_publication_settles_the_whole_chain`,
`an_abandoned_partial_still_reserves_its_name`,
`a_crash_leaves_a_partial_or_a_complete_zip`,
`publication_failures_name_their_phase_and_delete_nothing`,
`every_publication_boundary_keeps_the_fallback_until_a_keeper_settles`
(a failure, crash or weak witness at each step keeps the prior snapshot
until a keeper is settled through app data). The in-process markers are
recorded after each call returns and cannot prove the call was made; the
real system calls are a standing gate: `scripts/check-backup-syscalls.mjs`
runs `syscall_gate_scenarios` under `strace` and checks that each partial
is `fsync`ed before its rename, that the `<graph-id>.zips/`, `backups/`,
app-data `fsync` chain follows every rename, that a keeper is settled before
any snapshot is unlinked, and that an unchanged launch settles its baseline.
Hosted Linux CI runs it (`ci.yml`, job `test`; without `strace` it fails
under `CI=true`); removing any one of the four syncs fails it (og-backup-zip
receipt, 2026-10-11).

| Target | Zip file | No-replace rename | Directory sync |
|---|---|---|---|
| Linux | `fsync` | `renameat2(RENAME_NOREPLACE)`; where the flag is refused, an absence check then rename | `fsync` on the directory |
| Android | `fsync` | as Linux | as Linux |
| macOS | `F_FULLFSYNC` (std `sync_all`) | `renameatx_np(RENAME_EXCL)`; fallback as Linux | `F_FULLFSYNC` on the directory |
| iOS | as macOS | as macOS | as macOS |
| Windows | `FlushFileBuffers` (std `sync_all`) | `MoveFileExW(MOVEFILE_WRITE_THROUGH)`, no `REPLACE_EXISTING` | none |

The rename is the shared `no_replace` primitive (GH #538): storage that
refuses the flag (NFS, Android shared-storage FUSE) gets an absence check
and a plain rename, which the namespace lock keeps race-free among Tine
writers. On Windows there is no directory flush: the flushed file and the
write-through move on NTFS's metadata journal are the accepted substitute
(the same recipe as page saves). A directory sync the filesystem does not
offer (the shared tolerated set, `tine-files::directory_durability::sync_directory_witness`
`Unsupported`) makes the snapshot weakly durable: it is published and
restorable, logged `backup-weak-durability`, and prunes nothing, so on such a
filesystem changed states accumulate without a keep-count bound (a capacity
policy is a follow-up). Pre-operation snapshots (`pre-restore`,
`pre-journal-rename`) are settled where the platform provides a
directory-sync witness: a weak one still lets its operation proceed, logged
`backup-safety-weak`. A real sync error fails the snapshot, and a safety
snapshot's failure refuses its operation. On macOS, a directory under the
user's home must report `Durable`
(`macos_home_directory_sync_is_a_strong_witness`, run on hosted macOS by
`ci.yml` scope `macos`), or backups there would never prune.

**Unchanged launch.** A launch snapshot whose capture (every file's path,
length and SHA-256, the scope and directories) equals the manifest of the
newest snapshot of any suffix writes nothing, but only when that newest
snapshot is a zip that fully verifies. It then settles that baseline again
(its file sync and the directory chain; no content changes) and runs the
same retention pass as a publication, so a keep-count that a busy or failed
prune left is applied by the next unchanged launch. A damaged, unreadable or
legacy baseline gets a fresh zip. Suffixed snapshots are always written.
Proof `the_skip_compares_with_the_newest_snapshot_of_any_suffix`,
`a_damaged_baseline_is_never_the_reason_to_skip`,
`another_roots_identical_zip_is_never_the_baseline`,
`an_unchanged_launch_applies_a_keep_count_a_busy_prune_left`,
`a_failed_prune_delete_is_retried_by_the_next_unchanged_launch`,
`an_unreadable_settings_file_never_prunes_a_backup`.

**Retention.** Every locked path (a launch, an unchanged launch, a suffixed
snapshot, a Settings prune) runs one retention pass (`maintain_locked`) with
the keep count the device settings state when that path reads them (a launch
reads them once, before its capture). While the settings file exists but
cannot be read or decoded, the count is unknown and the pass does not run:
nothing is retired, healthy or damaged, and nothing is verified. The
keep-count N keeps the last N successive distinct states among the counted
snapshots: legacy directories and zips written by og, neither `pre-restore`
nor another writer's (a schema-3 directory another writer made, or one of an
unknown schema, is neither counted nor pruned). Walking newest first, a
counted snapshot holds a slot only once it fully verifies (verification stops
once N are retained); a damaged one holds none and is deleted only once older
than the oldest retained healthy counted zip. A retained legacy directory is
not that boundary, and with no retained zip nothing damaged is deleted. The keeper is the newest zip that fully verifies; before
anything is deleted it is settled strongly (its own publication's chain, or
its file sync plus the chain). No keeper, or a weak or failed settle: no
deletion. `pre-restore` snapshots (damaged or not), unknown entries and
another writer's zips are never deleted, and old snapshots on a weak
filesystem are never retired. A failed delete is logged and retried by the
next locked pass. Proof `deletion_needs_a_verified_strongly_synced_keeper`,
`without_a_verified_zip_nothing_is_deleted`,
`a_payload_damaged_zip_holds_no_retention_slot`,
`a_damaged_pre_restore_zip_is_never_pruned`,
`keep_n_prunes_both_namespaces_with_the_exemptions`.

**Listing.** Both namespaces, newest first, as `zip:<name>` or `dir:<name>`
with a status: `ok`, `damaged` (its manifest is missing or fails its checksum)
or `unsupported` (a valid manifest of a schema this build does not know).
Listing reads the central directory and the manifest entry, never payloads,
so a listed snapshot can still fail restore's verification. Proof
`listing_shows_both_namespaces_with_ids_and_status`,
`listing_never_reads_snapshot_payloads`.

**Restore.** The store's complete observation after restoring supersedes earlier
watcher read uncertainty and stamp-specific refusals for paths it can read or
confirms absent. Retiring that uncertainty publishes a fresh parse even when
the restored files have exactly the baseline's bytes. This publication rebuilds
names, claimants and icons from the restored rows as well as page content;
it cannot carry the earlier last-good name or icon. Paths still unreadable
keep their guards, and the rebuilt graph still reports invalid restored
content. Obsolete read state cannot indefinitely refuse an orphan-asset
inventory after a successful restore.
Under the lock, read the zip whole into memory (bounded); after
the lock is released, verify every entry of those bytes against the manifest
(a concurrent prune can no longer change what is restored). Then refuse a
zip of another graph. Whether two names collide at their destination
is answered once, by `PageHost::restore`'s destination preflight
(`tine_files::destination_alias::check_destinations`, REVIEW-backup-zip-2 E2),
for zip and legacy snapshots alike, before any recovery area is reserved or
file retired. It resolves every input's actual destination (graph text
directories and the current assets target, which may be an external folder
with different case rules) to its nearest existing directory by file
identity, probes that directory's folding without writing (it case-flips
the ASCII letters of an existing entry and checks whether that resolves to
the same file; no usable entry or an error counts as folding, the side that
refuses), and validates the destination tree below it under that directory's
`NamePolicy`: full Unicode case-folding plus NFC on any folding volume,
case-sensitive NFC on case-sensitive macOS/iOS volumes, and exact OS names
elsewhere, refusing leaf aliases, differing-spelling equivalent directory
prefixes, and file-vs-directory collisions in either order. A collision
refuses with the graph unchanged. The app's pre-restore safety snapshot is
taken before `PageHost::restore` runs, so such a refused restore still leaves
that snapshot in app data. Residual (approved with D8): read-only ASCII case
probing cannot observe opaque kernel NLS codepages or volume-specific upcase
tables; a pair only the volume equates passes preflight, and the second copy
then retires the first restored file into recovery. Asset sidecars restore from `assets/` to the graph's
current assets target. The verified bytes go to `PageHost::restore` as
`RestoreFile { area, rel, bytes }`; nothing is reread from the backup after
verification. A legacy directory is read and hash-checked under the same
lock, its files bounded as they are read. The pre-restore safety snapshot
runs next. D5: any failure of it refuses the restore, and so does an empty
one when the live graph holds text, sidecars or `config.edn`; a weak one
proceeds (`backup-safety-weak`). Proof `src-tauri/src/backup/restore.rs`
`damaged_zips_are_refused_before_anything_is_written`,
`a_config_only_graph_needs_a_nonempty_safety_snapshot`,
`any_safety_snapshot_failure_refuses_the_restore`,
`external_assets_back_up_as_assets_and_restore_to_the_current_target`,
`src-tauri/src/backup/tests.rs` `restore_probes_the_destination_volume_folding`.

**Unit cost:** 0 bytes, 0 files and 0 transport bytes per edit on a 1-block
or a 60-block page: snapshots are taken at launch and before a rewrite the
user asked for, never per edit. Per launch on a copy of the anonymized graph
(1,075 text files, 1,300,622 bytes; measured 2026-10-11 with
`launch_backup_cost_on_corpus`, release build, ext4 NVMe):

| Launch | Before (schema 3 directory) | After (schema 5 zip) |
|---|---|---|
| First | 1,076 files, 1,455,488 B, 1,083 syncs, ~650 ms | 1 zip (+ the 0-byte lock), 918,576 B, 4 syncs, ~85 ms |
| Unchanged | 1,076 files, 1,455,488 B, 1,083 syncs, ~650 ms | 0 files, 0 B, 4 syncs (the baseline settled again), ~60 ms (of which ~8 ms full verification, ~3 ms the four syncs) |
| 3 pages edited | 1,076 files, 1,455,566 B, 1,083 syncs, ~650 ms | 1 zip, 918,623 B, 4 syncs, ~90 ms |
| Repair (newest zip damaged) | n/a | 1 zip, 918,623 B, 4 syncs, ~88 ms |
| Prune (keep 1, 3 deleted) | n/a | 1 zip, 918,646 B, 4 syncs, ~100 ms |

Counts are files created and deleted under `backups/`, their bytes, and
file and directory sync calls; not full I/O accounting. The unchanged launch
cost ~54 ms before it settled its baseline (D2); 11 runs now give 55.7 to
66.7 ms, median ~60 ms, and `strace -T` puts its four syncs at 2.9 to 3.2 ms.

Peak memory of the backup itself (the process's peak RSS above its RSS
before the backup, after the store's own graph load finished; same harness,
re-measured 2026-10-17 after the og-merge review): +2 to +6 MiB on the
anonymized copy. On a synthetic graph of 800 pages holding 400 MiB of text
(a 243 MiB zip): +0.39 GiB for an unchanged launch and +1.0 GiB for a first,
changed, repair or prune run. The capture holds the payload (~400 MiB). An
unchanged launch adds only the baseline's check, which reads the zip from
the file one entry at a time and keeps no payload; a run that writes adds
the archive assembly (the compressed entries and the assembled zip,
~490 MiB). A retention pass checks each zip the same way, holding about one
entry. Restore alone keeps the verified payloads, since it passes them to
`PageHost::restore`. The store's own loaded state for that graph was 1.9 GiB.
At the 512 MiB payload limit the backup's own peak is estimated (not
measured) at ~1.3 GiB for a run that writes.

## I-8 refusal scenarios

CONFLICT-INVALIDINPUT: a sync copy confirmed absent before planning a
resolution is settled without writing the page; Discard copy also treats
confirmed absence as settled. The UI removes the stale entry and explains
that the copy is gone. Missing winners are not missing copies. Changed copy
or winner revisions require a fresh comparison and fresh choices. Renamed
copies are re-derived from inventory, never followed by guessing their path.
Whole-side choices include that side's page properties; mixed choices can
still request property union, whose scalar clashes retain both files and
explain which property needs a choice. Conflict-command refusals retain their
explanation rather than reducing it to an I/O kind. Existing post-apply copy
cleanup guards remain: a late change keeps the copy and the saved merge.
No new persistent records or transport; bytes/files/syncs per successful fold
are unchanged, and settling an already absent copy writes nothing.

`git_disable_line_endings` (D-20261028-CRLF, ADR 0078 §4; all five targets since slice 3) repairs a sync
refusal only after a raw blob hash of every tracked regular working file equals
its index oid; missing/unreadable/nonregular paths and gitlinks refuse, with a
count and sample. Attribute conversion also refuses. The owner holds `RUN_LOCK`
and `index.lock` across the repeated check and libgit2's repository-local
`core.autocrlf=false` config write. Both config and config.lock pass the existing
bound metadata containment guard. No graph, index, ref, global or system config
changes. A crash leaves conversion on or off; sync continues refusing conversion
while it is on. This is an existing Git config key, not a new Tine persisted
format or page-writer path. A converted checkout links to the Guide's
commit-first, clean-status, local-config and re-checkout steps instead.

`git_remove_stale_lock` (D-20261029-GSL, ADR 0078 §1 slice 3; all five targets)
removes one file, the worktree gitdir's `index.lock`, and only on the person's click. In-scope threats: a crash
or the OS ending Tine mid-commit (the lock it leaves is Tine's own empty one), and concurrent honest git clients
(Termux git, Working Copy, a desktop git app, a lock a sync tool delivers with the other device's
modification time). It is offered only when the same repository guard, clean-state and attached-HEAD checks as
the click pass, Tine runs no git operation in this process (`RUN_LOCK` free), the lock is a regular
empty file and unchanged for 10 minutes (a future time counts as fresh). The click refuses, removing nothing:
`TineBusy` when `RUN_LOCK` stays held for 5 s (Tine's own operation may own the lock); `Changed` when the lock's
size, modification or creation time differs from the offer or it no longer qualifies (a git program took the
repository up again); `Failed` when the graph root or gitdir fails the bound metadata containment guard or the
rename fails. The lock is renamed aside to `tine-stale-index-<uuid>.lock` in the same gitdir (guard-checked) and
deleted only if the renamed file still carries the offered identity; otherwise it is hard-linked back to
`index.lock` (a link never replaces a lock created meanwhile), and if that fails the refusal names the aside file.
No graph file, index, ref or other lock (`refs/heads/<branch>.lock`, `HEAD.lock`, `packed-refs.lock`,
`shallow.lock`) is touched. A crash between the rename and the delete leaves an empty aside file only. No new
persisted format: the worker's offer is in-memory state.

| Stale-lock refusal or limit | In-scope threat and response |
|---|---|
| Lost Tine lock ownership | `IndexLock` records the created handle's identity (Unix device + inode; Windows volume serial + file ID), and compares it with the regular file at `index.lock` before writing its copy, immediately before installing it, and before unlinking on drop or acquisition-error cleanup. A missing, redirected, replaced or unidentifiable lock refuses installation through the existing git error paths ("the index lock was removed while Tine held it") and leaves the current lock alone; drop logs the refusal. A resumed Tine therefore cannot install its older index or delete another client's lock after observing lost ownership. |
| Frozen or suspended live holder | A process the OS froze or suspended while it held an empty lock (Android freezer, iOS suspension, e.g. Tine beside Tine Beta, or a git app paused mid-checkout) is indistinguishable by age. The ownership check limits the Tine-to-Tine cascade; third-party clients without that check remain a known gap in D-20261029-GSL's "never for a lock another git program holds" requirement. |
| Filesystem identity limits | No timestamp fallback. On Windows the 128-bit FileIdInfo ID is used, falling back to the volume serial and 64-bit file index where FileIdInfo is unsupported (FAT32/exFAT, Samba shares). If neither yields a nonzero ID, the commit is refused and the lock Tine just created is removed, so the index is not left locked. Android FUSE uses the same Unix identity checks, not a platform exemption; unstable IDs (including on NFS) may cause safe refusals. A filesystem returning the same nonzero ID for different files cannot provide this ownership guarantee. Honest native check-to-mutation races remain; this is not an atomic conditional rename/unlink. |
| Clock and link support | NFS/SMB server mtime versus a client clock over 10 minutes ahead, or a clock-skewed peer delivering a live `.git` lock, can make a live empty lock look stale. A filesystem or platform without hard links (some FUSE providers; Android, which denies hard links even in app-private storage) cannot restore a replacement in the check-to-move race; the refusal names the preserved aside file for recovery. |

Each row below is keyed by the source file, owning function and refusal family.
The count is the number of production constructions or save-adapter outcomes;
the source guard fails when an unreviewed site appears. These scenarios involve
ordinary sync, external editors, user actions, malformed files, or graph lifecycle.

| Key | Count | In-scope scenario and required response |
|---|---:|---|
| `transaction.rs::check::ModelCheck` | 1 | R-RENAME-CHECK, the conceptual model's check of a rename or merge (`transaction/model_check.rs`), on each prepared rewrite or move step's final bytes, before any write. P2: the file would not read as the model expects from its old reading under the rename, or would not sit at the path the model gives it; this is a writer bug, and the in-scope scenario is malformed or unusual input (a page an external editor, an importer or sync wrote in a shape the writer mishandles) reaching a writer path that would otherwise save a page Tine cannot read back as intended. P3: Tine's own unchanged save of the new bytes would publish other bytes; scenario: a page an external editor or another tool wrote in a layout Tine's save normalises (a first block that Tine reads as the page's properties), so the rename's bytes would change again at Tine's next save. Both refuse the whole operation, naming the file as it is on disk, with no repair, no retry and no skipped file; for P3 the user saves that file once in Tine and repeats the rename. Bytes the rename did not change (a verbatim move) pass even if Tine's save refuses them (conflict markers); bytes no parser reads (an oversized page moved as opaque bytes, non-UTF-8 moved unchanged) are not checked. Proof `crates/tine-ops/tests/cm_model_check.rs`. |
| `transaction.rs::refuse_marker_rewrite::ReadOnly` | 1 | R-VCS-MARKERS for reference rewrites and moves that rewrite references (og 21a, master a8fd4230d): an external VCS merge or a sync service left a referrer mid-conflict; rewriting `[[Old]]` inside it would edit sides of a merge the user has not adjudicated. The rename skips such referrers (byte-identical, a moved one moves verbatim) and reports them; this refuses any other caller's rewrite. A rewrite that changes nothing passes. |
| `transaction.rs::path::InvalidTarget` | 2 | A sync update changes a path into a symlink or invalid area while an operation resolves it; refuse access outside the approved graph root. Only a target proved outside is refused. One that cannot be inspected now (Windows refuses to open a page for a moment while a save replaces it) is re-probed for under 50 ms (in `canonical_existing_ancestor`, so the submit's OS-path check and the write-target check both do), an ordinary entry resolving through its folder; a link that does not resolve is refused at once. A target still uninspectable fails as that I/O error: the submit answers `failed` and the window keeps the text unsaved, rather than refusing it as outside (REG-WIN-WRITE-TARGET-TRANSIENT, proof `crates/tine-store/src/model/write_target.rs` `write_target_probe_tests`). |
| `transaction.rs::disk_twin::Twin` | 1 | Sync delivers an alternate-extension twin, potentially after the last index publication. Refuse the ambiguous create and exempt a move's own source. |
| `transaction.rs::check_page_claim::Twin` | 1 | A second file claims the same page name or journal day. Transaction planning, admission and the creating host save share the check, including files held before their owner's first publication at launch. Move and final host-save checks consult published claimants (live discovery before the first publication). Ordinary transaction creation checks live claimants. Refuse a twin and exempt a move's own source. A page a save creates claims the name its text gives (`title::`, else the file name), so a taken title is refused; a file delivered or restored as bytes (a git pull, a rescue) and a move's destination claim the file name, so an arrival always lands. At the host save boundary, the save notice names the claimant and the host retains the proposed bytes in draft custody (audit L8-02). |
| `transaction.rs::preflight::InvalidTarget` | 10 | A legitimate caller supplies a malformed path or unsupported operation (including moving config), or an external rename changes target shape; refuse before any step changes disk. Config moves require live config publication. |
| `transaction.rs::page_save_target::InvalidTarget` | 2 | A page save names a non-page path, or a caller attempts to save a virtual Guide DTO; refuse before any step changes disk. Guide content needs an explicit graph copy. |
| `transaction.rs::check_admission::InvalidTarget` | 1 | A page host open (STEP3 §2) names a non-page path, as a malformed link or an external rename leaves it; refuse before the page is registered or anything changes disk. |
| `transaction.rs::serialize_page_at::ReadOnly` | 2 | Malformed imported or externally delivered page bytes panic the parser or a block/page-property projection of the save base: refuse before planning or host-submit admission, retaining the file and proposed edit even when the base revision matches. Repairing the source permits retry; the cache state is irrelevant. An Org page no longer round-trips after an external edit; keep its bytes and the unsaved editor proposal. Round-trip is judged with every line terminator read as `\n` (`org::org_round_trips`; the writer restores each line's own terminator), so a CRLF or lone-CR page is refused exactly when its LF twin is. R-VCS-MARKERS: a VCS merge by an external writer left unresolved markers; a rewrite would re-indent them and silently lose a side. Only `SaveBase::ResolvingMarkers` (the Concord resolver) passes, and it first stages the old bytes in `logseq/.recycle/`. |
| `transaction.rs::unreadable_owner::UnreadableOwner` | 1 | R-CREATE-UNREADABLE-OWNER (master 69e0a885ddf9 + 69525c055f0b, GH #543): sync delivery, an interrupted external write or malformed imported Markdown/Org leaves a page file Tine cannot read (not UTF-8 where its name lives, an oversized preamble, a permission error) or a directory it cannot list, so the file's page name is unknown; creating a page of a name it could carry would give that name two files once the bad file is repaired. Refuse a name-only creation (`CreateNew` save, `create`, `create_unique` of an ordinary page) only for a name that entry could be (`Graph::unreadable_page_could_own`: its file-name name; its preamble name when that still decodes; otherwise a name its bytes, folded as page names are, contain; any name for an unlistable directory or a file unreadable now; nothing for a FIFO, socket, device, journal or vanished entry), and name the entry. Every other creation, save, move and the watcher proceed. |
| `transaction.rs::preflight::RepeatedFile` | 1 | A unique filename collides with a fixed step of the same operation; refuse the ambiguous plan. Earlier unique allocations are reserved and later unique steps choose the next free candidate. |
| `transaction.rs::apply::InvalidTarget` | 1 | A generated unique candidate is no longer a valid target after a concurrent change; refuse that candidate. |
| `transaction.rs::apply::RepeatedFile` | 1 | A unique candidate collides with another step after planning; refuse rather than overwrite. |
| `transaction.rs::prepare_steps::InvalidTarget` | 1 | A non-page transaction receives a page source or destination through a dynamic file ID, including a configured page directory or a unique candidate. Refuse the whole transaction before any mutation; page changes require a host plan. |
| `transaction.rs::prepare_steps::FileTextRealization` | 1 | The same complete-text/title refusal raised by a rewrite or move is annotated with that step's on-disk input file before its index is discarded. No new refusal condition: imported or externally edited text cannot be certified, or changing a title's references would change its page identity. The typed window and CLI boundary retains the exact reason and file, offers an edit instruction for title identity, and attributes other certificate failures to Tine. |
| `transaction.rs::prepare_steps::TextRealization` | 2 | The census counts the match on an existing text refusal and its fallback for a step without file context. This adds no refusal condition; file-bearing rewrite/move failures take FileTextRealization instead. |
| `transaction.rs::own_section::InvalidTarget` | 1 | A defect in Tine runs a plan made for one open graph in another open graph's write section (two graph windows). The plan's checks would then read one graph while the section guards the other; refuse the whole plan before any step changes disk. |
| `transaction.rs::preflight_names::Closed` | 1 | A graph is closed while a queued save or plan waits; refuse its old binding. |
| `transaction.rs::preflight_names::RepeatedFile` | 1 | A multi-step action names one file twice; refuse before any write or operation. |
| `transaction.rs::plan::InvalidTarget` | 5 | A plugin or frontend defect passes a non-page effect, a read-only expectation or an unsupported shape to a page host planner, or imported oversized page bytes cannot be staged within the existing parse cap; refuse before publication and keep every source. A byte-preserving non-page-to-page move stages only the page destination; its source cleanup belongs in a separate guarded transaction (§3.1c C2, P3 re-review rescue correction). |
| `transaction.rs::rewrite_proposal::Undecodable` | 1 | Sync makes a referrer invalid UTF-8 before rename rewrite; keep that file and refuse the rename. |
| `transaction.rs::rewrite_move::Undecodable` | 1 | Sync leaves a title-owned move source invalid UTF-8; refuse the rename before moving the file or publishing a new title. |
| `transaction.rs::reuse::TextRealization` | 3 | Malformed imported or externally edited text cannot match the merge's prepared baseline, input partition or complete output certificate; refuse before any page write or source deletion. |
| `transaction.rs::rewrite_proposal::TextRealization` | 1 | A span rewrite of imported or externally edited text cannot certify complete input/output bytes and multiplicity; refuse the whole rename without writing a partial substitution. |
| `transaction.rs::rewrite_move::TextRealization` | 1 | The own title is one edit from `RenameProposal::rebind_title`. An edit outside its kept tail is an encoding/partition refusal. An actual rebound title that names a different page from its namespace image refuses as internal TitleIdentity; preflight checks stationary titled pages too. The typed boundary names the file and explains editing the title before retrying. Imported text or an external edit must never publish a new identity through an inner reference. The complete transaction stays unchanged. |
| `transaction.rs::title_identity::Undecodable` | 2 | Imported or externally edited old or proposed title bytes are not UTF-8; preserve the complete transaction without guessing a title. |
| `transaction.rs::title_identity::TextRealization` | 1 | The actual native title after a rename or merge names a different identity from its namespace image, including a stationary page whose inner reference changes. Refuse as internal TitleIdentity before publication; the message names the file and asks the user to edit the title and retry. |
| `transaction.rs::refuse_read_only_org::ReadOnly` | 1 | An Org referrer is not round-trip editable (malformed imported Org); keep its bytes instead of rewriting it, whether preflight computes the rewrite or reuses one prepared by the rename planner (GH #623). |
| `transaction.rs::prepare_steps::ReadOnly` | 1 | Malformed input (og-gh644 F3): an external editor, sync delivery or an import left a page whose bytes panic the parser while a transaction's preflight reads it (a moved page's own-title read, a referrer's rewrite). Refuse that transaction before any write, keep the file's bytes, and keep the writer lock usable for every other operation, instead of letting the panic unwind through the writer guard and poison it. |
| `transaction.rs::rewrite_move::ReadOnly` | 1 | An imported Org page named by `#+TITLE:` or a `:title:` drawer is not round-trip editable; refuse the rename rather than rebind its title in bytes Tine cannot reproduce. |
| `transaction.rs::content_refusal::Undecodable` | 1 | An existing or imported page has invalid UTF-8; refuse the write without reporting a transient I/O failure. |
| `transaction.rs::content_refusal::InvalidTarget` | 1 | Existing or serialized page content exceeds the byte or nesting parse bound; refuse while retaining unsaved edits. The same check guards every page output a plan publishes, saves, replacements, reference rewrites (a merge survivor, a referrer) and renaming moves alike: large pages from Logseq, an import or an external editor (malformed or unusual input) whose merge or longer name would grow past the bound are refused before any write, both files unchanged, never published as a page the store refuses to open (REG-CM-MERGE-UNOPENABLE-SURVIVOR, proof `merge_text_trace.rs::a_merge_never_publishes_a_survivor_the_store_cannot_open`, `a_rename_never_publishes_a_page_the_store_cannot_open`). |
| `transaction.rs::page_content_bytes<'a>::InvalidTarget` | 1 | A raw page stream exceeds its cap; refuse before creating an unreadable page. Shared validation supplies staged bytes to planning too. |
| `transaction.rs::validate_config_bytes::InvalidTarget` | 1 | A config edit or create names a directory outside the graph; refuse before changing disk. |
| `transaction.rs::config_write_failure::ConfigUnreadable` | 1 | config.edn could not be read at graph open or live reload (not valid UTF-8, too large, inaccessible, or an iCloud placeholder), so the page file-name format is unknown and a page file would be written under another name; the transaction guard refuses before anything changes. The window receives the same problem at open and live, shows the catalog explanation on page banners and in Settings, and clears the graph restriction and notice when repair is observed (cards HVgII, Hl2_0). |

The following rows cover refusals outside the constructor family counted
above. Their individual call sites are inventoried in `og/batches/E-survey-errors.md`
§I-8; the key here is the production owner and operation family. Error-return
sites that report a disk failure rather than refusing an operation are covered
by I-9's typed failure paths.

| Owner / operation family | In-scope scenario and required response |
|---|---|
| `tine-owner` Windows namespace and pipe (`owner-unsafe`, L9-01/L9-02) | On a shared machine another account pre-created or loosened the directory, or occupied the pipe name, and could replace the lock or answer graph requests. Refuse CLI ownership with `owner-unsafe`; the app may open with a diagnostic and no endpoint. A lingering predecessor pipe name is retried for 3 s while holding the owner lock before refusal; a busy pipe waits within the caller's I/O deadline and never means no owner. Proof: `crates/tine-owner/src/windows_security.rs` directory and connected-pipe checks, `crates/tine-owner/src/windows.rs` busy-client, predecessor-release and persistent-squatter tests (Windows CI). |
| `tine-store::model` path and graph acquisition | A configured graph or asset directory is retargeted, malformed, or resolves outside the approved root after sync or external editing; refuse reads and writes through that path. |
| `tine-files::root_binding::RootBinding::check` (R-ROOT-MOVED, L9-02) | The user, file manager, sync/cloud client or unmounted volume moves, removes or replaces the directory bound at open. Linux/macOS/iOS use stat identity (Linux adds birth time when both sides supply it; SMB/FUSE filesystems compare device and birth time only, since their inode numbers change after eviction); Windows uses file id, or where FileIdInfo is unsupported the volume serial plus directory presence, else vanish-only (GH #973). Android deliberately uses vanish-only until FUSE identity is device-verified, so same-path directory replacement is not caught there. Fail detected detachment as `GraphRootMoved`, keep input in host/device-draft custody, show the sticky moved/kept/reopen notice. Shared write-target guards and restore's capability path check the binding. Proof: `production_guard_tests.rs` root cases, `root_binding.rs::l9_platform_policy_pins_android_vanish_only_and_stat_identity`, `root_binding.rs::l9_stat_identity_ignores_unstable_inode_numbers_and_one_sided_birth`, `root_binding.rs::gh973_windows_identity_falls_back_where_file_ids_are_unsupported`, `root_binding.rs::gh973_binding_without_file_ids_saves_and_still_sees_a_moved_folder` (Windows), `tests/transaction.rs::l9_all_transaction_entry_paths_refuse_a_detached_graph`, `restore.rs::l9_restore_refuses_a_replaced_root_before_reserving_recovery`, ModelFs root schedules and native replay. Device acceptance limits remain above. |
| `tine_owner::register` container rule (L9-01) | iOS gives the app another container, so a recorded folder no longer exists under its old path. Two paths are one folder of the app's documents only when both are absolute, have the same prefix and the same path below `Documents`, different valid container UUIDs, and no traversal. The window names no old folder. Proof: `the_graph_of_an_earlier_container_keeps_its_name`. |
| `root_identity::recover_orphan_drafts`, desktop owner claim (L9-01) | Concurrent honest instances or in-process retiring hosts still hold the source or target draft namespace. Desktop recovery requires the current lease and takes the old key's existing owner lock, refusing contention or lock errors. All five targets exclude bound registry slots and HostRetirement entries for both namespaces, exempting only the current target under its saved-stop barrier; iOS relocation skips while either namespace is held. Mobile sandboxing supplies cross-process exclusion only. Recovery stops the current host before renaming into an empty census. Windows open contention uses the existing app-owner error with no handover endpoint. Proof: `old_graph_id_uses_the_same_owner_lock_as_the_host`, `adoption_requires_an_empty_target_and_moves_the_whole_census`, `host_retirement.rs::l9_retiring_source_refuses_draft_recovery`, `l9_recovery_and_relocation_exclude_both_bound_and_retiring_namespaces`, five-target guards and `crates/tine-owner/src/lock.rs` exclusion tests. |
| `tine-files::directory_durability::DirectoryCreation` (REG-M2-DIRCREATE-BOUND; M2-1/M2-2) | A sync client, file manager, disconnected/remounted volume or concurrent honest instance moves/replaces the graph root or a directory parent after planning. Before every path-based mkdir, recheck the original graph binding using its existing platform policy and the actual parent's canonical containment. Detected root detachment fails as `GraphRootMoved`; an outside parent or inspection error fails as I/O, keeping input in host/device-draft custody. The planned replacement root and outside symlink target stay untouched in the M2 regressions on identity-checking test filesystems. Retryable path-based sync debt is retained; no directory handles persist. Android's vanish-only root policy cannot detect same-path replacement. Initial capture, final check-to-create and parent rename/check-to-sync residuals remain explicit above and in A-ROOT-BOUND/A-PATH-IDENTITY. Proof: `conformance_environment_tests.rs::m2_finding_c1_replaced_root_between_directory_plan_and_finish`, `m2_finding_c2_symlink_between_directory_plan_and_finish`, the `directory_durability.rs` dircreate tests, and `binding_root_tests.rs` permission/Discard/Close regressions. |
| `tine-store::store` read, scan and handoff | Graph close revokes queued requests; a symlink, non-file (for the asset opener: neither file nor directory), or escaped path appears after the caller selected it, or sync retargets `assets/`; refuse stale bytes and OS handoff. A failed initial parse withholds an unpublished view. |
| `src::components::Page` pinned-route refusal (GH #863) | Sync delivery (a temporary file renamed onto the page, carrying its source's modification time), an external editor's rename, a missed or late OS notification, a same-name twin. A path-pinned route opens only the file it names. It refuses ("no longer available at that path") only when a fresh read of that path (A-H1) finds no file, or a different path or name. Whether the file is a journal day is the store's answer for its path, carried on every read: a route or loaded page that guessed another kind takes the file's kind and opens it (GH #863: a template-created day held as an ordinary page). It keeps the route, retries on the page's publication and probes. A sibling is never substituted. A file that exists but cannot be read (a disk error, a Windows sharing violation) shows that error and is retried the same way. Proof: `crates/tine-pagehost/src/page_host/binding_path_tests.rs`, `src/components/Page.pathRecovery.test.tsx`, `src/components/Page.templateJournalKind.test.tsx`. |
| `tine-store::model::configured_hidden` scope (og T2, master `hidden_parse_failed_closed`) | A torn or hand-broken `config.edn` (sync-service delivery, an external-editor race or crash) can make an authored exclusion unreadable. The config reader also classifies input exceeding 64 MiB as an unreadable exclusion. In either case graph-text scope hides all graph text, protecting the owner's exclusions during listing, indexing, snapshots and exports. Repairing `config.edn` lets the watcher reload the scope. A snapshot taken meanwhile holds no graph text and records `hidden_parse_failed_closed`, so its restore retires none (proof `crates/tine-store/tests/store_read.rs` `malformed_hidden_value_hides_all_graph_text`, `src-tauri/src/backup/restore.rs` `failed_closed_hidden_snapshot_records_scope_and_retires_nothing`). A readable config with a missing `:hidden` or a non-vector value hides nothing (OG). [Config recovery rules](contracts/config-live-reload.md) |
| `tine-pagehost::page_host` request answers (step 3b, `Refusal`) | A submit or Discard for a page the host does not hold (`NotHeld`; a frontend or plugin defect, or a request from an earlier window state): refuse and change nothing. A Discard whose disk read fails (`ReadFailed`, SPEC-s2 §4.11 "discard failed"; a disk error), including the read of any page of a running rename that the Discard would give up: refuse whole, change neither page, keep the rename's order (proof `crates/tine-pagehost/src/page_host/command_tests.rs` `an_answer_that_did_not_take_its_request_names_why`, `a_discard_whose_partner_source_read_fails_changes_nothing`). A move whose versions are no longer current (`Stale`; newer input in this window raced it): refuse both pages. A move whose receiver draft cannot be written (`DraftFailed`; a full disk or an app-data disk error): refuse and change nothing. |
| `tine-pagehost::page_host` operations (step 3b P2b, `ApplyRefusal`, `PageOperation`) | An operation's draft cannot be written (a full disk or an app-data disk error): the rename, merge move or deletion answers `DraftFailed`, nothing changed on disk or in memory, no order is installed and no reply slot is left (proof `binding_order_tests.rs` `a_rename_whose_draft_fails_changes_nothing`). An operation over a running rename's pages is `Waiting` or `Busy` (above, "Rename order"). A page the rename would rewrite has unsaved input (`Unsaved`; an honest edit in this window races it) or cannot be rewritten (`Unwritable`; malformed imported Org or non-UTF-8 bytes): refuse before anything changes. |
| `tine-pagehost::page_host` trash custody (A4, `HostIo::trash_sync`) | A deleted page's trash name cannot be made durable: the payload's stat or a trash-chain directory sync fails (a disk error, R-STORAGE-ERROR). The next saves of that page fail while its custody is owed, so a recreation never lands before the deletion's trash name is durable. The third consecutive failure escapes: the save goes ahead with a sticky error, and the unfinished custody stays as debt that launch retries. Discard never waits for custody (proof `crates/tine-pagehost/src/page_host/production_tests.rs` `unsyncable_trash_escapes_after_three_failures_and_never_blocks_discard`, `scheduler.rs` `failing_custody_fails_saves_until_the_three_failure_escape`). |
| `tine-pagehost::page_host::delete` target & protection refusals (step 3b + C2753, `page_host/binding_delete.rs`, `store/memory.rs`) | Web content, a plugin or a frontend defect passes `page_delete` a path that is not a page file of this graph (outside the root, not a graph text file): refuse before the deletion is registered or anything is written, as `check_admission::InvalidTarget` does for an open (proof `crates/tine-ops/tests/page_delete_missing.rs` `a_delete_outside_the_graph_refuses_without_writes`). Every delete door (`PageHost::delete`, `pages::delete_page_expected`, `pages::delete_page_file`, CLI `page.delete`, and browser `BrowserGraph::{delete_page_json, delete_file_json}`) shares the single storage read-only predicate (`WholeGraph::page_bytes_read_only`, shared with `WholeGraph::page_read_only`) and by-name Guide check (`pages::delete_target`) and refuses `ReadOnly` (browser `"read-only"`) for unreadable `config.edn`, non-round-tripping `.org` files (including after an external Org edit race), read-only browser views, or bundled Guide pages (`Tine-guide/`, case-insensitively by resolved `page_key` while keeping `tine-guide/` user copies deletable; a user's own page with a non-lowercase `Tine-Guide/` prefix refuses by name and remains deletable by exact file); `PageHost::delete` and the window doors (`pages::delete_page_expected`, `pages::delete_page_file`) also refuse `ReadOnly` for non-UTF-8 bytes. When the host lacks the graph owner lock (`DraftOwnership::Unowned`), `PageHost::delete` refuses `NoOwnerLock` (CLI `refused:owner-lock`, window `delete-reason-owner-lock`) before staging any recovery copy. Every refusal leaves disk bytes and held drafts untouched. |
| `tine-ops::pages::delete_page_expected` confirmed no file (`PageOperation::Stale`) | A page or journal file acquired the name while Delete waited for confirmation (another window, an external editor or sync). The native check refuses before trashing any file. Proof `crates/tine-ops/tests/page_delete_missing.rs` and `scripts/e2e-page-file-identity.mjs`. |
| `tine-pagehost::page_host::delete` stale checked bytes (`PageOperation::Stale`) | An external editor, a sync service or another instance changed the page file after the caller's identity check read it: a deletion over bytes other than the checked ones deletes nothing. A page with no unsaved input whose loaded bytes differ from the checked ones, and a conflicted page whose reread differs, answer `Stale`; a reread that fails refuses. The window then shows "This page target changed; reopen the page actions menu." and the CLI answers `stale`. A conflicted page's input may already have a recovery copy in the conflict trash (proof `crates/tine-pagehost/src/page_host/binding_delete_tests.rs` `a_checked_delete_over_changed_bytes_answers_stale`, `a_conflicted_delete_over_changed_disk_answers_stale_and_a_read_error_refuses`; `crates/tine-graph-features/tests/page_delete_twin.rs` `a_file_delete_at_a_stale_revision_or_outside_the_pages_refuses_and_writes_nothing`). |
| `tine-pagehost::page_host::apply` (host-only-writer P2, `HostOp`, `ApplyRefusal`) | A feature's planned write runs as one host operation, admitted only if every page still holds the bytes the feature planned from (`Expected`). A page that no longer does, or that the host cannot read (`Changed`; the window, an external editor or a sync service changed the file since the plan): refuse whole, change nothing, and the feature replans (`host_write::operation`). A publication or config delivery after the planner's bound view also refuses Changed before admission (B2), even if the planned page bytes are unchanged. An absent destination's name slot is rechecked on the driver under the operation's path locks, using the transaction's claimant/twin and unreadable-owner rules (raw create checks the filename, CreateNew save also checks the DTO name, move exempts its own source). An arriving claim refuses `Changed` before the inner `Host::apply`; no operation or draft is recorded. This binding refusal is an s33 pre-admission stutter: the one-path-per-page model, its `opApply` conformance and pins are unchanged. C3 is proven by the real Guide API regressions for an arriving twin and an unreadable owner. Unsaved input on a page (`Unsaved`; an honest edit in this window races the writer): a `Refuse` writer refuses naming the page; a `Flush` writer saves it first and refuses only when that save cannot complete (a conflict or a persistent disk error). Store reads answer saved bytes, so a `Flush` feature saves its pages' input before it plans (`PageHost::flush_input`, `tine-pagehost::host_write::operation`): a page that exists only as typed input would otherwise plan as absent. The save-first wait is the host's flush wait: past `OPERATION_WAIT` only a page a rename holds refuses `Busy`. A path that is not a page of this graph or reaches outside it through a symlink, a page named twice, or a move that is not one (`Refused`; a plugin or frontend defect, or an imported graph holding a symlinked folder): refuse before the operation is admitted or anything is written (pages named earlier in the operation may already be registered; registration writes nothing). A path that only collides with a registered entry, unproved, is `Changed` (an external rename or case-variant twin since the plan). Not admitted within `OPERATION_WAIT` (`Busy`; another operation, rename or path lock holds its pages, as above); after a flush the admission gets a whole `OPERATION_WAIT` again. A draft that cannot be written (`DraftFailed`; a full disk or an app-data disk error): nothing changed. After admission it answers as a rename does (`Unwritten`, `Superseded`, `Uncertain`). Exception for folded case moves (S3): before any entry move the driver checks the write set's clean input, expected bytes and bound view/config and retains verified old bytes in trash using the existing no-replace copy recipe; a refusal can leave a harmless recovery copy. A withdrawn copy wait reports Busy; a late/ended copy wait reports Uncertain. Each guarded byte-preserving entry move runs first, under its path lock, rechecking clean input, old bytes and view/config; only a fresh listing can advance host spelling. The content HostOp then repeats full admission at the new spelling. Once any entry has moved, or if a move attempt fails unconfirmed (I/O, sync, two-step move error, or a late/ended wait), every failure — including a later Changed, Unsaved, Busy or DraftFailed — reports SpellingIncomplete; clean pre-move refusals before any entry moves (Changed, Unsaved, Busy, Refused) return as themselves through `spelling_refusal` so `host_write::operation` replans or surfaces them, CLI maps them to `stale`/`unsaved`/`page-busy`, and `git_pull` holds (`pull-held`). The file name may already be changed; the text change is not confirmed. Save or discard pending edits, then rename again to the intended name; if already displayed, check the text. No automatic entry completion is promised; unchanged names are always no-ops. A deleted page keeps its bytes in the graph trash, as every host deletion does (proof `crates/tine-pagehost/src/page_host/binding_apply_tests.rs`; physical random lockstep for current/stale plans, absent/present effects and claimed creates: `crates/tine-pagehost/src/page_host/scheduler_random_tests.rs` `scheduler_random_walks_with_faults_and_disabled_actions`). |
| `tine_owner::git_pull::pull` (ADR 0078 §4 rev 2, storage model s3.7) | Multi-device divergence delivered through git: a fetched upstream commit `U` that fast-forwards `HEAD` = `H`. Before writing, refuse by name (`pull-refused`, nothing written): a symbolic link, submodule, type or mode change (or a new executable file under `core.filemode`), a file that becomes a folder or the reverse, a path Tine does not write, a path git would convert on checkout, a staged index entry other than `H`'s or `U`'s blob (another git program's staged change), an ignored local file where `U` adds one, a folder or link in the way. All host operations are planned and non-page transactions validated read-only before the first write; publication repeats their guards. A refusal discovered after any publication (including a foreign staged blob under `index.lock`, or on a later retry) is `pull-stopped`, naming the path and saying files were already updated; resolve the named obstacle in git, then retry. A graph inside a bigger work tree, eol conversion, sparse checkout and a mid-merge repository refuse sync (`refused`). Hold and retry next cycle (`pull-held`), possibly after earlier operations updated files: a pulled page has unsaved input (`Unsaved`, an honest edit racing the pull), a file no longer holds its `H` bytes (an external editor or sync service; the next cycle's autocommit records it and the pull is `diverged`), another operation, `index.lock` or `gc.pid` holds the pages or the repository. Pages go through one host operation per rename plus one for the rest (`HostOp`, `Input::Refuse`, row above); other files through revision-guarded transactions. Anything that stops after the first write (`pull-incomplete`: `Unwritten`, `Superseded`, `Uncertain`, `DraftFailed`, a failed write, a failed durability barrier, a crash or quit) leaves `HEAD` at `H`, the index at `H` or `U`, never `HEAD` ahead of the index (P1, P1b); the next cycle resumes, skipping paths already at `U` and re-syncing them before the index install (P2). The host records P4 at guarded publication, including publications after an Uncertain caller answer. Admission checks the shared receipt set under the same driver state as publication, also before a case-only entry move: a receipt arriving after planning refuses stale work without writing that path. The next cycle replans and skips it; this Changed answer need not imply divergence. A byte-preserving entry move already publishes its destination, so a receipted pull omits that destination from the subsequent content operation. Case-only candidates use the store's Unicode fold, retaining the actual alias/absence proof and guarded no-replace publication. On a provider that keeps the old case (Android shared storage) the entry move is the two-step move of "Case-only page moves" (GS1); a kill between its halves is finished by the restarted host's launch, and the resume then finds the destination at `U` and skips it. An admitted pull pins `H`, `U` and its branch in memory until completion; pull and every autocommit's P3 test use that target even after a newer fetch. A force push replacing the pending target stops as `diverged` and retains that provenance. Until it lands every autocommit skips while each path differing from `H` holds its pinned `U` blob or was applied by this process (P3, P4), and also when the status scan behind that test, or its read of one differing file, fails (a page save replacing a file under libgit2's hashing), so a half-applied pull is never committed as a local change. Stated limit (D-20261028-GU): a pulled path edited back to exactly its `H` bytes, then a crash or graph switch before the ref moves, is overwritten by the resume; that text stays in git history as `H`'s blob. A lost ref compare-and-swap or captured-branch change is `diverged`; a race may leave earlier file updates in place. Pulled deletions keep their bytes in the graph trash. Tine's own `logseq/.tine-*` files (the trash; per-device recovery state) are left out of both `H` and `U` before the comparison (D-20261029-GT, REG-SB1-GIT-TINE-OWN-TRASH): a pull neither writes them nor refuses over them, and a rename git would pair with a trash copy is a plain deletion. The index's own entries still take `U`'s, before the index install (so nothing is staged under the published `U`); the files are not written, so terminal `git status` may list them as modified or deleted until the next real autocommit untracks them. Limits: the namespace is literal (any `logseq/.tine-*` file counts as Tine's own, whoever wrote it); Tine's byte-exact `logseq/.tine-` prefix governs staging, untracking and the pull, while git's matching of the `.gitignore` line under `core.ignorecase` is wider and only keeps other spellings (`logseq/.TINE-x`) from being added untracked. Autocommit never stages them (an unconditional backstop beside the `logseq/.tine-*` line it adds to the graph root `.gitignore` once per device, as for `.syncthing.*`, D-20261026-GI) and untracks those an older Tine committed in a commit of their own (`Tine: stop tracking its own device files …`) just before its next real change, never alone, so two devices untracking the same files do not diverge over that; the files stay on disk. A process ended mid-pull (a crash, quit or the OS ending a mobile app) resumes to the pinned `U` on a restarted host; an operation the kill interrupted is finished by the host first, so the resume may answer `pull-held` for a cycle or two before it lands (the same holds after a process ended right after a finished pull: the host retires an operation's draft after it answers, so the next launch may recover that draft as unsaved input until it is saved again); a killed publication can leave its hidden temp file, which autocommit never stages. An external edit to a pulled non-page file between the page operation and its transaction keeps the outside bytes (`pull-held` Changed, then `diverged`). Proof: `src-tauri/src/owner/owner_tests/git_pull_tests.rs` (qGit* scenarios, each repair with fail-before evidence; `q_git_outside_edit_to_a_pulled_file_during_the_apply_is_kept`) and `src-tauri/src/owner/git_mobile_tests.rs` `a_pull_the_os_ends_resumes_to_the_fetched_tip` (process kills across the apply, at least one inside it, of a 150-page pull with a rename, a non-page file and a deletion; one hosted Windows run resumed to `diverged` before REG-SB1-GIT-RESUME-STATUS-ERROR was fixed, the sequence that fix covers: ledger A-GIT-PULL follow-up). |
| `tine_owner::git_sync_cycle::cycle` and the sync worker (ADR 0078 §3–§5, slice 2) | Multi-device divergence and sync delivery through a git remote, a remote that cannot be reached or turns down the token, a crash or quit mid-sync. One cycle (fetch, the pull above, push) runs on the binding's git thread, each step under `RUN_LOCK`; it changes the graph only through the pull. Fetch, pull or push `diverged` (both sides have new commits, or a push is rejected): stop, change nothing in the graph or on the remote (push never forces), and back off; the user merges in git. Network failure, an `auth-required` answer and a refused repository or remote configuration back off too (doubling from the interval, at most an hour); held and busy rows retry at the next cycle; `pull-incomplete` resumes there; `pull-stopped` (files already updated) waits for the user to fix the named path in git, then backs off like `diverged`. Quit starts no network step and cancels one in flight before the bounded quit autocommit. On Android and iOS (slice 3) the app leaving the foreground (the OS may then end the process without warning, a power cut or kill mid-write) first saves the pages, then commits what is pending at once without an interval limit (D-20261101-GB; no edits since the last successful commit means no new commit attempt, and a clean tree never creates an empty commit) and, under `sync-automatically`, pushes what the remote lacks (`push_pending`; never a fetch or pull in the background: the away state the background edge sets holds off every automatic cycle, and a requested one, until the foreground edge clears it; a worker that starts while the app is away starts away; a background edge a newer foreground edge overtook is dropped); coming back to the foreground runs a sync cycle at once without forcing a commit (a pre-pull autocommit still runs when the remote has changes). A process ended mid-commit or mid-push leaves every object, ref and the index readable (libgit2 publishes each by lock file and rename, fsync on), but may leave `index.lock` (a push holds it only for its local checks, never across the network transfer) or a commit's branch lock (`refs/heads/<branch>.lock`): Tine never removes either unasked, so commits and pushes wait as `busy` and Settings names the lock actually held (`held_lock`) after three busy cycles or 30 minutes; a stale `index.lock` alone is offered for removal on the person's click (`git_remove_stale_lock`, the I-8 paragraph above) (stated limit; proof `src-tauri/src/owner/git_mobile_tests.rs` `a_commit_or_push_the_os_ends_leaves_the_repository_whole`, 13 SIGKILLs per run on Linux and on the Android emulator's shared storage). Android shared storage reports another owner for every file (MediaProvider FUSE), so libgit2's repository-owner check (`safe.directory`) is off on Android only. Accepted under the storage trust model (manager, 2026-10-28): Tine does not defend against an attacker with write access to the account or filesystem, which is the only attacker that check stops; no in-scope threat needs it. A device token file (`git-credentials.json`) that cannot be read or comes from a newer Tine (disk error, a torn write by another program, an external editor, a newer Tine on the same app data) reads as signed out; signing in writes a fresh one; tokens are re-obtainable from the host. Proof: `src-tauri/src/owner/owner_tests/git_sync_cycle_tests.rs`, `crates/tine-owner/src/git_sync_cycle.rs` tests, `crates/tine-owner/src/git_sync/credentials.rs` tests. |
| `tine-store::model::Graph::external_assets_target` (ADR 0039) | A graph delivered by git or a sync service, or a link the user made, has an `assets` link or junction whose canonical target is the graph root or a folder above it. An approval of a folder above the root would give asset reads and writes, which page content, imports and plugins drive, every file of the graph and its neighbours. Refuse where the entry is read: the access inspection (so no approval is offered or stored) and every open that passes the preceding managed-directory checks, with `assets directory contains the graph: <link> resolves to <folder>`. Nothing is written. The comparison is by canonical spelling and nothing more: the target is refused when the root's canonical path starts with the target's, so a folder that does not hold the graph is never refused. Not recognized: a folder that holds the graph but whose canonical path is not the start of the root's (a second mount point, or another second spelling, of a folder above the graph); it is offered for approval and opened as before this rule. An `assets` link that resolves below the root is refused at open by the managed-directory check (`assets directory escapes graph root`). The identity that the link identity read (`Store::read_link_identity_at`) reports does not depend on this or any layout check: a copy the open refuses still answers the graph id its identity file holds, so a `tine://` link that names the graph keeps that copy among its candidates instead of leaving it out. Whether the copy opens stays the open's answer; the read's page and block probe asks the checked open and takes a refusal as "possibly there". Proof `an_assets_link_to_a_folder_that_contains_the_graph_is_refused` (Unix: the root, its parent, the parent's parent), `the_identity_read_does_not_ask_whether_the_graph_may_be_opened`, `a_copy_the_open_refuses_stays_a_candidate_and_reports_its_refusal` (both Unix). |
| `tine-store::watch` reconcile | A graph closes, its root disappears, or an external config edit changes directory layout; stop reconciliation rather than publishing a false view. |
| `tine-store::watch` OS watch setup (og 22a) | The OS refuses live file notifications for the graph (inotify's per-user watch limit is spent by other apps, a network or FUSE mount without events, a root replaced while open); degrade to a 3-second poll that runs the same reconcile, retry the live watch every cycle, and report the refusal and its restoration (`Subscription::observe_watch_status`, `graph-watch-refused` / `graph-watch-restored`, flight event `watcher.refused`). The graph is never silently stale (I-9). |
| `tine-store::transaction` undo of a replaced file | Disk full, a disk error, or a crash while rolling back a failed multi-file save (C3 L07): undo stages the file's pre-transaction bytes as a `tx-old` conflict-trash copy before it withdraws the transaction's bytes, and removes that copy once the old bytes are back live. If the copy cannot be written it withdraws nothing, leaves the transaction's bytes live and reports the file in `undo_failed` (proof `c3s_content_loss.rs`). |
| `tine-pagehost::conflicts::resolve_sync_conflict` pairing | Sync-service delivery (Dropbox, Syncthing, Seafile) of a conflict copy whose base page is missing or whose page name holds parentheses (C3 L01): a copy is merged only into the page its own name shadows (`sync_copy_winner`); any other pairing is refused before anything is written or trashed, and the copy stays for its real reconcile (proof `crates/tine-graph-features/tests/c3s_sync_copy_base.rs`). |
| `tine-pagehost::sync_diff::merge_blocks3` copy | Sync delivery or an external edit can leave a second winning block ID after stripping the incoming copy’s held primary ID. Refuse the resolve before planning a write or retiring either side. Review the conflicting row again and select one version or correct the IDs. Covered by `keep_both_preserves_both_files_on_residual_collision` in `c3w_keep_both_ids.rs`. |
| `src-tauri::capture_target::resolve` native capture into a named graph (og H1b) | An Android photo or voice memo that finishes after the window switched graphs has its only copy in the app cache: it is written into the graph it was started in, named by the frontend, through the ordinary asset transaction, never into the new graph, and the user is told where it went. The caller must still be a live bound window. The frontend names the key the graph was opened with: open graphs are asked first, then the list of this device's graphs, where a graph that has moved is found by its first path and by the folder it is in. A name of no graph known on this device is refused before anything is written (scenario: plugin or web content in the WebView naming an arbitrary directory; an honest capture always names a graph this device opened). A root that no longer resolves to a folder (moved or deleted by sync or the user mid-capture) is refused by path acquisition. In both cases the capture stays in the cache and the failure is reported (proof `src-tauri/src/capture_target.rs` tests, `src/render/Block.mobileCapture.test.tsx` "stopped after a graph switch"). |
| `tine-pagehost::conflicts::resolve_duplicate_journal_day` and `tine-ops::pages::merge_duplicate_journal_day` pairing (master 9dc54e4a7) | A duplicate journal day (a date-stem file plus a title-named one, left by a journal date-format change or delivered by sync) folds only a stray of the SAME day into that day's canonical file, the file the day opens (the claimant order's winner; the duplicate-day list marks it alone as canonical and lists it first, CM step 2 OW-2): a stale review after sync-service delivery, an external rename or a date-format change that re-sorted the day refuses before anything is written or trashed, so the command can never merge two unrelated pages; a Markdown/Org pair of one day (malformed pairing: one body would be rewritten in the other format) is refused and offers no row choices. Past the pairing guard it is the sync-copy fold (`fold_pair`): the same revision guards, Org round-trip firewall and recoverable trash (proof `crates/tine-graph-features/tests/f8_duplicate_journal.rs`). With a page host, the duplicate-day fold is one host operation (P3): winner write and stray delete, with `moved = (winner, stray)`. After a crash, relaunch completes the stray's deletion. The Settings list's Merge of a duplicate day (`merge_duplicate_journal_day`, the whole-file merge into the keeper it listed) refuses the same stale pairing with the same error: an external editor or sync service delivers a new keeper file of the day (written, renamed in, or an ISO-named Org file) after the list was shown; the merge refuses, nothing is appended and the stray is not trashed. Both commands decide the keeper inside the host operation's plan, on every replan and after the merge saves pending input, so a keeper published before the plan is seen (proof `crates/tine-graph-features/src/duplicate_day_keeper_tests.rs`). Not claimed: a keeper published between the plan and the host's apply of it, a window of the same class as the R1 window. |
| `tine-pagehost::conflicts::union_pre` page-property merge (og C3W W5) | Honest multi-device divergence: both devices set the same page property (or an Org drawer line) to different values and the user resolves with the page properties on "both (merge)". The copy's other pre-block lines, list members and free text are kept; a value that cannot be kept twice refuses the resolve naming the key, before anything is written or trashed, so the user chooses mine or theirs (proof `crates/tine-graph-features/tests/c3w_union_pre.rs`). |
| `tine-ops::pages::rename_page_after_inventory` unreadable page (og C3W W2) | Malformed imported or sync-delivered content (non-UTF-8, over the size or outline-depth cap) in a page the rename must move or rewrite: the rename refuses naming the file, before anything is written, instead of skipping it while rewriting its referrers (proof `crates/tine-ops/tests/c3w_rename_unreadable.rs`). |
| `tine-ops::pages::rename_plan::plan_rename` listed-unreadable referrer (REG-PANIC-RENAME-UNINDEXED-REFERRER) | Malformed imported or sync-delivered content, or a page an index stage panicked on: a file Tine could not index has no reference row, so a rename would leave its `[[Old]]` dangling with no word, and it is not safe to rewrite. The rename refuses naming the file, before anything is written, when the file holds a reference the rename rewrites; a file over the size or depth cap, or that panics the rewriter, is searched for the renamed name itself under page identity's folding (case and Unicode normal form), and an unreadable one refuses. A listed path Tine has no permission to read, a file or a folder, refuses every rename until access returns (disk error or permission state: its contents cannot be checked, and renaming anyway would leave a link in it dangling with no word once it is readable again). A listed file without the name blocks nothing. Recovery: repair, restore access to or remove the file, then rename (proof `crates/tine-ops/tests/c3w_rename_unreadable.rs`). |
| `PageHost::restore` source, destination and recovery | A selected snapshot source changes type or length, a live/recovery path is retargeted, or an external writer creates the destination; refuse publication and retain displaced bytes in recovery. A whole-graph restore (og-B, ADR 0062) takes graph text only as `Area::Graph` inside the graph-text scope the snapshot recorded, and a configured-roots restore never takes `Area::Graph`: a malformed or mixed snapshot refuses before any live file moves (proof `crates/tine-store/tests/restore.rs` `graph_restore_refuses_text_outside_its_recorded_scope`). It retires only unlisted live text inside that recorded scope, into `<restore-id>/graph/`, so text a later `:hidden` edit exposed is never displaced by a snapshot that could not have held it. Power loss after the replacement is published must not lose a retired file (its only copy can be an external editor's edit newer than the safety snapshot): the recovery root, every directory created for it, and each retired entry are synced before the replacement is published, and a real directory-sync failure (disk error) stops the restore with its recovery locations reported (proof `crates/tine-store/tests/restore.rs` `restore_makes_the_recovery_tree_durable_before_publishing_replacements`). Transactions that move, trash or create into a directory they create sync every created entry the same way (`tine-files::directory_durability::create_dir_all_durable`). Two inputs that collide at their actual destination (probed read-only on each destination's deepest existing directory, for example a case-insensitive external assets target under a case-sensitive graph root) refuse before any recovery area is reserved: on any folding destination (including NTFS, FAT, exFAT, and unreadable/empty directories), full Unicode case-folding plus NFC normalization (`Pic.edn`/`pic.edn`, `straße.md`/`STRASSE.md`, and NFC/NFD pairs such as `café.md`/`café.md`); on case-sensitive Apple volumes, Unicode NFC normalization; and on every destination (folding, normalizing, or exact), differing-spelling equivalent directory prefixes (`Folder/a.md` and `folder/b.md`, or NFC/NFD directory prefixes on normalizing/folding volumes) and file-vs-directory collisions in either order (`Folder.md` and `folder.md/b.md`, or identical-spelling `a.md` and `a.md/b.md` on exact volumes). Otherwise the second copy retires the first restored file or fails after the graph changed (`tine_files::destination_alias::check_destinations`; proof `a_pair_aliasing_only_at_the_assets_target_refuses_before_mutation`, `the_same_pair_on_case_sensitive_destinations_restores_both`, `dir_prefix_retire_extras_hazard_and_file_vs_dir_refuse_before_mutation`, `tine_files::destination_alias::tests::policies_compare_case_unicode_and_whitespace`, `tine_files::destination_alias::tests::destination_tree_catches_prefix_file_vs_dir_and_leaf_collisions`). |
| `tine-store::publish` staged site | An external writer retargets output or stage paths or wins the destination name; refuse replacement and retain the previous site. |
| `tine-ops::pages` rename, rescue, merge and delete | A referrer carrying VCS conflict markers (an external merge or sync left it mid-conflict) is skipped, not rewritten, and reported (`skipped_conflicted_referrers`; R-VCS-MARKERS). Sync or an external editor changes a revision, creates a twin, occupies a destination, or makes Org non-round-tripping; refuse the affected transaction or host operation and retain source bytes. A merge refuses (`FusedLineEnding`, both files unchanged) when mixed line endings from an external editor or sync would place a lone CR directly before an LF it did not precede: the two would read as one CRLF and join two lines (proof `merge_text_trace.rs::valid_merge_keeps_lone_cr_line_endings`). A merge also refuses, both files unchanged, where the conceptual model does not yet place an Org head-drawer entry written by Logseq or an external editor: a source drawer entry whose key the survivor header already has, or a drawer alias whose duplicate member stays protected leftover text (`HiddenOccurrence`: inside the leftover quote a drawer line is no property), or leftover drawer delimiters that make the reader take a following `#+title` line for a tag (`AddedOccurrence`, also for an empty source drawer, which the merge used to write with that tag); a survivor that would not read the united alias members in one declaration is refused by the model check (R-RENAME-CHECK, P2). A rescue also refuses a name already carried by a retained non-portable legacy filename (`pages/A:B.md` from OG on Linux/macOS), which OG would load as a second file for that page. Delete refuses a stale path if an external editor changed its title or replaced its claimant; confirmed file absence succeeds without writes (GH #620). A delete of one named file (`delete_page_file`, GH #978) refuses a path that is not a page file of the graph (a frontend defect or web content passing a path) and a revision other than the one the window loaded (an external editor, sync delivery or honest concurrent instance changed the file after the window read it), writing nothing. A rename commits every step only in the view and config it was planned in (`Transaction::expect_view`; a rename of several pages is a host operation that carries that view and is admitted only in it, else refused `Changed`): sync or an external editor delivering a referrer or `config.edn` between plan and commit makes the attempt replan, within the existing four attempts, then `WouldBlock` (A-W1 B2; proofs `crates/tine-ops/src/pages_snapshot_tests.rs`, `crates/tine-store/tests/transaction_plan.rs` `a_view_bound_operation_refuses_after_a_config_delivery`). The home page in `config.edn` is written after the pages, in its own transaction: a failure there leaves the renamed pages and the home setting on the old name, and is reported. A case-only rename whose destination file is already listed for another page (an external editor or sync delivery left it there, or the disk tells names apart by case) refuses `FileTaken`, naming that page, before any step is planned, and writes nothing; it no longer replans until `WouldBlock`, since a retry cannot help (CM step 2 R14; proof `crates/tine-ops/tests/cm_merge_rules.rs`). These rename refusals are model rules, not storage threats, and also write nothing: a rename or merge onto a used name inside the renamed page's own namespace (`OwnChild`, M-Q6 / CM-OWN-CHILD: a file claims it or the renamed page declares it as an alias; one test, `pages_rename_plan.rs` `own_child_used`; another page's alias is O3's alias-held refusal, decided first), a rename where any touched name (every name under the page, from a file, a reference or any page's alias, and the page's own aliases) would land on a name another page holds (`Capture`) or is claimed by several files (`Contested`; model r6 O4, decided once in `pages_rename_plan.rs` `Touched`; proof `crates/tine-ops/tests/cm_touched.rs`), and a plain rename onto a name that is only another page's alias without the user's answer (`AliasOf`, M-Q5: the dialog offers a merge into the owner or "make it its own page"). The window asks the planner (`rename_offer`) and never re-derives either. |
| `tine-pagehost::conflicts` resolve | A sync conflict winner or copy changes or disappears during resolution, or an Org member is not editable; preserve both sides and require retry. A sync copy that changes after the winner's operation applied is kept. The winner holds the reviewed merge, and a retry re-reviews. Sync-service delivery (Syncthing or Dropbox) after the review can trigger this refusal. The copy's transaction guard now runs after the host operation. A `"merged"` row whose reviewed Concord-ledger base (`merge_base_rev`) is gone or different at apply time (sync delivery or an honest concurrent instance moved the ledger, or the ledger became unreadable) refuses with `merge base changed since the review` and writes nothing; every other decision never reads the base, so a ledger failure refuses nothing else (ADR 0056). |
| `tine-pagehost::live_conflict` merge (og 8e; read-only: the window submits the merged page through its page host with the reviewed disk revision, STEP3 R6) | The file changed after the review (external-editor race, sync-service delivery, an honest concurrent instance), including a file that reappeared after an `absent` review: the merge refuses with `live conflict changed on disk` and the resolver refreshes its review; a submit whose reviewed revision is no longer the disk's leaves the page conflicted, and its save's base-revision guard writes nothing. The draft stays in the editor and in the page host's drafts. A `"merged"` row whose reviewed ledger base (named by its sha256) is no longer retained refuses with `merge base changed since the review`; other decisions never read the base. An Org file on disk that does not round-trip refuses (malformed imported content). Missing or unknown row choices keep both sides (L9-03). The shared native resolving-submit boundary copies the reviewed disk bytes into conflict trash before admission, using Concord's durable no-replace helper; a recovery-copy error refuses before publication and keeps the draft (L9-04). This also covers whole-page Keep mine. An absent disk revision needs no copy. A late refusal may leave an extra recovery copy. A page whose live draft is refused AND that has a queued artifact (sync copy, VCS markers, duplicate day) offers the live review first: every artifact fold refuses over the page's unreviewed input (row below), so the in-page resolver (`pageConflictToResolve`) shows the artifact only once the draft is resolved, and the artifact's Apply over a still-conflicted page points to the save-conflict bar (GH #800; proof `src/components/LiveConflictResolution.test.tsx`). The merged page gives every block its own runtime key: a disk block's positional key never repeats a kept draft block's key (`assign_doc_runtime_ids`; proof `f8e_live_conflict::keep_both_never_hands_the_window_two_blocks_under_one_key`), and the window drops the host text it held back during the conflict before installing the merge, so that pre-review text never replaces the merge (proof `src/document/host/client.test.ts`, GH #800; native `scripts/e2e-gh800-save-then-copy.mjs`). |
| `tine-pagehost::host_write` plan helper and host-operation runner and `tine-store::feature_refusal` diagnostics for the page writers under a page host (STEP3 §7, R6) | With the binding's running page host (every graph window binding runs one). Each writer keeps today's input rule (Q3), checked at host admission. A refusing writer (sync-copy and duplicate-day fold, VCS-marker resolve, an interrupted title completion) meets a hosted page with unsaved input as today's changed-on-disk refusal (an honest edit in this instance races the writer as an external editor would) and writes nothing; a refusal names each page by its current spelling (a host key is opaque, REVIEW-3a5). A flush-first writer (rename, merge, rescue, journal migration and trash, PDF highlights, the Guide copy) saves that input first, and refuses naming the page only when its save cannot complete (a conflict or a persistent disk error), as today's stuck pages refuse. A host operation admits only the pages it writes (A-R3): a journal migration runs each still-eligible proposal on its own and skips one whose page cannot be saved, naming it, while the others migrate; a rename writes the referrers it rewrites, not one it leaves byte-identical (unchanged, or carrying VCS conflict markers). Moving a journal to trash and merging two pages (P2), rescuing a stray file to a page, migrating a journal filename and creating a Guide page (P3), and renaming several pages (a namespace, a merge or a reference-only rename; S2) are host operations (`HostOp`); a case-only spelling move first keeps verified old bytes in recoverable trash, then a non-drafted driver command moves the entry under its key path lock, rechecking clean input, expected bytes, view/config and the unlisted folded alias (S3). The content HostOp repeats admission at the resulting spelling. Once entry work starts, an unfinished move or content step reports SpellingIncomplete: the filename may have changed while the text update is unconfirmed. No persisted spelling intent or automatic entry completion is promised, except a two-step move's temporary entry on a provider that keeps the old case, which the next host launch completes (GS1, "Case-only page moves"). Save or discard pending edits, then retry the intended rename; home is updated only after both steps succeed. An operation carries any number of moves, no page in two: receivers publish first, then the other pages, then the sources' deletions. The model checks one move per operation; N-move ordering is an implementation obligation pinned by `page_host::order::tests::one_move_gates_as_before`, `several_moves_order_receivers_then_others_then_sources` and `a_discarded_receiver_cancels_its_own_move`. Each builds the store transaction it replaced, and calls `PagePlan::plan` inside a read-only planner. Move metadata comes only from a move_file step or a feature's explicit post-plan declaration of content transfer (merge, fold, PDF migration), validated against the effects at admission; effect count never establishes a move. Creation checks remain those of the original transaction step, independent of that declaration. Unique allocations reserve names chosen by preceding unique steps in the transaction. Planning shares commit's preflight (target, claimant, unreadable owner, twin, nesting, markers, round-trip firewalls and serialization), stages the old bytes, preserves `Why`, and publishes nothing. Non-page effects stay outside the operation; `Store::as_page` decides page-ness. A byte-preserving move from a non-page source plans only its page destination using the move's staged bytes and slot checks; other non-page steps are refused by `plan`. `Store::page_bytes` has been removed. A page changed since the plan is refused `Changed`, and the writer replans (row above). A rescue and a migration move bytes unchanged. The target is written over no file, then the source is deleted from the planned bytes, in a rename's order. A crash between them completes at relaunch. A non-page rescue source (including a sync-conflict file) instead stays outside the operation: its destination is staged unchanged by the original move preflight, including invalid UTF-8, without raw-create content validation, and its source is trashed only after Applied, guarded by the read revision. Uncertain keeps the source; a crash before cleanup keeps both copies. A target that appeared since the plan (sync delivery, an external editor or a saved window draft) is never overwritten. The rescue refuses `AlreadyExists` when its claimant check sees it. The migration skips the proposal with its transaction refusal. Each proposal is its own operation; one that cannot run is skipped with its reason while the others migrate. A Guide page is created over no file (`Expected::Absent`). A file or folder at its path, including one that appears after the plan through an external editor or sync delivery, is reported skipped and never written. Guide assets stay their own transactions. The sync-copy and duplicate-day folds are host operations too (P3). A sync copy is trashed after the fold's operation applied, guarded by the bytes it read. A copy changed since is kept, and the resolve refuses as changed on disk. The sync-copy trash fences nothing: the copy is not a page. Writing PDF highlights is a host operation too (P3). The sidecar EDN holds the highlight data and is not a page. It is saved first in its own guarded transaction outside the planner. The read-only planner reads the annotation page bytes before checking that the saved sidecar revision still holds; if another saver changed it, it returns to the outer loop to redo the merge and sidecar save, including on a page replan. A later saver that replaces both sidecar and page invalidates the staged page base at planning or admission. Then the annotation page and any migrated legacy-key page's deletion run as one host operation, planned from the page bytes and ordered as a move when migrating. The operation names and admits the page under the spelling the plan resolves, including an encoded file name. A refused or unfinished page operation returns its error with the sidecar saved. A subsequent successful save can add missing annotation blocks from highlights retained in the sidecar. If a deletion reaches the sidecar but the process crashes before recording the page operation, a later save may no longer have the baseline needed to remove that annotation; automatic deletion catch-up is not guaranteed. The legacy sidecar and deleted crops are retired best effort after the operation applies. If the page operation fails or remains pending while an old-key sidecar remains, the fixed LEGACY_SIDECAR_LEFT diagnostic reports it without retiring it early. Resolving a file's VCS conflict markers is a host operation too (P3). It is planned from the marker bytes with the resolving parse. A copy of those bytes is staged into the conflict trash outside the read-only planner, before the operation. A refused operation leaves one harmless extra copy there; the file is unchanged. A page changed since the plan is refused under the `Refuse` policy and never overwritten. With no running host (the slot is off: the host failed to start, or to relaunch after a restore, on a disk error) every one of these writers refuses "The graph isn't open right now. Reopen it, then try again." and writes nothing (host-only-writer S1; proof `src-tauri/src/host_off_refusal_tests.rs`). A non-page target (a Guide asset, a journal entry `Store::as_page` does not name) is its own guarded transaction with no fence. A single page's rename is the host's operation: an Org page that does not round-trip refuses as today; a page the admitted operation could not yet write (disk error) is reported, and the operation finishes once it can. The host admits it only while the planning view and config are current, else the rename replans (B2). Its final pages are the referrers whose bytes the rename changes, held buffers included, which the planner may not list: a held referrer the rename leaves byte-identical (it already says the new name, or carries VCS conflict markers, which the report lists as skipped) is not one of them: its unsaved input or a writer holding it neither blocks nor refuses the rename, and it is not written (A-W1 R3, R4). A rename over a page of a rename still finishing (its destination's save or its draft keeps failing on a disk error, or a referrer is conflicted by an external editor or sync delivery) is refused `WouldBlock` with the shared busy message naming the rename once `OPERATION_WAIT` has passed since it started, with nothing admitted; other busy pages are waited for (M6; proof `crates/tine-ops/tests/retained_over_running_rename.rs`, `binding_apply_tests.rs`). Proof `crates/tine-graph-features/tests/retained_host.rs`, `crates/tine-pagehost/src/page_host/binding_rename_tests.rs`, `crates/tine-ops/tests/host_moves.rs`, `crates/tine-graph-features/tests/guide_host_op.rs`, `crates/tine-graph-features/tests/pdf_host.rs`, `crates/tine-graph-features/tests/host_op_conflicts.rs`. |
| `tine-ops::journals` migration and trash | A journal disappears or changes after selection; refuse that item and leave other journals intact. |
| `tine-pagehost::conflicts::trash_copy` non-page writer | A sync copy changed since the review (Syncthing or Dropbox delivery after the review): refuse and keep the copy. For a fold, this guard runs after the winner's host operation applied. The winner holds the reviewed merge, and a retry re-reviews. Sync copies are not pages and need no page fence. A copy whose bytes equal its page's holds nothing to decide (Syncthing delivering several identical copies, or a resolve that made the page equal another copy, GH #875): `trash_identical_sync_copies` byte-compares the queue's copies with no decidable row and trashes each recoverably over the revision it read; a copy differing in any byte, or changed since, is kept for review. It runs off the watcher thread after a change that touched the queue, and once after the first inventory (proof `crates/tine-graph-features/tests/f8_concord.rs` `sync_copies_identical_to_their_page_are_trashed_and_others_stay`, `resolving_one_copy_lets_its_identical_twin_be_trashed`; native `scripts/e2e-beta-sync-copy-875.mjs`). |
| `tine-ops::pdf_graph` highlight and sidecar | Sidecar or notes bytes change concurrently, a malformed imported sidecar appears, or Org notes cannot round-trip; retain the source and refuse or retry within the bounded loop. With a page host the annotation page is a host operation. A page changed since the plan is refused `Changed`, and the writer replans (the window, an external editor or a sync service changed it). If the saved sidecar changed, the page replan returns to the outer merge and guarded sidecar-save loop; it does not reuse stale merged highlights. |
| `tine-graph-features::config` and `tine-ops::assets` | Config or an asset changes repeatedly while applying a user update; stop before overwriting the external winner. |
| `src-tauri::backup::restore` legacy selection (schema 2/3 `dir:` ids) | A backup is incomplete, belongs to another graph, fails its manifest hash, loses a source file or a whole snapshot area (`graph/` for schema 3; `journals/`, `pages/` for schema 2; assets), or changes while it is read (its bytes are hash-checked as read, under the namespace lock); refuse restore before touching live content ("this backup is damaged; pick another" for damage). A schema-2 snapshot made under different `:pages-directory`/`:journals-directory` settings still refuses (it names roots, not paths); schema 3 places text at its recorded graph-relative path and ignores them (ADR 0062). |
| `src-tauri::backup::restore::verified_zip` (schema 5 `zip:` ids, ADR 0074) | Power loss, a disk error or a hand edit truncates, flips or rewrites a zip: a failed checksum, CRC, length, hash, header agreement, bound or entry-to-manifest match refuses with "this backup is damaged; pick another" before anything is written. A valid manifest of a schema or field set this build does not know, or a version needed to extract other than 10, 20 or ZIP64's 45 (a newer Tine sharing app data), refuses as unsupported. A zip of another graph root refuses. Names that would be one file at their destination are `PageHost::restore`'s refusal (row above). |
| `src-tauri::backup::restore::require_safety_snapshot` (D5) | The pre-restore safety snapshot fails (disk error, a sync error, a held lock that does not clear in 30 s), or comes out empty while the live graph holds text, sidecars or `config.edn`: refuse the restore, since nothing would bring the replaced files back. A published but weakly durable one (a filesystem without a directory-sync witness) does not refuse: the restore proceeds, logged `backup-safety-weak`. |
| `src-tauri::backup::capture` limits | A graph whose captured text, sidecars and `config.edn` exceed 128 MiB in one file, 512 MiB in total or 199,999 files (pages grown large, a sync service delivering a huge file): the snapshot fails in its read phase (`backup-failed:graph:FileTooLarge`, `assets:` or `config:`) and publishes nothing; a launch continues and logs it, and a safety snapshot's failure refuses the operation that asked for it. A zip Tine wrote must stay restorable under the reader's identical limits, and the capture's memory stays bounded. |
| `src-tauri::backup::restore` namespace lock (BUSY) | A concurrent honest Tine instance holds the graph's backup lock past 30 s (a long snapshot or prune): refuse the restore with "backups are busy in another Tine window or process; try the restore again in a moment"; nothing changed. |
| `src-tauri::backup::write_snapshot` busy namespace | A concurrent honest Tine instance holds the graph's backup lock for more than 30 s: a launch snapshot is skipped (diag `backup-busy`), since that instance is backing up this graph now; a suffixed snapshot fails (`backup-failed:busy:WouldBlock`), and the rewrite that asked for it does not run. |
| `src-tauri::backup::maintain_locked` keeper | No zip fully verifies, or settling the keeper is weak or fails (disk error, a filesystem without directory sync): delete nothing. Old snapshots stay until a keeper is settled; a disk error never turns into losing the last good snapshot. |
| `src-tauri::backup::restore_hosted` restore stop (STEP3 §7, R7) | Only with a running page host. A drained edit whose save fails (disk error) or conflicts (external-editor race), an unretired draft, or a known draft copy whose census could not be synced (power loss, M2), at the restore stop: restore nothing, keep the host, and name the pages (today's restore aborts when its flush fails). The binding's host lock is held throughout (S8), so a writer, a retirement or another restore waits for this outcome. A fresh host that cannot start after the restore (an app-data disk error) is reported, and page writers then refuse until the graph is reopened (row above). Proof `src-tauri/src/backup/restore.rs` `a_restore_holds_the_host_gate_until_one_fresh_host_runs`. |
| `src-tauri::portable` portable Windows app data (GH #719) | A disk error or a filesystem the user cannot write (a write-protected stick, a read-only share): a portable `tine-data` folder that cannot take a file stops the launch in `portable::preflight()` (first in `main` and `run`), before the debug log, CLI, settings or Tauri write anything, with a native error naming the folder and saying to move Tine somewhere writable. Refusal, not recovery: a fallback to the installed profile would split app state across two homes, and the next launch from a writable folder would silently leave the newer half behind. The graph is never touched. Portable identity (manual updates) holds either way. Portable mode never reads, moves or deletes existing `%APPDATA%` / `%LOCALAPPDATA%` state. |
| `src-tauri::data_home::ensure_usable` app-data home (og I1a, master 8e1ea0bfd) | A disk error or a filesystem the user cannot write (a root-owned `~/.local/share`, a read-only mount): the app-data home is relocated for this launch to the first writable fallback (`~/.tine-data`, `$XDG_RUNTIME_DIR/tine-data`, `$TMPDIR/tine-data-<uid>`) and the frontend says where, once, stickily. Only when none is writable does the launch refuse: one sentence naming the `ErrorKind`, exit 1, instead of Tauri's setup panic. |
| `src-tauri::state` graph binding | Two windows try to own overlapping roots, or a queued command carries an old binding generation, or a queued worker holds a binding a reopen has since adopted (`review_p1_late_old_slot_writer_cannot_bypass_adopted_reservation`, `review_p1_a_queued_restore_cannot_enter_after_slot_adoption`); refuse a wrong-graph write. A graph whose page host is still retiring (saving after its window closed) owns its root too: an open of an overlapping root first waits for it outside the registry lock, up to 12 s (`OPERATION_WAIT`), telling the window it waits (`graph-open-waiting`), and is refused only past that bound, naming the graph still saving (`host_retirement` `a_stuck_retirement_refuses_an_overlapping_open_naming_the_saving_graph`). The same root is adopted, never waited for. |
| `src::carry` destination day and capture destination (og I1e, og J1, master 7bd793bd0 family) | Sync-service delivery or a journal date-format change leaves two files for today (a duplicate day), and the second one is open path-pinned under today's name. Carry and capture (quick capture, `appendToTodayJournal`, capture into a page) load the file the name resolves to (`admitPageFile`): a second file holding the name with no unsaved input is replaced by it and the write lands in the real file; one WITH unsaved input (the in-scope harm: replacing it would discard that input) refuses before any block moves or is appended, naming both files. A refused capture keeps its text in the capture window. A source page whose replacement the working set declines stops carry the same way. The duplicate-day resolver folds the pair. |
| `src::document::workingSet` name slot (og J1, master 7bd793bd0) | The working set is keyed by name, so a second file holding a name — a duplicate day left by sync-service delivery or a journal date-format change, or a same-named page opened by path — can occupy the slot while it has uncommitted input (an edit, a save in flight, a conflict, an active editor, a component draft). `ensurePageLoaded`, `loadRoutedPage`, `loadSingle`, `loadFeed`, `appendFeed` and `restoreTodayJournalInFeed` then return a typed `PageLoadRefusal` instead of replacing it, and nothing is published under the requested name: the journals feed keeps its previous window (on first load it shows why in place) and fills in place once the holder is replaceable (`whenPageReplaceable`), a sidebar item says why and retries, a route shows why. Replacing would discard that input; publishing would show, and save edits into, the wrong file. The PDF-notes refresh declined for an active editor, a move or a draft pin waits the same way instead of being dropped. Consumption is guarded by `src/refusedReplacement.guard.test.ts`. |
| `src::document::host` delete input (audits L9-06, L2-04, F6) | From sending a delete until its answer, the page accepts no input through the shared `pageWritable` store boundary; the editor and sheet affordances read the same gate. A refused, waiting, pending, uncertain, superseded or thrown delete unlocks the page with its text intact. A conflicted delete does not discard first: the native boundary reads the conflicted buffer through the driver, stages its durable recovery copy outside the driver and path locks, then admits the normal revision-guarded deletion only if the buffer still equals the staged bytes and the checked disk identity still matches under the page lock. A changed buffer waits for a fresh staging attempt. Disk errors or an obstructed/unwritable recovery directory cause staging to refuse with the original conflict and input intact. A conflicted page whose file is already gone (an external editor or sync delivery deleted it) has nothing to delete: the same staging and buffer check precede Applied (`PageHost::delete` with `checked: None`); a file that reappeared refuses and keeps input (L9 review R1; proof `binding_delete_tests.rs`). Only Applied consumes the window's unsent input and retires the page; the draft remains recoverable even if an admitted deletion is pending across a crash (D-20261022-JJ6). Cost: one driver snapshot read, one recovery payload write/fsync plus directory sync outside the driver, one locked admission/identity read and the existing guarded publication. A late refusal can leave an extra copy; there is no new write path. Proof `src/document/deleteInput.test.ts`, `src/render/Block.deleteInput.test.tsx`, `binding_delete_tests.rs`. |
| `src::document::host` transfers (L9-07, F4) | An unfinished or malformed page-header draft cannot serialize. With a host, refuse before moving or roll back all endpoints, including their invalid header input; never fall back to independent page saves. Every rollback at this boundary reports the invalid header, conflict or inability to save the move, including callers without preflight. Independent saves are only for the no-host case. Menus, keyboard, drag/drop, journal carry and undo/redo share this boundary. Proof `src/document/host/l9Transfer.test.ts`. |
| `src::quickCaptureReceiver` retry (L9-08, F1–F3) | A save backoff, lost acknowledgement, graph-window reload or graph switch can follow an insertion. The sender retains the request id and original snapshot across transport and manual retries. A native process-memory claim precedes insertion; pending claims survive WebView reload and are not evicted by the 100 completed-id cap. A live receiver retries only its landed destination's guarded save. When reload/rebinding prevents proof of the old attempt, acknowledge a distinct uncertain/previous-graph state, keep scratch and retry identity (including on Escape), and tell the user to check that graph before capturing again; never silently reinsert. A proved refusal before insertion releases the claim and permits a new snapshot. After success, subtract matching submitted prefixes by node identity, retaining new nodes and additions. Rewritten non-prefix input stays with a reminder that the earlier capture is saved; IME subtraction waits for composition end. Scratch and claims last only for the running process. No new persisted record or graph write path. Proof `src/capture.followups.test.tsx`, `src/capture.keptText.test.tsx`, `src/App.capture.test.tsx`, `src-tauri/src/capture_receipts.rs`. |
| `src::document::host` window writes (step 3b P2b: the page host is the only writer of page edits; the frontend save engine is gone) | An alias draft (a page with no file whose name became an alias, L13) lands in its owner only while the owner is open in the host, idle and not conflicted, and no editor is open on it (an IME composition is DOM-local input the store does not hold yet); otherwise it stays, unsaved and listed. The landing is recorded when the owner's live text receives the copy, before submission and publication are proved; if either fails, the draft stays recoverable. A retry after an unproved publication or a mid-save edit replaces the landed copy instead of appending the draft again; when the owner's text no longer holds that copy (an external editor or sync client changed the owner meanwhile) the landing refuses, says so, and keeps the draft (proof `src/document/save/aliasDraft.test.ts`, `src/document/save/aliasDraftRetry.test.ts`; audit L9-05). A watcher observation of a page with unsaved input conflicts in the host; the conflict lifts when the file provably returns to the baseline the editor loaded (an external editor's temp+rename or a mid-delivery sync gap), and the frozen edit is saved against it (og I1c, master c68c0b6e7; proof `src/document/conflictLift.test.ts`). |

M3 fault evidence for the `tine-pagehost::page_host::apply` I-8 row:
`native_environment_tests.rs#m3_c6_draft_failed_matches_i8_host_apply_row`
replays StorageFull, Other (EIO class), PermissionDenied and ReadOnlyFilesystem
at draft temp/rename/sync on ModelFs and the native adapter. A refused operation
answers DraftFailed, changes no held page or graph bytes and installs no order.
Failed saves are I-9 error returns, not new counted I-8 refusal sites:
`m3_c6_errno_classes_keep_sticky_failure_and_admitted_input` checks the failed
outcome/cause, at-risk input, durable draft retention, reattach and repaired
retry. `m3_c6_errno_notice_stays_sticky_until_publication_on_both_backends`
also runs the actual notice policy through three failures, durable drafting,
idle reconciliation and successful-publication clearing on both backends.
C3/C4 parent loss before the base guard conflicts rather than publishing
stale recreation. Directory behavior is tested against the model; M3-1/M3-2
are active regressions for post-publication currentness and retained sync debt,
with cold draft/repaired retry and current-chain re-planning checks. Android's
vanish-only directory policy excludes the native M3-2 replacement case (see
ASSUMPTIONS.md A-DIRSYNC). Transactions
have only bounded C2/C3 escape checks and retain `oracle=false` in the mutation
ledger. No native power-loss refinement is claimed.

The CLI passes `None` as the session to `PageHost::delete`, capturing the current
binding session when that method begins, after the owner's window flush and
checked-byte read. A reload after this capture and before admission refuses;
a reload between the flush/read and the call is already part of the newly
captured session and does not by itself refuse. An explicit window caller
carrying the previous session would refuse in that interleaving. Checked-byte,
dirty-input, locking and settle checks still apply. It adds no deletion writer
or recovery format; the owner flushes the window's canonical page name before
reading the bytes it passes as `checked`.

Before conflicted deletion (FU1), the window freezes page edits and drains its
debounced and in-flight submits through the existing host client, with a five-second
timeout. A timeout refuses deletion with the same unsaved-input message, removes
the page's tombstone and keeps its editable input; a late drain answer cannot
resume that deletion.
It checks that
no input or answer remains outstanding before calling native delete, so the
recovery copy includes the last local keystrokes. Refused or unserializable
input stops the deletion and unlocks the unchanged page; no unsent input may be
consumed by the later discard. Ordinary deletes still require publication.

A capture acknowledgement timeout (FU2) keeps the original identity and offers
only a plain retry, including after Escape. A stale-generation request queries
the native receipt without creating a claim: missing means proved non-insertion
and permits a fresh snapshot after refreshing the capture binding, saved means success, and only pending justifies
the previous-graph warning. A failed lookup keeps identity with plain retry;
it proves neither insertion nor non-insertion. The status lookup is process
memory only, read-only, scoped by window and id, and may inspect an old claim
across binding generations. A receiver that obtained a new claim but knows it
never called insertion forgets that pending claim even if its binding retired
during the claim or destination read. Forget is process-memory cleanup scoped
to the window, id and original receipt generation; it cannot remove a saved
receipt or another generation's claim. A failed cleanup or lookup keeps the
conservative retry behavior. Escape keeps text after every unconfirmed filing,
including a proved refusal; only a confirmed save consumes the submitted text.
A title retained after an older snapshot saves,
with no remaining body text, shows an Add text reminder and remains editable
(H4); empty outline bullets are checked by node content, not Markdown syntax.

An uncertain capture's **Start a new capture** action explicitly retires that
request identity while keeping all scratch text. It writes nothing; the user is
told to remove anything already saved in the previous graph before filing the
new snapshot. Ordinary retries keep the old identity and cannot reinsert it.

Page writers construct a `PagePlan` through `Store::page_plan`. Its only public
consuming operation is `plan()`: a feature crate cannot commit it. The public
`Transaction` has no page-save or reference-rewrite methods, and preflight
refuses any mutating file step whose dynamically resolved source or destination
is a page. Read-only page expectations remain allowed. Both builders use the
same revision, containment, claimant and content preflight. Host publication
is the only page writer: `PagePlan` has no commit, and a page step reaching the
non-page commit is a programmer error. Restore and demo graph creation retain
their documented exceptions. Compile-fail doctests keep the public separation
checked; the former writer call-graph census is retired. The operation-kind
check remains.

The store's ten path-based mutation wrappers and the folded-spelling rename
take a `WriteTarget` for the path they write. The containment check constructs
it. The file id selects the bound (the approved assets folder for `assets/`
ids and the graph root otherwise), and Tine checks its own folders and
launch recovery paths against the graph root.
A checked target can derive a descendant or a parent directory within
its bound without probing the disk. `Graph::create_folder_of` takes a
`WriteTarget` and reads its bound to create missing parent directories
durably. Before creating the root or any area directory, new-graph
creation checks the new root under the user-chosen parent folder to
obtain a `WriteTarget`. It derives the area directories from that target.
Path identity remains an assumption between the final check and the OS call.

Direct host publication, graph-local static publication, and restore enforce
containment through typed `WriteTarget` scope values rather than a thread-local
test record:

- Direct host publication checks targets through `BoundDirectory::write_target`.
- Graph-local static publication derives its stage parent from the checked
  output `WriteTarget` and carries a checked directory `WriteTarget` in
  `PublishRecovery` for retirement and invalid-stage isolation, while reserved
  directory handles and stage identity govern writes, final no-replace
  installation, and delayed cleanup. Explicit external exports remain outside
  the graph bound and keep their canonical outside-graph parent capability,
  create-only installation, and stage identity checks.
- Restore checks the graph root and approved assets root into `WriteTarget`
  values in production, carries the live root and recovery directory targets in
  `Recovery` across handle-based parent walks and retirement, and derives
  replacement targets below the checked root after verifying normal relative
  components. Restore retains its stopped-host exception.

Watcher reconciliation distinguishes a successful page read, an intentionally
excluded nonregular or escaped path, and a failed read. A successful read can
advance the file baseline only when its bytes match the observed revision.
Intentional exclusions never enter the page cache. A failed re-read after
hashing leaves the old cached page in place, lists the path as unreadable, and
keeps it eligible for the next scan even if its metadata does not change.
Deletion still forgets the cached page; a timestamp-only touch updates its
observed time without reparsing. Tests cover these neighboring outcomes in
`watch.rs` and `tests/watch.rs`.

The watcher drops events under `.git/`, `.stfolder/` and other noise
directories before reconciling. A burst of more than 32 changed paths is
reconciled as one full diff and published as one revision; the desktop adapter
forwards more than 32 page changes in one publication as a single
`graph-changed-bulk` event. Returning focus asks for `rescan_graph_now`, whose
completion is signalled only after the dispatch thread has emitted every change
up to the rescanned revision. None of these paths writes: a reload never
replaces a page holding an unsaved draft, and the frontend's "always ask"
policy only holds clean changes it would otherwise apply silently. Tests cover
these in `watch.rs`, `tests/watch.rs` and `src-tauri/src/watcher.rs`.

`Change::files` retains physical evidence, including losing twins, for conflict
inventory and mutation bookkeeping. `Change::pages` enumerates changed active
pages: editing a losing twin's body carries no graph-page event and does not
force full query invalidation. A claim transition includes an unchanged sibling
newly promoted to opening file; a still-existing logical page is not reported as deleted when
its former opening disappears. Own writes retain their empty external page
list. Block deep links use `WholeGraph::blocks(_, false)` to navigate to the
physical holder, while block references, previews and rendering use active-only
lookup. Both modes share the exact physical block index and inspect only its
answering pages. Proof: `src-tauri/src/{watcher,deep_links}.rs`.

Every publication, including an own text-only save, carries the existing
`answers: {rev, inventoryChanged, blockRefCounts}` envelope with an added
`summary: {rev, pages, blocks, linksTo, textTo, tagsTo, tagTableTo, refsTo, queryTo, days, journals, templates, props, inventoryChanged, full}`.
The revision is a decimal string, monotonic per graph. `pages` contains edited
source-page keys; `blocks` contains changed runtime and persisted block ids,
including affected ancestors for subtree readers. `linksTo` conservatively
includes old and new explicit reference targets, namespace ancestors, aliases
and journal-day spellings. `props` maps source-page and alias keys to changed
page-property keys. These are invalidation hints, not result patches.

`inventoryChanged` is true exactly when the `All` page inventory answer moved:
a page file claimed or released a name, an alias changed, or a name entered,
left or changed its spelling in the graph-wide referenced-name set (another
page's existing reference, or a page file of that name, makes a link edit
silent), or a namespace parent started or ended. A session that has not yet answered an inventory or completion read
has no name table, so there any change of a saved page's own alias or
reference set signals, as before. When no file claim, unreadable file or configuration changed and the
previous generation had already answered an inventory or completion read,
the envelope also carries `inventoryDelta: {keys, entries}`: drop the alias
and reference-only entries of `keys`, add `entries` (same shape as
`page_inventory` entries), and the result equals a fresh `page_inventory`
read at `rev`. This is the one result patch in the envelope. The frontend
applies it only in order (`patchPageIndex`: an answer held, no read in flight
or queued) and otherwise refetches. Without `inventoryDelta` it refetches as
before. The graph-wide referenced-name table that answers this, the
inventory's reference-only names and `[[` completion lives in memory only
(`model/referenced_names.rs`): built on first read from the per-page index,
inherited by later generations through per-page patches, never persisted or
checkpointed (cost-model audit 2026-11-02 rows 1 and 2; tests
`crates/tine-store/tests/inventory_delta.rs`, `src/pageIndex.test.ts`).

A page that starts or stops existing without a file of its own (a
reference-only page, a namespace parent) is in no edited document, so the
edit predicate cannot see it. The change summary's fileless comparison
(`fileless_changes` in `store/change_summary.rs`, described with the summary
below) is its one producer: the fileless keys that came or left. A mounted
query that a fileless row of one of those keys could meet fires in
`queryTo`, and a carried memo answer it could list is dropped; the test is
the names execution narrows fileless rows by (`Plan::may_list_fileless`), so
a block-anchored query, a property-only query or a different exact name is
untouched. An edit that moves no key fires nothing extra. Proof:
`crates/tine-store/tests/change_summary.rs`.

Namespace parents have one answerer, `model/namespace_parents.rs` (conceptual
model rule 1, CM3-3; CM step 2 batch 10). A name `n/y` makes `n` a page: every
proper `/`-prefix of a non-blank active page file's name (journals included;
a blank file supplies its own page only, as OG's `extract` skips blank content)
and of every referenced name is a page, unless a file claims it, a page aliases
it or a reference names it directly. `page_inventory` lists each as an absent
entry with `namespace_parent: true` (sent only when true), spelled by the least
prefix spelling of its seeds so the whole answer and an `inventoryDelta`'s
one-key answer agree. The delta carries a parent's key whenever a changed
reference name lies under it, or a page file under it gains its first content
or loses its last, so a live edit that adds or removes its last child updates
it. That one-key answer reads the least spelling from the in-memory parents
support (`fileless_names::DaySupport`: per parent key, every seed ordered by
spelling, carried per changed page), O(log P) for P parent keys whatever the
namespace's size; it walks the names under the parent only in a session
whose only reads so far are `[[` completion, which builds the name table but
not that support (card hehIo;
tests `a_namespaced_edit_reads_the_parent_entry_without_walking_its_children`,
`the_resident_parent_answer_equals_the_walk_over_random_graphs`). A parent opens itself (`Absent`, no `link`), is listed in All
pages and in page queries' page sets (`reference_only_page_names`), and its
Linked References are the blocks under it by the namespace closure of
references (Q6, `namespace_refs`), unchanged. Nothing is persisted: it is
derived per read from the claims, the in-memory referenced-name table and
the in-memory parents support.
Proof: `crates/tine-store/tests/inventory_delta.rs`, the conformance harness
(`cm_conformance_tests.rs`, `src/cmConformanceNamespaces.test.ts`). The
frontend's namespace views (sidebar tree, Namespaces, `{{namespace}}`,
Hierarchy, the page's crumb) nest the listed names by `/` and add no level of
their own. Only a namespace name nests (`tine_names::is_namespace_name`,
OG `namespace-page?`; model round 10, S15): a listed name that contains `/` but
is a relative path or an origin-bearing URL (`./x`, `../x/y`, `https://a.b/c`)
carries `not_namespace: true` on its wire row (sent only when true;
`tine_interface::inventory_wire::entry_wire`), and the views neither split nor nest it
(`pageIndex.ts isNamespaceName`; no TypeScript copy of the test). The published
snapshot's `answers` v1 rows never carry it (v1 is frozen,
`docs/contracts/quick-share.md`). Rename asks the same test: the moved subtree
(`InventoryScope::FilesAtOrUnder`) and the own-child guard take only namespace
names under the old name, so renaming `.` leaves `./x` alone.

R10-Q2 (D-20261105-CM11, model round 11) excludes alias-only spellings from
the namespace page universe. The live inventory keeps these names for alias
completion and navigation, with `namespace_excluded: true` from the Rust wire
answer. File-backed alias pages and reference-only pages remain nodes. All
namespace views and counts read this answer; TypeScript does not decide
whether an alias is a page. An edge goes only to an existing immediate
nonempty parent; an alias-only intermediate supplies no edge across it (r11
C12). The global tree omits isolated pages. Both live namespace flags are
omitted from the frozen published `answers` v1 rows. No checkpoint field or
FORMAT changes.

The rename offer selects a real target file independently of content
(R13-C4). An empty real target is filled through the existing guarded merge
path; it never routes source content to another alias declarer. A fileless
alias target retains the existing owner-choice flow pending the later r13
candidate-planning batch. Both retain the declaring alias. A merge maps
children, links, aliases and stored queries to the chosen survivor's spelling;
the own-page answer uses the requested spelling. Rust's `RenameOffer::AliasOf` carries separate `merge` and `ownPage`
permissions. A reference-only source has no OwnPage permission and its API
submission is refused; an empty alias file source retains both choices.
Cancel writes nothing. Alias-only source renaming remains unchanged pending
R10-Q3. All writes still pass through the host's guarded save/merge path.

`register_unlinked_reference(subscription, target)` registers a mounted reader;
`target: null` releases it. Registrations are in-memory in the graph/window's
Store, pinned to the native binding generation. A weak reference to the slot's
existing cancellation flag retires matching immediately on revocation/drop,
even when another binding adopts the same Store; publication prunes dead leases.
The frontend registers before its initial read, orders release after registration,
and keeps collapsed readers registered. Registration never waits on a writer
(reads never wait on writes) and neither reads nor writes graph files: a
publication snapshots the registry with its counter before capture, and at
install, under the snapshot write lock, fires `text:<P>` for every target
registered since, so the reader's first read either sees that publication or
is invalidated by it (`unlinked_registration_during_publication_neither_waits_nor_goes_stale`). Each publication
selects changed blocks and their ancestors once per edited page side, then
checks only those projections (and a changed header) against registered names,
using the unlinked reader's parser-owned plain-occurrence matcher, alias/day
closure and source exclusions. `textTo` contains matching target keys from
before or after. Work is O(edited page + changed blocks × mounted targets),
plus the reachable alias/day closures, never a graph scan.
Journal self-exclusion reuses the reader's name resolver, supplying the
configured-title claimant lookup through the existing name and path indices.
An ordinary date-named page is therefore still a source for a real journal's
unlinked references; no per-publication journal scan is introduced.

`tagsTo` contains old/new page-property tag targets, widened through the same
alias/day owner. Any changed page property emits these keys because tagged page
rows expose all properties. `refsTo` is the union of incoming block-reference
targets in changed old/new projections, including changed headers and ancestors;
retained references with edited text therefore invalidate too.

`tagTableTo` includes `linksTo` and the edited page's own name/namespace
ancestors, with alias/day widening. Unlike backlinks, `(tag P)` includes
blocks from P itself via inherited page refs, so this separate key is needed
for new rows and header edits without refreshing P's reference sections.

Linked references subscribe to `links:<target>`, block-tag tables to
`tagTable:<target>`, unlinked
references to `text:<target>`, tagged pages to `tags:<target>`, and block
referrers to `refsTo:<id>`. Readers displaying block subtrees also subscribe to
their already-shown block ids. Collapsed sections refresh on the same keys as
expanded ones. The tag table remains a block-tag query; tagged pages remain a
page-property query. Neither is changed into the other.
Breadcrumbs currently carry ancestor text without ancestor ids. A result with
displayed breadcrumbs therefore also subscribes to its contributing source
page; this can over-invalidate an unrelated edit within that source, but keeps
ancestor edits live without a graph walk or a second Markdown parser.

Initial publication, rebuild, a change of a build-relevant config setting
(`Config::build_key`), alias change, a named file that is active on
neither side (a losing case twin), unavailable old/new pages,
unreadable-inventory changes, more than 32 edited pages, or a day change since
the previous publication set `full`. A publication that moves a page name
(create, delete, rename, a `title::` change, a twin promoted or demoted) is
precise (D-20261102-PERF row 3): `ReadSnapshot::page_changes` reads both sides
of each changed path only, and the summary treats each side as an edit from or
to the empty document, so it names that page's own blocks, references, tags,
properties and templates, the moved key in `pages`, and, in `linksTo`,
`textTo` and `tagsTo`, the moved name's reference-invalidation spellings in the
old and new graph (namespace ancestors, journal-day spellings). A moved
journal or date-spelling name sets `days` and `journals` and renews plans
whose reference classes have a day or that name (`Plan::reference_classes_reshaped_by`);
a moved name with an alias neighbour on either side stays `full`. Pages
without a file that the publication brings or removes are edits too, of the
empty document under their fileless entry (the row a page query evaluates): a
namespace child brings its parent and its last child removes it, a page's
references bring reference-only pages, and a file taking or leaving a name
removes or brings that name's fileless row. The candidates are the changed
pages' moved names, changed references, and namespace prefixes, including a
child's prefixes when it gains or loses its last text. Each is looked up on
both sides by `ReadSnapshot::resident_reference_only_page` (the
`reference_only_pages` rule for one name). It reads only the resident name
table and day support. The summary produces the changed fileless keys once;
both carried memo eviction and mounted query invalidation consume them through
`Plan::may_list_fileless`, using execution's required-name constraints without
evaluating vanished rows in the current graph. When either side's inputs are
not resident, both conservatively invalidate plans that can list any fileless
row; required properties still exclude fileless rows. Synthetic
edits still name the other reader families; search also checks the edited
pages' names and references. The `full` bound (more than 32 changed paths) is decided before any of
this reads a page, and the preparation is linear in the batch (one active-path
set). Unrelated mounted queries do not rerun: proof
`crates/tine-store/tests/page_lifecycle_summary.rs` (oracle per scenario,
fileless parents and reference-only pages on create, rename and delete, a
counter at N = 8 and 64, and a batch-work counter at 8, 16, 40 and 400 files)
and `fileless_change_producer_probes_only_changed_names` (two probes per
changed fileless name, zero for typing, at 8 and 64 unrelated pages)
and steps 60–62 of the random reader oracle in
`crates/tine-store/tests/change_summary.rs`. The frontend create, delete and rename
paths no longer add a full refresh of their own: create and delete no longer
call `bumpDataRev()` with no summary, and the rename refresh
(`refreshAfterRename` in `src/graph.ts`) no longer bumps `graphEpoch`, which
re-subscribed every mounted query and reference panel. Each bumps only
`pageInventoryRev` (the page index) and leaves readers to the publication
summary. Their frontend results change (`beginResultsChange`) still gates
adoption of and actions on shown answers, but a mounted `{{query}}` reruns only
on its own `query:<id>` key: as in the Query workspace (GH #907), the macro
passes its subscription as the membership resource's `scopedRevision` and
re-adopts an unchanged answer (`src/query/QueryMacro.tsx`). Any other
config change (favorites, templates, display settings) rebuilds no name or
index and publishes no reader key: settings readers follow `graphMeta`
(`docs/contracts/config-live-reload.md`). An own
publication has no external page-reload entries: its answers arrive in an
empty `graph-changed-bulk` envelope. External publications attach the answers
once, on their first `graph-changed` entry or their bulk envelope. The
`load_graph` answer (`loaded` and `already_current`) carries `published_rev`:
the last publication whose window events the binding's dispatch thread had
emitted when the answer was made (`RescanCursor::emitted`, seeded with the
subscription's `start_rev`; O(1), no extra IPC). Every later publication's
summary follows on the event channel, and the window's readers fetch after the
answer, so the frontend receiver takes it as its baseline at graph open (in
the binding's new epoch) and reads the next consecutive summary as the delta
it is (UI-FEED-FIRST-CHANGE-RESTART). Without a baseline (an older host, an
epoch bump, a store reset) it treats its first summary as `full`; a revision
gap (a summary missed) is always `full`, and duplicate/older revisions,
including those at or below the baseline, are ignored. S3's shared key layer releases
these invalidations at the existing publication/refresh-hold boundary; result
retention is unchanged. Legacy summaries lacking S2 fields conservatively
refresh their reader families. No new state is persisted or save path changed.

S5 adds three conservative boolean hints, computed from the old and new edited
documents, never a whole-graph scan: `journals` for journal content, `days` for
explicit journal-date references (using the existing widened reference names
and journal parser) or parsed scheduled/deadline facts, and `templates` for
edits to a document containing a template, including its property header.
Removal fires the old dependency too. Journal feeds and Upcoming use `days`;
calendar dots use `journals`; the lazy slash-template cache uses `templates`.
Editing an existing journal's text alone does not fire `days` (D-20261102-PERF,
cost audit row 9): the feed's days are the listed journal files and the
referenced days, which such an edit leaves as they were, and the edited day's
body reaches a loaded feed through that page's own reload, so the feed is not
re-read from its first day. Creating or deleting a journal changes the feed's
days and must fire `days` (both publish `full` today). Missing hints from older hosts fire the corresponding family.
Day rollover retains its existing frontend clock signal and host full fallback.

All Pages metadata explicitly depends on every publication because its Updated
column spans all pages. Deferred external reloads use that same publication key
only as a lifecycle wakeup. An unregistered query or an unclassified membership
reader conservatively uses every publication; registered graph-search and twin
fallbacks retain S4's host `full` dependency and quiet scheduler. Formula cells
and filters depend on their row's block and source page.
This retires the historical I-13 `referencedPageNames` specimen: page-name
inventory already follows its own publication in `src/pageIndex.ts`, and
`src/changeKeys.ratchet.test.ts` forbids the legacy global counter symbols.

Full runtime graph-text scans with unchanged configuration enumerate metadata outside the page/save writer.
They validate the cache generation and publication revision after acquiring the
writer, retrying an observation crossed by an own edit or another publication.
Only changed or racy paths are sorted for reconciliation; unchanged files retain
their known revisions. A change of a build-relevant config setting enumerates
and reparses under the writer; any other config change enumerates nothing.
Failed-load recovery retains its synchronous full parse followed by writer-ordered
reconciliation. Applying detected changes remains writer-ordered, including
racy rehashes, unreadable subtree retention and ordinary external publication.

Search page rows read authored properties through the shared `page_facets`
producer for selected owners rather than initializing graph-wide query facts.
Exact page-name query constraints select every physical owner from the existing
name claimant and page-position maps; simple, advanced and IR execution use the
same evaluator and page-fact producer. OR and negation remain conservative;
property coercions and used-as-tag retain their global facts. This changes no
stored index, cache, checkpoint format, query membership or save protocol.

A property presence (`(property k)`, `(page-property k)`, TQL `prop('k') is not
null`, any `any`/`every` over `k`'s atoms) narrows the scanned pages the same
way, to the pages the generation's query index lists for `k` (its key -> pages
table, patched per edit; normalized key, so case and `-`/`_` spellings meet).
The table holds every property key except the `tine.type` declaration and the
built-in and configured hidden keys outside `tine.` (`id::`, `collapsed::`),
which still scan every page; so the export-definitions query
(`tine.export`/`tine.share`) visits only the pages holding a definition. The
answer equals the full scan's (`query/exec_key_tests.rs`). A conjunction with
several such constraints (names, an OR of page-anchored branches, keys) visits
the pages of its tightest one, sized from the name claimants and the key's
holder count before any holder is walked, whatever its evaluation order; an
unindexed key never displaces a name. FORMAT 29 discards
older checkpointed tables, which lacked the `tine.*` keys; the body schema is
unchanged. A page-anchored presence query builds no fileless rows: a page
without a file has no properties, so only a name need keeps them (in a
conjunction, a name every narrowing conjunct names).

Unit cost (PC-7, I-25) of the `tine.*` keys in that table: one digest entry and
one posting member per (page, `tine.*` key) pair, whatever the number of
blocks on the page holding it (a 1-block and a 60-block page cost the same);
about 49 B in the uncompressed checkpoint body, about 12 B compressed, and
about 94 B retained (slot sizes plus key and path bytes; persistent-map nodes
not counted). An edit adding or removing such a key changes one pair; it adds
no file, and no transport bytes (the table never leaves the store). The
checkpoint is still written whole, on its own cadence. Measured by
`query/index_checkpoint.rs::tine_key_table_unit_cost` (ignored probe) on the
realistic 10k generator (`scripts/generate-realistic-graph.mjs`, 7,000 pages,
3,000 journals, seed 543, plus one Exports page). That graph has 2 pairs: 103 B
encoded and 234 B retained, against a 2.34 MB encoded index and a 45.3 MB
checkpoint file. With view settings (`tine.view`, `tine.columns`) added to
1,000 pages the graph has 2,002 pairs: 98.8 kB encoded, 24.6 kB compressed
and 188 kB retained (+0.07% of the 142 MB checkpoint body).

Review rule: a new refusal must identify a reachable scenario involving an honest
local user, sync or external editor. Source scans cannot prove reachability;
the reviewer traces the path and records the scenario here before accepting it.

| `transaction.rs::check_orphan_asset::AssetReferenced` | 1 | The published graph still references the asset: an external-editor/sync reference arrived after the orphan listing, or another page uses a file the user just dropped from one block (GH #623). Retain the asset; `tine-ops::assets::trash_asset` returns it as the normal `TrashOutcome::Referenced` result (never an error), and the `trash_asset` command reports `referenced`. A partial reference inventory, including a set-aside file replaced or changed during the read by sync or an external editor, reports an IO failure naming the file rather than granting trash. |

| `transaction.rs::check_orphan_asset::InvalidTarget` | 1 | An orphan-asset action is given a page/config/trash target; refuse without touching it. Ordinary trash remains available for intentional page or PDF artifact removal. |

Launch config metadata and its read failure come from the same bounded read. A second successful read cannot clear the failure while leaving directories taken from the earlier fallback. A repaired config is applied by the existing watched refresh or a reopen.

### Query publication (OG-R3C2)

`Store::publish(PublishDest::{GraphSite, QueryLeaf, External}, emit)` is the one
publication door; its graph-site and query-leaf arms share one stage/commit.
A query leaf is `published-queries/<portable-folder>/`; the shared discovery
predicate excludes the whole directory from pages, watching and graph backups.
Review (`query_publication_destination`) creates nothing, reports collisions and
suggests a free suffix. Commit uses the explicitly chosen name, never reallocates.
Create uses no-replace installation. Replace retires the current leaf into
`logseq/.recycle/<stamp>__previous-publish/previous`, and reports that
path even on success. It preserves whatever legitimate directory arrived between
review and commit; a late install winner remains untouched. Files and directory
entries are synced before install; recovery directory entries are synced before
installing the new leaf. Windows retains the existing directory-sync limitation.
An interruption may leave an unpublished hidden stage; it never exposes a partial
leaf. After retirement the previous leaf remains in recovery, even if installation
has not happened. Callers inspect output/recovery on any post-rename I/O failure.

`tine-render`'s `publish_query` takes attachment names from
`tine_index::Corpus::asset_refs` (the orphan detector's collector), checks each
size through `Store::path_for_os_handoff` before any output exists, and streams
each into the stage with `SiteWriter::copy`, which bounds the copy again. No
attachment is held whole. A file renamed over or removed while it is being
copied is copied whole as opened; one whose length or modification time changes
during its copy, or that is gone or unreadable when its turn comes, stops the
export by name and nothing is published. Static, live and query exports share one Rust default of 1 GiB, which
the app replaces with the device-local Settings limit and the command line with
`--attachment-limit-mib`. A file that does not fit becomes the typed
`AssetBudgetExceeded` naming it (IPC `assetBudget` for query exports); no leaf or
recovery is touched on that refusal. A missing asset is a visible warning.

Refusals defend these in-scope scenarios: imported invalid folder names or output
aliases (invalid destination); an external editor/provider retargeting a stage or
parent (identity mismatch); an honest concurrent instance winning a destination
(create collision); disk failures during emit/sync/rename; and an imported local
asset unexpectedly exceeding the device's chosen disk-work budget. Successful
replacement reporting preserves and reveals concurrent content, rather than
claiming an atomic compare-and-replace that the filesystem cannot provide.

The query fingerprint binds request/query rows and held selected documents.
Explicit destination/replace and device-budget choices do not affect source
membership or content and are excluded from that fingerprint. A separate folder
choice is displayed explicitly and commit never recomputes a suffix. This keeps
og's reviewed-source fingerprint while permitting the master's collision UX.

Unit cost: no per-edit publication records or writes; export emits one staged
file per final output file, plus copied asset bytes. Replace renames the old leaf
once into existing recovery (no copying of old bytes). 1/60-block measured artifact
bytes and files are recorded in the OG-R3C2 receipt; transport per edit is zero.

Unit cost (L9-04, L2-04): ordinary edits are unchanged. Resolving an existing
live conflict adds one durable conflict-trash file containing the reviewed disk
bytes (11 B / 660 B in the 1-/60-block native fixtures). Deleting a conflicted
page adds one durable file containing its local draft (14 B / 840 B), besides
the ordinary deleted-disk-file trash. Each uses the existing no-replace copy:
one payload write and file sync plus directory sync, including created-parent
syncs on first use. Resolve takes its bytes from the host's observed snapshot;
conflicted delete adds one checked disk read under its existing path lock.
There is no new host lock round trip, persisted format or transport record.
Measured by `binding_delete_tests.rs` through the native resolving-submit and
delete boundaries, counting the recovery files and their exact bytes.

## Case-only page moves (GH #609)

`PagePlan::move_file` plans a destination spelling that resolves to its
unique source, but refuses a separately listed destination entry even when it
is a hard link to the same inode (external-editor/sync-delivery collision).
The feature layer plans a RenamePage host operation for title, references
and namespace descendants; config home spelling is its guarded post step.
Identity stays normalized; there is no second page entity for a casing change.
On a folding volume each same-key move first changes the entry, then runs
a content Write at the destination over the source's expected bytes.
Before moving any entry the driver checks clean input and expected bytes
for the write set, its bound view/config, and keeps a
verified old-byte copy in graph trash when the text changes, under the page
path locks and store writer, using the existing durable no-replace recipe.
A later refusal can leave a harmless recovery copy. A
non-drafted driver command moves the entry under its key's path lock,
rechecking clean input, bytes, config and the folded alias. It keeps the
key, held page and queued requests, and moves the spelling and lock handle.
An unsaved-input refusal carries the plan's participant ID and the held
page's current spelling. A conflict fold uses the participant to name
the refused side.
A single-page rename refuses unsaved input; namespace renames keep
their existing flush policy. Several folded entries use this same command
in turn before the shared content operation, which repeats full admission
at the observed destination spellings. The model has no spelling
concept; these commands add no draft kind or model claim.

A case-only destination file that is listed for a different page (its
`title::` names another page) is not a spelling move: the rename planner
refuses it `FileTaken` with that page's name and plans nothing (CM step 2
R14), so the move preflight above never sees it.

The same refusal covers an ordinary rename whose destination a case-folding
volume answers through another listed spelling: renaming `A` to `B` while
`pages/b.md` is page `C`'s refuses `FileTaken` naming `C`, instead of
replanning until `WouldBlock` (scenario: an external editor or sync delivery
left that file there). Which entry occupies a destination is one answer,
`Store::move_occupant`, used by both this planner check and the transaction's
no-replace move guard. It first checks the destination as that guard does
(a valid id inside its area, no ancestor linked out of the graph, the graph
write-target check) and probes nothing otherwise, so an absolute,
parent-relative or out-of-graph destination is refused (`InvalidTarget`)
rather than named (scenario: malformed input, or an external editor or sync
delivery replacing a graph folder with a link out of it). A final symlink is
its own entry and is never followed to the page it points at; only a regular
entry resolves to its listed folded spelling. Cost per destination candidate:
the guard's fixed destination check, one `lstat`, and two more
canonicalizations when a regular entry answers (proof
`crates/tine-store/src/store/move_occupant_tests.rs`,
`crates/tine-ops/tests/cm_merge_rules.rs`
`rename_onto_a_case_spelled_link_does_not_blame_its_target`, and the K
witness `folded_occupant` row on Windows).

Case-only moves first try the existing atomic no-replace primitive on Linux,
Windows, macOS, Android and iOS. Only an already-exists refusal permits an
alias check: the requested destination spelling must be absent from the
directory listing and resolve to the same file as the source (`same-file`:
Unix device/inode, Windows volume serial/file index). For that unique folded
alias, one plain `std::fs::rename` uses the atomic-write path's platform rename
(rename(2) / MoveFileExW with REPLACE_EXISTING). A separately listed entry,
including a hardlinked twin, stays an ordinary collision. After a case move,
a fresh directory listing must contain the destination spelling and omit the
source spelling (NFC/NFD normalization is accepted). The transaction helper
uses undo; the host command retains old content and reports uncertainty
on a move/sync failure, following the new spelling if the entry moved.
The host decides whether it moved from a fresh listing containing the
destination and omitting the source, including when the syscall returned
success but a provider silently kept the source case. It never follows a
spelling solely because rename returned success.
These checks defend external-editor/sync-delivery collisions and a
filesystem/provider silently retaining the old spelling.

A provider that returns success while keeping the old spelling (Android
shared storage, MediaProvider FUSE; GS1, D-20261029-GS1) gets a two-step
move instead of a refusal: the source moves no-replace to its temporary
entry `logseq/.tine-respell/<destination's graph-relative path>`, both
folders synced, then no-replace to the destination, both folders synced,
and the fresh listing check above decides as before. Only that observed
state (source listed, destination unlisted after a successful rename) takes
this path; every other platform keeps the single atomic move. A temporary
entry that already exists refuses, moving nothing. If the second half fails,
the entry moves back to the source; if that fails too, the bytes stay whole
at the temporary entry, the page is absent from both spellings until the
graph is opened again, and the move reports failure (`SpellingIncomplete`,
whose message also says to reopen the graph). When the way back failed, or its
folders could not be synced, the transaction's error says that Tine could not
confirm on disk that the file is back under its old name, beside the first
failure. After a power cut the bytes are then under the old name or at the
temporary entry, which the next launch finishes. That error is an ordinary I/O
failure: never a directory sync failure, which callers read as "the move
happened", nor a collision. The move is not done and the fresh listing decides
as before. The page host's refusal keeps its fixed text, which covers both. `logseq/.tine-*` keeps the
entry out of git staging, the pull and the page index (D-20261029-GT). The
temporary entry is per device; a sync service that carries
`logseq/.tine-respell` to another device makes that device's next launch
finish or trash it (no bytes lost; a running Tine there sees the source's
deletion first, so the page is missing there until its next launch).

**Launch completion.** Each page host launch first finishes such moves,
under the store writer and before recovered drafts resolve their spellings:
each regular file `logseq/.tine-respell/<rel>` moves no-replace to `<rel>`
and is published into the store at once (final-file observation and a
generation move, never left to the watcher), unless `<rel>`'s folder lists
an entry spelling its name exactly or by case/Unicode fold, or the folder is
missing or not a write target; then the entry moves into
`logseq/.recycle/<stamp>__respell__<rel_with_underscores>` and nothing is
overwritten. Empty folders under `logseq/.tine-respell` are removed; a
failure leaves its entry for the next launch and never stops the launch.
Diagnostics count completed and trashed entries
(`caseMovesFinishedAtLaunch`), without names. Proof:
`move_file.rs` `a_provider_keeping_the_old_case_moves_through_a_temporary_entry`,
`a_failed_temporary_case_move_puts_the_source_back`,
`internal_case_transactions.rs`
`an_unconfirmed_way_back_of_a_case_move_is_told_and_is_no_move`,
`a_launch_finishes_a_case_move_left_at_its_temporary_entry`,
`a_launch_keeps_a_temporary_entry_in_trash_when_its_name_is_taken`;
`internal_case_transactions.rs`
`gs1_a_case_move_killed_between_its_halves_finishes_at_the_next_launch`
(process abort between the halves); Android emulator
`git_mobile_tests.rs` `a_pulled_case_only_rename_lands_on_the_graph_volume`.
Unit cost, only on such a provider: per case-only move 2 extra renames and
4 extra directory syncs (plus the folders' creation on first use), 0 extra
bytes written, 0 files left on success, no transport bytes; 0 elsewhere.

For a host move, before the atomic rename, the source is live; after it, original bytes are
live at the new spelling. There is no intermediate Trash-only window or
manual page restoration step. After the host's atomic rewrite, updated
title/reference bytes are live there. Retrying after the rename finishes an
old explicit title in place, through `PagePlan::rewrite_refs` with
`TitleRebind::Own` under the same revision guard; `move_file` onto its own
source names one file twice and is refused (`RepeatedFile`). An I/O failure attempts ordinary transaction undo;
failed undo keeps live or recoverable bytes. Changed directories use the
existing sync policy. The no-replace primitive retains Windows write-through;
the folded-alias fallback uses the same replacement/durability policy as
atomic writes. The existing check-to-rename race with honest external writers
and flag-refusal fallback policy remain.

For the host path the order is entry first, then content. Before the move,
the source holds all original bytes. After the atomic move but before its
directory sync, a process crash leaves whole original bytes at the new
spelling; a power loss may retain either spelling under the existing sync
policy. After sync but before content admission, the new filename holds
the old text. Relaunch indexes whichever spelling survived: the page key
is case-insensitive on a folding volume, so the page stays reachable.
An explicit old title still displays the old name: an ordinary rename from
that name to the intended name completes title and referrers in place via
the existing interrupted-title rebind path. During content, ordinary durable
drafts own recovery; relaunch completes recorded content. After content,
the new filename and text agree. A titleless page already displays its new
filename-derived name after the move; old-case references still reach that
same identity. An unchanged title is always a silent no-op and never
normalizes legitimate case or Unicode spelling, including namespace children.
There is no persisted spelling intent or automatic entry completion,
except a two-step move's temporary entry (above), which the next launch
completes. Home
stays on its old spelling unless both steps succeed; a crash before the
separate guarded config post step can retain old home casing.
Recovery resolves a draft key's leaf to its current disk spelling before
checking that leaf as a write target and acquiring its path lock. It first
checks the original parent, so a folder retargeted while stopped cannot
redirect recovery. Checking the old leaf first would reject a legitimate
case alias and park the draft at an unwritable spelling.

| Host crash boundary | Relaunch and ordinary recovery |
| --- | --- |
| After move sync, before content drafting | New filename and original bytes. An explicit old title permits old → intended to complete title/referrers in place. A titleless page already displays the new filename name; old-case links still resolve, and unchanged confirmation does nothing. No automatic reference-case repair is promised in this gap. |
| During content after a durable draft | Draft keys retain their identity but resolve to the moved disk spelling; normal guarded saves complete the recorded content on relaunch. If an explicit title still displays old, old → intended is an ordinary retry; unchanged confirmation remains a no-op. |
| Two-step move (GS1), after the first half | Whole bytes at `logseq/.tine-respell/<rel>`; the page is absent from both spellings until the launch completes the move to `<rel>` (or trashes the entry if that name was taken meanwhile). |
| Two-step move, after the second half, before its sync | A power loss keeps the temporary entry or the destination; launch completion handles the first, the second is the moved page. |
| Two-step move, a second instance launching between the halves | Its launch completes the move; this instance's second half then fails, and the fresh listing showing the destination counts the move as done. |
| Between namespace entry moves | Mixed entry spelling and original content until content begins. With an explicit old parent title, retry old → intended rebinds moved titles and moves remaining entries. With a titleless parent already moved, it displays the intended name and unchanged confirmation is a no-op; remaining children require individual renames. Move order follows sorted paths (the parent first with triple-lowbar; a child can precede it with legacy `%2F`). |

Pure entry moves lose no bytes at either name and use the existing sync
recipe. Content pays the normal HostOp draft/publication cost and retains
the same old-byte trash copy as the transaction rename. No new draft record
or transport is needed. One refusal answerer (`spelling_refusal`) separates
pre-move refusals from post-move failures: while no directory entry has moved,
clean pre-move refusals (`Changed`, `Unsaved`, `Busy`, `Refused`) return as
themselves so `host_write::operation` replans or surfaces them, CLI maps them
to `stale`/`unsaved`/`page-busy`, and `git_pull` holds (`pull-held`). Once any
entry has moved, or if a move attempt fails unconfirmed (I/O, sync, two-step
move error, or a late/ended/post-start-withdrawn wait), every failure —
including a later content admission refusal — reports `SpellingIncomplete`: the
file name may already be changed; the text change is not confirmed. Save or
discard pending edits, then rename again to the intended name; if already
displayed, check the text. No user text is lost: the entry move preserves all
bytes,
old bytes have trash custody before replacement, and content uses the normal
draft and guarded save path. Case-sensitive moves keep their ordinary drafted completion
message, including when their names differ only by case.

Transaction-helper unit cost: one namespace rename instead of two for case-only moves; no staging
directory, added payload copy or retained record on success. If content changes,
the existing rename old-byte trash copy remains O(page bytes), on both 1-block
and 60-block pages; no sync transport. Process-abort tests exercise before
rename, after rename and after rewrite; Linux fault injection exercises the
folded-alias refusal, plain rename and failed spelling post-check. Actual
folding-filesystem platform runtime proof remains separate. The retained
payload test measures 10 B live plus 10 B old for 1 block and 600 B live plus
600 B old for 60 blocks, with exactly one old-byte copy and zero staging copies.

## Rename publication work (GH #623)

A non-page transaction's final publication indexes its plans and undo records
once and matches each observed file only against its records. A host reference
rewrite parses the changed document once when it publishes; there is no
old-document serialization/parse comparison. Failed transactions and external
bytes keep ordinary reconciliation. The revision observations,
publication error reporting, path locks, ordered writes and undo remain the same.
`rename_cost.rs` checks changed-document parses at the literal feature/store
entry. A rename now publishes through the page host (step 3b), so its linear
publication work is the host's (REVIEW-3b-P2b R5): per page publication, the
reply slots and running orders examined (`Order::published`); per index
publication, one probe; and per wake of the caller waiting for the operation's
witnesses, a count comparison plus the host's stuck pages (conflicted, or past
their third failed save, kept by `Progress::reconcile`), never a rescan of every
answered page. `rename_cost.rs` bounds these `host_publication_probes` at
12 per written page for 8 and 64 referrers (measured about 5). A host step's own
scheduling follows what changed (M4): `Progress::reconcile` visits the pages
whose buffer or live logical draft changed since the last step and the pages
its new events name; the draft index is kept per page; the operation worker
locks only the pages its current draft file names. Proved envelope: a
rename's host work through its cleanup is linear in its pages for each counted
primitive (reconcile visits, draft records, save, draft and retirement
candidates, worker keys, Book) at 100, 200 and 400 referrers against fixed
per-page constants, and an edit's reconcile, draft-index and worker work does
not grow with the pages the window holds (`rename_cost.rs`
`rename_host_work_is_linear`, `host_edit_cost.rs`
`an_edit_among_many_held_pages_visits_what_changed`). That test measures with
the background watcher stopped: when the watcher's cycle falls between the
save's rename and its publication (the machine's load decides), its echo of the
save reaches the host as one more observation round (measured once: two more reconcile and six more worker-key visits at 400
held pages), so an exact count cannot include it. Named remaining
dimensions, walked per step and not bounded by these proofs: the window's
subscribed pages S (retirement candidates per poll, quiet notices per
collection), queued requests Q (checked per retirement candidate), surfaced
draft errors E (checked per visited page). The frontend matches touched paths against loaded
pages once; it still reloads only clean rewritten pages and discards moved pages.

Unit cost (step 3b P2b, a single page's rename through the page host, Q-P2b-2;
re-measured after RENAME-COST 2026-10-11 and flat `.recycle` D-20261218-TRL): the 1-/60-block referrer fixtures
write 4 files and 320/4,157 bytes with 14 syncs for the rename itself (the paired operation
draft adds 5 bytes: escape, tag, pair count and two indexes; a 60-block source writes
1,915 bytes; the flat `.recycle/` custody payload prefix adds 15 bytes to the custody marker so legacy bare payloads keep resolving to `logseq/.tine-trash/pages/`, and removes one trash directory level), with no added sync, launch read or listing; the check of the new page adds
one read per removed source: the operation draft, the
referrer, the destination page and the source's custody marker (16 before
RO3 (a), which stopped syncing the trashed source's data). The probe counts 18: one more is the
host launch's draft sync, and three are the fresh graph's first deletion creating the trash chain
and the custody directory (each created directory's parent sync, counted since 2026-10-21). On
Windows the custody marker is not written, so a rename writes 3 files and 204/4,041 bytes and counts 15 syncs
(measured with markers forced off on Linux; the counter counts each sync call, and Windows'
directory syncs are no-ops). The
referrer's old and new payloads are each written once into the operation
draft, and the new one into the page (three payload copies). Each extra page
of an operation adds one file (its page) and two syncs (the file and its
directory). The operation draft retires whole after the operation's last
publication: one unlink and one draft-directory sync, with no per-page draft
copy, unless a text of it still waits for the user then (that text is copied
out first). Measured by
`rename_cost.rs` with every host write, byte and sync counted at the `HostIo`
seam (`page_host/production.rs`, `cost_counters`). No transport bytes.

### Rename reads (GH #623, QF3b)

A rename opens each rewritten referrer five times: the planner's read,
PagePlan's base-revision stage, the host admission load, the final comparison
inside `PreparedWrite::publish_if`, and the publication read. The planner names only
the renamed page's own files (`WholeGraph::inventory(InventoryScope::FilesAtOrUnder)`), not the
whole-graph inventory. It queues each unmoved, marker-free referrer with
`PagePlan::rewrite_refs_prepared` and the old/new text already selected by
`RenamePlan::pages`; unchanged non-title referrers queue nothing. The shared
`tine_names::refs::rename_rewrite` supplies the prepared text. A moved,
marker-free page's rewrite is proposed once from the rename's read and queued
with its move (`PagePlan::move_file` with `MoveRewrite::Prepared`); the move's preflight rebinds
the own title (which depends on the destination) from that proposal instead
of walking the page again. The plan's steps share one `Arc<RenameMap>` (no step copies it), and preflight matches a moved
page's own title through a per-map index built once, so a K-child namespace rename does O(K) map work, not O(K^2). Marker-bearing pages are asked of `rename_rewrite`
directly, since a marker-bearing file must not be queued before the planner's
VCS-marker skip. Preflight still stages the file against the expected revision
and reuses the kept bytes or proposal only when the staged bytes are
byte-identical to the prepared old bytes, the filename format is unchanged
and (for a move) the source and destination have the same syntax, and its
certificate checks; otherwise it recomputes; the read-only Org and VCS-marker
refusals and every move check run on the staged bytes either way. A changing reference
rewrite has no separate stage-2 read: the final pre-rename guard compares the
same file with the same baseline and refuses a mismatch as the same conflict
(external-editor or sync race), after writing only a temporary file.
Publication names the page from the bytes it read, and the name index reuses
that entry unless the transaction changed a build-relevant `config.edn` setting. The own-write stamp
takes its metadata from the publication read's handle; the watcher re-hashes
the file only when a later `symlink_metadata` differs from it, and a racy
stamp is reread on the next poll as for every other file.
The watcher's re-reads of an operation's own writes (the racy re-read,
storage spec §5.4, and on Windows also the echo event's path-scoped diff)
are an accepted cost, on the watcher thread after publication: once the
watcher settles they are at most twice the files the operation wrote plus a
small constant (measured on 31 written pages: one read each on Linux when one
watcher cycle takes all their echoes, two on Windows; two on Linux too when
the echoes straddle two cycles, as under host load: the echo's cycle, then
the one full diff the operation's own directory event forces while the
own-write stamps are still racy). They are linear in the files written and do not grow with the
graph (D-10). An echo of a page the host still holds is forwarded to the
host, which re-reads it as an owed observation (§5); that read has the same
cause and the same bound, whatever thread makes it. The exact publication
comparison (`rename_io::rename_publication_reopens_no_referrer`) stops and
joins the background watcher before measurement. A forwarded removal echo
can make the host's unchanged-observation publication stamp the absent
source again (`Bridge::index` → `note_own_observed`): it has no successful
whole-file read to bill as `observation_reads`, and its stamp is not made
on the watcher thread, so `stamps_by_path` alone does not isolate publication.
M3-1 adds one post-directory-sync identity probe per written referrer, so the
publication bound is now two metadata stamps per referrer: that probe and the
existing own-write check at its later boundary. Payload read/hash bounds are
unchanged. The separate live
echo check (`rename_io::rename_watcher_echo_cost_is_linear_in_written_files`)
retains 60/600-page graphs and the same watcher read/stamp bounds.
The live-watcher rename cost tests measure through an acknowledged drain
(`PageHost::quiesce_for_tests`,
`watch/test_drain.rs`; REVIEW-3b-P2b-2 N3, REVIEW-3b-P2b-3), not through quiet
counters: each drain request writes its own sentinel, named by the request's
id, after the operation's writes; it reaches the watcher behind their
notifications (one watch delivers in order; checked on Linux and hosted
Windows), and the watcher acknowledges the id the sentinel names only after
the cycle that drained them has reconciled, store writer included. A late or
duplicate notification of an older sentinel acknowledges only that older
request. A sentinel written before the watch was registered (a drain
requested while a loaded host was still starting its watcher, or across a
re-install) raised no notification: the installed watch adopts it and
answers it only after a full diff that began after it. A due racy follow-up
runs first, and then the host has no owed
observation, page, job or request left. A lost sentinel fails the test; a
watcher blocked on the writer is never declared drained, nor is a drain
answered by an older sentinel
(`n3_a_watcher_blocked_on_the_writer_is_not_drained`,
`n3_an_older_sentinel_does_not_acknowledge_a_newer_drain`,
`n3_a_late_notification_of_a_completed_drain_acknowledges_only_it`,
`a_drain_requested_before_the_watch_is_installed_is_answered`). The
tests bill publication only for the operation's own reads, and bound the
settled re-reads separately: the watcher's (`watcher_reads`,
`watcher_stamps_by_path`) and the host's re-reads of forwarded echoes
(`observation_reads`, at most the files written plus a small constant).
The same holds for files someone else delivered (a sync tool, an external
editor; REVIEW-3b-P2b R4(b)): the racy rehash is linear in the files changed
or delivered within the racy window, not in the graph. An aged unrelated file
is not reread, and each delivered file is opened a bounded number of times per
delivery (measured on Linux: its reconciliation's whole read and two preamble
opens, then one racy rehash once its stamp leaves the 2 s window; one by-path
stamp), after which the settled watcher reads nothing. `racy_delivery_cost.rs`
pins four opens per delivered file plus a constant, the same count on 60 and
600 pages, and none once settled. A delivery that leaves the whole graph fresh
(a first sync) rehashes each of its files once. An edit's publication reads and
stamps the edited page only, on aged and freshly delivered graphs of 60 and 600
pages alike (`host_edit_cost.rs`, R4(a)). That exact publication-path
comparison stops the background watcher before measurement: process-global
counts must not include its racy rehashes or forwarded save echoes at a
load-dependent point in the window. The live watcher's cost remains measured
separately by `racy_delivery_cost.rs` through its acknowledged drain.

Unit cost: unchanged bytes, files and syncs per edit (22/1,320 bytes on the
1-/60-block fixtures, one temporary file and two syncs per referrer); per
rewritten referrer four whole-file opens instead of eight and one metadata
stamp, no preamble open and no own-write re-hash, measured by
`rename_io.rs` cost counters; no persisted record or transport bytes.
