import { msg } from "./i18n";
import { createSignal } from "solid-js";
import { backend } from "./backend";
import { GRAPH_CONFIG_DEFAULTS } from "./graphConfigDefaults.gen";
import { writeGraphSignal } from "./graphPreferences";
import type { GraphConfig } from "./types";

// Task workflow from config.edn (:preferred-workflow): every editor surface
// reads this signal. Each independent WebView seeds it from its bound graph.
export const [workflow, setWorkflow] = createSignal(GRAPH_CONFIG_DEFAULTS.preferred_workflow);

export function applyTaskWorkflow(meta: Pick<GraphConfig, "preferred_workflow">) {
  setWorkflow(meta.preferred_workflow ?? GRAPH_CONFIG_DEFAULTS.preferred_workflow);
}

/** Apply Settings immediately; the guarded config write rolls back on failure. */
export function changeWorkflow(wf: "now" | "todo") {
  if (wf === workflow()) return;
  writeGraphSignal("workflow", workflow, setWorkflow, wf,
    (next) => backend().setPreferredWorkflow(next), msg("toast-save-workflow-failed"));
}
