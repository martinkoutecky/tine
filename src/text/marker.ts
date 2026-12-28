// Task-marker cycling, matching OG Logseq's cycle-marker-state:
//   TODO -> DOING -> DONE -> (none)
//   LATER -> NOW -> DONE -> (none)
//   (none) -> LATER (":now" workflow) or TODO (":todo" workflow)
// Bound to mod+enter (Ctrl+Enter on Linux/Windows) in the editor, like OG.

import { WORKFLOW_CHAIN, chainStep, headerTokens } from "../markers";

export type Workflow = "now" | "todo";

/** Re-export the one shared recognizer (src/markers.ts) so existing importers
 *  keep working. DUP-7: a second copy here had drifted from lsdoc/the renderer. */
export { leadingMarker } from "../markers";

export function nextMarker(marker: string | null, workflow: Workflow): string | null {
  if (marker === "DONE") return null;
  const step = chainStep(marker);
  return step ? step.chain[step.at + 1] : WORKFLOW_CHAIN[workflow][0];
}

/** The text before the accepted marker, the marker, and the text after it (one separating space stripped); null
 *  when a token has no place, so a writer changes nothing. Splicing at the accepted offsets keeps leading
 *  whitespace and blank lines instead of adding a second marker. */
function aroundMarker(raw: string): { head: string; marker: string | null; rest: string } | null {
  const { marker, unplaced } = headerTokens(raw);
  if (unplaced) return null;
  return marker ? { head: raw.slice(0, marker.start), marker: marker.text, rest: raw.slice(marker.end).replace(/^ /, "") }
    : { head: "", marker: null, rest: raw };
}

/** Cycle the marker on `raw`; returns the new raw and the caret delta (its change in length, all of it at the marker). */
export function cycleMarker(raw: string, workflow: Workflow): { raw: string; delta: number } {
  const at = aroundMarker(raw);
  if (!at) return { raw, delta: 0 };
  const next = nextMarker(at.marker, workflow);
  const newRaw = `${at.head}${next ? `${next} ` : ""}${at.rest}`;
  return { raw: newRaw, delta: newRaw.length - raw.length };
}

/** Set the leading task marker explicitly. `null` removes any existing marker. */
export function setMarker(raw: string, marker: string | null): string {
  const at = aroundMarker(raw);
  if (!at) return raw;
  return `${at.head}${marker ?? ""}${marker && at.rest ? " " : ""}${at.rest}`;
}
