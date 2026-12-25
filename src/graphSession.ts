import { msg, type Msg } from "./i18n";
import { createMemo, createRoot, createSignal } from "solid-js";
import { type GraphConfig, type GraphMeta } from "./types";
import { GRAPH_CONFIG_DEFAULTS } from "./graphConfigDefaults.gen";
import { backend } from "./interface";
import { pushToast } from "./toasts";
import { captureBinding, bindingCurrent } from "./binding";
import { bindingOwner, advanceRevision, currentRevision, serializeDurable } from "./owned";

export const [graphMeta, setGraphMeta] = createSignal<GraphMeta | null>(null);

/** What a record outside the graph calls the open graph. It stays when the folder moves. A published graph has only its root. A path
 *  is not one, so what takes a graph's key takes no path. */
export const graphKey = () => (graphMeta()?.key ?? graphMeta()?.root) as string & { readonly ofGraph: never } | undefined;

/** The graph config in effect, reactive on `graphMeta`: the open graph's meta over `tine-config`'s defaults, and the
 *  defaults alone before a graph's meta arrives. One spread per meta publication; a read is a field read. */
export const graphConfig = createRoot(() => createMemo<GraphConfig>(() => ({ ...GRAPH_CONFIG_DEFAULTS, ...graphMeta() })));

// True once the startup graph-load attempt has finished (success OR failure). The
// onboarding Welcome screen shows only when this is set AND no graph loaded — so a
// fresh install with no configured graph gets the wizard, but a normal startup
// never flashes it while the graph is still loading.
export const [firstLoadDone, setFirstLoadDone] = createSignal(false);

/** Why the graph chosen at launch could not be opened (Welcome recovery card).
 * Set by App's launch open and by the card's retry; cleared when a retry loads. */
export const [startupOpenFailure, setStartupOpenFailure] =
  createSignal<{ path: string; message: string } | null>(null);

// Ordered, revisioned config writes for the journal template (I-20/I-21). The
// queue keeps two quick choices from reaching config.edn out of order; the
// revision lets only the NEWEST choice roll the optimistic UI back; `confirmed`
// is the last value known to be on disk for that graph, so a rollback restores
// what is really persisted rather than a neighbouring optimistic value.
const journalTemplateWrites = {};
let confirmedTemplate: { root: string; value: string | null } | null = null;

/** Set (or clear, with null) the template applied to new journal days, persisting
 *  it to config.edn `:default-templates {:journals "Name"}` and updating the live
 *  meta so the UI reflects it immediately. Writes run one at a time in call
 *  order; a failure always shows a sticky error, and reverts the UI to the last
 *  persisted value only when it belongs to the newest choice in the same graph.
 *  Cost: one guarded config write per call, retaining parsed pages. Native
 *  publication may still read page preambles and rebuild in-memory indexes. */
export function setJournalTemplate(name: string | null) {
  const binding = captureBinding();
  const m = graphMeta();
  if (m && confirmedTemplate?.root !== m.root) {
    confirmedTemplate = { root: m.root, value: graphConfig().default_journal_template };
  }
  const root = m?.root;
  const revision = advanceRevision(journalTemplateWrites);
  if (m) setGraphMeta({ ...m, default_journal_template: name });
  void serializeDurable(journalTemplateWrites, bindingOwner(), () => backend().setDefaultJournalTemplate(name))
    .then((result) => {
      if (result.kind === "current" && root !== undefined && confirmedTemplate?.root === root) confirmedTemplate = { root, value: name };
    })
    .catch((e) => {
      // A durable failure is reported even when the graph has since changed.
      pushToast(msg("graph-session-couldn-t-save-the-journal-template-setting", { error: String(e) }), "error");
      if (!bindingCurrent(binding) || currentRevision(journalTemplateWrites) !== revision) return;
      const cur = graphMeta();
      if (cur && cur.root === root && confirmedTemplate?.root === root) {
        setGraphMeta({ ...cur, default_journal_template: confirmedTemplate.value });
      }
    });
}
// Bumped when the open graph changes, so views reload against the new graph.
export const [graphEpoch, setGraphEpoch] = createSignal(0);
export function bumpGraphEpoch() {
  setGraphEpoch((n) => n + 1);
}

// Page-name inventory changes are much rarer than ordinary content saves. Keep
// their invalidation separate so navigation can refresh canonical names after a
// create/delete without turning every keystroke save into a whole-page-list IPC.
export const [pageInventoryRev, setPageInventoryRev] = createSignal(0);
export function bumpPageInventoryRev() {
  setPageInventoryRev((n) => n + 1);
}
// Bumped when a patched inventory change (no refetch) touched an alias entry,
// so alias-group headers re-ask; `pageInventoryRev` covers every refetch.
export const [pageAliasRev, setPageAliasRev] = createSignal(0);
export function bumpPageAliasRev() {
  setPageAliasRev((n) => n + 1);
}

// A graph switch/restore/close is a quiescent state transition: once true, the
// current editor has been committed and no UI interaction may create another
// mutation until the transition either installs the new graph or aborts.
const [transitioning, setTransitioning] = createSignal(false);
export const setGraphTransitioning = (on: boolean): void => { setTransitioning(on); };
/** Why no graph can be edited until Tine starts again; null while one can. It
 * holds every window action a transition holds, and nothing ends it. */
export const [graphStopped, setGraphStopped] = createSignal<Msg | null>(null);
export const graphTransitioning = (): boolean => transitioning() || graphStopped() !== null;
