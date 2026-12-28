// jsdom has no frames. This gives a window the order a browser keeps in one: animation-frame callbacks, then
// `observers` (what ResizeObservers do), then IntersectionObserver geometry. Returns the function that runs a frame;
// its `hold()` keeps the reports back, and the function that returns delivers them, the newest frame first (Chromium
// keeps no order between observers).
export function drawnFrameClock(w) {
  let callback;
  const observing = new Set();
  let held;
  const deliver = observer => { const records = observer.takeRecords(); if (records.length) observer.report(records); };
  w.requestAnimationFrame = next => { callback = next; return 1; };
  w.cancelAnimationFrame = () => { callback = undefined; };
  w.IntersectionObserver = class {
    targets = [];
    records = [];
    constructor(report) { this.report = report; observing.add(this); }
    observe(target) { this.targets.push(target); }
    disconnect() { observing.delete(this); }
    takeRecords() { return this.records.splice(0); }
  };
  const frame = observers => {
    callback(w.performance.now());
    observers?.();
    for (const observer of [...observing]) {
      observer.records.push(...observer.targets.splice(0).map(target => ({ target, boundingClientRect: target.getBoundingClientRect() })));
      if (held) { if (!held.includes(observer)) held.unshift(observer); } else deliver(observer);
    }
  };
  frame.hold = () => { held = []; return () => { const late = held; held = undefined; late.forEach(deliver); }; };
  return frame;
}
