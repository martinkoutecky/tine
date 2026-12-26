// The edges of a block: a press beside its code card, and Up and Down on its first and last drawn line.
import { sleep } from "./press-browsers.mjs";

const body = "const a = 1;\nconst b = 2;", fence = "```js\n" + body + "\n```";
const cards = {
  only: fence, org: `#+BEGIN_SRC js\n${body}\n#+END_SRC`, "with an id": `${fence}\nid:: 65f00000-0000-4000-8000-000000000001`, empty: "```js\n\n```", "no line": "```js\n```", calculator: "```calc\na = 1 + 2\nb = a * 30\n```",
  "words above": `Words above\n${fence}`, "words below": `${fence}\nWords below`, "two cards": `${fence}\n${fence}`, "in a quote": fence.replace(/^/gm, "> "),
};
/** What opens at a press at each side of the card: the source with the caret at its start or end, or a place in the code. */
const source = { above: "start", below: "end", left: "start", right: "end" }, code = { above: "code", below: "code" };
const opens = { only: source, org: source, "with an id": source, empty: source, "no line": source, calculator: source, "words above": { above: "source", below: "code" }, "words below": { above: "code", below: "source" }, "two cards": code, "in a quote": source };

export const beside = () => ["cm6", "textarea"].flatMap(editor => Object.entries(cards).flatMap(([id, raw]) => Object.entries({ ...opens[id], inside: "code" }).filter(([side]) => side !== "inside" || !["no line", "empty", "in a quote"].includes(id)).map(([side, want]) => ({
  name: `${id}: ${side} (${editor})`,
  async test(p) {
    const format = id === "org" ? "org" : "md", shown = raw.replace(/\nid::.*/, ""), calc = id === "calculator";
    await p.show({ it: raw, last: "The last block" }, { format, engine: editor === "cm6" });
    // A card fills the row; a theme can make it narrower, and then the row has room beside it.
    await p.eval(narrow => { document.querySelector("#narrow")?.remove(); if (narrow) document.head.insertAdjacentHTML("beforeend", "<style id=narrow>.block-content > pre, .block-content > .calc-block, .block-content > * > :is(pre, .calc-block) { margin-inline: 60px !important; }</style>"); }, side === "left" || side === "right");
    const card = await p.box("it", ":is(pre, .calc-block)"), letter = side === "inside" ? await p.at("it", calc ? "30" : "b = ", calc ? 1 : 0) : null;
    if (side === "inside" && !letter) throw new Error("the letter to press is not drawn");
    const at = letter ?? { x: side === "left" ? card.left - 20 : side === "right" ? card.right + 20 : card.left + 90, y: side === "above" ? card.top - 3 : side === "below" ? card.bottom + 3 : side === "left" ? card.top + 12 : card.bottom - 12 };
    await p.click({ x: Math.round(at.x), y: Math.round(at.y) });
    await sleep(120);
    const { doc, head, editing } = await p.state(), text = calc ? shown.split("\n").slice(1, -1).join("\n") : want === "code" ? body : shown;
    const place = side === "inside" ? Math.abs(head - text.lastIndexOf(calc ? "30" : "b = ")) < 2 : want === "start" ? head === 0 : want === "end" ? head === text.length : true;
    await p.eval(() => { window.T.close(); document.querySelector("#narrow")?.remove(); });
    return { ok: editing === "it" && doc === text && place, seen: { editing, doc, head } };
  },
}))));

const fa = "یادداشت فارسی", long = "words that go on ".repeat(12).trim(), longFa = `${fa} بلند `.repeat(12).trim();
const texts = {
  "left to right": "plain words only", "a Persian task": `TODO ${fa}`, "a Hebrew task": "TODO שלום עולם", "ends in the other direction": "یادداشت word", "both directions": `one ${fa} two ${fa} three`,
  wrapped: long, "wrapped Persian": longFa, "wrapped, both directions": `TODO ${longFa} english words here ${longFa}`, "a first line of the other direction": `TODO ${long} ${longFa}`, "three lines": `${fa}\nword ${fa}\n${fa} word`, "an emoji and bold": `😀 **${fa}** word ${long}`, empty: "",
};
const neighbours = { plain: "abcdefghij klmnop", mixed: `TODO ${fa} word`, wrapped: `TODO ${longFa}` };
/** Which way the carets of `it` go: at each place in turn, and on both sides of a place where the line was broken. The
 *  drawn lines are read here from the boxes of the characters, not from what the editor says of its lines, and again
 *  for each caret, because markup at the caret is drawn and moves the breaks. */
export const arrows = () => Object.entries(texts).flatMap(([name, raw], i) => ["ArrowUp", "ArrowDown", "Shift+ArrowUp", "Shift+ArrowDown"].map(key => ({
  name: `${name}: ${key}`,
  async test(p) {
    const next = Object.values(neighbours)[i % 3];
    await p.show({ above: next, it: raw, below: next });
    await p.eval(() => window.T.player()); // the app's keys
    const seen = await p.eval(async ([key, raw, next]) => {
      const view = () => document.querySelector('[data-block-editor="cm6"] .cm-content')?.cmTile?.root?.view, down = key.endsWith("Down"), shiftKey = key.startsWith("Shift");
      const until = async done => { for (let n = 0; n < 200 && !done(); n++) await new Promise(r => setTimeout(r, 4)); };
      const open = async (id, text) => { window.T.start(id, 0); await until(() => window.T.editing() === id && view()?.hasFocus && view().state.doc.toString() === text); return view(); };
      /** The first place of each drawn line. */
      const starts = v => { const text = v.state.doc.toString(), found = [0]; let low = -1;
        for (let at = 0; at < text.length; at++) { const box = v.coordsAtPos(at, 1), prev = at && v.coordsAtPos(at - 1, 1); if (at && box.top > prev.bottom - 4 && box.top > low) found.push(at); low = box.top; }
        return found; };
      let rows = starts(await open("it", raw));
      const wrong = [], drawn = rows;
      const row = (at, side) => rows.findLastIndex(from => from < at || from === at && (side > 0 || at === 0 || raw[at - 1] === "\n"));
      const places = [...new Set([...Array.from({ length: 13 }, (_, n) => Math.round(raw.length * n / 12)), ...rows.flatMap(from => [Math.max(0, from - 1), from, Math.min(raw.length, from + 1)])])];
      for (const at of places) for (const side of [-1, 1]) {
        const v = await open("it", raw), Selection = v.state.selection.constructor;
        v.dispatch({ selection: Selection.create([Selection.cursor(at, side)]) });
        rows = starts(v);
        const line = row(at, side), want = down ? line === rows.length - 1 : line === 0;
        v.contentDOM.dispatchEvent(new KeyboardEvent("keydown", { key: key.replace("Shift+", ""), shiftKey, bubbles: true, cancelable: true }));
        const left = shiftKey ? window.T.selected().includes("it") : window.T.editing() !== "it";
        let head = null, expected = null;
        if (left && !shiftKey) {
          await until(() => view()?.hasFocus && view().state.doc.toString() === next);
          head = view().state.selection.main.head;
          const there = starts(view()), from = down ? 0 : there.at(-1), to = down ? there[1] ?? next.length : next.length;
          expected = Math.min(from + at - rows[line], to);
        }
        if (left !== want || head !== expected) wrong.push({ at, side, line, left, head, expected });
        window.T.close();
      }
      return { rows: drawn, places: places.length, wrong: wrong.slice(0, 6), count: wrong.length };
    }, [key, raw, next]);
    return { ok: !seen.count && (!/wrapped|first line|emoji/.test(name) || seen.rows.length > 1), seen };
  },
})));
