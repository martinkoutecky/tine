import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { assertGraphUnchanged, graphBytes } from "./e2e-graph-bytes.mjs";

function graph(t) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "tine-graph-bytes-"));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  fs.mkdirSync(path.join(root, "logseq"));
  fs.mkdirSync(path.join(root, "pages"));
  fs.writeFileSync(path.join(root, "pages/A.md"), "- a\n");
  return root;
}
const write = (root, name, text) => fs.writeFileSync(path.join(root, name), text);

test("the graph id written on open is the one new file allowed", t => {
  const root = graph(t), before = graphBytes(root);
  write(root, "logseq/tine-graph-id", "one\n");
  assertGraphUnchanged(before, root, "open");
  write(root, "logseq/other", "x\n");
  assert.throws(() => assertGraphUnchanged(before, root, "open"), /"added":\["logseq\/other"\]/);
});

test("a changed, removed or new file or folder is named", t => {
  const root = graph(t), before = graphBytes(root);
  write(root, "pages/A.md", "- b\n");
  assert.throws(() => assertGraphUnchanged(before, root, "fold"), /"changed":\["pages\/A\.md"\]/);
  fs.rmSync(path.join(root, "pages/A.md"));
  assert.throws(() => assertGraphUnchanged(before, root, "fold"), /"removed":\["pages\/A\.md"\]/);
  write(root, "pages/A.md", "- a\n");
  fs.mkdirSync(path.join(root, "assets"));
  assert.throws(() => assertGraphUnchanged(before, root, "fold"), /"added":\["assets\/"\]/);
});

test("a graph id that was already there may not change or go", t => {
  const root = graph(t);
  write(root, "logseq/tine-graph-id", "one\n");
  const before = graphBytes(root);
  write(root, "logseq/tine-graph-id", "two\n");
  assert.throws(() => assertGraphUnchanged(before, root, "read"), /"changed":\["logseq\/tine-graph-id"\]/);
  fs.rmSync(path.join(root, "logseq/tine-graph-id"));
  assert.throws(() => assertGraphUnchanged(before, root, "read"), /"removed":\["logseq\/tine-graph-id"\]/);
});
