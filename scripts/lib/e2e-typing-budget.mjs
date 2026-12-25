// Typing latency on a machine that other programs keep busy (Linux).
// A key's time to paint contains the time Tine's threads were ready to run and
// had no processor. The kernel counts that per thread (/proc/<pid>/task/<tid>/
// schedstat: ns run, ns waited), so it is taken off, and the limit is fixed.
import fs from "node:fs";
import { Worker, isMainThread, parentPort, workerData } from "node:worker_threads";

export const TYPING_P95_MS = 16;
/** Twelve letters, typed and deleted three times and typed once more: enough
 * keystrokes for a p95 while the block stays short. */
const LETTERS = "x".repeat(12), BACKSPACE = "\uE003";
export const TYPED_KEYS = `${LETTERS}${BACKSPACE.repeat(LETTERS.length)}`.repeat(3) + LETTERS;
/** How many must be measured: p95 of 60 leaves room for three slow ones. */
export const MEASURED_KEYS = 60;
/** How far from a keystroke's start and end the counters may have been read. */
const MAX_GAP_MS = 10;
const now = () => performance.timeOrigin + performance.now();

/** The threads a painted keystroke passes through: the page's own first, then
 * the two that bring it the frame clock. */
function typingThreads(driverPid) {
  const stat = pid => {
    const text = fs.readFileSync(`/proc/${pid}/stat`, "latin1"), end = text.lastIndexOf(")");
    return { pid, name: text.slice(text.indexOf("(") + 1, end), parent: Number(text.slice(end + 2).split(" ")[1]) };
  };
  const all = fs.readdirSync("/proc").filter(name => /^\d+$/.test(name)).flatMap(name => {
    try { return [stat(Number(name))]; } catch { return []; } // ended meanwhile
  });
  const below = parent => all.filter(p => p.parent === parent).flatMap(p => [p, ...below(p.pid)]);
  const threads = below(driverPid).flatMap(({ pid, name }) => {
    const wanted = name.startsWith("WebKitWebProc") ? "ReceiveQueue" : name === "tine" ? "VBlankMonitor" : null;
    return !wanted ? [] : fs.readdirSync(`/proc/${pid}/task`).flatMap(tid => {
      const page = wanted === "ReceiveQueue" && Number(tid) === pid;
      const file = `/proc/${pid}/task/${tid}`;
      return page || fs.readFileSync(`${file}/comm`, "utf8").trim() === wanted ? [{ page, file: `${file}/schedstat` }] : [];
    });
  });
  if (threads.filter(thread => thread.page).length !== 1) throw new Error("typing not measured: the page's thread was not found");
  return threads.sort((a, b) => b.page - a.page).map(thread => thread.file);
}

/** Read the threads' counters about every millisecond until `stop()`, which
 * answers the readings: [time, page ran, page waited, frame clock waited] in ms. */
export async function watchTypingThreads(driverPid) {
  const stopped = new Int32Array(new SharedArrayBuffer(4));
  // A worker takes over node's options unless told otherwise, and a journey started
  // with `--input-type` then cannot start one from a file.
  const worker = new Worker(new URL(import.meta.url), { execArgv: [], workerData: { files: typingThreads(driverPid), stopped } });
  const message = () => new Promise((resolve, reject) => { worker.once("message", resolve); worker.once("error", reject); });
  await message();
  return { stop: () => { const readings = message(); Atomics.store(stopped, 0, 1); return readings; } };
}

if (!isMainThread && workerData?.stopped) {
  const { files, stopped } = workerData, sleep = new Int32Array(new SharedArrayBuffer(4));
  const open = files.map(file => fs.openSync(file, "r")), buffer = Buffer.alloc(80), readings = [];
  const read = () => {
    const at = now();
    const [page, ...clock] = open.map(fd => buffer.toString("latin1", 0, fs.readSync(fd, buffer, 0, 80, 0)).split(" ").map(ns => ns / 1e6));
    readings.push([at, page[0], page[1], clock.reduce((sum, [, waited]) => sum + waited, 0)]);
  };
  read();
  parentPort.postMessage("started");
  while (!Atomics.load(stopped, 0)) { read(); Atomics.wait(sleep, 0, 0, 1); }
  read();
  parentPort.postMessage(readings);
}

/** Judge keystrokes `{ at, ms }` (start and time to paint) by the readings.
 * What counts of one is its time without the waits, but never less than the
 * page's thread worked in it, so no wait elsewhere can hide work. */
export function judgeTyping(keys, readings) {
  const p95 = times => times[Math.ceil(times.length * 0.95) - 1];
  const sorted = times => [...times].sort((a, b) => a - b);
  const counted = keys.flatMap(({ at, ms }) => {
    const from = readings.findLast(([time]) => time <= at), to = readings.find(([time]) => time >= at + ms);
    if (!from || !to || at - from[0] > MAX_GAP_MS || to[0] - at - ms > MAX_GAP_MS) return [];
    const [, ran, waited, clock] = to.map((value, i) => value - from[i]);
    return [Math.max(Math.min(ran, ms), ms - waited - clock)];
  });
  const wall = sorted(keys.map(key => key.ms)), times = sorted(counted), round = ms => ms === undefined ? null : Math.round(ms * 10) / 10;
  const verdict = times.length < MEASURED_KEYS ? "not measured" : p95(times) < TYPING_P95_MS ? "ok" : "too slow";
  return { verdict, keys: keys.length, measured: times.length, p50: round(times[Math.floor(times.length / 2)]), p95: round(p95(times)),
    wallP50: round(wall[Math.floor(wall.length / 2)]), wallP95: round(p95(wall)) };
}
