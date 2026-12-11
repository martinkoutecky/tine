# Window IPC

The window uses `Backend` from `src/backend.ts` for the native app, browser
preview, and published exports. The Rust functions registered in
`src-tauri/src/lib.rs` define the native command names, wire arguments, and
successful results. The `ipc_types_are_current` test generates `src/ipc.gen.ts`
from those functions and checks that the checked-in file is current.

An entry marked `=>` generates a positional method in `NativePassThrough`.
`_` derives the lower-camel-case name. An identifier supplies an existing
facade name that differs from that spelling. The method uses the Rust
argument order and forwards the keys in that order. Each positional
parameter takes its type from `Commands`. Trailing optional wire fields
accept an omitted positional argument and are still present in the object
passed to `call`. A parameter with required fields after it keeps its
position. A zero-field command omits the payload argument unless its
registration ends in `{}`, which forwards an empty object.

The native methods issue one call and return its promise. Ordering,
graph-binding leases, refresh tracking, error translation, and diagnostics
pass through the common native dispatch. Handwritten methods handle window
policy such as search sequencing, byte limits, provenance callbacks, events,
and file consent. The interface declarations in `backendInterface.ts` carry the
window's stricter inputs, projected reads, browser result variants, and
optional capabilities. Published exports and the browser preview use the
same surface with their own answers and refusals.

The window page host carries the window's session and request identity on
mutations. The ordered lane sequences them, and a resolved refusal means
that the request was refused admission. Answers and pushes arrive on
`onPageMail`. The publication wait has a five-second upper bound and can
return null at the bound. The browser preview implements a single-window
host over its memory graph.

`pageInventory` is the graph-wide name inventory, including aliases and
reference-only names. `pageIndex.ts` holds it for the window. Page modification
times already live in the store and are requested when the All Pages view
opens. Reference filter context reads the visible subtree and facets only
for the supplied roots. Block resolution is shallow, and the explicit
`previewBlock` call asks for a bounded subtree.

The query registry is built per graph generation. Cold query evaluation
visits pages and blocks and uses the existing snapshot memoization.
Empty-explanation requests evaluate their conjuncts without returning
result rows. Published query preparation binds its reviewed selection with
a fingerprint. Quick-share preparation keeps its payload native for ten
minutes, and creation uploads that payload once.

Conflict inventory reads the change-fed queue, with an initial graph-wide
read. Live conflict review computes a merge without writing. The window
submits the result against the reviewed disk token through the guarded
page host. Git attribution and page comparison take the supplied page
snapshot, including unsaved text, against the bound graph.
