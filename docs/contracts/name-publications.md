# Captured name resolution

The window resolves a written name and requested kind against one captured graph publication. The Rust resolver uses the physical claimants, active alias declarations and parsed ordinary-name mask held by that publication. An unreadable physical claimant stays an existing file and carries its diagnostic. A native body read still handles files discovered after publication.

The initial name snapshot carries the binding, claims sequence and effective resolver configuration. The store advances that sequence for changes to resolver inputs and for resets. A local edit supplies changed paths and alias memberships. Text edits that leave the inputs equal emit no claims records. A reset notification asks for a full snapshot of the current binding. Display inventory refreshes have their own transport.

The window applies a delta to its exact base. It discards older or foreign-binding messages and waits for a current snapshot after a gap. During that gap, resolution yields `Unknown`. A ready lookup uses the relevant name buckets and alias memberships with no file reads or IPC.

An absent resolution proposes a path. When **Create page** in the Quick Switcher saves a file, it opens the returned file key. Rename sends the written name and any expected path to the native operation. A confirmed delete by name sends the written name and the path held when the confirmation opened, or null for a view with no file. Native deletion refuses a new claimant for a confirmed empty view and checks ambiguity and revision before trashing a held file.
