import { EditorState, StateEffect, type AnnotationType, type ChangeSpec } from "@codemirror/state";
import type { EditorView, ViewUpdate } from "@codemirror/view";
import { historyReplaying, makeOwnNumberedList, node, pinPageWhileDrafting } from "../document";
import { autoPairing, typographyMode } from "../ui";
import { cm6InputData } from "./cm6InputIntent";
import type { UndoStep } from "./commitExit";
import { codeLanguageChange, codeLanguageInput, editOnTypedChar, fullWidthOnCompositionEnd, typedCharEdit } from "./typingRules";

const ownNumbered = StateEffect.define<null>();
const fenceScaffold = StateEffect.define<null>();

const WHOLE = ["input.paste", "input.drop", "move.drop", "delete.cut"];
const undoStep = ({ transactions }: ViewUpdate): UndoStep => {
  const is = (event: string) => transactions.some(tr => tr.isUserEvent(event));
  return WHOLE.some(is) ? "own" : is("input.normalize") ? "join" : "typing";
};

/** Apply the textarea's post-input edits before CM publishes the transaction.
 * Paste, commands, deletions and IME preedit never enter single-key transforms.
 * The one rule for saving (GH #767): text on screen is in the store. Every text change the view takes is
 * committed at once, composing or not; a voice keyboard may never end its composition. Only what would disturb
 * the keyboard waits for the end: normalization, auto-pairing, completion, structure keys and redrawing the view. */
export function cm6Typing(ctx: {
  id: string; format: "md" | "org"; sheet: boolean;
  current(): boolean; view(): EditorView | undefined;
  commit(text: string, step?: UndoStep): void; /** Bring the view to the store's text; `ended` even if CM still counts a composition. */ sync(ended: true): void; refresh(): void; pauseCompletion(): void;
  literal(): boolean; scaffold(): void; /** A composition has ended. */ composed(): void;
  projection: AnnotationType<boolean>;
}) {
  let composing = false;
  let ending = false;
  let ended = false;
  let pasted = false;
  let generation = 0;
  let endValue: string | undefined;
  let compositionBefore: string | undefined;
  let releaseHold: (() => void) | undefined;
  const begin = () => {
    if (!ctx.current()) return;
    composing = true;
    compositionBefore ??= ctx.view()?.state.doc.toString();
    ending = false;
    ended = pasted = false;
    generation++;
    endValue = undefined;
    ctx.pauseCompletion();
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
    const text = update.docChanged ? update.state.doc.toString() : undefined, step = undoStep(update);
    if (composing || ending || update.view.compositionStarted) {
      // Three texts can be on screen and not stored: one whose commit was refused (reported with its text), one in
      // an editor that is no longer writable, and a DOM change of the frame in which CM holds an Android Enter or
      // Backspace back while the editor closes.
      if (text !== undefined) ctx.commit(text, step);
      return false;
    }
    if (endValue !== undefined && update.transactions.some(tr => tr.isUserEvent("input") || tr.isUserEvent("delete"))) {
      const duplicate = endValue === (text ?? update.state.doc.toString());
      endValue = undefined;
      if (duplicate) { if (text !== undefined) ctx.commit(text, step); return false; } // no write when it is stored already
    }
    if (update.transactions.some(tr => tr.effects.some(effect => effect.is(ownNumbered)))) {
      makeOwnNumberedList(ctx.id, "");
      return true;
    }
    if (text !== undefined) {
      // Hold the raw scaffold before committing, so the reactive projection
      // cannot hide its opener while the picker is being installed.
      if (update.transactions.some(tr => tr.effects.some(effect => effect.is(fenceScaffold)))) ctx.scaffold();
      ctx.commit(text, step);
    }
    return true;
  };
  const finish = (closing = false) => {
    if (!composing && !ending) return;
    const view = ctx.view();
    if (view && ctx.current()) {
      ctx.sync(true); // a write to the block during the composition waited for this; normalize its text, not the old one
      const text = view.state.doc.toString(), s = view.state.selection.main;
      const edit = codeLanguageChange(compositionBefore ?? text, text, ctx.format, ctx.literal())
        ?? (s.empty && !pasted ? fullWidthOnCompositionEnd(text, s.head, autoPairing()) : null);
      if (edit) view.dispatch({ changes: { from: 0, to: text.length, insert: edit.value },
        selection: { anchor: edit.caret }, userEvent: "input.normalize" });
      endValue = view.state.doc.toString();
    }
    composing = ending = false;
    compositionBefore = undefined;
    releaseHold?.(); releaseHold = undefined;
    ctx.composed();
    if (!closing) ctx.refresh();
  };
  const end = (event?: Event) => {
    pasted = (event as UIEvent | undefined)?.detail === 1; // editorClipboard's own end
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
  // CM holds some DOM changes back (Android: the final composition text waits a frame); take them now.
  const flush = () => (ctx.view() as unknown as { observer: { forceFlush(): void } } | undefined)?.observer.forceFlush();
  // A plain key in the same event turn as compositionend still owns its normal
  // editor command (desktop WebKit). Native confirming/229 keys never call this.
  // The key acts on the text on screen: Tine's listeners run before CM's own keydown flush.
  const beforeKey = () => {
    flush();
    if (ending && !ctx.view()?.compositionStarted) finish();
  };
  /** The editor is going away: a tap on another block unmounts it without a blur. Its text is in the store except a
   *  DOM change CM still holds; a composition nobody ended is normalized here, as a blur does. An editor closed by undo or redo writes nothing: history keeps its stacks. */
  const dispose = () => {
    try { if (!historyReplaying()) { flush(); finish(true); } }
    catch { /* a refused save was reported with its text (commitRecovery); the editor still closes */ }
    composing = ending = false;
    releaseHold?.(); releaseHold = undefined;
  };
  return { filter, changed, begin, end, finish, input, active, settling: () => ending, beforeKey, dispose };
}
