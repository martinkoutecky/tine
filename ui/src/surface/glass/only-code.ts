// Who clicks into the code of a block writes in the code alone: its fences, and the signs in the rest of the block, stay as they
// are when nobody writes there. When the cursor leaves the code, or something else of the block is clicked, the whole block is
// shown with its signs, until he leaves the block (chapter 03).
import { type ChangeDesc, type EditorState, StateEffect, StateField } from "@codemirror/state";
import { focusOf, pressedField, writtenAt, writtenRow } from "./focus";

/** The code, in the document. */
export interface CodeRange {
  readonly from: number;
  readonly to: number;
}

export const setOnlyCode: ReturnType<typeof StateEffect.define<CodeRange>> = StateEffect.define<CodeRange>();

const moved = (code: CodeRange | null, changes: ChangeDesc): CodeRange | null => code && { from: changes.mapPos(code.from, -1), to: changes.mapPos(code.to, 1) };
const isIn = (code: CodeRange, { anchor, head }: { readonly anchor: number; readonly head: number }): boolean => Math.min(anchor, head) >= code.from && Math.max(anchor, head) <= code.to;

/** `now`: where one writes; `seen`: how it is drawn, which stays while the mouse is pressed, as `writtenAt` does. */
export const onlyCodeField: StateField<{ readonly now: CodeRange | null; readonly seen: CodeRange | null }> = StateField.define({
  create: () => ({ now: null as CodeRange | null, seen: null as CodeRange | null }),
  update(before, tr) {
    let now = tr.docChanged ? moved(before.now, tr.changes) : before.now;
    for (const e of tr.effects) if (e.is(setOnlyCode)) now = e.value;
    if (now && (focusOf(tr.state) !== "cursor" || !isIn(now, tr.state.selection.main))) now = null;
    const seen = tr.state.field(pressedField) ? moved(before.seen, tr.changes) : now;
    return now === before.now && seen === before.seen ? before : { now, seen };
  },
});

export const onlyCode = (state: EditorState): CodeRange | null => state.field(onlyCodeField).now;

/** The row that is written in and shows its signs. */
export function rowWithSigns(state: EditorState): number | undefined {
  const { seen } = state.field(onlyCodeField);
  const at = writtenAt(state);
  return seen && at && isIn(seen, at) ? undefined : writtenRow(state);
}
