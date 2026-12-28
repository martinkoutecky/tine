import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import test from "node:test";
import { judgeTyping, MEASURED_KEYS, TYPED_KEYS, watchTypingThreads } from "./e2e-typing-budget.mjs";

const TYPING_KEYS = TYPED_KEYS.length;

/** Keystrokes 100 ms apart, each read around exactly. `key(i)` gives what the
 * page's thread worked, what it waited, what the frame clock waited, and the rest. */
function typed(key) {
  const keys = [], readings = [];
  let ran = 0, waited = 0, clock = 0;
  for (let i = 0; i < TYPING_KEYS; i++) {
    const at = 1000 + i * 100, k = { worked: 6, waited: 0, clock: 0, idle: 2, read: true, ...key(i) };
    const ms = k.worked + k.waited + k.clock + k.idle;
    keys.push({ at, ms });
    if (k.read) readings.push([at, ran, waited, clock]);
    ran += k.worked; waited += k.waited; clock += k.clock;
    if (k.read) readings.push([at + ms, ran, waited, clock]);
  }
  return judgeTyping(keys, readings);
}

test("a busy machine is not slow typing", () => {
  const result = typed(() => ({ waited: 9, clock: 5 }));
  assert.equal(result.wallP95, 22);
  assert.deepEqual([result.verdict, result.p95], ["ok", 8]);
});

test("12 ms more work per keystroke is too slow, on a quiet and on a busy machine", () => {
  assert.equal(typed(() => ({ worked: 18 })).verdict, "too slow");
  assert.equal(typed(() => ({ worked: 18, waited: 9, clock: 5 })).verdict, "too slow");
});

test("a wait of the frame clock while the page works hides no work", () => {
  const keys = Array.from({ length: TYPING_KEYS }, (_, i) => ({ at: 1000 + i * 100, ms: 18 }));
  const readings = keys.flatMap(({ at, ms }, i) => [[at, i * 18, 0, i * 18], [at + ms, (i + 1) * 18, 0, (i + 1) * 18]]);
  assert.deepEqual([judgeTyping(keys, readings).verdict, judgeTyping(keys, readings).p95], ["too slow", 18]);
});

test("one keystroke in twenty may be slow, not more", () => {
  const slow = count => typed(i => (i < count ? { idle: 40 } : {})).verdict;
  const allowed = Math.floor(TYPING_KEYS / 20);
  assert.deepEqual([slow(allowed), slow(allowed + 1)], ["ok", "too slow"]);
});

test("too few keystrokes with counters around them are not measured, not too slow", () => {
  assert.equal(typed(i => ({ worked: 30, read: i < MEASURED_KEYS - 1 })).verdict, "not measured");
  assert.equal(typed(i => ({ read: i < MEASURED_KEYS })).verdict, "ok");
  assert.equal(judgeTyping([], []).verdict, "not measured");
});

// A journey is also started as `node --input-type=module -e <bootstrap> script`;
// the counters' worker must not take those options over.
test("the counters are read in a journey started from a command-line bootstrap", () => {
  const journey = `
    import { spawn } from "node:child_process";
    import { watchTypingThreads } from ${JSON.stringify(new URL("./e2e-typing-budget.mjs", import.meta.url).href)};
    // Stands in for the page's process: its name is what the threads are found by.
    const page = spawn(process.execPath, ["-e", "process.title = 'WebKitWebProcess'; console.log(); setInterval(() => {}, 1000)"]);
    try {
      await new Promise(resolve => page.stdout.once("data", resolve));
      const watch = await watchTypingThreads(process.pid);
      console.log((await watch.stop()).length);
    } finally { page.kill(); }
  `;
  const readings = execFileSync(process.execPath, ["--input-type=module", "-e", journey], { encoding: "utf8", timeout: 30_000 });
  assert.ok(Number(readings) >= 2, readings);
});

test("a page thread that is not found is not measured", async () => {
  await assert.rejects(watchTypingThreads(process.pid), /typing not measured/);
});
