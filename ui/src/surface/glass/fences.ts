// The fences of a code block can't be eaten from beside them (chapter 02): a break between a fence and a line with words stays. An
// empty code block goes as a whole.
import type { Transaction, TransactionSpec } from "@codemirror/state";
import type { CodeRange } from "./only-code";

/** `codes`: the code blocks of the row, with their fences. null: nothing of theirs is touched. */
export function withoutFences(tr: Transaction, codes: readonly CodeRange[]): readonly TransactionSpec[] | null {
  const { doc, selection } = tr.startState;
  let gone: CodeRange | null = null;
  tr.changes.iterChangedRanges((from, to) => void (gone = { from, to }));
  const { from, to } = gone ?? { from: 0, to: 0 };
  const goes = (at: number): boolean => from <= at && at < to;
  for (const { from: first, to: last } of codes) {
    const [begins, ends] = [doc.lineAt(first), doc.lineAt(last)];
    if (goes(begins.to) || goes(ends.from - 1)) {
      const isEmpty = ends.number - begins.number === 1 || (ends.number - begins.number === 2 && !doc.line(begins.number + 1).length);
      return isEmpty && tr.isUserEvent("delete.backward") && selection.main.head > begins.to ? [{ changes: { from: begins.from, to: ends.to }, selection: { anchor: begins.from }, userEvent: "delete.backward", scrollIntoView: true }] : [];
    }
    if (goes(begins.from - 1) && doc.line(begins.number - 1).length) return [];
    if (goes(ends.to) && doc.line(ends.number + 1).length) return [];
  }
  return null;
}
