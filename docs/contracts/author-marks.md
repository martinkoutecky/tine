# Author marks (GH #892, #893, #896)

`tine.author` names the author of one block's words. Absence means the graph
owner; there is no inheritance. Editing and moving keep that property. This
display contract adds no graph writes or file format.

Ordinary blocks written by someone else sit on a faint tint of that author's
colour (one stable colour per name, the same as the chip's), rounded, behind the
block's own row and never its children. The tint hangs four pixels into the
bullet-to-text gap (three for numbered bullets) and four past the right edge,
and padding takes the same room back, so text coordinates never change: the
first letter is at the same offset from the bullet as in an owner block.
It remains visible in both block editors. While a block is selected the
selection colour replaces the tint, so a selected row has one colour. Comments
and replies keep their existing author headers and tints and have no author
tint of their own. The bulletless host of a whole-block embed also has no tint;
the source block tints itself. A block that is authored and also carries a
comment shows both: the row tint, and the comment's inline highlight on the
quoted passage.

Consecutive siblings in one rendered list with the same author share a
card and a chip on the first block: members touch, the run's inner corners are
square and its outer corners rounded. An owner block, author change,
different parent/page, embed, comment thread or child outline breaks the run.
A block with children may finish a run but does not connect to its next sibling,
including when folded; a child starts its own sibling context. Embed hosts are
singletons (including a block containing an inline embed; code examples remain
literal). Each rendered subset starts independently, including embedded and
sidebar copies. Every tinted row has the author's name as its tooltip (not
while it is being edited), so a continuation without a chip still names its
author. The first chip retains its **Remove author** menu.

The card above is the tint's own rule, kept to siblings so a card never bends
around a child (classes `author-card-continued` and `author-card-continues`,
internal). The public run classes `author-run-continued` and `author-run-continues`
follow reading order through depth, for the thread look and for theme authors
(GH #892): a run goes from a parent into its first drawn child and out of the
last descendant to the next block, and a folded block ends where it is drawn.
Their definition, the `html.tine-author-marks-thread` look (every outline row reserves
one gutter, `--tine-author-gutter` wide, at its end, which holds the line and the chip and
never a text line or a trailing control; a long name is cut to it), the author icon token and
the `data-author` hooks are in `docs/contracts/theme-tokens.md` section 8. Nothing
here changes the default look: the thread look is the **Author marks** row in
Settings > Appearance > Fine-tuning (Tint by default, Thread), and applies only
while author marks are shown.

**Remove author** is a palette command and bindable shortcut, without a default
key. It acts on the complete block selection (folded descendants included), or
the edited block when there is no selection. The block context menu acts on
that same selection when its pointer is inside it, otherwise on the pointer
block. It is offered when at least one target is writable and carries
`tine.author`; read-only blocks and blocks without attribution are skipped.
The shared action removes only `tine.author`, retaining other text/properties,
through the property writer in one undo step and one guarded save per changed
page. Availability stops at the first matching target; execution costs
O(selected property bytes), plus the existing affected-page undo/save cost.

**Show/Hide author marks** is an independent palette command, rebindable under
Settings → Keyboard shortcuts, without a default key. Settings → Appearance
groups its switch with **Show/Hide comments**. It controls the row tint and its
tooltip only (GH #896's definition of a mark); author chips, comment headers and comment
visibility remain available. Marks are shown by default, preserving the prior
default. The device preference uses the display-preference door; when storage
refuses the write, the change still takes effect and the door's toast says it was not saved.

Cost: the tint is CSS on one class and one tooltip attribute per authored row;
it adds no DOM element, listener or signal beyond the row's existing author fact
(the earlier gutter element and its hover label are gone). One O(sibling IDs) adjacency map per rendered list, rebuilt only when
list membership/order changes. Reused ID arrays cost O(1) to admit; if a view
filter emits a new array, an O(sibling IDs) equality check compares its existing
IDs only, without reading authors or graph nodes. Equal membership keeps the
map and run memos unchanged. This same stable list feeds the renderer, so equal
IDs do not rerun whole-list geometry or run derivation. A row compares only its two rendered neighbours,
using cached parser facets and parent/page/child metadata. An ordinary text edit
invalidates at most that row and its two neighbours for authorship, never a
whole-page authorship computation or graph scan. The thread's run sides read, per
authored row, the row's parent (first child), its last-drawn-descendant chain
(next sibling) and its next sibling; an edit re-runs them for the row and the
one or two rows next to it in reading order, never its other descendants
(`Block.authorRuns.test.tsx` counts the calls). The thread look's gutter is one stylesheet
padding rule over the outline rows (no element, class, listener or signal per row), and hiding
marks toggles one class on `<html>`. No disk read, IPC, save,
fsync, lock, index or transport record is added. The preference writes one
localStorage opt-out (`1`); graph bytes per edit remain unchanged.
Embed detection's opening-token gate is O(local raw bytes); its body AST
classification is cached, and it never expands or reads an embedded graph.
