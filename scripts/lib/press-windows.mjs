// A press in every place that draws blocks: the whole app, the quick capture window, a second window, a sheet's cells.
import { sleep } from "./press-browsers.mjs";

const grid = ["Grid\ntine.view:: grid", ["row one", "alpha words in a cell", "beta words in a cell"], ["row two", "delta words", "\u05e9\u05dc\u05d5\u05dd \u05e2\u05d5\u05dc\u05dd"]];
const table = ["Table\ntine.view:: table", ["Title of the first row"], ["Title of the second row"]];
const cell = raw => ({ sheet: raw, last: "The last block" });
 // as the backend sends it
const view = kind => ({ facets: { sheet: { properties: [["tine.view", kind]] } } });

/** The app over the mock, on a page whose first blocks are these. */
async function appWith(p, texts) {
  const app = await p.openPage(p.app, () => document.querySelectorAll(".main-content .ls-block").length > 2);
  await sleep(600);
  await app.eval(async texts => {
    const { setRaw } = await import("/src/document/index.ts");
    const ids = [...new Set([...document.querySelectorAll(".main-content .ls-block")].map(row => row.dataset.blockId))].slice(0, texts.length);
    window.ids = ids;
    ids.forEach((id, i) => setRaw(id, texts[i]));
    window.T = { editing: () => document.querySelector("[data-block-editor], .ls-block textarea")?.closest(".ls-block").dataset.blockId ?? null, selected: () => [] };
  }, texts);
  await sleep(300);
  return { app, ids: await app.eval(() => window.ids), raws: () => app.eval(async () => { const { node } = await import("/src/document/index.ts"); return window.ids.map(id => node(id)?.raw); }) };
}

