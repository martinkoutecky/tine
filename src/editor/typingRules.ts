import type { EditorOriginalKey } from "../actions";
import { codeFences, rangeInLiteral, calcSource, languageEntry, typoTypeReplace } from "../text";
import { fullWidthCloserEdit, fullWidthRefReplace } from "./autocomplete";
import { autoPairInsertOnInput, backspacePairEdit, SELECTION_WRAP, wrapSelectionEdit } from "./autopair";

type Format = "md" | "org";
const FENCE_SCAFFOLD = "```\n\n```";

/** Typing decisions use editor-buffer UTF-16 offsets and touch at most one block. */
export function selectionWrapOnKey(event: EditorOriginalKey, command: string | null, start: number, end: number, text: () => string) {
  return command || start === end || event.ctrlKey || event.metaKey || !Object.hasOwn(SELECTION_WRAP, event.key)
    ? null : wrapSelectionEdit(text(), start, end, event.key);
}

export function pairOnBackspace(text: string, caret: number, event: KeyboardEvent, pairing: boolean) {
  if (event.ctrlKey || event.metaKey || event.altKey || (!pairing && (text[caret - 1] !== "[" || text[caret] !== "]"))) return null;
  return backspacePairEdit(text, caret);
}

export function fullWidthOnCompositionEnd(text: string, caret: number, pairing: boolean) {
  return fullWidthRefReplace(text, caret) ?? fullWidthCloserEdit(text, caret, pairing);
}

/** OG property-name authoring moves the caret before an empty property delimiter. */
export function propertyNameInputCaret(value: string, caret: number, inserted: string, sheet: boolean): number | null {
  if (sheet || inserted !== ":" || caret < 2) return null;
  const start = value.lastIndexOf("\n", caret - 3) + 1;
  return caret - start === 2 && value.slice(start, caret) === "::" ? start : null;
}

/** One typed character, in one order for both engines (TYPE-ORDER): the property-name caret move first, else the
 * typed-character edit `edit` computes. The two never both apply. */
export function typedCharEdit(value: string, caret: number, propertyInput: string, sheet: boolean,
    edit: () => ReturnType<typeof editOnTypedChar> | false) {
  const propertyCaret = propertyNameInputCaret(value, caret, propertyInput, sheet);
  return propertyCaret !== null ? { propertyCaret } : edit() || null;
}

export function editOnTypedChar(text: string, caret: number, ch: string, format: Format, literal: boolean,
    pairing: boolean, typography: boolean, collapsed: boolean) {
  if (!literal && ch === "`" && format === "md" && text === "```" && caret === 3)
    return { value: FENCE_SCAFFOLD, caret, scaffold: true };
  if (!literal && ch === " " && text === "1. ") return "numbered" as const;
  const wide = !collapsed ? null : "【（〈".includes(ch) ? fullWidthRefReplace(text, caret)
    : "】）".includes(ch) ? fullWidthCloserEdit(text, caret, pairing) : null;
  return wide ?? autoPairInsertOnInput(text, caret, ch, pairing)
    ?? (!literal && typography ? typoTypeReplace(text, caret, ch,
      (from, to) => calcSource(text) !== null || rangeInLiteral(text, format, from, to)) : null);
}

/** Use the parser-owned language slot to supply a missing Org separator. */
export function codeLanguageInput(text: string, format: Format, caret: number, inserted: string, replaced = "", literal = false) {
  if (literal) return null;
  let start = 0, oldEnd = replaced.length, end = inserted.length;
  while (start < oldEnd && start < end && replaced[start] === inserted[start]) start++;
  while (oldEnd > start && end > start && replaced[oldEnd - 1] === inserted[end - 1]) { oldEnd--; end--; }
  caret -= inserted.length - end;
  inserted = inserted.slice(start, end);
  if (!inserted || inserted.trimStart() !== inserted) return null;
  const from = caret - inserted.length;
  const before = text.slice(0, from) + text.slice(caret);
  const fence = codeFences(before, format).find(fence => fence.delimEnd === from);
  const entry = fence && languageEntry(before, fence);
  return entry?.separator ? { value: text.slice(0, from) + entry.separator + text.slice(from), caret: caret + entry.separator.length,
    change: { from, insert: entry.separator } } : null;
}

/** Whole-buffer input uses the same slot lookup as the changed-range adapter. */
export function codeLanguageChange(before: string, text: string, format: Format, literal = false) {
  return before === text ? null : codeLanguageInput(text, format, text.length, text, before, literal);
}
