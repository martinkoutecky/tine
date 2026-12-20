import { msg } from "./i18n";
import { createSignal, type Accessor } from "solid-js";
import { backend } from "./interface";
import { graphEpoch } from "./graphSession";
import { pushToast } from "./toasts";

// A store reset also invalidates work before graphEpoch is published. The native
// generation pins calls which wait inside the backend before invoking Tauri.
let resetGeneration = 0;
const scopedClears = new Set<() => void>();

export interface Binding {
  readonly epoch: number;
  readonly resetGeneration: number;
  readonly backendGeneration: number;
}

export function captureBinding(): Binding {
  const generation = backend().graphBindingGeneration?.() ?? 0;
  return {
    epoch: graphEpoch(),
    resetGeneration,
    backendGeneration: generation,
  };
}

/** The identity of the current graph binding alone: the store-reset generation
 * and the backend binding generation, WITHOUT the display epoch. Display-only
 * repaints (page rename, typography, journal-title format) bump `graphEpoch`
 * but keep the same graph, so work that must survive them (a plugin command in
 * flight) compares this instead of `stillBound`. O(1); never throws. */
export function bindingIdentity(): string {
  return `${resetGeneration}:${backend().graphBindingGeneration?.() ?? 0}`;
}

/** R4 / I-20: is the graph binding captured in `binding` still the current
 * one? This is exactly the binding lifetime (store reset + backend binding
 * generation) and ignores the display epoch, so it is the token for a data
 * write or its bookkeeping: a save's base revision, a restored dirty mark, a
 * conflict mark. A typography toggle, a journal-title-format change or a
 * rename of another page repaints the same graph and must not retire a write
 * already in flight. Exemplar: `doSave` in src/document/save/engine.ts. O(1). */
export function bindingCurrent(binding: Binding): boolean {
  return binding.resetGeneration === resetGeneration
    && binding.backendGeneration === (backend().graphBindingGeneration?.() ?? 0);
}

/** The binding is current AND no display-only repaint has happened since it
 * was captured. Use it for a render or read-only result that depends on
 * display state (journal title format, typography, page names); never as the
 * owner of a data write, which uses `bindingCurrent`. O(1). */
export function stillBound(binding: Binding): boolean {
  return binding.epoch === graphEpoch() && bindingCurrent(binding);
}

/** Retire every binding (store reset: graph switch, restore): bumps a
 * module-private, non-reactive reset generation (not `graphEpoch`) and runs every
 * registered clear in registration order: each `graphScopedSignal`'s (closing
 * its popup) and each `clearOnBindingInvalidated` callback (e.g. the outline
 * selection). Each clear is isolated: one that throws does not stop the others
 * or the caller's remaining reset. Each failure is logged as fixed text (I-5)
 * and together they show one error toast with the fixed family `binding.clear`
 * (I-9). Never throws. Idempotent.
 * O(number of registered clears). */
export function invalidateBinding(): void {
  resetGeneration++;
  let failures = 0;
  for (const clear of scopedClears) {
    try {
      clear();
    } catch {
      failures++;
      console.error("binding.clear: a graph-scoped clear failed");
    }
  }
  if (failures > 0) {
    pushToast(msg("binding-some-state-of-the-previous-graph-could-not", { failures: String(failures) }), "error");
  }
}

/** I-20: module state that names graph content (a block id, page name or
 * selection) and outlives the component that set it, such as a popup, editor
 * or menu target mounted at the app root. Runtime block ids are derived from
 * (page path, sibling position), so the same id exists in every graph; a
 * target that survived a graph switch would write into the new graph.
 * The value carries the binding captured when it was set. It reads `null` once
 * that binding is stale and is cleared by `invalidateBinding`, so the popup
 * closes on a switch. A writer that holds the value it was opened with checks
 * `signal() === value` before writing and otherwise calls `refuseStaleWrite`.
 * Exemplar: `formulaEditor` (src/ui.ts) and FormulaEditor's `save`.
 * Reads are O(1) and track `graphEpoch`; a change of the backend binding
 * generation alone is seen on the next read but does not notify (a graph switch
 * also clears the value through `invalidateBinding`). `lifetime: "binding"`
 * keeps graph-level recovery notices through display-only epoch changes while
 * still clearing them on a graph switch. */
export function graphScopedSignal<T>(lifetime: "display" | "binding" = "display"): readonly [Accessor<T | null>, (value: T | null) => void] {
  const [held, setHeld] = createSignal<{ value: T; binding: Binding } | null>(null);
  scopedClears.add(() => setHeld(null));
  const read = () => {
    const current = held();
    return current && (lifetime === "binding" ? bindingCurrent(current.binding) : stillBound(current.binding)) ? current.value : null;
  };
  const write = (value: T | null) => setHeld(value === null ? null : { value, binding: captureBinding() });
  return [read, write] as const;
}

/** Register a clear for existing module state of the graph-scoped class that
 * is not a `graphScopedSignal` (e.g. the outline selection). The registration
 * is permanent (call it at module level); the same function registers once.
 * A throwing clear is isolated and surfaced by `invalidateBinding`. */
export function clearOnBindingInvalidated(clear: () => void): void {
  scopedClears.add(clear);
}

/** The visible refusal for a write whose popup outlived its graph. */
export function refuseStaleWrite(what: string): void {
  pushToast(msg("binding-was-not-saved-it-was-opened-in-a", { what: String(what) }), "error");
}
