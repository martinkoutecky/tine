import { EditorState, StateEffect, type AnnotationType, type ChangeSpec } from "@codemirror/state";
import type { EditorView, ViewUpdate } from "@codemirror/view";
import { historyReplaying, makeOwnNumberedList, node, pinPageWhileDrafting } from "../document";
import { autoPairing, typographyMode } from "../ui";
import { cm6InputData } from "./cm6InputIntent";
import { codeLanguageChange, codeLanguageInput, editOnTypedChar, fullWidthOnCompositionEnd, typedCharEdit } from "./typingRules";

const ownNumbered = StateEffect.define<null>();
const fenceScaffold = StateEffect.define<null>();

/** Apply the textarea's post-input edits before CM publishes the transaction.
 * Paste, commands, deletions and IME preedit never enter single-key transforms. */
export function cm6Typing(ctx: {
  id: string; format: "md" | "org"; sheet: boolean;
  current(): boolean; view(): EditorView | undefined;
  commit(text: string): void; refresh(): void; pauseCompletion(): void;
  literal(): boolean; scaffold(): void;
  projection: AnnotationType<boolean>;
}) {
  let composing = false;
  let ending = false;
  let ended = false;
  let disposed = false;
  let generation = 0;
  let endValue: string | undefined;
  let compositionBefore: string | undefined;
  /** The block's stored text when the held composition began. */
  let heldRaw: string | undefined;
  let releaseHold: (() => void) | undefined;
  const begin = () => {
    if (!ctx.current()) return;
    composing = true;
    compositionBefore ??= ctx.view()?.state.doc.toString();
    ending = false;
    ended = false;
    generation++;
    endValue = undefined;
    ctx.pauseCompletion();
    if (!releaseHold) heldRaw = node(ctx.id)?.raw;
    releaseHold ??= pinPageWhileDrafting(() => node(ctx.id)?.page);
  };
  const active = () => composing || ending || !!ctx.view()?.compositionStarted;
  const filter = EditorState.transactionFilter.of(tr => {
    if (!tr.docChanged || tr.annotation(ctx.projection)) return tr;
    if (!ctx.current()) return [];
    if (composing || tr.isUserEvent("input.type.compose")) {
      compositionBefore ??= tr.startState.doc.toString();
      return tr;
    }
    const text = tr.newDoc.toString(), s = tr.newSelection.main;
    const literal = ctx.literal(), typed = tr.isUserEvent("input.type");
    const separators: ChangeSpec[] = [];
    let inserted = "", count = 0;
    tr.changes.iterChanges((a, b, _from, to, insert) => {
      const value = insert.toString();
      if (typed) { count++; inserted += value; }
      const language = !literal && codeLanguageInput(text, ctx.format, to, value, tr.startState.doc.sliceString(a, b));
      if (language) separators.push(language.change);
    });
    if (separators.length) return [tr, { changes: separators, sequential: true }];
    if (!typed) return tr;
    const inputData = tr.annotation(cm6InputData);
    const edit = typedCharEdit(text, s.head, inputData === undefined ? inserted : inputData ?? "", ctx.sheet,
      () => count === 1 && s.empty && inserted.length === 1 && editOnTypedChar(text, s.head, inserted,
        ctx.format, literal, autoPairing(), typographyMode() === "type", true));
    if (edit === "numbered") return [tr, { changes: { from: 0, to: text.length }, selection: { anchor: 0 },
      effects: ownNumbered.of(null), sequential: true }];
    if (edit && "propertyCaret" in edit) return [tr, { selection: { anchor: edit.propertyCaret }, sequential: true }];
    if (edit) return [tr, { changes: { from: 0, to: text.length, insert: edit.value }, selection: { anchor: edit.caret },
      effects: "scaffold" in edit ? fenceScaffold.of(null) : undefined, sequential: true }];
    return tr;
  });
  const changed = (update: ViewUpdate) => {
    if (update.transactions.some(tr => tr.isUserEvent("input.type.compose")) && !ending) {
      // Android can reconcile the final composition mutation on a timer after
      // compositionend. It is a final flush, not a new unending preedit session.
      if (ended && !update.view.compositionStarted) end();
      else begin();
    }
    if (composing || ending || update.view.compositionStarted) return false;
    const text = update.docChanged ? update.state.doc.toString() : undefined;
    if (endValue !== undefined && update.transactions.some(tr => tr.isUserEvent("input") || tr.isUserEvent("delete"))) {
      const duplicate = endValue === (text ?? update.state.doc.toString());
      endValue = undefined;
      if (duplicate) return false;
    }
    if (update.transactions.some(tr => tr.effects.some(effect => effect.is(ownNumbered)))) {
      makeOwnNumberedList(ctx.id, "");
      return true;
    }
    if (text !== undefined) {
      // Hold the raw scaffold before committing, so the reactive projection
      // cannot hide its opener while the picker is being installed.
      if (update.transactions.some(tr => tr.effects.some(effect => effect.is(fenceScaffold)))) ctx.scaffold();
      ctx.commit(text);
    }
    return true;
  };
  const finish = (closing = false) => {
    if (!composing && !ending) return;
    const view = ctx.view();
    if (disposed || !view || !ctx.current()) {
      composing = ending = false;
      releaseHold?.(); releaseHold = undefined;
      return;
    }
    const text = view.state.doc.toString(), s = view.state.selection.main;
    const edit = codeLanguageChange(compositionBefore ?? text, text, ctx.format, ctx.literal())
      ?? (s.empty ? fullWidthOnCompositionEnd(text, s.head, autoPairing()) : null);
    // Keep normalization and the final CM flush local until the single commit.
    if (edit) view.dispatch({ changes: { from: 0, to: text.length, insert: edit.value },
      selection: { anchor: edit.caret }, userEvent: "input.normalize" });
    composing = ending = false;
    compositionBefore = undefined;
    ctx.commit(view.state.doc.toString());
    endValue = view.state.doc.toString();
    releaseHold?.(); releaseHold = undefined;
    if (!closing) ctx.refresh();
  };
  const end = () => {
    ended = true;
    ending = true;
    // CM's compositionend observer queues its final DOM reconciliation before
    // our handler. Finish after that flush, including an immediate blur.
    const at = generation;
    queueMicrotask(() => { if (at === generation) finish(); });
  };
  const input = (event: InputEvent) => {
    if (event.isComposing && !composing) begin();
    if (composing || ending) return false;
    const duplicate = endValue === ctx.view()?.state.doc.toString();
    endValue = undefined;
    // A platform notification can retry a refused commit without changing
    // CM's state again. Unchanged successful commits remain no-ops.
    if (!duplicate && ctx.view()) ctx.commit(ctx.view()!.state.doc.toString());
    return !duplicate;
  };
  // A plain key in the same event turn as compositionend still owns its normal
  // editor command (desktop WebKit). Native confirming/229 keys never call this.
  // The key acts on the text on screen: CM holds DOM changes back (Android: the final composition text arrives
  // after compositionend and waits a frame), and its own keydown flushes them before acting. Tine's listeners
  // act first, so they flush here; otherwise Enter splits the text without it and the closing editor drops it (GH #767).
  const beforeKey = () => {
    const view = ctx.view();
    if (view) (view as unknown as { observer: { forceFlush(): void } }).observer.forceFlush();
    if (ending && !view?.compositionStarted) finish();
  };
  /** The editor is going away. A composition nobody ended holds text that exists only in the view: a tap on
   *  another block moves editing without a blur, and a voice keyboard may never end its composition. Save it
   *  as a blur does (GH #767). A block written since the composition began is left alone: its view only lags
   *  the store, and whoever wrote the block took the text from the view. An editor closed by undo or redo
   *  writes nothing, as before: history keeps its stacks. */
  const dispose = () => {
    try {
      if ((composing || ending) && !historyReplaying() && node(ctx.id)?.raw === heldRaw) finish(true);
    } catch { /* a refused save was reported with its text (commitRecovery); the editor still closes */ }
    disposed = true; releaseHold?.(); releaseHold = undefined;
  };
  return { filter, changed, begin, end, finish, input, active, settling: () => ending, beforeKey, dispose };
}
