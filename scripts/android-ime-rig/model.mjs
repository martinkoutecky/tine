// The parts of the rig that need no device: sequence files, what an InputConnection should do to a text,
// the Markdown the graph file should hold afterwards, and the verdict.
import fs from "node:fs";

const OPS = ["setComposingText", "commitText", "finishComposingText", "setComposingRegion", "setSelection",
  "deleteSurroundingText", "performEditorAction", "sendKeyEvent", "beginBatchEdit", "endBatchEdit",
  "getTextBeforeCursor", "hide", "delay", "neverFinish", "paste"];
const NEEDS = { setComposingText: ["text"], commitText: ["text"], setComposingRegion: ["start", "end"],
  setSelection: ["start", "end"], deleteSurroundingText: ["before"], sendKeyEvent: ["key"], delay: ["ms"], paste: ["text"] };
/** The argument names of a call written as an array, e.g. ["deleteSurroundingText", 3, 0]. */
const POSITIONAL = { setComposingText: ["text", "cursor"], commitText: ["text", "cursor"], setComposingRegion: ["start", "end"],
  setSelection: ["start", "end"], deleteSurroundingText: ["before", "after"], performEditorAction: ["action"],
  sendKeyEvent: ["key"], delay: ["ms"], neverFinish: ["on"], getTextBeforeCursor: ["n"] };
const GROW_MS = 150;

/** One step in any accepted spelling: {op,...}, {call|method|type,...,args:[...]}, or ["op", ...args]. */
export function normalizeStep(step, where) {
  let op, rest;
  if (Array.isArray(step)) { op = step[0]; rest = { args: step.slice(1) }; }
  else { const { op: a, call, method, type, ...others } = step; op = a ?? call ?? method ?? type; rest = others; }
  if (op === "wait" || op === "sleep") op = "delay";
  if (!OPS.includes(op)) throw new Error(`${where}: unknown step ${JSON.stringify(step)}`);
  const { args, ...named } = rest;
  (args ?? []).forEach((value, i) => {
    const name = POSITIONAL[op]?.[i];
    if (!name) throw new Error(`${where}: too many arguments in ${JSON.stringify(step)}`);
    named[name] = value;
  });
  for (const name of NEEDS[op] ?? []) if (named[name] === undefined) throw new Error(`${where}: ${op} needs ${name}`);
  return { op, ...named };
}

/** Reads a sequence file: an array, or {sequences:[...]}. `grow` is shorthand for a composition set 150 ms apart. */
export function loadSequences(file) {
  const json = JSON.parse(fs.readFileSync(file, "utf8"));
  const list = Array.isArray(json) ? json : json.sequences;
  if (!Array.isArray(list) || !list.length) throw new Error(`${file}: no sequences`);
  const names = new Set();
  return list.map((entry, i) => {
    const name = String(entry.name ?? entry.id ?? `sequence-${i + 1}`).replace(/[^\w.-]+/g, "-");
    const where = `${file}: ${name}`;
    if (names.has(name)) throw new Error(`${where}: name used twice`);
    names.add(name);
    const steps = [], start = entry.start ?? "Start";
    for (const text of entry.grow ?? []) steps.push({ op: "setComposingText", text }, { op: "delay", ms: GROW_MS });
    // ["exit"] in a list marks where the block is left; the calls after it are the late ones.
    const calls = entry.steps ?? entry.calls ?? [], leaves = calls.findIndex(step => (step.op ?? step[0]) === "exit");
    for (const step of leaves < 0 ? calls : calls.slice(0, leaves)) steps.push(normalizeStep(step, where));
    const late = [...(leaves < 0 ? [] : calls.slice(leaves + 1)), ...(entry.late ?? [])].map(step => normalizeStep(step, where));
    if (!steps.length) throw new Error(`${where}: no steps`);
    // "voice-input sequences v1" says that a composition left open must stay open.
    const open = json.format?.startsWith("voice-input sequences") && !!applySteps(start, steps)?.composing;
    // Always sent: the keyboard keeps the setting between sequences.
    steps.unshift({ op: "neverFinish", on: entry.neverFinish ?? open });
    return { name, note: entry.note ?? entry.style ?? "", start, steps, late, expect: entry.expect };
  });
}

