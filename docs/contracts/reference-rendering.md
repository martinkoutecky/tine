# Reference rendering lifetime (development)

Linked and Unlinked References keep ordered membership, group headers and group
disclosure intent. A reference occurrence owns its stable surface identity,
nested fold choices, breadcrumb context, full-excerpt choices and measured
geometry independently of its disposable rendered child. Removing membership
disposes that state. Queries, embeds and previews keep their existing lifetime.

Reference content enters near the viewport and retires when distant, leaving
its last measured height. Width changes may refine the measurement on re-entry;
a visited group does not revert to an estimate. Initial unvisited space is a
literal-line estimate. Outline and reference windows share scroller observers,
geometry transactions and measured-height observation. Mobile overscan is
relative to the scroller height and follows viewport resizing.

The current editor (including IME and draft), a pending header edit, native text
selection, model block selection and drag interactions pin their content and
source page, so working-set eviction cannot replace selected live DOM with DTOs. Pins
may exceed the ordinary viewport bound. Find does not count reference panels
(Linked and Unlinked References, a block's reference panel; GH #935): it neither
holds nor restores their groups, and loads none to build a full-reference search
index. The find bar names the panels it leaves out and hands its query to the
panel's own search, which covers every group (the panel root carries
`data-inpage-find-references`). Large property headers use measured
chunks, retaining their geometry with the occurrence. Large root lists use the
ordinary outline windows and model-based reveal/navigation scope.

Until its source page has loaded, a row is a read-only copy. A press on the
copy's text while that read runs is held: the editor opens on the live row that
takes the copy's place, unless a newer press, key, scroll, text selection or edit
came first or the row no longer names that block (`resolveResultRow`). The browser
keeps the press on a copy, so the editor it leaves closes at once, whether or not
the row opens; a key typed before the page arrives reaches no block.

Ctrl/Cmd+A after a blank click selects the clicked outline's live roots in
display order. Each renderer registers its shell and its own blank layout.
The hit must follow that outline's registrations from the target to the shell.
Row padding, child indentation and the empty part of a reference card header
belong to their outline. The routed page or zoom also owns the scroller gutter
and inner padding. A result group's shell can remember a click while live rows
mount. Ctrl/Cmd+A uses its roots at the keypress without forcing a load.
Native select-all remains available when there are no live roots and on journal
separators, result chrome, errors, shared spacers, text fields, sidebars and
hover previews. An open comment thread owns its outline in the popup.

A second Ctrl/Cmd+A leaves the selection as it is. Another gesture ends it,
including a Shift-click, a click elsewhere, a focus change, or Escape. Copy
serializes each selected subtree once, including folded children, and clears
the highlight. Delete and Backspace clear the blank-space selection even if
removal is refused or empty. Cut clears the blank-space selection after the
clipboard write if the same selection is still active. Ordinary block ranges, including the full outline
selected from an editor, select only a row that outline still draws (the next
drawn block, else the previous), and clear the selection when none survives. Unlinked excerpts stay outside
structural selection. Copy / export can include excerpts and groups the view
never loaded.

When the source file changes outside Tine during an edit, the editor continues
only on the same block: its `id::`, or its whole text, stands once in both
versions, or nothing before it changed and its place holds its own text or, in a
page of as many blocks, a new one. A new text there never continues a block that
had an `id::`. Otherwise it closes; it never moves to another
block. A row in Linked References, a block-reference panel or an embed keeps its
editor while its block keeps its key; a moved block gets it back when the answer
is read again (`keysIn`, `outlineKnown`).

In-outline embeds and queries belong to Find's page scope. Find counts their
loaded rendered content and discloses the number of hosts not searched yet,
including parser-identified hosts in unvisited outline windows. Each embed or
query macro, and each whole-block `#+BEGIN_QUERY` container, counts once; queries are not run to count their groups. An embed
leaves that number when its source is mounted; a query leaves when it has
answered and all content it renders is mounted (including an empty answer).
The match count may grow while the note is visible. Mounts update matches and
the note together without retyping. When no hosts remain pending, the full
count stays stable while scrolling. Find does not mount offscreen content to
compute this number. The inventory is independent of the search text; scope
changes build it from the outline, while edits and DOM mount deltas patch it.
Already mounted embed/query sources stay pinned while Find is open, so scrolling
cannot replace searched live descendants with shallow result copies. Closing
Find releases that hold. Unvisited hosts and reference panels gain no hold.

Visible admissions precede overscan work. `src/references/referenceAdmission.ts` alone
decides the order: callers name the element the work is for and whether it is
urgent (a Find or navigation reveal), never a priority. Work whose element is in
view, or that is urgent, runs first, oldest first; everything else follows,
oldest first. At most two source reads wait concurrently. Shell creation and document admission yield between groups at
frame/task boundaries. Queued obsolete work is discarded; in-flight replies
must still own their graph and occurrence immediately before document admission.
Backend reads are not forcibly interrupted. Browsing adds no authored writes;
editing continues through the existing guarded save path.

Performance acceptance for GH #886 is measurement-gated. The receipt records
the fixed budgets and native evidence; component tests alone do not certify
responsiveness, memory plateaus, or behavior on other native engines.
