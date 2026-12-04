# Captured name resolution

The window resolves a written name and requested kind against one captured graph publication. The Rust resolver uses the physical claimants, active alias declarations and parsed ordinary-name mask held by that publication. An unreadable physical claimant stays an existing file and carries its diagnostic. A native body read still handles files discovered after publication.

The initial name snapshot carries the binding, claims sequence and effective resolver configuration. The store advances that sequence for changes to resolver inputs and for resets. A local edit supplies changed paths and alias memberships. Text edits that leave the inputs equal emit no claims records. A reset notification asks for a full snapshot of the current binding. Display inventory refreshes have their own transport.

The window applies a delta to its exact base. It discards older or foreign-binding messages and waits for a current snapshot after a gap. During that gap, resolution yields `Unknown`. A ready lookup uses the relevant name buckets and alias memberships with no file reads or IPC.

An absent resolution proposes a path. Create rechecks through the native host and opens the file key returned by the guarded save. Rename and delete by name send the written name and any expected path to the native operation, where the ambiguity and revision guards apply.
