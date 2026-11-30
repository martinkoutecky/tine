#!/usr/bin/env node
// Records develop's paste outcomes into src/fixtures/paste-develop-outcomes.json by running develop's own code:
// clipboard.pasteDevelop.test.ts is copied into a develop checkout, whose vitest runs it (recording, with
// $PASTE_OUTCOMES_OUT set) against that tree's paste and its vendored wasm. Run once per change of the family:
//
//   git worktree add /tmp/develop <develop commit>   (or git archive <commit> | tar -x -C /tmp/develop)
//   ln -s "$PWD/node_modules" /tmp/develop/node_modules
//   node src/clipboard.pasteDevelop.generate.mjs /tmp/develop <develop commit>
import { copyFileSync, readFileSync, writeFileSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const [checkout, commit] = process.argv.slice(2);
if (!checkout || !commit) throw new Error("usage: generate.mjs <develop checkout> <develop commit>");
const here = dirname(fileURLToPath(import.meta.url));
const fixture = join(here, "fixtures", "paste-develop-outcomes.json");
const raw = resolve(checkout, "paste-develop-outcomes.raw.json");
copyFileSync(join(here, "clipboard.pasteDevelop.test.ts"), join(checkout, "src", "clipboard.pasteDevelop.test.ts"));
execFileSync("npx", ["vitest", "run", "src/clipboard.pasteDevelop.test.ts"], {
  cwd: checkout,
  stdio: "inherit",
  env: { ...process.env, PASTE_OUTCOMES_OUT: raw },
});
const { labels, outcomes } = JSON.parse(readFileSync(raw, "utf8"));
const lines = outcomes.join(",\n");
writeFileSync(fixture, `{"develop": ${JSON.stringify(commit)}, "labels": ${JSON.stringify(labels)}, "outcomes": [\n${lines}\n]}\n`);
