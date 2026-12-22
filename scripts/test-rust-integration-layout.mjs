import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, dirname, join, normalize } from 'node:path';
import { test } from 'node:test';

// Suites that need crate-private API compile into the lib test target from
// `src/` (`#[path = "../tests/x.rs"]`, Storage S4); every other file in
// `tests/` belongs to the one integration target.
function libIncludedTests(dir) {
  const found = [];
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) found.push(...libIncludedTests(path));
    else if (entry.name.endsWith('.rs')) {
      for (const match of readFileSync(path, 'utf8').matchAll(/#\[path = "(?:\.\.\/)+tests\/(\w+\.rs)"\]/g)) {
        found.push(match[1]);
      }
    }
  }
  return found;
}

// `mod x;` declarations at the start of a line (a commented-out one does not compile), with an optional `#[path]`.
const MODULE = /^[ \t]*(?:#\[path = "([^"]+)"\][ \t]*\n[ \t]*)?(?:pub(?:\([^)]*\))? )?mod (\w+);/gm;

// Raw string literals hold Rust source fixtures (clock_guard.rs's `mod chosen;`), not declarations: blank them, keeping
// line breaks so `^` anchors stay on real lines.
const withoutRawStrings = (source) => source.replace(/\br(#*)"[\s\S]*?"\1/g, (literal) => literal.replace(/[^\n]/g, ' '));

// How many copies of each file the integration target compiles: a file gets one copy per copy of each parent
// that declares it, following `mod` from `tests/integration.rs`.
function integrationModules(crate) {
  const reached = new Map();
  const expand = (file, copies, path) => {
    for (const [, attr, name] of withoutRawStrings(readFileSync(file, 'utf8')).matchAll(MODULE)) {
      const stem = path.length === 1 ? '' : `${basename(file, '.rs')}/`;
      const target = normalize(join(dirname(file), attr ?? `${stem}${name}.rs`));
      assert.ok(!path.includes(target), `module cycle through ${target}`);
      reached.set(target, (reached.get(target) ?? 0) + copies);
      expand(target, copies, [...path, target]);
    }
  };
  const root = `${crate}/tests/integration.rs`;
  expand(root, 1, [root]);
  return reached;
}

// The `#[test]` functions of `source` that take neither integration lock, directly or through a helper they
// call. Bodies end at the closing brace at the function's own indentation (rustfmt).
function unlockedTests(source) {
  const body = name => {
    const start = source.search(new RegExp(`^([ \\t]*)(?:pub )?fn ${name}\\(`, 'm'));
    if (start < 0) return '';
    const indent = source.slice(start).match(/^[ \t]*/)[0];
    const end = source.indexOf(`\n${indent}}\n`, start);
    return source.slice(start, end < 0 ? undefined : end);
  };
  const locks = (name, depth) => {
    const text = body(name);
    if (/integration_lock\(\)/.test(text)) return true;
    if (depth === 0) return false;
    return [...text.slice(text.indexOf('{')).matchAll(/\b([a-z_][a-z0-9_]*)\(/g)].some(([, called]) => called !== name && locks(called, depth - 1));
  };
  const tests = [...source.matchAll(/^[ \t]*#\[test\][^\n]*\n(?:[ \t]*(?:#\[|\/\/)[^\n]*\n)*[ \t]*(?:pub )?fn (\w+)\(/gm)];
  return tests.map(([, name]) => name).filter(name => !locks(name, 1));
}

const crates = ['crates/tine-index', 'crates/tine-store', 'crates/tine-graph-features', 'crates/tine-outline', 'crates/tine-ops', 'crates/tine-render', 'src-tauri'];

for (const crate of crates) {
  test(`${crate}: one integration target includes every test module`, () => {
    const manifest = readFileSync(`${crate}/Cargo.toml`, 'utf8');
    assert.match(manifest, /^autotests = false$/m);
    assert.equal((manifest.match(/^\[\[test\]\]$/gm) ?? []).length, 1);
    assert.match(manifest, /name = "integration"\npath = "tests\/integration.rs"/);
    const fromLib = new Set(libIncludedTests(`${crate}/src`));
    const reached = integrationModules(crate);
    const files = readdirSync(`${crate}/tests`).filter(name => name.endsWith('.rs') && name !== 'integration.rs');
    // A file with tests runs exactly once: in the lib target (Storage S4) or in the one integration target.
    // A helper without tests may be compiled into both, but into at least one.
    const runs = files.filter(name => {
      const count = (reached.get(`${crate}/tests/${name}`) ?? 0) + (fromLib.has(name) ? 1 : 0);
      return /^[ \t]*#\[test\]/m.test(readFileSync(`${crate}/tests/${name}`, 'utf8')) ? count !== 1 : count === 0;
    });
    assert.deepEqual(runs.map(name => `${name}: ${reached.get(`${crate}/tests/${name}`) ?? 0} + ${fromLib.has(name) ? 1 : 0}`), []);
    const entry = readFileSync(`${crate}/tests/integration.rs`, 'utf8');
    if (!/^static INTEGRATION_LOCK:/m.test(entry)) return;
    // A cost probe holds the exclusive lock, so every case beside it must hold the shared one.
    const unlocked = [];
    for (const file of reached.keys()) {
      if (!file.startsWith(`${crate}/tests/`)) continue;
      for (const name of unlockedTests(readFileSync(file, 'utf8'))) unlocked.push(`${file}: ${name}`);
    }
    assert.deepEqual(unlocked, []);
  });
}

// The test host has one home, the crate tine-testhost, built over the library builds of the store and the page
// host. A unit test of the store sees the store's own `cfg(test)` build, a different crate instance, so a test that
// needs a host or the write engine is a case of the integration target (tests/hosted/), never a file of src/.
const HOST_NAMES = /\b(?:tine_testhost|test_host_writer|start_for_tests|HostWriter::)/;
const hostNamers = (dir) => {
  const found = [];
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) found.push(...hostNamers(path));
    else if (entry.name.endsWith('.rs') && HOST_NAMES.test(readFileSync(path, 'utf8').replace(/\/\/[^\n]*/g, '').replace(/"(?:[^"\\]|\\.)*"/g, '""'))) found.push(path);
  }
  return found;
};

test('crates/tine-store: no unit test names the test host', () => {
  assert.deepEqual(hostNamers('crates/tine-store/src'), []);
  const planted = mkdtempSync(join(tmpdir(), 'host-'));
  writeFileSync(join(planted, 'a.rs'), '// tine_testhost in a comment\nfn f() { let s = "HostWriter::start"; }\n');
  writeFileSync(join(planted, 'b.rs'), 'fn g() { tine_testhost::HostWriter::start(&store); }\n');
  const seen = hostNamers(planted);
  rmSync(planted, { recursive: true });
  assert.deepEqual(seen.map(path => basename(path)), ['b.rs']);
});

test('the layout check counts every inclusion and sees an unlocked case', () => {
  const crate = mkdtempSync(join(tmpdir(), 'layout-'));
  mkdirSync(join(crate, 'tests'));
  const write = (name, text) => writeFileSync(join(crate, 'tests', name), text);
  write('integration.rs', '#[path = "a.rs"]\nmod a;\nmod b;\n// mod commented;\n');
  write('a.rs', '#[path = "shared.rs"]\nmod shared;\n');
  write('b.rs', '#[path = "shared.rs"]\nmod shared;\n');
  write('shared.rs', '#[path = "leaf.rs"]\nmod leaf;\n');
  write('leaf.rs', '#[test]\nfn twice() {}\n');
  write('c.rs', '#[path = "d.rs"]\nmod d;\n');
  write('d.rs', '#[path = "c.rs"]\nmod c;\n');
  const reached = integrationModules(crate);
  rmSync(crate, { recursive: true });
  const count = name => reached.get(join(crate, 'tests', name)) ?? 0;
  // The leaf's test would run twice, through two copies of its helper parent.
  assert.deepEqual(['a.rs', 'b.rs', 'shared.rs', 'leaf.rs', 'c.rs', 'd.rs', 'commented.rs'].map(count), [1, 1, 2, 2, 0, 0, 0]);
  const source = '#[test]\nfn locked() {\n    let _g = crate::integration_lock();\n}\n\n#[test]\n#[ignore]\nfn via_helper() {\n    helper();\n}\n\nfn helper() {\n    let _g = crate::exclusive_integration_lock();\n}\n\n#[test]\nfn bare() {\n    let x = 1;\n}\n';
  assert.deepEqual(unlockedTests(source), ['bare']);
});

test('third-party debug info is disabled while workspace line tables remain', () => {
  const manifest = readFileSync('Cargo.toml', 'utf8');
  assert.match(manifest, /\[profile.dev\]\ndebug = "line-tables-only"/);
  assert.match(manifest, /\[profile.dev.package."\*"\]\ndebug = false/);
});
