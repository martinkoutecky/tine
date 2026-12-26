// What a press case asks of a page: where a character is drawn, what is selected, and a drag between two points.
import { sleep } from "./press-browsers.mjs";

/** `open(url, ready)` opens another page of the same server in the same browser. */
export function probe(page, app, open) {
  let shown = "", pressed = 0;
  const p = {
    ...page, app, openPage: open,
    down: (n, button) => { pressed = Date.now(); return page.down(n, button); },
    /** WebKitGTK counts clicks by the clock: a press soon after another one is its second click. */
    settled: async () => { if (page.name === "webkit") await sleep(Math.max(0, 520 - (Date.now() - pressed))); },
    /** A page of these blocks, scrolled to the top, with nothing open. The same page is not made again unless changed. */
    async show(blocks, { facets = {}, format = "md", fresh = true, engine = true } = {}) {
      const key = JSON.stringify([blocks, facets, format]);
      if (fresh || key !== shown) await page.eval(([b, f, o]) => window.T.show(b, f, o), [blocks, facets, format]);
      else await page.eval(() => { window.T.close(); document.querySelector("main").scrollTop = 0; });
      shown = key;
      await page.eval(on => window.T.engine(on), engine);
      // Drawn, fonts and formulas included.
      await page.eval(async () => { await document.fonts.ready; const frame = () => new Promise(r => requestAnimationFrame(() => setTimeout(r))); await frame(); await frame(); });
    },
    open: async (id, offset = 1e6) => { await page.eval(([id, n]) => window.T.start(id, Math.min(n, window.T.raw(id).length)), [id, offset]); await sleep(50); },
    center: id => page.eval(id => document.querySelector(`[data-block-id="${id}"]`).scrollIntoView({ block: "center" }), id),
    /** The leading edge and the middle of character `off` of `word`, as the row draws it now; `off` at the word's end: its trailing edge. */
    at: (id, word, off = 0) => page.eval(([id, word, off]) => {
      const row = document.querySelector(`[data-block-id="${id}"]`), walk = document.createTreeWalker(row, NodeFilter.SHOW_TEXT);
      for (let n = walk.nextNode(); n; n = walk.nextNode()) {
        const i = n.data.indexOf(word);
        if (i < 0 || n.parentElement.closest(".katex-mathml, button, style, .gutter-mirror")) continue;
        const range = document.createRange(), end = off === word.length, rtl = /[\u0590-\u05ff]/.test(n.data);
        range.setStart(n, i + off - (end ? 1 : 0)); range.setEnd(n, i + off + (end ? 0 : 1));
        // WebKit adds an empty box at the end of the line before.
        const box = [...range.getClientRects()].findLast(box => box.width) ?? range.getBoundingClientRect();
        return { x: Math.round(end !== rtl ? box.right - 1 : box.left + 1), y: Math.round(box.top + box.height / 2), left: box.left, top: box.top };
      }
      return null;
    }, [id, word, off]),
    box: (id, selector) => page.eval(([id, selector]) => {
      const box = document.querySelector(`[data-block-id="${id}"] ${selector}`)?.getBoundingClientRect();
      return box && { left: box.left, top: box.top, right: box.right, bottom: box.bottom, x: Math.round((box.left + box.right) / 2), y: Math.round((box.top + box.bottom) / 2) };
    }, [id, selector]),
    /** The open editor: its text, selection and caret; and the selected blocks. */
    state: () => page.eval(() => {
      const base = { editing: window.T.editing(), blocks: window.T.selected() }, content = document.querySelector('[data-block-editor="cm6"] .cm-content');
      const area = document.querySelector(".ls-block textarea"), view = content?.cmTile?.root?.view;
      if (view) {
        const { from, to, head } = window.T?.range?.(view) ?? view.state.selection.main, own = document.querySelector(".cm6-held-caret")?.getBoundingClientRect(), box = own ?? view.coordsAtPos(head);
        return { ...base, text: view.state.sliceDoc(from, to), from, to, head, doc: view.state.doc.toString(), focus: view.hasFocus, shown: content.innerText,
          caret: box && [Math.round(box.left), Math.round((box.top + box.bottom) / 2)] };
      }
      if (area) return { ...base, text: area.value.slice(area.selectionStart, area.selectionEnd), from: area.selectionStart, to: area.selectionEnd, head: area.selectionStart, doc: area.value, focus: document.activeElement === area };
      return base;
    }),
    async click(at, n = 1, button = "left") { await p.move(at.x, at.y); for (let i = 1; i <= n; i++) { await p.down(i, button); await page.up(i, button); } },
    /** Presses at `a` (the last of `clicks` stays down) and moves to `b` in steps; `b` may be asked for after the press, which can move other lines. Answers the state at the press. */
    async drag(a, b, { clicks = 1, steps = 4 } = {}) {
      await p.move(a.x, a.y);
      if (page.clicks) { pressed = Date.now(); await page.clicks(clicks); }
      else for (let i = 1; i <= clicks; i++) { await p.down(i); if (i < clicks) await page.up(i); }
      const before = await p.state();
      if (typeof b === "function") b = await b();
      if (b) for (let i = 1; i <= steps; i++) await page.move(a.x + (b.x - a.x) * i / steps, a.y + (b.y - a.y) * i / steps);
      return before;
    },
    scroll: () => page.eval(() => document.querySelector("main").scrollTop),
  };
  return p;
}
