# Bullet last changed (GH #831)

Prior decisions: follow D-20261107-MC3 §9 and ADR 0079 first-parent attribution.

Resting the pointer on a block bullet for 500 ms opens its gesture tooltip and
adds last-change information to it; the history is read then, and leaving sooner
reads nothing. Desktop bullets reuse the clock badge's tooltip surface so asynchronously
loaded dates update visibly; there is no competing native-title popup. A committed
block shows its newest body-changing commit's timestamp,
formatted in local time using `Date.toLocaleString()` (the Settings convention).
A changed or never-committed body says **Changed, not yet committed**. A block
with no date (a graph outside git) shows the gesture help alone. An older
unresolved lineage says **Unknown — history limit reached**. No creation time or
graph property is stored. Fallback reference rows whose current source is
unavailable show the gesture help alone; loaded live references and embeds use
their source page's current snapshot.

`get_page_last_changed(path, current_text)` takes a graph-relative path and the
existing unsaved-inclusive page snapshot. It returns tagged facts keyed by
structural block paths into that snapshot. Fold properties and trailing spaces
normalize as in seen-state. First-parent merges belong to the merge commit.
Malformed/non-UTF-8 history is unknown. A graph with no usable repository (none,
a `.git` file naming a missing directory, a bare repository, a work tree that
does not hold the graph, a repository another user owns) has no dates and
raises no error: the user may never have used git (GH #980; threats: sync and
copies leave such folders behind). I/O errors inside a usable repository
remain command failures; the interface shows a failed read once per graph
binding, not on every hover.

The read runs off the UI thread and reuses the seen owner's bounded Walk,
History and structural aligner. The graph binding owns one page/HEAD cache,
replaced when either changes and dropped with the binding. Cache hits check
HEAD but read no historical objects; changed working text only realigns the
current snapshot. First reads walk at most 500 commits, touching the page or
not. No timestamp work happens on render/page open. Touch has no new gesture.

Unit cost: zero persisted bytes, files and transport bytes per edit on both
one-block and sixty-block pages. The cache is memory only.
