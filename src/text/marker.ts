// Task-marker cycling, matching OG Logseq's cycle-marker-state:
//   TODO -> DOING -> DONE -> (none)
//   LATER -> NOW -> DONE -> (none)
//   (none) -> LATER (":now" workflow) or TODO (":todo" workflow)
// Bound to mod+enter (Ctrl+Enter on Linux/Windows) in the editor, like OG.

import { WORKFLOW_CHAIN, chainStep, taskCheckboxState } from "../markers";

export type Workflow = "now" | "todo";

export function nextMarker(marker: string | null, workflow: Workflow): string | null {
  if (marker === "DONE") return null;
  const step = chainStep(marker);
  return step ? step.chain[step.at + 1] : WORKFLOW_CHAIN[workflow][0];
}

/** The state a click on the marker's label sets: TODO <-> DOING and LATER <-> NOW, as in Logseq, apart from the
 *  keyboard's cycle. Undefined where a click does nothing: DONE and every other marker, so a stray click never takes
 *  completion away. */
export function labelTarget(marker: string | null | undefined): string | undefined {
  const step = chainStep(marker);
  return step && step.at < 2 ? step.chain[1 - step.at] : undefined;
}

/** The state a click on the checkbox sets, as Logseq's `check`/`uncheck`: DONE for an open task, the workflow's first
 *  state for a done one. Undefined without a checkbox (no marker, or CANCELED). */
export function checkboxTarget(marker: string | null | undefined, workflow: Workflow): string | undefined {
  const done = taskCheckboxState(marker);
  return done === null ? undefined : done ? WORKFLOW_CHAIN[workflow][0] : "DONE";
}