/** What the calls do to a plain text field (android.view.inputmethod.InputConnection's documentation). */
export function applySteps(start, steps) {
  let text = start, from = start.length, to = start.length, region = null;
  const replace = (a, b, insert, cursor) => {
    text = text.slice(0, a) + insert + text.slice(b);
    const caret = cursor > 0 ? a + insert.length + cursor - 1 : a + cursor;
    from = to = Math.max(0, Math.min(text.length, caret));
  };
  for (const s of steps) {
    const [a, b] = region ?? [from, to];
    if (s.op === "setComposingText") {
      replace(a, b, s.text, s.cursor ?? 1);
      region = s.text ? [a, a + s.text.length] : null;
    } else if (s.op === "commitText") { replace(a, b, s.text, s.cursor ?? 1); region = null; }
    else if (s.op === "finishComposingText") region = null;
    else if (s.op === "paste") { replace(from, to, s.text, 1); region = null; } // at the caret; the composed text stays
    else if (s.op === "setComposingRegion") {
      const [lo, hi] = [s.start, s.end].sort((x, y) => x - y).map(n => Math.max(0, Math.min(text.length, n)));
      region = lo === hi ? null : [lo, hi];
    } else if (s.op === "setSelection") { from = Math.min(s.start, s.end); to = Math.max(s.start, s.end); }
    else if (s.op === "deleteSurroundingText") {
      const after = Math.min(s.after ?? 0, text.length - to), before = Math.min(s.before, from);
      text = text.slice(0, from - before) + text.slice(from, to) + text.slice(to + after);
      if (region) region = region.map(n => n >= from ? Math.max(from - before, n - before) : Math.min(n, from - before));
      from -= before; to -= before;
    } else if (["sendKeyEvent", "performEditorAction"].includes(s.op)) return null; // the app decides: such a sequence states `expect`
  }
  return { text, caret: to, composing: region };
}

export const BEFORE = "The block above";
export const AFTER = "The block below";
export const pageFor = start => `- ${BEFORE}\n- ${start}\n- ${AFTER}\n`;

/** The top-level and nested blocks of a small Markdown page, each {depth, text}. */
export function parseBlocks(markdown) {
  const blocks = [];
  for (const line of markdown.replace(/\r/g, "").split("\n")) {
    const bullet = /^(\t*)-(?: (.*))?$/.exec(line);
    if (bullet) blocks.push({ depth: bullet[1].length, text: bullet[2] ?? "" });
    else if (line.trim() && blocks.length) blocks.at(-1).text += "\n" + line.trimStart();
    else if (line.trim()) blocks.push({ depth: -1, text: line });
  }
  return blocks;
}

/** The block texts the page should hold. Enter splits the block at the caret. */
export function expectedBlocks(sequence, exit) {
  const result = applySteps(sequence.start, sequence.steps);
  const text = sequence.expect ?? result?.text;
  if (text === undefined) throw new Error(`${sequence.name}: needs "expect", because it presses a key`);
  const caret = result?.text === text ? result.caret : text.length;
  const own = exit.startsWith("enter") ? [text.slice(0, caret), text.slice(caret)] : [text];
  return [BEFORE, ...own, AFTER];
}

/** Editors may drop a space that ends a block; the file never keeps it. A trailing empty block (a tap on blank space adds one) is not a loss. */
const comparable = texts => {
  const list = texts.map(text => text.replace(/\u00a0/g, " ").trimEnd());
  while (list.length > 3 && list.at(-1) === "") list.pop();
  return list;
};
const same = (a, b) => JSON.stringify(comparable(a)) === JSON.stringify(comparable(b));

/**
 * OK: the file holds what was entered. UNSAVED: it does not, but the app still shows it.
 * LOST: text is missing from both. WRONG: nothing is missing, but the page differs (doubled text, a missing split).
 */
export function verdict(expected, fileBlocks, screenBlocks) {
  if (same(expected, fileBlocks)) return "OK";
  if (screenBlocks && same(expected, screenBlocks)) return "UNSAVED";
  const squash = texts => texts.join("").replace(/\s+/g, "");
  const all = squash(fileBlocks);
  return expected.every(text => all.includes(squash([text]))) ? "WRONG" : "LOST";
}

/** Where a view is on the screen, from the view tree of `dumpsys activity top`: offsets are relative to the parent. */
export function viewBounds(dump, className) {
  const parents = [];
  for (const line of dump.split("\n")) {
    const m = /^(\s*)([\w.$]+)\{\S+ \S+ \S+ (-?\d+),(-?\d+)-(-?\d+),(-?\d+)/.exec(line);
    if (!m) continue;
    const indent = m[1].length, [x, y, r, b] = m.slice(3).map(Number);
    while (parents.length && parents.at(-1).indent >= indent) parents.pop();
    const base = parents.at(-1) ?? { x: 0, y: 0 };
    const here = { indent, x: base.x + x, y: base.y + y };
    parents.push(here);
    if (m[2].split(".").at(-1) === className) return { x: here.x, y: here.y, width: r - x, height: b - y };
  }
  return null;
}

export function resultTable(results) {
  const cell = value => String(value ?? "").replace(/\|/g, "\\|").replace(/\n/g, "⏎");
  const rows = results.map(r => `| ${[r.sequence, r.exit, r.verdict, r.expected?.slice(1, -1).join(" ⏎ "), r.file?.join(" ⏎ "), r.screen?.join(" ⏎ "), r.note].map(cell).join(" | ")} |`);
  const count = {};
  for (const r of results) count[r.verdict] = (count[r.verdict] ?? 0) + 1;
  return `${Object.entries(count).map(([k, n]) => `${k}: ${n}`).join(", ")}\n\n| Sequence | Exit | Verdict | Expected in the block | File | Screen | Note |\n|---|---|---|---|---|---|---|\n${rows.join("\n")}\n`;
}
