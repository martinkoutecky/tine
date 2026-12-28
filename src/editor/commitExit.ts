import { blockWritable, finishPageHeaderEdit, rawToWrite, setRaw, type PendingEdit, type blockNodeBinding } from "../document";
import { serializeCalcExitCommit, type HidePolicy, type PropFormat as Format } from "../text";
import { editorCommitRecovery } from "./commitRecovery";
import { leadingMarker } from "../markers";
import { normalizePlanning } from "./planning";
import type { propertyEditorSession } from "../document";

/** Retain the accepted task state through incomplete typed markers. The end of typing
 * asks for the clock (`rawToWrite`) with the current reattached history. */
function editorMarkerBaseline(initial: string, format: Format) {
  let baseline = initial, own = initial;
  return {
    /** `raw` is what the block holds now: a state a command took away meanwhile is gone, not half typed. */
    before(raw: string): string {
      if (raw !== own || leadingMarker(raw, format)) baseline = own = raw;
      return baseline;
    },
    wrote(raw: string): void { own = raw; },
  };
}

/** Stage the settled raw for one block in O(block bytes), holding the draft if the join throws.
 * Structural callers can inspect the staged raw before applying the write. */
export function editorCommit(e: {
  id: string; binding: ReturnType<typeof blockNodeBinding>; format: () => Format;
  session: ReturnType<typeof propertyEditorSession>; hidden: () => string; hide: () => HidePolicy;
  visible: () => string; shown: () => string; calc: () => boolean; code: { join(body: string): string | null };
  element: () => HTMLElement | undefined; buffer: () => string; write: (apply: () => void, calc: boolean) => void;
}) {
  const { id, binding, format } = e;
  let rawBeforeCommit = binding.shownNode.raw;
  const baseline = editorMarkerBaseline(rawBeforeCommit, format());
  const recovery = editorCommitRecovery(id, e.element, binding.current, e.buffer);
  const writable = () => binding.writable() && blockWritable(id);
  const stage = (text: string): PendingEdit => {
    const raw = binding.node().raw;
    const unchanged = (): PendingEdit => ({ raw, editorText: text, write() {} });
    if (!writable()) return unchanged();
    if (text === e.shown()) { recovery.applied(); return unchanged(); }
    const calc = e.calc();
    const next = recovery.join(() => (calc ? null : e.code.join(text))
      ?? e.session.join(calc ? serializeCalcExitCommit(text, e.visible()) : text, e.hidden(), raw, e.hide(), format()), text);
    if (next === raw) return unchanged();
    const settled = rawToWrite(id, next, baseline.before(raw));
    return { raw: settled, editorText: text, write: () => e.write(() => {
      rawBeforeCommit = binding.node().raw;
      setRaw(id, settled);
      baseline.wrote(settled);
    }, calc) };
  };
  return { stage, commit: (text: string) => stage(text).write(), writable, recovery, rawBeforeCommit: () => rawBeforeCommit };
}

/** Normalize only a real exit, never a literal body or an occurrence handoff.
 * Header validation and cleanup use the same document boundary in both editors. */
export function commitBlockEditorExit(ctx: {
  id: string;
  text: string;
  format: Format;
  literal: boolean;
  handoff: boolean;
  commit(text: string): void;
}): void {
  ctx.commit(ctx.literal || ctx.handoff ? ctx.text : normalizePlanning(ctx.text, ctx.format));
  if (!ctx.handoff) finishPageHeaderEdit(ctx.id);
}