export const windows = ({ engine }) => [
  { name: "the whole app: typing after a double click near the top of a page lands in the clicked block", async test(p) {
    const long = "A block that is being edited, with [a label](https://example.org/a/very/long/address/that/wraps/when/it/is/shown/because/it/does/not/fit/in/one/row) in it";
    const { app, ids, raws } = await appWith(p, [long, "One line and more", "The quick brown fox"]);
    try {
      await app.click(await app.at(ids[0], "edited", 1));
      await app.settled();
      await sleep(100);
      await app.click(await app.at(ids[2], "brown", 2), 2);
      await app.type("red");
      await sleep(400);
      const seen = await raws();
      return { ok: seen[0] === long && seen[1] === "One line and more" && seen[2] === "The quick red fox", seen };
    } finally { await app.close(); }
  } },
  { name: "quick capture: a drag across blocks selects them", async test(p) {
    const capture = await p.openPage(`${p.app}capture.html`, () => !!document.querySelector(".ls-block .cm-content, .ls-block textarea"));
    try {
      await sleep(300);
      const text = await capture.eval(() => { const box = document.querySelector(".ls-block .cm-content, .ls-block textarea").getBoundingClientRect(); return { x: box.left + 5, y: box.top + 8 }; });
      await capture.click(text);
      await capture.type("alpha one");
      await capture.key("Enter");
      await capture.type("beta two");
      await sleep(150);
      const at = await capture.eval(() => [...document.querySelectorAll(".ls-block")].map(row => { const box = (row.querySelector(".cm-line, textarea, .block-content") ?? row).getBoundingClientRect(); return { x: box.left + 30, y: box.top + box.height / 2 }; }));
      await capture.settled();
      await capture.move(at[0].x, at[0].y); await capture.down();
      for (const part of [0.3, 0.6, 1]) await capture.move(at[0].x, at[0].y + (at[1].y - at[0].y) * part);
      const seen = await capture.eval(() => [document.querySelectorAll(".ls-block").length, document.querySelectorAll(".ls-block .selected, .ls-block.selected, [aria-selected=true]").length, !!document.querySelector(".ls-block .cm-content, .ls-block textarea")]);
      await capture.up();
      return { ok: seen[0] === 2 && seen[1] >= 2 && !seen[2], seen };
    } finally { await capture.close(); }
  } },
  // Not in WebKitGTK: its driver reports the release of the middle button as the left one's, and opens no second window.
  ...(engine === "chromium" ? [{ name: "the whole app: the middle button on a reference in the open block opens a tab in the background", async test(p) {
    const { app, ids, raws } = await appWith(p, ["First block", "See [[Some Page]] after"]);
    try {
      await app.click(await app.at(ids[1], "after", 2));
      await sleep(100);
      const tabs = () => app.eval(() => [...document.querySelectorAll(".tab-title")].map(tab => tab.textContent.trim())), before = await tabs();
      await app.click(await app.at(ids[1], "Some Page", 3), 1, "middle");
      await sleep(400);
      const after = await tabs(), [, raw] = await raws();
      return { ok: after.length === before.length + 1 && after.some(tab => tab.includes("Some Page")) && raw === "See [[Some Page]] after" && !!(await app.state()).editing, seen: [before, after, raw] };
    } finally { await app.close(); }
  } }, { name: "a second window: a drag selects what the pointer passed over", async test(p) {
    await p.show({ bold: "Some **emphasised words** and more", last: "The last block" });
    const opened = p.raw.waitForEvent("popup");
    await p.eval(() => window.T.second("bold"));
    const second = await opened;
    try {
      const at = (word, off) => second.evaluate(([word, off]) => {
        const walk = document.createTreeWalker(document.body, 4), range = document.createRange();
        for (let node = walk.nextNode(); node; node = walk.nextNode()) if (node.data.includes(word)) { const i = node.data.indexOf(word) + off; range.setStart(node, i); range.setEnd(node, i + 1); const box = range.getBoundingClientRect(); return { x: box.left + 1, y: box.top + box.height / 2 }; }
      }, [word, off]);
      const state = () => second.evaluate(() => { const view = document.querySelector(".cm-content")?.cmTile.root.view, { from, to } = (view && (window.opener.T.range?.(view) ?? view.state.selection.main)) ?? {}; return { text: view?.state.sliceDoc(from, to), shown: view?.contentDOM.innerText, painted: [...(window.CSS.highlights.get("tine-press") ?? [])].join("") }; });
      const a = await at("emphasised", 2), b = await at("more", 2);
      await second.mouse.move(a.x, a.y); await second.mouse.down();
      await second.mouse.move((a.x + b.x) / 2, b.y); await second.mouse.move(b.x, b.y);
      const during = await state();
      await second.mouse.up();
      const after = await state();
      return { ok: during.text === "phasised words** and mo" && after.text === during.text && !during.shown.includes("**") && after.shown.includes("**") && during.painted === "phasised words and mo", seen: [during, after] };
    } finally { await p.eval(() => window.T.close()); await second.close(); } // the app ends the edit before a window goes
  } }] : []),
  { name: "a sheet's cells: a drag that begins on a cell selects cells, and one within the open cell selects its text", async test(p) {
    await p.show(cell(grid), view("grid"));
    const box = id => p.eval(id => { const box = document.querySelector(`.sheet-cell[data-block-id="${id}"]`)?.getBoundingClientRect(); return box && { left: box.left, right: box.right, x: (box.left + box.right) / 2, y: (box.top + box.bottom) / 2 }; }, id);
    const a = await box("sheetr0c0"), b = await box("sheetr0c1");
    await p.drag({ x: a.x, y: a.y }, { x: b.x, y: b.y });
    const cells = await p.eval(() => document.querySelectorAll(".sheet-cell-in-range, .sheet-cell-selected").length), dragged = await p.state();
    await p.up(); await p.settled();
    const words = () => p.eval(() => { const walk = document.createTreeWalker(document.querySelector('.sheet-cell[data-block-id="sheetr0c0"] .sheet-cell-body'), 4); let node = walk.nextNode(); while (!node.data.includes("alpha")) node = walk.nextNode(); const range = document.createRange(), boxes = [2, 8].map(i => { range.setStart(node, i); range.setEnd(node, i + 1); const box = range.getBoundingClientRect(); return { x: box.left + 1, y: box.top + box.height / 2 }; }); return boxes; });
    await p.click((await words())[0], 2); await p.settled(); await sleep(60);
    await p.key("ArrowRight"); // a press on a selected word would drag the word itself
    const word = await words();
    await p.drag(word[0], word[1]);
    const { text } = await p.state();
    await p.up();
    return { ok: cells >= 2 && dragged.editing === null && text === "pha wo", seen: [cells, dragged, text] };
  } },
  ...[["the right-to-left cell, left of its text", "sheetr1c1", "left", "end"], ["a left-to-right cell, right of its text", "sheetr0c1", "right", "end"]].map(([name, id, side, wanted]) => ({
    name: `a double click beside the text: ${name}`, async test(p) {
      await p.show(cell(grid), view("grid"));
      const at = await p.eval(([id, side]) => { const el = document.querySelector(`.sheet-cell[data-block-id="${id}"]`), box = el.getBoundingClientRect(), range = document.createRange(); range.selectNodeContents(el.querySelector("[data-so]")); const line = range.getBoundingClientRect(); return { x: side === "left" ? (box.left + line.left) / 2 : (box.right + line.right) / 2, y: line.top + line.height / 2 }; }, [id, side]);
      await p.click(at, 2); await sleep(60);
      const { head, doc } = await p.state();
      return { ok: head === (wanted === "end" ? doc?.length : wanted), seen: [head, doc] };
    } })),
  { name: "a double click in a table's title puts the caret where it was made", async test(p) {
    await p.show(cell(table), view("table"));
    const at = await p.eval(() => { const walk = document.createTreeWalker(document.querySelector('.sheet-title-cell[data-block-id="sheetr1"]'), 4), range = document.createRange(); for (let node = walk.nextNode(); node; node = walk.nextNode()) if (node.data.includes("second")) { const i = node.data.indexOf("second") + 2; range.setStart(node, i); range.setEnd(node, i + 1); const box = range.getBoundingClientRect(); return { x: box.left + 1, y: box.top + box.height / 2 }; } });
    await p.click(at, 2); await sleep(60);
    const { head, doc } = await p.state();
    return { ok: head === "Title of the se".length, seen: [head, doc] };
  } },
];
