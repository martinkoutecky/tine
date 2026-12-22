import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { test } from 'node:test';

// The hosted Rust test lines (`cargo test … -p tine-index …`) name every workspace crate under crates/, so a new
// crate's tests run where tine-index's do from its first day. Not listed, each with why:
//   lsdoc-wasm: wasm32 only; `npm run build:wasm` builds it.
//   tine-outline: its tests were never in the hosted lists; adding them is a separate CI change.
const NOT_LISTED = new Set(['lsdoc-wasm', 'tine-outline']);

function workspaceCrates() {
  const manifest = readFileSync('Cargo.toml', 'utf8');
  const members = manifest.match(/^members\s*=\s*\[([\s\S]*?)\]/m);
  assert.ok(members, 'Cargo.toml has a [workspace] members list');
  return [...members[1].matchAll(/"([^"]+)"/g)]
    .map(([, dir]) => dir)
    .filter(dir => dir.startsWith('crates/'))
    .map(dir => readFileSync(`${dir}/Cargo.toml`, 'utf8').match(/^name\s*=\s*"([^"]+)"/m)[1]);
}

// For each `cargo test` line that names tine-index, the crates it leaves out.
function missingCrates(workflow, crates) {
  return workflow
    .split('\n')
    .filter(line => /\bcargo test\b/.test(line) && /(^|\s)-p tine-index(\s|$)/.test(line))
    .map(line => ({ line: line.trim(), missing: crates.filter(crate => !new RegExp(`(^|\\s)-p ${crate}(\\s|$)`).test(line)) }));
}

test('every hosted tine-index test line names every listed workspace crate', () => {
  const crates = workspaceCrates().filter(crate => !NOT_LISTED.has(crate));
  assert.ok(crates.includes('tine-index'));
  const lines = readdirSync('.github/workflows')
    .filter(name => name.endsWith('.yml'))
    .flatMap(name => missingCrates(readFileSync(`.github/workflows/${name}`, 'utf8'), crates).map(row => ({ name, ...row })));
  assert.ok(lines.length > 0, 'some workflow runs the tine-index tests');
  assert.deepEqual(lines.filter(row => row.missing.length), []);
});

test('every exception names a workspace crate', () => {
  const crates = new Set(workspaceCrates());
  assert.deepEqual([...NOT_LISTED].filter(crate => !crates.has(crate)), []);
});

test('a planted line without a crate fails', () => {
  const planted = 'run: cargo test --no-fail-fast -p tine-index -p tine-store\n run: cargo test -p tine-store --lib x';
  assert.deepEqual(missingCrates(planted, ['tine-index', 'tine-store', 'tine-files']), [
    { line: 'run: cargo test --no-fail-fast -p tine-index -p tine-store', missing: ['tine-files'] },
  ]);
});
