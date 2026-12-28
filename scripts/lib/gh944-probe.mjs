// Self-contained for WebDriver.execute, after `installDrawnFrames`; all geometry is in CSS pixels.
export function installAgendaProbe(blockEditor) {
  const findContainer = () => document.querySelector('.agenda-block');
  const find = () => findContainer()?.querySelector('.query-block');
  const rows = () => [...(find()?.querySelectorAll('.ls-block') ?? [])];
  const scroller = document.querySelector('.main-content');
  const p = window.__gh944 = { keys: [], frames: [], allMutations: [], current: null };
  let known = new Set(rows());
  let observedAgenda = findContainer();
  const editing = () => document.activeElement?.matches(blockEditor) ? document.activeElement : null;
  const measured = () => { const editor = editing(); return [find(), editor?.closest('.ls-block'), editor]; };
  let drawn = measured().map(el => el?.getBoundingClientRect());
  const sample = source => {
    const [box, row, text] = drawn, editor = editing();
    return { t: performance.now(), source, top: box?.top ?? null, height: box?.height ?? null,
      rowIds: rows().map(row => row.dataset.blockId),
      editorHeight: row?.height ?? null,
      editorBlockId: editor?.closest('.ls-block')?.dataset.blockId ?? null,
      textareaHeight: text?.height ?? null, scrollTop: scroller?.scrollTop ?? null };
  };
  const observer = new MutationObserver(records => {
    records = records.filter(r => observedAgenda.contains(r.target) || [...r.addedNodes, ...r.removedNodes]
      .some(node => node === observedAgenda || (node.nodeType === 1 && node.matches('.agenda-block'))));
    if (!records.length) return;
    observedAgenda = findContainer() ?? observedAgenda;
    const current = new Set(rows());
    const replacedRows = [...current].filter(row => !known.has(row)).length;
    const removedRows = [...known].filter(row => !current.has(row)).length;
    known = current;
    const touched = new Set(records.map(r => (r.target.nodeType === 1 ? r.target : r.target.parentElement)?.closest('.ls-block')).filter(Boolean));
    const batch = { t: performance.now(), records: records.length, replacedRows, removedRows,
      touchedRows: touched.size, textWithinOneRow: !replacedRows && !removedRows && touched.size === 1,
      characterData: records.filter(r => r.type === 'characterData').length,
      childList: records.filter(r => r.type === 'childList').length };
    p.allMutations.push({ ...batch, keyIndex: p.current ? p.keys.length - 1 : null });
    p.current?.mutations.push(batch);
  });
  // Parent observation detects replacing the list itself as well as its rows.
  observer.observe(findContainer().parentElement, { childList: true, subtree: true, characterData: true });
  const onKey = event => {
    if (p.current && event.key !== 'Shift') {
      p.current.events.push({ key: event.key, t: performance.now() });
      p.current.frames.push(sample('keydown'));
    }
  };
  document.addEventListener('keydown', onKey, true);
  p.begin = key => {
    p.current = { key, frames: [sample('before')], events: [], mutations: [] };
    p.keys.push(p.current);
  };
  p.finish = () => { p.current.frames.push(sample('after')); p.current = null; };
  p.stop = () => {
    stopFrames();
    observer.disconnect();
    document.removeEventListener('keydown', onKey, true);
    return p.keys;
  };
  const stopFrames = window.drawnFrames(measured, rects => {
    drawn = rects;
    const frame = sample('drawn');
    p.frames.push(frame);
    p.current?.frames.push(frame);
  });
  return { rows: known.size, initial: sample('initial') };
}

export function summarizeKeys(keys) {
  return keys.map(key => {
    const before = key.frames[0], after = key.frames.at(-1);
    const tops = key.frames.map(f => f.top).filter(top => top !== null);
    const firstTop = before.top ?? tops[0], lastTop = after.top ?? tops.at(-1);
    const low = Math.min(firstTop, lastTop), high = Math.max(firstTop, lastTop);
    const drawn = key.frames.filter(f => f.source === 'drawn');
    return { key: key.key, frames: drawn.length, events: key.events.length,
      maxTopExcursion: tops.length ? Math.max(0, ...tops.map(top => Math.abs(top - firstTop))) : null,
      topRange: tops.length ? Math.max(...tops) - Math.min(...tops) : null,
      missingListFrames: drawn.filter(f => f.top === null).length,
      framesOverHalfPixel: drawn.filter(f => f.top !== null && Math.abs(f.top - firstTop) > 0.5).length,
      maxTransientOvershoot: Math.max(0, ...tops.map(top => Math.max(low - top, top - high))),
      persistentTopDelta: before.top !== null && after.top !== null ? after.top - before.top : null,
      oneFrameEditorDips: key.frames.filter((f, i, all) => i > 0 && i < all.length - 1
        && f.editorHeight !== null && all[i - 1].editorHeight !== null && all[i + 1].editorHeight !== null
        && f.editorHeight < Math.min(all[i - 1].editorHeight, all[i + 1].editorHeight) - 0.5).length,
      mutationBatches: key.mutations.length,
      rowsReplaced: key.mutations.reduce((n, m) => n + m.replacedRows, 0),
      rowsRemoved: key.mutations.reduce((n, m) => n + m.removedRows, 0),
      textOnlyRowBatches: key.mutations.filter(m => m.textWithinOneRow).length };
  });
}
