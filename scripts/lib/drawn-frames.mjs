// The one way a journey samples what a reader sees in each frame.
// A browser runs requestAnimationFrame callbacks first, then layout and every ResizeObserver, then computes
// IntersectionObserver geometry, then paints. A rectangle read in requestAnimationFrame can therefore be a place
// that an observer still corrects and that is never drawn. A new IntersectionObserver always reports each target
// once, with the rectangle of the frame that is about to be painted, however late its callback runs.
//
// Self-contained for WebDriver.execute and page.evaluate: run it once in the page, before the probe that uses it.
// `drawnFrames(targets, each)` calls `each(rects, time, elements)` once for every drawn frame, until the returned stop:
// one rectangle for each element of `targets()`, or null for one that is absent or not rendered in that frame.
export function installDrawnFrames() {
  window.drawnFrames = (targets, each) => {
    let raf;
    const frames = []; // drawn, not reported yet
    // Oldest first: Chromium delivers the records of several observers in no particular order.
    const report = () => {
      while (frames.length) {
        const { observer, elements, time } = frames[0];
        const records = frames[0].records ?? observer.takeRecords();
        if (!records.length) return;
        frames.shift();
        observer.disconnect();
        const rects = new Map(records.map(record => [record.target, record.boundingClientRect]));
        each(elements.map(element => {
          const rect = rects.get(element);
          return rect && (rect.width || rect.height) ? rect : null;
        }), time, elements);
      }
    };
    const tick = time => {
      const elements = targets();
      const frame = { elements, time, observer: new IntersectionObserver(records => { frame.records = records; report(); }) };
      frames.push(frame);
      // The root is always there, so a frame in which every target is absent is reported too.
      for (const element of new Set([document.documentElement, ...elements])) if (element) frame.observer.observe(element);
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => { cancelAnimationFrame(raf); report(); };
  };
}
