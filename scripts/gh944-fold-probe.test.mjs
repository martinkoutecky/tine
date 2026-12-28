import test from 'node:test';
import assert from 'node:assert/strict';
import { JSDOM } from 'jsdom';
import { installDrawnFrames } from './lib/drawn-frames.mjs';
import { drawnFrameClock } from './lib/drawn-frame-clock.mjs';
import { installFoldProbe, summarizeFold, classifyFold } from './lib/gh944-fold-probe.mjs';

const frame = (t, top, scrollTop, scrollHeight = 3000, extra = {}) => ({ t, top, scrollTop, scrollHeight, clientHeight: 800,
  docTop: top === null ? null : top + scrollTop, agendaHeight: 700, agendaRows: 8, ...extra });
const run = (frames, over = {}) => ({ frames, commands: {}, before: [], after: [], ...over });

test('a block that stays put is no movement, and counts only query commands', () => {
  const summary = summarizeFold(run([frame(0, 400, 900), frame(16, 400, 900), frame(32, 400, 900)],
    { commands: { query_run: 1, save_page: 1 } }));
  assert.equal(classifyFold(summary), 'no-movement');
  assert.deepEqual(summary.queryCommands, { query_run: 1 });
  assert.equal(summary.framesOverHalfPixel, 0);
});

test('a lasting displacement while the page still scrolls is a real jump', () => {
  const summary = summarizeFold(run([frame(0, 400, 900), frame(16, 316, 900), frame(32, 316, 900)]));
  assert.equal(summary.maxExcursion, 84);
  assert.equal(summary.finalDisplacement, -84);
  assert.equal(classifyFold(summary), 'jump-persistent');
});

test('a bounce that returns is a transient jump with a maximum excursion', () => {
  const summary = summarizeFold(run([frame(0, 400, 900), frame(16, 340, 900), frame(32, 400, 900)]));
  assert.equal(summary.maxExcursion, 60);
  assert.equal(summary.finalDisplacement, 0);
  assert.equal(classifyFold(summary), 'jump-transient');
});

test('C837: movement because the page now fits the window, or clamped to its new end, is by design', () => {
  const fits = summarizeFold(run([frame(0, 400, 120, 1000), frame(16, 280, 0, 800)]));
  assert.equal(fits.stillScrolls, false);
  assert.equal(classifyFold(fits), 'c837-fits-window');
  const clamped = summarizeFold(run([frame(0, 400, 900, 1700), frame(16, 300, 800, 1600)]));
  assert.equal(classifyFold(clamped), 'c837-clamped-to-end');
});

test('a target that disappears is reported, not read as a zero-pixel position', () => {
  const summary = summarizeFold(run([frame(0, null, 0), frame(16, null, 0)]));
  assert.equal(classifyFold(summary), 'target-gone');
});

// One run of the in-page probe: each step is where the row stands when animation-frame callbacks run, and where
// the observers of that same frame leave it before it is painted.
const recordRun = steps => {
  const dom = new JSDOM('<div class="main-content"><div class="ls-block" data-block-id="reader">reader</div></div>', { runScripts: 'outside-only' });
  const w = dom.window;
  try {
    let top = 400;
    w.fetch = () => {};
    Object.defineProperty(w.document.querySelector('.main-content'), 'scrollHeight', { value: 3000 });
    w.document.querySelector('.ls-block').getBoundingClientRect = () => ({ top, width: 300, height: 24 });
    const frame = drawnFrameClock(w);
    w.eval(`(${installDrawnFrames})()`);
    w.eval(`(${installFoldProbe})('reader')`);
    for (const [early, painted] of steps) { top = early; frame(() => { top = painted; }); }
    return w.__gh944fold.stop();
  } finally { w.close(); }
};

test('a place that the observers of the same frame correct is never drawn, so it is no jump', () => {
  assert.equal(classifyFold(summarizeFold(recordRun([[400, 400], [376, 400], [400, 400]]))), 'no-movement');
});

test('a step that lasts one drawn frame is a jump, also when no animation-frame callback saw it', () => {
  assert.equal(classifyFold(summarizeFold(recordRun([[400, 400], [376, 376], [400, 400]]))), 'jump-transient');
  const run = recordRun([[400, 400], [400, 376], [400, 400]]);
  assert.equal(classifyFold(summarizeFold(run)), 'jump-transient');
  assert.equal(run.frames.filter(f => f.source === 'drawn').length, 3, 'one sample for each drawn frame');
});

test('a jump in the last drawn frame is still recorded when the probe stops', () => {
  assert.equal(classifyFold(summarizeFold(recordRun([[400, 400], [400, 376]]))), 'jump-persistent');
});

test('frames whose reports come late are still recorded in the order they were drawn', () => {
  const dom = new JSDOM('<p>row</p>', { runScripts: 'outside-only' });
  const w = dom.window;
  try {
    let top = 0;
    const row = w.document.querySelector('p'), tops = [];
    row.getBoundingClientRect = () => ({ top, width: 300, height: 24 });
    const frame = drawnFrameClock(w);
    w.eval(`(${installDrawnFrames})()`);
    const stop = w.drawnFrames(() => [row], ([rect]) => tops.push(rect.top));
    frame();
    let deliver = frame.hold();
    top = 10; frame(); top = 20; frame();
    deliver();
    assert.deepEqual(tops, [0, 10, 20]);
    deliver = frame.hold();
    top = 30; frame(); top = 40; frame();
    stop();
    assert.deepEqual(tops, [0, 10, 20, 30, 40], 'stopping records every frame drawn until then');
  } finally { w.close(); }
});

test('a run that recorded no drawn frame is an error, not a pass', () => {
  assert.throws(() => recordRun([]), /no drawn frame/);
});
