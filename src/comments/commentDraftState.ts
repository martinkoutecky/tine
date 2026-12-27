import { createSignal, onCleanup } from "solid-js";
import { clearOnBindingInvalidated } from "../binding";

function newDraft() {
  const [draft, setDraft] = createSignal("");
  const [expanded, setExpanded] = createSignal(false);
  return { draft, setDraft, expanded, setExpanded, leases: 0 };
}

// One state per thread block, kept in memory while a box holds it or it has typed text: the box does
// not own the text, so a fold, a closing Find or leaving the page loses nothing. It goes when sent or
// cancelled (the box clears it), or with the graph. Never written to a file.
const drafts = new Map<string, ReturnType<typeof newDraft>>();
clearOnBindingInvalidated(() => drafts.clear());

export function commentDraftState(id: string) {
  let state = drafts.get(id);
  if (!state) { state = newDraft(); drafts.set(id, state); }
  const held = state;
  held.leases++;
  onCleanup(() => {
    held.leases--;
    queueMicrotask(() => {
      if (!held.leases && !held.draft().trim() && drafts.get(id) === held) drafts.delete(id);
    });
  });
  return held;
}
