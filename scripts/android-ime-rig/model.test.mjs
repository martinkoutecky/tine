import assert from "node:assert/strict";
import test from "node:test";
import { applySteps, AFTER, BEFORE, expectedBlocks, loadSequences, normalizeStep, pageFor, parseBlocks, resultTable, verdict, viewBounds } from "./model.mjs";

const own = loadSequences(new URL("./sequences.json", import.meta.url).pathname);
const by = name => own.find(s => s.name === name);

test("the shipped sequences give the text a person dictated", () => {
  const texts = Object.fromEntries(own.map(s => [s.name, applySteps(s.start, s.steps).text]));
  assert.deepEqual(texts, {
    "long-open": "Start we should meet on Friday morning", "long-open-empty-block": "今天下午我们开会讨论计划",
    "long-open-default-finish": "Start we should meet on Friday", "corrected-then-commit": "Start Ice cream for all of us",
    "commit-chunks": "Start first phrase second phrase third phrase", "replace-whole": "Start recognize speech today",
    "region-reopened": "Start the quiet brown fox", "delete-and-recommit": "Start see you tomorrow",
    "paste-while-open": "Start draft words pasted words",
    "paste-finished": "Start draft words pasted words",
    "paste-plain": "Start pasted words", "paste-late": "Start draft words pasted words", "paste-copied-earlier": "Start pasted words",
    "phrases-last-open": "Start buy milk and bread then call home", "clear-then-commit": "Start Call me later today",
    "late-commit": "Start see you soon",
  });
  assert.deepEqual(applySteps("Start", by("long-open").steps).composing, [5, 38]);
});
test("the fix's sequences load, and the model agrees with their expected texts", () => {
  const theirs = loadSequences(new URL("./sequences-voice-input.json", import.meta.url).pathname);
  for (const s of theirs) assert.equal(applySteps(s.start, [...s.steps, ...s.late]).text, s.expect, s.name);
  const late = theirs.find(s => s.name === "endedAfterExit");
  assert.deepEqual(late.late.map(step => step.op), ["delay", "finishComposingText"]);
  assert.equal(late.steps[0].on, true);
  assert.equal(theirs.find(s => s.name === "ended").steps[0].on, false);
});
test("steps are accepted in three spellings and unknown ones are refused", () => {
  const want = { op: "deleteSurroundingText", before: 3, after: 0 };
  assert.deepEqual(normalizeStep(["deleteSurroundingText", 3, 0], "t"), want);
  assert.deepEqual(normalizeStep({ call: "deleteSurroundingText", args: [3, 0] }, "t"), want);
  assert.deepEqual(normalizeStep(want, "t"), want);
  assert.throws(() => normalizeStep({ op: "typeText" }, "t"), /unknown step/);
  assert.throws(() => normalizeStep({ op: "commitText" }, "t"), /needs text/);
});
test("Enter splits at the caret; a region correction leaves the caret in the middle", () => {
  assert.deepEqual(expectedBlocks(by("commit-chunks"), "enterKey"), [BEFORE, "Start first phrase second phrase third phrase", "", AFTER]);
  assert.deepEqual(expectedBlocks(by("paste-while-open"), "tapBlock"), [BEFORE, "Start draft words pasted words", AFTER]);
  assert.deepEqual(expectedBlocks(by("region-reopened"), "enterKey"), [BEFORE, "Start the quiet", " brown fox", AFTER]);
});
test("verdicts", () => {
  const want = expectedBlocks(by("long-open"), "tapBlock"), start = parseBlocks(pageFor("Start")).map(b => b.text);
  assert.equal(verdict(want, want, null), "OK");
  assert.equal(verdict(want, [...want, ""], null), "OK");
  assert.equal(verdict(want, start, want), "UNSAVED");
  assert.equal(verdict(want, start, start), "LOST");
  assert.equal(verdict(want, [BEFORE, want[1] + want[1], AFTER], null), "WRONG");
  assert.equal(verdict([BEFORE, "a", "", AFTER], [BEFORE, "a", AFTER], null), "WRONG");
  assert.equal(verdict(want, [BEFORE, want[1]], null), "LOST");
});
test("page parsing keeps empty blocks, nesting and continuation lines", () => {
  assert.deepEqual(parseBlocks("- a\n  more\n-\n\t- b\n"), [{ depth: 0, text: "a\nmore" }, { depth: 0, text: "" }, { depth: 1, text: "b" }]);
});
test("view offsets add up through the parents", () => {
  const dump = "    com.android.internal.policy.DecorView{1a V.E...... R....... 0,0-720,1280}\n"
    + "      android.widget.LinearLayout{2b V.E...... ........ 0,0-720,1196}\n"
    + "        android.widget.FrameLayout{3c V.E...... ........ 0,42-720,1196 #1020002 android:id/content}\n"
    + "          page.tine.app.RustWebView{4d VFEDHVC.. .F...... 0,10-720,1154 #1}\n";
  assert.deepEqual(viewBounds(dump, "RustWebView"), { x: 0, y: 52, width: 720, height: 1144 });
  assert.equal(viewBounds(dump, "Nope"), null);
});
test("the table counts verdicts and escapes bars", () => {
  const table = resultTable([{ sequence: "s", exit: "e", verdict: "LOST", expected: ["x", "a|b", "y"], file: ["a"], note: "" }]);
  assert.match(table, /^LOST: 1/);
  assert.match(table, /a\\\|b/);
});
