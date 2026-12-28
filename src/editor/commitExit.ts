import { blockWritable, finishPageHeaderEdit, rawToWrite, retitled, setRaw, type PendingEdit, type blockNodeBinding } from "../document";
import { serializeCalcExitCommit, type HidePolicy, type PropFormat as Format } from "../text";
import { editorCommitRecovery } from "./commitRecovery";
import { leadingMarker } from "../markers";
import { normalizePlanning } from "./planning";
import type { propertyEditorSession } from "../document";

export type UndoStep = Parameters<typeof setRaw>[2];

/** Retain the accepted task state through incomplete typed markers. The end of typing
 * asks for the clock (`rawToWrite`) with the current reattached history. */
function editorMarkerBaseline(initial: string, format: Format) {
  let baseline = initial, own = initial;
  return {
    /** `raw` is what the block holds now: a state a command took away meanwhile is gone, not half typed. Any other
     *  line written meanwhile, as an id is, leaves the state kept. */
    before(raw: string): string {
      if (leadingMarker(raw, format) || raw !== own && leadingMarker(own, format)) baseline = raw;
      own = raw;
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
  const stage = (text: string, step?: UndoStep, change?: Parameters<typeof retitled>[1]): PendingEdit => {
    const raw = binding.node().raw;
    const unchanged = (): PendingEdit => ({ raw, editorText: text, write() {} });
    if (!writable()) return unchanged();
    const same = text === e.shown(), calc = e.calc();
    if (same) recovery.applied();
    const next = same ? raw : recovery.join(() => (calc ? null : e.code.join(text))
      ?? e.session.join(calc ? serializeCalcExitCommit(text, e.visible()) : text, e.hidden(), raw, e.hide(), format()), text);
    if (next === raw && !change) return unchanged();
    const before = baseline.before(raw), titled = change && retitled(id, change, next, before);
    const settled = typeof titled === "string" ? titled : rawToWrite(id, next, before);
    if (settled === raw) return unchanged();
    return { raw: settled, editorText: text, write: () => e.write(() => {
      rawBeforeCommit = binding.node().raw;
      setRaw(id, settled, step);
      baseline.wrote(settled);
    }, calc) };
  };
  /** Store `text` with the block's title changed, in one write and as one undo step. The text the editor shows then,
   *  which its own buffer may not hold yet. */
  const retitle = (text: string, change: Parameters<typeof retitled>[1]): string => {
    if (!writable()) return text;
    stage(text, "own", change).write();
    return e.shown().replace(/\r\n?/g, "\n");
  };
  return { stage: (text: string, step?: UndoStep) => stage(text, step), retitle, commit: (text: string, step?: UndoStep) => stage(text, step).write(), writable, recovery, rawBeforeCommit: () => rawBeforeCommit };
}

/** Normalize only a real exit, never a literal body or an occurrence handoff. What was typed is the user's edit; putting
 * it in order is not, also after an Undo that brought back a text in the middle of an edit.
 * Header validation and cleanup use the same document boundary in both editors. */
export function commitBlockEditorExit(ctx: {
  id: string;
  text: string;
  format: Format;
  literal: boolean;
  handoff: boolean;
  commit(text: string, step?: UndoStep): void;
}): void {
  ctx.commit(ctx.text);
  if (!ctx.literal && !ctx.handoff) ctx.commit(normalizePlanning(ctx.text, ctx.format), "none");
  if (!ctx.handoff) finishPageHeaderEdit(ctx.id);
}
