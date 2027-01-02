// Undo in a field. The web view's own is for nobody: it has one list for the whole page, in which what the editor does to its drawing
// stands too, so that one press too many in a field takes words out of a block. So each field has a list of its own here, and no field
// does anything for it. It begins with what stood there when he came; at its beginning a press does nothing.

type Field = HTMLInputElement | HTMLTextAreaElement;
type Cursor = readonly [from: number, to: number];
interface Step {
  readonly words: string;
  /** Where the cursor is when one comes back to this. */
  before: Cursor | null;
  /** And when one comes to it again. */
  readonly after: Cursor | null;
}
interface Steps {
  all: Step[];
  at: number;
  /** What he is just doing: letters one behind the other are one step, till a new word begins. */
  run: { readonly kind: string; readonly until: number } | null;
  /** What those who hear `change` know, and whether an Undo came since; WebKit tells them only of what was typed. */
  told: string;
  isUndone: boolean;
}
const MOST = 500;
const steps = new WeakMap<Field, Steps>();
let composition = 0;

const isField = (on: EventTarget | null): on is Field => on instanceof HTMLTextAreaElement || (on instanceof HTMLInputElement && !/^(checkbox|radio|file|button|submit|color|range)$/.test(on.type));
const cursorIn = (field: Field): Cursor | null => (field.selectionStart === null || field.selectionEnd === null ? null : [field.selectionStart, field.selectionEnd]);
const stepOf = (field: Field): Step => ({ words: field.value, before: null, after: cursorIn(field) });

/** With what the program has put in meanwhile: that is a step as well. */
function known(field: Field): Steps {
  const its = steps.get(field);
  if (!its) return begins(field, field.value);
  if (its.all[its.at]!.words !== field.value) puts(its, stepOf(field));
  return its;
}
function puts(its: Steps, step: Step): void {
  its.all = [...its.all.slice(0, its.at + 1), step].slice(-MOST);
  its.at = its.all.length - 1;
  its.run = null;
}
/** It is for something else now. `words`: what stood there, if his first letter has taken its place already. */
export function begins(field: Field, words: string): Steps {
  const its: Steps = { all: [{ words, before: [0, words.length], after: null }], at: 0, run: null, told: words, isUndone: false };
  steps.set(field, its);
  if (field.value !== words) {
    puts(its, stepOf(field));
    its.run = { kind: "insertText", until: field.selectionEnd ?? field.value.length };
  }
  return its;
}

/** Answers whether that was a field; then the key is done, also if there was nothing to take back. */
export function undoes(on: EventTarget | null, which: "undo" | "redo"): boolean {
  if (!isField(on)) return false;
  const its = known(on);
  const to = its.at + (which === "undo" ? -1 : 1);
  const step = its.all[to];
  if (!step || on.readOnly) return true;
  [its.at, its.run, its.isUndone] = [to, null, true];
  on.value = step.words;
  const cursor = which === "undo" ? (step.before ?? step.after) : step.after;
  if (cursor && cursorIn(on)) on.setSelectionRange(...cursor);
  on.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: which === "undo" ? "historyUndo" : "historyRedo" }));
  return true;
}

function wrote(field: Field, { inputType }: InputEvent): void {
  if (/^history/.test(inputType)) return;
  const its = steps.get(field);
  if (!its) return void begins(field, field.value);
  const [was, now] = [its.all[its.at]!, stepOf(field)];
  if (was.words === now.words) return;
  // (from `execCommand` WebKit gives it no name)
  const kind = /Composition/.test(inputType) ? `composition ${composition}` : inputType || "insertText";
  const until = now.after?.[1] ?? now.words.length;
  const { run } = its;
  const isOne = now.words.length - was.words.length === 1;
  const goesOn = run?.kind === kind && (!/^insert(Text)?$/.test(kind) || (isOne && run.until === until - 1 && !/\s\S$/.test(now.words.slice(0, until)))) && !/Paste|Drop|Cut|LineBreak|Paragraph/.test(kind);
  if (goesOn) its.all = [...its.all.slice(0, its.at), now];
  else puts(its, now);
  its.run = { kind, until };
}

/** Once in each page that has fields. */
export function keepsSteps(): void {
  const hears = <K extends "focusin" | "blur" | "change" | "compositionstart" | "beforeinput" | "input">(type: K, does: (field: Field, e: WindowEventMap[K]) => void): void =>
    window.addEventListener(type, (e) => void (isField(e.target) && does(e.target, e)), true);
  hears("focusin", (field) => {
    const its = known(field);
    [its.told, its.isUndone] = [field.value, false];
  });
  hears("compositionstart", () => void composition++);
  hears("beforeinput", (field) => {
    const its = known(field);
    const now = cursorIn(field);
    if (its.run?.until !== now?.[1] && its.run?.kind !== `composition ${composition}`) its.run = null;
    if (!its.run) its.all[its.at]!.before = now;
  });
  hears("input", wrote);
  hears("change", (field) => {
    const its = known(field);
    [its.told, its.isUndone] = [field.value, false];
  });
  hears("blur", (field) => {
    const its = known(field);
    if (its.isUndone && its.told !== field.value) field.dispatchEvent(new Event("change", { bubbles: true }));
  });
  // and nobody else gets at the web view's list
  window.addEventListener("beforeinput", (e) => {
    if (!/^history/.test(e.inputType)) return;
    e.preventDefault();
    e.stopImmediatePropagation();
  }, true);
}
