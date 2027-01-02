import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import test from "node:test";
import type { Answer, Core } from "../../ui/src/channel/index.ts";

registerHooks({
  resolve(name, from, next) {
    if (name === "./names") return { url: "data:text/javascript,export const isSamePage = Object.is", shortCircuit: true };
    return next(name === "solid-js" ? "solid-js/dist/solid.js" : name, from);
  },
});
const { answerTo, once } = await import("../../ui/src/shell/leading.ts");
const { createRoot, createSignal } = await import("solid-js");

test("retry keeps the rows, ends the old question and ignores even a queued answer", () => {
  const calls: ((answer: Answer | null) => void)[] = [];
  const ended: number[] = [];
  const limits: number[] = [];
  const core = {
    ask(_question, most, take) {
      limits.push(most);
      const n = calls.push(take);
      return { end: () => ended.push(n), most: () => {}, instead: () => assert.fail() };
    },
  } as Core;
  const [shown, show] = createSignal(true);
  let dispose!: () => void;
  const live = createRoot((end) => {
    dispose = end;
    return answerTo(core, () => shown() ? { asks: "Kinds", most: 5 } : null);
  });
  const first = { whole: "StillReading" } as Answer;
  calls[0]!(first);
  assert.ok(live.current() && live.reading());
  calls[0]!(null);
  assert.ok(live.failed() && !live.current() && !live.reading());
  live.most(10);
  live.retry();
  assert.deepEqual(ended, [1]);
  assert.deepEqual(limits, [5, 10]);
  assert.ok(live.reading() && !live.failed() && !live.current());
  assert.equal(live(), first);
  const last = { whole: "Yes" } as Answer;
  calls[1]!(last);
  calls[0]!(first);
  assert.equal(live(), last);
  assert.ok(live.current() && !live.reading());
  show(false);
  assert.ok(!live.current() && !live.reading());
  show(true);
  dispose();
  calls[2]!(null);
  live.retry();
  assert.deepEqual(ended, [1, 2, 3]);
  assert.equal(calls.length, 3);
  assert.ok(!live.failed());
});

test("replacing a preview keeps the last text but only the new request can make it current", () => {
  const calls: ((answer: Answer | null) => void)[] = [];
  let ended = 0;
  const core = {
    ask(_question, _most, take) {
      calls.push(take);
      return {
        most: () => {},
        end: () => ended++,
        instead(next, accept) {
          ended++;
          return core.ask(next, 1, accept);
        },
      };
    },
  } as Core;
  const live = answerTo(core, { changed: () => {} });
  live.replace("Kinds", 1);
  const first = { whole: "Yes" } as Answer;
  calls[0]!(first);
  live.replace("Kinds", 1);
  calls[0]!(null);
  assert.equal(live(), first);
  assert.ok(!live.failed() && !live.current());
  assert.ok(!live.reading(), "what stands there is whole: nothing says that more comes");
  calls[1]!(first);
  assert.ok(live.current());
  live.end();
  live.replace("Kinds", 1);
  assert.equal(calls.length, 2);
  assert.equal(ended, 2);
});

test("once its place is gone a question is over and never answered", async () => {
  let ended = 0;
  let answers!: (answer: Answer | null) => void;
  const core = {
    ask(_question, _most, take) {
      answers = take;
      take({ whole: "StillLooking" } as Answer);
      return { end: () => ended++, most: () => {}, instead: () => assert.fail() };
    },
  } as Core;
  const check = new AbortController();
  let isAnswered = false;
  void once(core, "Kinds", 1, check.signal).then(() => (isAnswered = true));
  check.abort();
  assert.equal(ended, 1);
  answers({ whole: "Yes" } as Answer);
  await new Promise((later) => setTimeout(later));
  assert.equal(isAnswered, false);
});
