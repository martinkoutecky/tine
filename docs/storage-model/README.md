# Tine's storage model: specification, Quint models and Lean proofs

This directory holds the formal model of how Tine saves your pages, the evidence that the model keeps its
guarantee, and the scripts to check that evidence yourself. It covers the part of Tine that owns page buffers
and every file write: saves, drafts, crash recovery, external edits, page rename and delete, and one general
host operation. It does not cover the UI, search, or how fast text is saved.

- [`spec/`](spec/): the prose specifications. `SPEC-s2.md` is the base design; `SPEC-s3.md` extends it with
  rename, delete, `load`, the rename write order and the host operation (it explains the model through s3.3
  and records the s3.5 guard change; s3.4 is described in the model's header comments and the lineage table
  below). Each starts with a short publication note.
- [`quint/`](quint/): the [Quint](https://quint-lang.org/) models, one file per version, the scenario files,
  and the runners (`sweep.py`, `cons.py`, `run.py`). **The Quint model is the specification**; the prose
  explains it, and where they differ, the model wins.
- [`lean/`](lean/): a Lake project with the [Lean 4](https://lean-lang.org/) transcription of the models and
  the proofs. `src/Headlines.lean` states every headline theorem quoted below.
- [`replay/`](replay/): the Quint-versus-Lean outcome replay, the evidence that the Lean copy behaves like
  the Quint model.

**Where this stands (s3.5 safety proof, with the s3.6 supplement below).** In the Lean proof, the three safety properties of the
s3.5 model of 2026-10-14 (the whole guarantee, `orderHolds` and `renameResolves`) hold in **every reachable state**, for
any number of pages and for every race profile (`Storage35.all_targets_reachable35_11`; exact scope and what
it does not cover below). Each Lean round (the s2.1 rebuild aside) was rebuilt, audited and replayed by an
independent verifier, and this package rebuilds from a clean checkout. The proof is about the abstract model. That the Lean copy equals
the Quint model is checked by replay, not proved, and that the shipped code follows the model is checked by
conformance tests, not proved (see "The trust gaps"). Beta code from 2026-10-15 (og `490465a70`, after
0.8.0-beta.1) is tested against s3.5; the 0.8.0-beta.1 release was tested against the older s3.3 model. For
the code, the claim is the conformance-test claim only.

## The guarantee in plain language

The model has a window (the editor, which sends typed text with the version it was typed on) and a backend
(which holds every page buffer and does all file I/O). A save is a guarded publish: write a temp file and
fsync it, check that the file still holds exactly the bytes the buffer is based on, rename, fsync the
directory. A page that is not safely saved is *at risk* and has a draft in app data. Launch restores every
draft before anything else touches the page. Against this, the model allows at any moment: app crashes,
window reloads, power cuts (which may undo anything not yet synced), graph switches, and other programs
writing, creating or deleting files, durably or not.

Under the assumptions below, the guarantee (`guarantee` in the models) says:

- **A, no loss.** The newest text Tine acknowledged for a page (by a published save, a durable draft, an
  applied move, or a page operation) survives any crash, power cut or graph switch: it, or a newer text Tine
  wrote, is at the page's path or in the draft store.
- **B, unsaved is never replaced.** A background step never replaces or drops a buffer holding text that is
  neither acknowledged nor equal to what is on disk.
- **B′, what the window sent is taken.** The window's text is replaced only once the backend has it.
- **C, no blind overwrite.** A Tine write replaces only the bytes its guard check found.
- **G, no overwrite of unseen changes.** A Tine save never replaces file bytes the user was never shown,
  unless Tine wrote them itself, across crashes too.
- From s3 on: **deleted bytes reach the trash** (`trashed`): bytes a Tine delete removed are at the path or
  in the graph's trash, across power cuts; and every page a rename or delete changes is drafted and covered
  by A, B and G like an edit. From s3.2 on the models also check **`orderHolds`** (while Tine runs, a
  rename's old page is removed only after the new page and every rewritten link are safely on disk) and
  **`renameResolves`** (a renamed page keeps a file at one of its two paths). In the Lean statements of
  s3.4 and s3.5, "the whole guarantee" (`guarantee`) is A, B, B′, C, G, the accepted non-losses and `trashed`;
  `orderHolds` and `renameResolves` are separate predicates, and the joint theorem
  `all_targets_reachable35_11` states all three.

The SB1 **s3.6 supplement** (`quint/storage-s36.qnt`) restricts ordinary
creating `flush` admission when another path claims the logical name. Input
submission stays admitted. A refused physical attempt never publishes; input
retention is checked separately against a risk-marking/draft endpoint. A claimant arriving after admission still relies on
the production owner check. This adds no permanent global uniqueness or native
check-to-call race guarantee. `MNC` bypasses the new guard and is caught before
publication. The s3.5 files, invariants, bounds, mutants, full-state replay and
Lean theorem retain their original hashes and scope; no s3.6 Lean proof is
claimed.

s3.6 also has `recordFirst(p)`: an unsaved page may be put at risk, and so
drafted, before its own save. The host does it when the page's record holds an
older text, or the text waited behind a slow save. It permits and never
requires, so `flush` is unchanged. `ownRecordFirst` pins a kill during that
save (the newer text is recovered), `ownSaveWithoutRecord` and
`ownSaveWithoutRecordPublishes` a save with no draft store. What launch does
with an interrupted save's file is outside the model, which has no such file.

And s3.6 has `later`: the pages whose file was written after their newest draft
was, as the two files' dates tell the host. `launch` gives such a page an unknown
base when its file holds the draft's base again, so the draft's text is offered
and not saved by itself. `ownOlderRecord`, `ownOlderDeletion` and
`ownRecordNotSaved` pin the three outcomes; the mutant `MLR` ignores `later` and
overwrites the later save. This changes one old outcome:
`qOldDraftAfterStaleCrash`, where another program puts the draft's base back
after the draft, now waits for the user instead of saving. The dates themselves,
and what makes one wrong, are outside the model. The Rust oracle `page_state`
stays the s3.5 transcription; the host's conformance driver adds this one rule
to its launch (`conformance::Oracle::launch`), from the physical ledger's dates.

And in s3.6 a text's save reads its file back: `dirSync(true)` (Published) needs
the path to hold the save's bytes, else only `dirSync(false)` (Uncertain) is
possible, and the next `observe` makes the page a conflict. `ownReadBackOther`,
`ownReadBackOtherConflict`, `ownReadBackOtherKilled`, `ownReadBackOtherTyping`,
`ownReadBackSame` and `ownReadBackBase` pin the outcomes; the mutant `MRO` does
not compare and loses the text. The guard only removes behaviours. Two old
scenarios, `qDeleteBeforeReply` and `qExternalBetweenRenameAndReply`, end their
save Published over another program's change in s3.5; s3.6 refuses that step, and
its scenario file takes the Uncertain one. The host's conformance driver already
took that step for such a write (`conformance_step.rs`). s3.7-gitpull does not
have this rule or `later` yet.

**What was typed on an older text** has a model of its own,
[`quint/plain-join.qnt`](quint/plain-join.qnt): one page of the host, its window,
and programs that write its file, also in two pieces; a send, its application and
its answer are three steps. `./plain-join.sh` in `quint/` runs it. A window names
only versions whose text it had (`named_`), nothing typed is gone, what a program
wrote stands, and half a text takes nothing off the page (`halfIsNoSide`). With the
window's rule of before (`oldWindow`), half a text as a side of the join
(`takesHalf`), no wait for a program that is still writing (`noWait`) and each other
part taken out it fails, and so it does for a host with two windows (`twoWindows`),
which Tine does not have. The model also says what could come after: joining a file
that another program changed under unsaved text (`source`, `again`, `carried`). The
code does not do that; such a file is a live conflict ("Live conflicts" in
`docs/storage-contract.md`). The join itself is a set of lines here; its rule is
`docs/block-text-model/lean/Join.lean`.

`replay/replay36.py` exports 36 semantic endpoints from actual Quint ITF tests
(nine scenarios in four profiles). It hash-links both the model and scenarios
to `s36-policy.json`. The new native binding tests use its base-profile
creation endpoints, actual title/twin/unreadable claimant arrival, refusal,
physical draft scans and departure/retry. The G3 test replays five progress
journeys in all four profiles through the real driver and default `Progress`,
without manually pumping saves or drafts: save, conflict draft, failed-save
draft, draft refresh and three dirty pages. It compares the physical page and
stable maps, buffer/base/conflict/risk/typed state and physical durable draft
bytes/base/current version at bounded checkpoints. It is semantic endpoint
replay, not full-state stepwise refinement of every scheduling interleaving.

G3 assumes weakly fair driver scheduling, advancing time, finite input and
interference, released locks and successful draft I/O. Each checkpoint allows
5 seconds wall time and at most 10,000ms virtual-time advance. `MPD` deliberately
starves the scheduled `draftSync` witness; `mMPD` fails its unchanged durable
endpoint. Neither this bounded evidence nor the wakeup regression proves OS
fairness or unbounded temporal liveness. Linux is the recorded execution
platform; other target runtime acceptance remains separate.

Reproduce the supplement with `python3 docs/storage-model/replay/replay36.py --check`
and `python3 docs/storage-model/quint/cons36.py`, then the s3.6
`sweep.py` (`QNT=storage-s36.qnt SCEN=scenarios-s36.inc`) and the unchanged
s3.5 suite. `cons36.py` compares every old scenario under every old mutant in
every profile, allowing only the differences it names: the newly refused
creating flushes, the older draft that is offered as a question
(`qOldDraftAfterStaleCrash`), and the two saves named above. Detailed ITF, comparison and mutant logs live in `artifacts/sb1-model/`.

**Accepted, not losses** (SPEC-s2 §5, SPEC-s3 §3):
- R1: another program writing a file between Tine's guard check and its rename. Where a page replace is an
  ordinary rename (see the storage contract), its text is overwritten. No portable OS mechanism closes this window.
- R3: a weak filesystem that reverts a save it acknowledged, on a power cut.
- An external write after Tine's published save (it wins).
- Text Tine never acknowledged: unsent input lost by a window reload, a renderer crash or an OS kill of a
  foreground window (the client sends within 1 s of typing, `client.ts` `SEND_MAX_WAIT_MS`; hiding a window
  flushes first), and text the backend accepted but had not yet saved or drafted when the whole app crashed. Also three narrow cases of text the user saw but Tine
  never acknowledged as durable, reverted by a power cut (SPEC-s2 §5 lists them).
- A duplicate left by an interrupted move: the moved text may end up in both places, never in neither.
- A refused discard still drops the unsent input it was asked to drop.

**Assumptions** (SPEC-s2 §4.7–4.8): the filesystem's rename is atomic, and after a power cut a file holds
either its old or its new bytes, never a torn mix; the draft store is durable (atomic, checksummed, synced);
page texts are opaque values compared by equality. The claim is made for ordinary local filesystems (the
"strong" profiles); other stores (Android/iOS document providers, network drives, stores without atomic
replace) run the same code on a best-effort basis.

**Race profiles.** Every check runs in four profiles: `base`, `R1` (adds the race above), `weak` (adds R3),
and `all` (both). In the Lean theorems the R1 and weak switches, and whether crashes and power cuts occur,
are four independent arbitrary booleans.

**What is not modelled:** progress (how soon text is saved; the implementation's obligation is about one
second), torn or in-place writes, document-provider semantics, finding every page that refers to a renamed
page and computing the right rewrite (the model takes both as arbitrary inputs), and anything about the UI.
The binding-level conflicted-delete recovery copy is also outside the model:
an existing file uses a clean disk-based plan, while an already absent file
answers Applied after staging and checking recovery, without `delete_checked`
(see SPEC-s3's D4 exception).

## Version lineage

| Version | Date | File (SHA-256 prefix) | Scenarios (prefix) | What changed |
|---|---|---|---|---|
| s2 | 2026-10-08 | `storage-s2.qnt` (`1c319429`) | `scenarios-s2.inc` (`f6efe526`), 88 | Base design: buffers, guarded saves, drafts, moves, launch recovery. |
| s2.1 | 2026-10-09 | `storage-s2x.qnt` (`b0b9322f`) | `scenarios-s2.inc`, 88 | One fix: a file read is applied even when it equals the last read (SPEC-s3 §1a). |
| s3 | 2026-10-09 | `storage-s3.qnt` (`baaaeab4`) | `scenarios-s3.inc` (`b446ab25`), 120 | s2.1 plus page rename (with reference rewrite) and page delete. |
| s3.1 | 2026-10-09 | `storage-s31.qnt` (`614f82a8`) | `scenarios-s31.inc` (`4b4e2720`), 143 | `load`: operations act only on pages the backend holds. |
| s3.2 | 2026-10-10 | `storage-s32.qnt` (`1e6ec36c`) | `scenarios-s32.inc` (`92a75904`), 159 | A rename's write order while Tine runs (gates; `orderHolds`, `renameResolves`). |
| s3.3 | 2026-10-11 | `storage-s33.qnt` (`353162e9`) | `scenarios-s33.inc` (`033fc5b7`), 177 | `opApply`: one general host operation that later features reuse. |
| s3.4 | 2026-10-13 | `storage-s34.qnt` (`ddcc4332`) | `scenarios-s34.inc` (`b322d41b`), 191 | Name-slot admission: a new page cannot take a name another file already claims. |
| s3.5 | 2026-10-14 | `storage-s35.qnt` (`7ebed877`) | `scenarios-s35.inc` (`9200a284`), 194 | A cancelling Discard of a rename's destination restores the source's text only when the source is still held (s3.4 also rewrote a retired, unheld source's buffer; no disk, draft or trash effect, all targets held). Three lines changed, one mutant (`MRH`) and three scenarios added. 2026-11-29 (`aae06e7e`): an edit save's check and rename are one host step, so between them only the rename, its failure, other programs' writes and claims, crashes, power cuts and the window process move (`PUBLISH_STEPS` in `commit`). The condition only removes behaviours, so every state it reaches is reachable without it and the s3.5 Lean theorems still hold; the scenarios and the 57 mutants are unchanged. 2026-12-26: text typed on a page whose deletion is not finished is typed on no file (`submitTo`; mutant `MTypedOnOld`, guarantee tag `D-overwrote-deleted`), in s3.5, s3.6 and s3.7. This adds behaviour, so the s3.5 Lean theorems are about the model before this change and do not cover it. |

Since 2026-12-26 the current s3.5, s3.6 and s3.7-gitpull Quint models have one
rule for a rename or merge that a crash cut off, and no paired recovery. `launch`
decides about each such operation, oldest first, before anything touches a page
(`settleOp`), and writes nothing. Where every new page's file holds its text, or
its place is still as the operation found it (or cannot be read), the operation's
gates, versions and drafts are back and the ordinary steps go on: `flush`,
`check`, `rename`, `dirSync`, and the same actions again after a failed write.
Else it stops: the old pages and their links stand, a new page's text is dropped
only when the old page's file holds the same text and otherwise waits as unsaved
text, and the operation's record goes.

A page belongs to one record (`absorb`): an operation that takes it over takes it
out of the older one.

Every operation has such a record (`ops`), most of them without a move. A page
one of them makes without an old page is asked the same question by itself
(`mayWrite`, `made`, `restoredBase`): written where its place is as the operation
found it, else unsaved text. It stays in an operation's record until it has a
file. Any other text for a page without a file waits. A record that owes no save
leaves whole when one of its pages has nothing more to record.

`launchUnread` is a start that cannot read some pages. `settleStep` is a random
driver for renames, starts, failed writes that work later, and an unwritable
recovery folder (`draftStore`), checked for the guarantee, `orderHolds`,
`renameResolves` and the record invariants. A discard names a version
(`upDiscard`): for another one it decides nothing. New mutants: `MSettleDrop`, `MSettleBlind`, `MSettleAny`,
`MSettleLinks`, `MSettleForgetsOld`, `MNewPageSaves`, `MGiveUpOne`, `MTypedWaits`,
`MMadeWaits`, `MMadeBlind`, `MMadeForgotten`, `MMadeOnce`, and for the three faults
a writing start had: `MFailEnds` (a failed write ends the rename), `MNotBusy` (a
second rename may start beside it), `MTwoRecords` (a page stays in two records).
`carried` names, from its start, the new page of each old page; whatever takes the
old page's file away, its removal or text typed on it, looks at that page first
(`check`): `MTypedNoLook` skips the look for typed text. Another new page's text goes
with a given-up one, or at a start that stops the operation, only while its old page
still has its own text (`keeps`): `MGiveUpGone` takes a missing file for one that holds
the text, `MGiveUpTyped` overlooks text typed there since, `MKeepsNew` compares the old
file with the new page's text, which an operation may have changed. A page changed
meanwhile is left to the running order: `MStartSkips` lets the start keep it without a
question. Whether an operation with moves still owes a
save, its gates say (`stillWrites`): `MGivenUpOwes` works it out from the pages again,
and a rename given up comes back once something is typed under its old name. An
operation that a start stops has no moves any more: what else it makes is still written.
The Rust oracle has the same rule (`page_state/settle.rs`) and the same random
search (`random_renames_and_starts_hold_the_guarantee`).

The Lean proof is about the earlier s3.5 revision, with its paired recovery;
the rule above has no Lean proof. The historical s3.5 replay against `Storage35`
uses the model and scenarios from revision `8f50fd330`.

Every s3.x model behaves exactly like s2.1 on runs that use none of the page operations (checked by
`cons.py` for each version, and proved in Lean for s3, s3.1, s3.3, s3.4 and s3.5). s3.3 adds to s3.2 and
s3.4 adds to s3.3 without changing existing actions; s3.5 changes only the one guard above (checked: all 191
s3.4 scenarios give the same outcome in every profile and under every mutant, 152 cases, 0 differences; proved
in Lean on runs that do not take the changed branch, `Storage35.compatible_runs_exact34_10`). s3.1 and s3.2
also tighten the s3 operations (held pages, the rename order), so they are not extensions of s3 in that sense. Full SHA-256 sums
are in [`quint/SHA256SUMS`](quint/SHA256SUMS), which the assumption-ledger meta-test checks against the
files. The published s3 is `baaaeab4`; the file has hashed `141f5698` since commit `a3f933103` added a
four-line comment pointing to SPEC-s3's JJ6 note (no model text changed), and the list names the file as
it is. Note that inside `SPEC-s3.md`, `storage-s3.qnt` names the
s3.2 model (its publication note explains the mapping).

## Status: what is checked and what is proved

"Scenarios" are hand-written runs, each with assertions, executed in all four profiles. "Mutants" are
deliberately broken variants of the model; each must be caught by its own scenario failing an assertion.
Every Lean result below, except the s2.1 rebuild, was rebuilt and audited by an independent verifier (a
separate model run with its own fresh build); the verdicts are summarised, with their limits. The verdict
words "Complete" and "Partial" are the verifiers'; nothing here is claimed beyond what they accepted.

| Version | Model checking (Quint) | Lean proof | Shipped code |
|---|---|---|---|
| s2 | 88 scenarios pass in all 4 profiles; 19/19 mutants caught. Also, superseded by the Lean proof: inductive invariants checked with Apalache at 2 pages × 13 texts plus a handwritten cutoff argument, both independently verified. Bounded TLC runs were supplementary and are not part of the claim. | **Complete.** The whole guarantee holds in every reachable state, for any number of pages, texts 1..T, every profile (`Storage.guarantee_positiveTexts`, `Storage.noLoss_positiveTexts`). Verifier: accepted, 0 findings. Replay: 2,024 outcomes equal. Non-vacuity: six mutants reach kernel-checked real losses. | Superseded by s3.x. |
| s2.1 | 88 scenarios pass in all 4 profiles. | **Rebuild, not separately verified.** The s2 proof rebuilds unchanged against the s2.1 transcription (recorded in SPEC-s3 §1a, and rebuilt again for this publication; see "s2.1" below). No separate verifier report. | Superseded by s3.x. |
| s3 | 120 scenarios pass in all 4 profiles; 27/27 mutants caught; on old-only runs identical to s2.1 (0 differences); random simulation 4 profiles × 5,000 runs × 60 steps, no violation. | **Complete** for texts T ≥ 2 (the initial disk holds two texts; a modelling artifact): `Storage3.guarantee_positiveTexts6`. Conservativity: old-only runs are exactly s2.1 runs, finite and infinite. Deleted bytes reach the trash: `Storage3.trashed_reachable`. Verifier: accepted, no findings. Replay: 3,720 outcomes equal. | Superseded. |
| s3.1 | 143 scenarios pass in all 4 profiles; 27 mutants caught (in `weak`/`all` MTS is not caught because those profiles allow the trash revert it causes; the sweep checks it in `base`); conservativity vs s2.1 80 cases × 88 scenarios, 0 differences; simulation 4 × 5,000 × 60, no violation. | **Complete** (superseded by the s3.5 proof): `Storage31.guarantee_positiveTexts7`, any P ≥ 1, T ≥ 2, every profile; old-only runs equal s2.1 runs (`no_new_actions_are_s21_runs7`, infinite versions too); `load` is reachable and enables a delete (non-vacuity). Verifier: accepted; two low documentation notes, no proof defect. Replay: 4,433 outcomes plus 572 for the heldness mutant, and 804 complete-state observations, all equal. | Superseded. |
| s3.2 | 159 scenarios pass in all 4 profiles; 32/32 mutants; conservativity vs s2.1 23 cases × 88, 0 differences; simulation 4 × 2,000 × 60 with `guarantee and orderHolds and renameResolves`, no violation. | **Partial.** Proved: the s3.1 guarantee holds on every run without a full rename (`Storage32.noFull_guarantee8`, which derives, not assumes, s3.1 reachability). **Open:** the guarantee, `orderHolds` and `renameResolves` on runs with full renames. Verifier: partial theorems accepted. Replay: 5,724 outcomes equal. Known model defect (low, verified): the two-page Discard's restore step also fires on an already retired, unheld source page and rewrites its unheld buffer; no disk, draft or trash effect and all targets hold on the trace; the fix (add `held` to the guard) is s3.5. | Its order is implemented (0.8.0-beta.1). |
| s3.3 | 177 scenarios pass in all 4 profiles; 36/36 mutants; additions only relative to s3.2; simulation 4 × 4,000 × 60 with all three invariants, no violation. | **Partial.** Proved: runs without `opApply` are exactly s3.2 runs, and old-only runs exactly s2.1 runs (`no_opApply_runs_exact_s32_8`, `no_new_actions_are_s21_runs8`); `orderHolds` and `renameResolves` on runs with no full rename and no designated move (`noMove_order_resolves8`, vacuous about moves); one-step `opApply` lemmas, including that one admitted step preserves the guarantee **given** it held before (`apply_guarantee8`). **Open:** the guarantee, `orderHolds` and `renameResolves` over all reachable s3.3 states. Replay: 7,080 outcomes and 8,624 complete-state observations equal. | **The model the shipped code is tested against** (0.8.0-beta.1 and current Beta): the save engine's conformance tests replay all 177 scenarios in each profile, in lockstep. |
| s3.4 | 191 scenarios pass in all 4 profiles; 37/37 mutants; conservativity vs s3.3 over all 177 old scenarios, every mutant in every profile (148 cases), 0 differences; simulation 4 × 4,000 × 60, no violation. These come from the modelling run's receipt (scenarios, mutants and conservativity were also rerun for the first publication); no independent review of the Quint side. | **Partial** (round 9; verifier: accepted, no new defect, "a public assertion that the whole shipped/current-model guarantee is proved would exceed these results"). Proved over every reachable s3.4 state: `orderHolds` (`Storage34.orderHolds_reachable34_9`, also for s3.2 and s3.3); the name-slot admission (`name_slot_history9`, `apply_no_claimed_create9`); the trash conjunct (`trashed_reachable34_9`) and version bounds; exact conservativity (runs without `extClaim` are s3.3 runs, without `extClaim` and `opApply` s3.2 runs, old-only runs s2.1 runs) and that every reachable s3.4 state projects onto a reachable s3.3 state; the whole guarantee on runs that use full renames but never the extra source-restoring Discard branch (`Storage32.noRestore_guarantee9`, `Storage34.noApplyRestore_guarantee34_9`); one-step `opApply` preservation given the guarantee before. **Open:** the unrestricted guarantee (compound source-restoring Discard; `opApply`'s custody and protocol induction) and `renameResolves` for actual moves. Both are closed for s3.5 below. Replay: 7,831 outcomes and 8,972 complete-state observations equal. | Not tested directly: Beta code is tested against s3.5, which changes one guard of s3.4. |
| s3.5 | 194 scenarios pass in all 4 profiles; 38/38 mutants caught (each by its own scenario); conservativity vs s3.4 over all 191 old scenarios, every mutant in every profile (152 cases), 0 differences; simulation 4 × 4,000 × 60 with `guarantee and orderHolds and renameResolves`, no violation. From the modelling run's receipt; the scenario sweep and the conservativity check were rerun for this publication (194 scenarios pass in each of the 4 profiles, 38/38 mutants caught; conservativity vs s3.4: 152 cases × 191 scenarios, 0 differences); no independent review of the Quint side. | **Complete** (rounds 10 and 11; both verifiers: accepted; round 11, no findings). In **every reachable state**: the whole `guarantee` (`Storage35.guarantee_reachable35_10`), `orderHolds` (`orderHolds_reachable35_10`), `renameResolves` (`renameResolves_reachable35_11`), and the three jointly (`all_targets_reachable35_11`), for any P ≥ 1, texts exactly 1..T with T ≥ 2, the four race switches (R1, weak, crashes, power cuts) independently arbitrary, unmutated model, no bound on history, versions, queues or referrers. This includes full renames, a cancelling Discard that restores a source, `opApply` (the general host operation), source deletion, external writes, crashes, power cuts, graph switches and relaunch. Also proved: the name-slot admission, the trash conjunct, and conservativity (old-only runs are s2.1 runs; runs that avoid the changed branch equal s3.4 runs). Replay: 8,148 outcomes (194 × (4 + 38)) and 9,168 complete-state observations equal. Scope notes below ("Exact scope"). | Beta code from og `490465a70` (2026-10-15, after 0.8.0-beta.1) is tested against this version: the transcription and the production host conformance described under "The trust gaps", with a mutation census (466 hand mutants: 359 caught, 107 argued equivalent; 884 cargo mutants: 771 caught, 57 argued equivalent, 56 unviable) and reachability sweeps (4 profiles × 4,096 × 80) backing the equivalence arguments. |

**Exact scope of the complete proofs.** "Every reachable state" means every state reachable from the
model's initial state by any sequence of enabled actions: any number of pages P ≥ 1, texts 1..T (T ≥ 2 from
s3 on), no bound on history length, versions, queues or external writes, every profile, with the unmutated
model. These are safety theorems (nothing bad ever happens); there is no liveness or progress claim. The
kernel checks them with only Lean's three standard axioms (`propext`, `Classical.choice`, `Quot.sound`).

Two points of scope for s3.5 (the verifiers' wording is the source). First, `renameResolves` is, as the
model defines it, an obligation over the rename pairs the model *currently retains*: a pair is dropped when
the app goes down (crash, power cut, graph switch), when another program writes at one of its two paths, or
when a later operation replaces one of its pages. While a pair is retained, at least one of its two paths
holds a file in every reachable state, including while a save is in flight; the proof does not change that
retention policy. Second, the premises of `all_targets_reachable35_11` are only: positive page count, texts
exactly 1..T with T ≥ 2 (so the two texts the initial disk holds are among them), the unmutated model, and that the state is
reachable from the initial state through enabled actions. Its input texts are never the "absent" value, but
page deletion is fully modelled (the deletion path writes the absent value through the normal guarded save,
and the proof covers it). What the abstract model takes as given is unchanged: the filesystem assumptions
above, finding every referrer and computing its rewrite, and the one-designated-move shape of `opApply`.

## Durable recovery for paired operations

`PairedRecovery` starts at a durable admission of one Stage 6 batch with
disjoint source and receiver slots. The admitted plan supplies the exact
source preimages and the exact receiver images. Process stops and launches
discard the driver's observations and permits. A power cut can select an old
or new graph entry and trash image independently. The admitted draft and
acknowledged choices survive these cuts.

Receivers are witnessed before the remaining non-source effects. The source
preflight requires settled dependencies, exact durable receiver bytes and the
declared source base. The trash move changes one source path. Its post-check
witnesses the exact receiver again after the source and trash barriers. An
outside replacement can intervene between these steps. The source
guard-to-syscall race can be enabled independently. Trash custody records the
bytes actually moved.

Use Disk on the receiver permanently disarms its paired removal. A reviewed
receiver permits removal only if its selected result is the exact admitted
image and the pair has never been disarmed. A resolved divergent referrer can
release the dependency and contributes a Conflict outcome. If a disarmed
source is known to have moved, a guarded create can restore its preimage at a
free source path when the receiver diverges. An occupied source path leaves
the original bytes in the recoverable draft. Evidence of the move can itself
be uncertain after a cut. The retained draft also covers that case.

`renameResolves_reachable` gives exact coverage for every undeleted pair
whose operation record is retained. This includes terminal conflicts that
still owe custody. `retirement_witness` requires each released pair to have a
durably observed original source, a certified receiver, or an explicit
deletion. That observation is the pair's settlement boundary for later
outside writes. `cancellation_survives` and `orderHolds_reachable` cover
relaunch and `stable_trash_survives` covers witnessed trash custody.

One operation has at most one terminal disposition. Applied witnesses every
planned effect. Cancelled requires every pair to have been abandoned by
receiver Use Disk before a durable trash move or explicit source deletion,
with the remaining rewrites witnessed and custody settled. A resolved
divergence that meets neither rule is Conflict. Unresolved effects stay
pending. The model observes one terminal retirement event and permits a
terminal Conflict to retain recoverable custody. It uses a history value for
a retired disposition and leaves post-retirement queries by operation ID
outside the protocol.

`PairedRecoveryProgress` constructs a finite successful replay queue when
each live entry at a written slot is still the before-image or already the
exact after-image, and there are no superseding choices. Fair service of that
queue reaches Applied with the exact durable written footprint. Concurrent
writers can replace a previously witnessed file before private retirement.
The stronger simultaneous end-state equality uses the quiet replay premise.
General progress from pending conflicts and native filesystem conformance are
separate obligations. The guarantee assumes a durable private store and
ordinary per-file durability. Weak providers retain best-effort behavior.

## The trust gaps

The real window has a bounded native conformance harness in
`src/document/host/nativeConformance.test.ts`. It runs the actual
`wiring.ts`, `HostClient`, planner drain and settle barrier through a controlled
JSON-lines transport to `binding_window_tests.rs` (an ignored lib-test peer,
never linked into the application). A one-page, three-text prefix follows the
existing Quint-derived Rust oracle through open, typing, sends, typing during
a send, answers and publication; it compares window acquisition, outstanding
work and full authored text at semantic boundaries, then the native buffer's
version and serialized text. Admission checks inspect actual queued/applying
requests before returning the native command reply. The model's `wSend`
abstracts synchronous request capture; command refusal is a stutter outside
that prefix. This does not claim whole application/model state equality.

The same seeded journeys check both reply/mail orders, newer input under a
real coalesced answer, stale-session admission and mail, two declared admission
refusals and retry, title rekeys with newer input, same-name replacement refusal,
close with publication debt, and saved-stop/relaunch around restore. After each
settled edit batch, reversed or ordered native `Change` publications update the
mounted count mirror, including reversed publications of different counts for
the same target. Initial count replies arrive either before or behind the deltas;
real query-cache results and working-set names/text are compared with a separate
Store reopened on copied files and a new document assembled from its DTOs.
Cold query evaluation uses the production IR entry. Runtime block ids and
file revisions are incidental; authored raws, outline shape, full query result
fields and count multiplicities are checked. A new count epoch is checked to
clear the prior graph's counts. Late query replies across an epoch are exercised,
but old and new calls use different scope-prefixed cache keys, so this checks key
isolation only: it does not certify the cache's retired-generation write guard
(removing that guard still passes). Declared branch counters are required, and
the seed count can be extended with `TINE_WINDOW_SEEDS=200` (default six). The
suite builds the native peer with cargo, so it runs as its own command,
`npm run test:storage-conformance`, after the Rust tests in CI's Linux jobs and
in the batch gate; the default `npm test` does not run it.

This transport calls the same PageHost methods as the thin `page_*` commands;
it excludes Tauri context/slot resolution, task dispatch, invoke argument
marshalling and window event routing. The existing `scripts/e2e-host-saves.mjs`
drives real app editing, conflict resolution and crash/relaunch through that
slice, but does not enumerate the controlled delivery schedules. The test does
not run Store's multi-file restore protocol, ModelFs faults, native power cuts,
all admission refusal variants, arbitrary random Quint traces through the real
window, mounted query-component invalidation/key construction, Org fixtures,
or controlled-clock liveness. The cache harness supplies a native-revision key.
Those limits remain outside its claim.

The lane also reproduced a lifecycle gap: releasing an acquisition made before
client rebind left the reopened page held (`REG-HOST-REBIND-ACQUISITION-RELEASE`).
The client fix moves each acquisition onto its reopened page; the same test file
checks against the native host that the final release after rebind closes it.

The chain is: prose spec → Quint model (checked) → Lean model (proved: complete for s2, s3, s3.1 and s3.5, partial for s3.2 to s3.4) → Rust code
(tested against the model, not proved). Two links are evidence rather than proof:

1. **Lean copy = Quint model** is checked by replay, not proved. The Lean transcription is executable; for
   each version, every scenario is run in both under every profile and mutant and the outcomes must agree
   (`replay/`), and for s3 to s3.5 complete states along scenario traces were also compared field by field (for s3.5: 776 traces, 9,168 states, 1.3 million field comparisons, no difference). Reviewers checked the
   transcription line by line. There is no proof that Quint's interpreter and the Lean definitions agree.
2. **Code = model** is checked by conformance tests, not proved. The save engine is an explicit state
   machine; its tests replay every model scenario in lockstep in each profile, plus random walks, on a
   simulated filesystem that drops unsynced data at a power cut, compare the code's state with the model's
   after every step, and run deliberately broken variants that must be caught. The production host runs the
   same steps (on the simulated filesystem and on real files), and each observed state must be a successor
   the model allows. Production may refuse more than the model in four listed cases (a twin file at a
   creating save, a create over an occupied name, a page whose input is still queued, and an arriving
   logical claimant or possible unreadable owner at a creating save, audit L8-02); each has a predicate,
   a no-change check and a planted spurious refusal that the tests catch.

The test-only physical scheduler also calls production `begin_draft_retiring`:
whole-operation retirement refines a sequence of enabled single-page
`draftSync` removals. It checks every physical barrier, the terminal's virtual
single-page cuts (including ghosts), busy custody/publication debt, and
crash/power recovery. The ordinary H/N per-page adapter remains unchanged.
Seeded walks interleave that worker with `opApply` (current and older captured
plans, present and absent effects), logical claimant arrival/removal, switch
completion, external deletion, and all eight three-page graph survivor sets.
Plan inputs come from host buffers/files; the oracle checks their outcomes.
Required branch/disposition counters fail if any declared branch is missing;
power counters also require both keeping and reverting changed graph bytes.
Apply's existing occupied-name/queued-input refusals are checked no-change
stutters; physical worker/allocator custody returns Busy, stale plans return
Changed (or an earlier documented Unsaved/Busy refusal), and switch completion
waits while work/input/drafts prevent it. Environment no-ops and writes in a
forbidden R1 window are disabled choices, not invented host actions. Directed
retirement tests inject before/after unlink/sync faults and restart at every
worker cut. This is ModelFs safety evidence, not native power-loss or real
Progress/driver liveness coverage.

The filesystem/process assumptions, their existing guards and tests, and the
remaining gaps are recorded in [ASSUMPTIONS.md](ASSUMPTIONS.md). The assumption
meta-test checks those references and the existing model/replay hash (G8).
The i01 mutation census walks production source and checks the classified
`crates/tine-store/tests/write_sites.toml` ledger. These are static review
ratchets, not a stronger formal claim. In particular, root identity remains
unguarded and the final containment-check-to-OS-call race remains accepted,
like R1; environment-fault schedules beyond today's conformance are pending.

## How to check it yourself

### Evidence classes and semantic conformance

These four kinds of durability evidence have different boundaries:

| Evidence class | What it certifies | Tests and limits |
|---|---|---|
| Model power cuts | Safety under the model's explicitly chosen unsynced survivors and filesystem axioms, checked after each transition. | Quint/Lean s3.5, `page_host/conformance_tests.rs`, `scheduler.rs` and `scheduler_retirement_tests.rs` with ModelFs. Simulated persistence is not a physical device experiment. |
| Native API/file ordering | Real adapter calls, returned errors/witnesses, readable whole files and their order agree with an independent physical ledger. | `page_host/native_conformance_tests.rs`: `native_committed_scenarios_in_four_profiles` and `native_temp_rename_sync_faults_preserve_whole_bytes_and_retry`. The latter injects errors before temp preparation, rename and directory sync using existing adapter seams, then retries. It does not inject partial writes inside a syscall. Adapter reattachment is in-process. |
| OS process abort/reopen | Bytes already visible to the OS survive termination of the writing process, remain live/recoverable, and can be reopened/retried. | `tests/i02_crash_gaps.rs`, including `generated_restore_abort_every_cut_conserves_payloads_and_external_arrivals`, plus the existing transaction, rewritten-move, undo and feature abort journeys. On Unix the generated worker must terminate with SIGABRT; a panic does not count. The OS and its page cache keep running. |
| Filesystem/platform power-survival assumptions | No native test here certifies device/controller cache behavior or actual power survival on every shipped filesystem. | [ASSUMPTIONS.md](ASSUMPTIONS.md), platform directory-sync/no-replace implementations and their directed tests state the premises. Neither a successful sync API nor process abort discharges those premises. |

F3 adds a separate semantic oracle, rather than forcing store transactions
or restore into the host model. `crates/tine-store/tests/conformance_f3.rs`
generates Markdown/Org fixtures and constructs exact expected rename/merge
bytes from typed pieces. It calls the actual graph-feature entry points:
single-page host rename, host namespace rename/rename-merge, and the
distinct host `merge_pages` operation (which preserves inbound references). It
covers explicit titles/aliases, ambiguous title twins, namespace descendants,
journal referrers, a clean held referrer, block references, Unicode/space
names, and export-definition selectors. OG 0.10.9's
`src/main/frontend/handler/page.cljs` functions `replace-page-ref!`,
`replace-tag-ref!`, `rename-update-refs!`, `rename-namespace-pages!` and
`merge-pages!` establish the link/tag and append-order expectation; definition
selectors follow Tine's existing export-definition contract. No production
rewrite function computes expected bytes.
The renderer also records Tine's existing file-level `RenameMap` policy:
bracketed query arguments in an already selected file are rewritten, whereas
OG selects individual ref-bearing blocks. This is not a full OG byte-parity
certificate; ordinary quoted TQL selectors remain literal.

The same suite and generated extensions in `tests/transaction.rs` and
`tests/restore.rs` reuse the F2/F5 snapshot oracle, factored into the
test-only `model/index_oracle.rs`. They warm lazy indexes before an operation
and compare afterward with a separate cold Store built on copied files.
Query observations include the original 15 fixed Simple queries plus Simple
and TQL block-reference queries for the generated old/new/alias names and
restore's `Before`/`After`. TQL page observations cover `any(links, ...)`,
`any(linked_by, ...)` and one-step `near` in all three directions; `Ref0` is
also probed to observe a renamed target's incoming edges. Nested `linked_by`
observations cover restore's fileless `Before`/`After` targets, which cannot
themselves appear as physical page rows. Fixture/schedule-derived positive
and negative controls check actual referring pages before and after changes;
aliases have positive Simple-query controls. Shared aliases can connect both
merge owners before the rename even when no block literally names the new
owner, so the Simple and TQL link expectations distinguish those cases.
This certifies these query consumers on the generated fixtures, not every
TQL expression, query plan, memo layout or advanced-query behavior.
Runtime block IDs are normalized by structural position; persisted ID
properties, reference targets, authored raws and projections remain exact.
Optional block-routing hints and incomplete candidate-signature cache layout
are compared through their consumers (full subtree previews, backlinks,
unlinked references and queries), since a broad restore invalidation legally
falls back to a full scan. The original oracle's layout checks remain intact
for its existing callers.

Generated transaction schedules permute create/save/move/trash and inject
existing indexed I/O and revision-guard failures, including external writes
during undo. Restore schedules vary payloads, format, width and within-area
order, collide each input's recovery name through the existing bound-handle
pause, and abort after every existing move/copy boundary. Copy failure at each
input is also exercised on Unix with a disposable child's OS file-size limit:
only the selected input exceeds the limit, making its temporary write return
`FileTooLarge` after detaching the old bytes, without a production hook.
Every failed operation checks byte custody immediately and after reopen,
and compares the observed live/fresh indexes. Live custody candidates are
the schedule's explicit live paths. Transactions allow only their page/asset
trash and conflict-copy namespaces. Restore validates its reported graph and
asset recovery roots and checks every displaced payload against its original
live path or those roots. After an abort, discovery accepts only recognised
restore-id directories in the two contract namespaces; retry keeps both the
interrupted operation's roots and the new report's roots. Arbitrary hidden
folders and unreported recovery directories cannot establish custody.
Abort journeys introduce an
external arrival at each cut (preferentially the detached target) and retry.
An external actor's own overwrite supersedes those old bytes; an unprocessed
backup input remains the backup caller's custody, rather than being promised
as a new durable host draft. These are bounded generated tests, not a new
formal proof or exhaustive fault model. The default is one seed, which still
runs both semantic formats and all four entry paths. Transaction/restore
format, width and order are less varied at that default; existing directed
Org tests remain necessary. Run the default with
`cargo test -p tine-store --test integration generated_ -- --nocapture`.
For a soak use `TINE_F3_SEEDS=16` with the same command and retain its emitted
coverage counters and seed count. Two or more seeds are appropriate when
validating storage changes. The seed count must be positive.

Recorded deterministic coverage counters (seed numbers `1..=N`):

| Coverage | 1 seed (default) | 2 seeds | 16 seeds (soak) |
|---|---:|---:|---:|
| Semantic graphs / held referrers | 8 / 8 | 16 / 16 | 128 / 128 |
| Generated referrer files | 22 | 43 | 378 |
| Ambiguous-title refusals | 2 | 4 | 32 |
| Transaction failure schedules / undo races | 12 / 4 | 23 / 7 | 178 / 50 |
| Transaction step positions | 4 | 8 | 64 |
| Restore recovery-name failures / successful controls | 5 / 1 | 11 / 2 | 95 / 16 |
| Restore copy-write errors (Unix) | 5 | 11 | 95 |
| Restore abort cuts / detached-target arrivals | 13 / 5 | 28 / 11 | 238 / 95 |
| Live/cold snapshot comparisons | 146 | 300 | 2,460 |

The one- and sixteen-seed runs exercise the repaired custody/query oracle;
the two-seed counters are from the preceding baseline with the same generator.
Each seed includes both Markdown and Org semantic graphs; transaction and
restore format/order/width are selected per seed. These counters describe
executed schedules, not exhaustive state-space coverage. Sequential generated
test wall time was 147.4 s at the old two-seed default and 78.4 s at the new
one-seed default, including the stronger query and reopen custody assertions
(compilation excluded; Linux, 2026-10-23).

### Quint (model checking)

Requires Node.js (tested with 20) and Python 3. Quint is pinned to 0.33.0.

```sh
cd docs/storage-model/quint
npm ci                                                     # installs Quint 0.33.0 into ./node_modules
QNT=storage-s35.qnt SCEN=scenarios-s35.inc python3 sweep.py # all scenarios x 4 profiles, every mutant (s3.5)
python3 cons.py storage-s2x.qnt storage-s35.qnt scenarios-s2.inc --two-pages   # s3.5 vs s2.1 on old runs
QNT=storage-s35.qnt SCEN=scenarios-s35.inc INV='guarantee and orderHolds and renameResolves' \
  python3 run.py base none 4000 60                         # random simulation (s3.2+: three invariants)
```

Use the model/scenario pairs from the lineage table (s2.1 uses `scenarios-s2.inc`). For s2 to s3.1 the
simulation invariant is `guarantee` (the default). Generated variants and logs go to `quint/.out/`
(override with `OUT=`); the model files are never modified. A full sweep took between about 3 and 12
minutes per version here (one core per Quint process; the s3.5 sweep took 4 minutes).

### Lean (the proofs)

Requires the Lean toolchain `leanprover/lean4:v4.31.0` (pinned in `lean/lean-toolchain`; with
[elan](https://github.com/leanprover/elan) installed, `lake` picks it up). No other dependencies.

```sh
cd docs/storage-model/lean
lake build          # builds all 202 modules; Headlines.lean prints the headline statements and fails the
                    # build if their dependency cone uses any axiom beyond propext/Classical.choice/Quot.sound
python3 audit.py    # prints the axioms of every named theorem (1,650) and checks them; scans for sorry etc.
```

A clean build of all 202 modules took about 2 to 3 minutes (1:51 and 2:41 in two runs) on four cores here and needs about 1.7 GB of memory. `src/Headlines.lean` lists each headline with its
statement; the module names in the table below locate the proofs.

| Version | Headline theorems | Proof entry points |
|---|---|---|
| s2 | `Storage.guarantee_positiveTexts`, `Storage.noLoss_positiveTexts` | `Storage.lean` (transcription), `Guarantee.lean`, `FinalA.lean`; non-vacuity `Nonvacuity*.lean` |
| s3 | `Storage3.guarantee_positiveTexts6`, `Storage3.initialized_old_runs_exact`, `Storage3.trashed_reachable` | `Storage21.lean`, `Storage3.lean`, `GClosure6.lean`, `Conservativity3.lean`, `Trash3.lean` |
| s3.1 | `Storage31.guarantee_positiveTexts7`, `Storage31.no_new_actions_are_s21_runs7` | `Storage31.lean`, `Guarantee31.lean`, `Conservativity31.lean`, `LoadWitness7.lean`, `Scope7.lean` |
| s3.2 (partial) | `Storage32.noFull_guarantee8` | `Storage32.lean`, `Partial8.lean` |
| s3.3 (partial) | `Storage33.no_opApply_runs_exact_s32_8`, `Storage33.noMove_order_resolves8`, `Storage33.apply_guarantee8` (one step, assumes the guarantee before) | `Storage33.lean`, `Conservativity8.lean`, `Partial8.lean`, `Apply8.lean` |
| s3.4 (partial) | `Storage34.orderHolds_reachable34_9`, `Storage34.name_slot_history9`, `Storage34.trashed_reachable34_9`, `Storage34.no_new_actions_are_s21_runs9`, `Storage32.noRestore_guarantee9`, `Storage34.projects_reachable33_9` | `Storage34.lean`, `Order9.lean` (+ `Order*9.lean`), `Slot9.lean`, `Trash9.lean`, `Bounds34_9.lean`, `Conservativity9.lean`, `Streams9.lean`, `Reduction9.lean`, `PartialGuarantee9.lean`, `Nonvacuity9.lean` |
| s3.5 (complete) | `Storage35.all_targets_reachable35_11` (= `guarantee_reachable35_10` ∧ `orderHolds_reachable35_10` ∧ `renameResolves_reachable35_11`); `Storage35.name_slot_history35_10`, `Storage35.trashed_reachable35_10`, `Storage35.old_only_are_s21_runs35_10`, `Storage35.compatible_runs_exact34_10`; non-vacuity `Witness35.all_guarantees10`, `Witness35.completed_targets11`, `Witness35.overlapping_unreachable11` | `Storage35.lean` (transcription), `Guarantee35Apply.lean`/`Guarantee35NoApply.lean` and `Safety35.lean` (round 10), `Resolution11.lean` with `GateOwnership11`, `Inputs11`, `PairPublication11`, `PairLive11`, `PairDiscard11`, `PairActions11` and the other `Pair*11.lean` (round 11), `Conservativity35.lean`, `Witness35.lean`, `Witness11.lean` |

`NonvacuityA.lean` and `Verifier7.lean` to `Verifier11.lean` were written by the independent verifiers
(reachable counterexamples for the mutants, witnesses that the restricted theorems are not vacuous, and
re-statements of the literal targets that check the headline statements are the model's own predicates; for
s3.5, `Verifier11.lean` also checks that the theorems hold in states with a completed rename or `opApply`
move, a restoring Discard, and that the predicate rejects a state whose endpoints are both missing).
The file names carry the proof round that produced them; Lean namespaces carry the model version
(`Storage` = s2, `Storage21` = s2.1, `Storage3` = s3, and so on).

**s2.1.** The published s2 transcription (`Storage.lean`) is s2. The s2.1 rebuild changes only the
`observe` guard; to repeat it, replace in `src/Storage.lean`

```lean
  | .observe p => x.s.alive && (x.s.pages p).held && !locked x.s p && x.s.disk p != (x.s.pages p).obs
```

with

```lean
  | .observe p => x.s.alive && (x.s.pages p).held && !locked x.s p &&
      table c (x.s.pages p) (x.s.disk p) (x.g.vc + 1) != x.s.pages p
```

and run `lake build`. (s3 and later use their own s2.1 core, `Storage21.lean`, which already has this
guard.)

### Replay (Lean copy versus Quint model)

After `lake build` and `npm ci`:

```sh
cd docs/storage-model/replay
python3 compare.py s35     # or s2, s3, s31, s32, s33, s34
```

`replay*.py` translate the scenario files into Lean programs (written to `replay/.out/`) and `compare.py`
runs both sides under every profile and mutant and requires identical outcomes. The complete-state
comparisons quoted above are not included in this package. The s3.4 and s3.5 replays took about 9 and 12
minutes here (the Lean side interprets each generated program once per profile and mutant).

## Provenance

The models, scenarios and Lean sources here are byte-identical to the files the cited checks and
verifications ran on (the SHA-256 sums match those recorded in the specs and verifier reports). The Lean
package is the proof tree of round 11 (which contains rounds 7 to 10 unchanged; the round-11 verifier
compared 402 inherited files and found no change) restricted to the modules the headline theorems depend
on: the complete s2, s3, s3.1 and s3.5 proofs, the partial round-8 and round-9 results, and the verifier
files `NonvacuityA.lean`, `Verifier7.lean` to `Verifier11.lean`. The earlier published package took its
proofs from round 8; the files it shared with round 11 are unchanged. (`src/headline9.lean` is round 9's
list of `#print axioms` lines, kept unedited because `Verifier9.lean` imports it.) Generated replay
states, the per-module audit drivers and intermediate proof attempts were left out; `audit.py` and
`Headlines.lean` replace them. The Quint-side evidence for s3.5 (the model lane's receipt) and the Lean
rounds' full evidence packets (logs, manifests, complete-state comparisons) are internal records and not
published.
Comments in the model files occasionally name internal working records (review notes such as
`subagent-tasks/notes/s3-review.md`, or `og/merged/storage-s3.qnt` for the previous version); those records
are not published, and the files are left unedited so that their hashes still match the evidence.

The process that produced this (Quint first, then Lean proofs, each round checked by an independent
verifier) is described in the announcement discussion. Decisions referenced as "Martin, 2026-10-xx" are the
project owner's recorded design decisions.
