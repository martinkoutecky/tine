// The cases of scripts/check-press.mjs, by group. A case answers whether it holds and what it saw.
import { sleep } from "./press-browsers.mjs";
import { places } from "./press-places.mjs";
import { windows } from "./press-windows.mjs";

const olam = "\u05e2\u05d5\u05dc\u05dd", meod = "\u05de\u05d0\u05d5\u05d3";
const blocks = {
  above: "A block that is being edited, with [a label](https://example.org/a/very/long/address/that/wraps/when/it/is/shown/because/it/does/not/fit/in/one/row) in it",
  plain: "The quick brown fox jumps over the lazy dog",
  bold: "Some **emphasised words here** and more after it",
  mixed: "One **bold** two *slanted* three `code` four ~~gone~~ five ==lit== six",
  nested: "Start **bold *both* tail** end of it",
  link: "Some [labelled text](https://example.org/a/long/address) words after it",
  page: "See [[Some Page]] and #tagged words after it",
  code1: "Run `npm install now` before the rest",
  todo: "TODO call **the plumber** about the kitchen",
  heading: "## A heading with **several bold** words",
  wrapped: "Words that go on and on until the **row is full and the rest** of them has to continue on the next row, which is also quite long, and then on one more",
  lines: "First line of the text\nSecond **line of** the text\nThird line of the text",
  rtl: `\u05e9\u05dc\u05d5\u05dd **${olam}** \u05d8\u05d5\u05d1 ${meod}`,
  code: "```js\nconst first = 1;\nconst second = 2;\nconst third = 3;\n```",
  among: "Words above the code\n```js\nconst fourth = 4;\n\tconst fifth = 5;\n```\nWords below it",
  quote: "> a quoted line with **bold** in it",
  math: "Before $\\frac{a+b}{c+d}$ after the formula",
  priority: "[#A] pay the invoice before the end of the month",
  last: "The last block",
};
const facets = { todo: { marker: "TODO" }, heading: { heading_level: 2 }, priority: { priority: "A" } };
/** Text as seen: without the markup the selection may hold. */
const strip = text => text.replace(/\]\([^)]*\)?/g, "").replace(/\*\*|~~|==|`|\[\[|\]\]|^## |^TODO |[*\[]/g, "");
const far = (a, b) => b ? Math.round(Math.hypot(b.left - a.left, b.top - a.top)) : "gone";

// block, word pressed, offset, word reached, offset, text seen between the two in reading order
const drags = [["plain", "quick", 2, "jumps", 3, "ick brown fox jum"], ["bold", "emphasised", 3, "here", 2, "hasised words he"], ["bold", "Some", 1, "emphasised", 4, "ome emph"],
  ["bold", "emphasised", 4, "more", 2, "asised words here and mo"], ["mixed", "slanted", 2, "five", 2, "anted three code four gone fi"], ["nested", "bold", 1, "tail", 2, "old both ta"],
  ["link", "labelled", 3, "text", 2, "elled te"], ["link", "labelled", 3, "words", 2, "elled text wo"], ["page", "Some Page", 2, "words", 2, "me Page and #tagged wo"],
  ["code1", "npm", 1, "now", 2, "pm install no"], ["code1", "Run", 1, "install", 3, "un npm ins"], ["todo", "call", 1, "kitchen", 3, "all the plumber about the kit"], ["todo", "plumber", 2, "about", 2, "umber ab"],
  ["heading", "heading", 2, "several", 3, "ading with sev"], ["heading", "several", 2, "bold", 2, "veral bo"], ["wrapped", "go on", 1, "one more", 3, strip(blocks.wrapped).slice(12, -5)],
  ["wrapped", "full", 1, "rest", 2, "ull and the re"], ["lines", "line", 1, "Third", 3, "ine of the text\nSecond line of the text\nThi"], ["rtl", olam, 1, meod, 2, `${olam.slice(1)} \u05d8\u05d5\u05d1 ${meod.slice(0, 2)}`],
  ["code", "first", 1, "second", 3, "irst = 1;\nconst sec"], ["among", "fourth", 1, "fifth", 3, "ourth = 4;\n\tconst fif"], ["quote", "quoted", 1, "line", 2, "uoted li"], ["quote", "quoted", 1, "bold", 2, "uoted line with bo"], ["math", "Before", 2, "after", 2, null]];
const presses = [["plain", "brown", 2], ["bold", "emphasised", 1], ["bold", "more", 1], ["link", "after", 1], ["link", "labelled", 5], ["code1", "npm", 1], ["code1", "before", 4], ["heading", "several", 1],
  ["todo", "plumber", 0], ["todo", "call", 1], ["wrapped", "full", 1], ["rtl", olam, 1], ["quote", "bold", 1], ["math", "after", 1], ["among", "fifth", 1]];
/** Each from the finished and from the open block. A press on a finished link is a click on the link. */
const bothWays = make => [false, true].flatMap(open => make(open).map(entry => ({ ...entry, name: `${open ? "open" : "finished"}, ${entry.name}` })));
const ready = async (p, id, open) => { await p.show(blocks, { facets, fresh: false }); if (open) await p.open(id); };

const dragCases = () => bothWays(open => drags.flatMap(([id, from, o1, to, o2, text]) => [false, true].map(back => ({
  name: `${id}: ${back ? `${to} to ${from}` : `${from} to ${to}`}`,
  async test(p) {
    await ready(p, id, open);
    const ends = [await p.at(id, from, o1), await p.at(id, to, o2)], [a, b] = back ? ends.toReversed() : ends, first = back ? to : from;
    await p.drag(a, b);
    const moved = far(a, await p.at(id, first, back ? o2 : o1)), held = await p.state();
    await p.up();
    await sleep(20);
    const end = await p.state();
    if (!open && (id === "link" || id === "page") && first !== "words") return { ok: !held.text, seen: held.text };
    return { ok: held.text !== undefined && (text === null || strip(held.text) === text) && moved === 0 && end.text === held.text, seen: { held: held.text, end: end.text, moved } };
  },
}))));

const pressCases = () => bothWays(open => presses.filter(([id, word]) => open || !(id === "link" && word === "labelled")).flatMap(([id, word, off]) => {
  const start = async p => { await ready(p, id, open); return p.at(id, word, off); };
  return [
    { name: `press: ${id}: ${word}`, async test(p) {
      const a = await start(p), pressed = await p.drag(a), moved = far(a, await p.at(id, word, off));
      await p.up();
      await sleep(150);
      const after = await p.state(), caret = pressed.caret && Math.round(Math.hypot(pressed.caret[0] - a.x, pressed.caret[1] - a.y));
      return { ok: moved === 0 && pressed.focus && caret !== null && caret <= 7 && !after.text && after.head === pressed.head, seen: { moved, caret, head: pressed.head, after: after.head } };
    } },
    { name: `out and back: ${id}: ${word}`, async test(p) {
      const a = await start(p);
      await p.drag(a, { x: a.x + 60, y: a.y });
      const out = await p.state();
      await p.move(a.x, a.y);
      await p.up();
      const back = await p.state();
      return { ok: !!out.text && back.text === "", seen: [out.text, back.text] };
    } },
    { name: `double click: ${id}: ${word}`, async test(p) {
      const a = await start(p);
      await p.drag(a, null, { clicks: 2 });
      const { text } = await p.state();
      await p.up(2);
      return { ok: text === word, seen: text };
    } },
    { name: `triple click: ${id}: ${word}`, async test(p) {
      const a = await start(p);
      await p.drag(a, null, { clicks: 3 });
      const { text = "" } = await p.state();
      await p.up(3);
      return { ok: id === "quote" ? !!text : id === "among" ? text.trim() === "const fifth = 5;" : strip(text.trim()) === strip(blocks[id]).trim(), seen: text };
    } },
  ];
}));

/** The painted text while the button is down is the selected text, and the picture shows it. */
const paintBlocks = {
  quote: "> a quoted line with **bold** in it",
  quotes: "Intro text here\n> a quoted line with **bold words** in it\n> and its second line\n\nand text after",
  list: "Groceries to buy\n* first item with **bold** text\n* second item here\n* third item there",
  table: "| name | price |\n|---|---|\n| apple pie | ten crowns |\n| plum jam | six crowns |",
  math: "Words before $a+b$ and after it",
  bold: blocks.bold,
};
const paints = [["quote", "quoted", 1, "bold", 2, "a quoted line with bold"], ["quotes", "Intro", 1, "second", 3], ["quotes", "quoted", 1, "second", 3], ["quotes", "bold", 1, "after", 3], ["quotes", "Intro", 1, "after", 3],
  ["list", "first", 1, "third", 3], ["list", "first", 1, "bold", 2], ["list", "Groceries", 2, "second", 3], ["table", "apple", 1, "six", 2], ["table", "price", 1, "plum", 2], ["math", "before", 1, "after", 3], ["bold", "Some", 1, "words", 2]];
const letters = text => (text ?? "").replace(/[^\p{L}\p{N}]/gu, "");
/** What is selected in the open editor and what is painted as selected. */
const painting = p => p.eval(() => {
  const view = document.querySelector('[data-block-editor="cm6"] .cm-content')?.cmTile?.root?.view, { from, to } = view.state.selection.main;
  const own = window.CSS?.highlights?.get("tine-press"), visible = range => { const f = range.cloneContents(); f.querySelectorAll(".katex-mathml, .code-gutter, .calc-lineno, .calc-out, button").forEach(el => el.remove()); return f.textContent; };
  return { text: view.state.sliceDoc(from, to), painted: own ? [...own].map(visible).join("\n") : getSelection().toString() };
});
const paintCases = () => bothWays(open => paints.flatMap(([id, from, o1, to, o2]) => [false, true].map(back => ({
  name: `${id}: ${back ? `${to} to ${from}` : `${from} to ${to}`}`,
  async test(p) {
    await p.show(paintBlocks, { fresh: false });
    if (open) await p.open(id);
    const first = () => p.at(id, from, o1), last = () => p.at(id, to, o2), [a, b] = back ? [await last(), first] : [await first(), last];
    // Half a letter at the end that was pressed, plain and selected: more than the letter itself changes its colour.
    const at = { x: back ? a.x - 6 : a.x, y: a.y - 6 }, plain = await pixels(p, at);
    await p.drag(a, b);
    const { text, painted } = await painting(p);
    const held = await pixels(p, at), changed = held.filter((pixel, i) => pixel !== plain[i]).length / held.length;
    await p.up();
    return { ok: !!text && letters(painted) === letters(text) && changed > 0.6, seen: { text, painted, changed } };
  },
}))));
/** The colours of 5 by 12 pixels of the page as the engine paints it. */
async function pixels(p, { x, y }) {
  const png = await p.shot();
  return p.eval(async ([png, x, y]) => {
    const image = new Image();
    image.src = "data:image/png;base64," + png;
    await image.decode();
    const canvas = document.createElement("canvas"), context = canvas.getContext("2d"), scale = image.width / innerWidth;
    [canvas.width, canvas.height] = [image.width, image.height];
    context.drawImage(image, 0, 0);
    const { data } = context.getImageData(Math.round(x * scale), Math.round(y * scale), 5, 12);
    return Array.from({ length: data.length / 4 }, (_, i) => data.slice(4 * i, 4 * i + 3).join());
  }, [png, x, y]);
}

/** The editor opens looking exactly like the finished block: a word in every kind of block stays where it was pressed. */
const uuid = "11111111-1111-4111-8111-111111111111";
const kinds = picture => ({ emoji: "Smile \u{1F600}\u{1F389} and then target here", glyph: "from a -> b -- and => target here", glyphbold: "from **a -> b** and target here", labelglyph: "from [a -> b](https://e.org) and target here",
  escape: "Star \\* and \\_ then target here", entity: "A &rarr; and &copy; then target here", sub: "H~2~O and x^2^ and target here", html: "Some <b>raw</b> and <kbd>K</kbd> target here", imginline: `Pic ![p](${picture}) then target here`,
  imgline: `Top line\n![p](${picture})\nthen target here`, math: "Sum $\\sum_{i=1}^{n} i$ then target here", mathblock: "Top\n$$\\frac{a}{b}$$\nthen target here", list: "Top line\n* one item\n* two item\nthen target here",
  olist: "Top line\n1. one\n2. two target here", quote: "Top line\n> quoted text here\n\nthen target here", table: "Top line\n| a | b |\n|---|---|\n| c | d |\n\nthen target here", hr: "Top line\n\n---\n\nthen target here",
  headline2: "Top line\n## second heading\nthen target here", codemix: "Top line\n```js\nlet a = 1;\n```\nthen target here", sched: "Do it soon target here\nSCHEDULED: <2026-12-30 Wed>", schedmid: "Do it soon\nSCHEDULED: <2026-12-30 Wed>\nthen target here",
  props: "Prop block\nfoo:: bar\nthen target here", propid: `Id block target here\nid:: ${uuid}`, blockref: `Ref ((${uuid})) then target here`, tagbr: "Tag #[[two words]] then target here", nestedref: "Ref [[a [[b]] c]] then target here",
  aliasref: "Ref [alias]([[Page X]]) then target here", rawurl: "Url https://example.org/some/path then target here", angle: "Url <https://example.org/x> then target here", macro: "Mac {{unknown a, b}} then target here", foot: "Foot[^1] then target here",
  callout: "> [!NOTE] A title\n> then target here", inlineend: "ends in **bold target**", bolditalic: "A ***both*** and __under__ then target here", codebold: "**has `code` in** then target here", linkbold: "[**bold label**](https://e.org) then target here",
  boldlink: "**see [x](https://e.org) y** then target here", trailing: "two spaces  \nthen target here", tab: "a\tb\tthen target here", done: "DONE [#B] did it then target here", headtask: "### TODO [#C] head **bold** target here", headtag: "## head #tag target here",
  rtlmix: `abc \u05e9\u05dc\u05d5\u05dd **${olam}** def target here`, long: "word ".repeat(60) + "**bold run of words that wraps over** target here " + "tail ".repeat(30), hiccup: '[:b "x"] then target here', ts: "At <2026-12-24 Thu> then target here",
  email: "Mail <a@b.org> then target here", cloze: "A {{cloze hidden}} then target here", highlight: "A ^^lit^^ and ==lit2== target here", codelone: "```js\nlet a = target;\n```", codetext: "Words above\n```js\nlet a = 1;\n\ttarget();\n```\nWords below", codewrap: "```js\nlet a = '" + "some words ".repeat(20) + "';\nlet b = target;\n```",
  subhead: "# Title\nbody\n### then target here", checklist: "Tasks\n* [ ] first\n* [x] then target here", escaped: "Some **strong\\_x** then target here", calc: "```calc\na = 1 + 2\nb = a * 30\n```" });
const kindFacets = { done: { marker: "DONE", priority: "B", done: true }, headtask: { marker: "TODO", priority: "C", heading_level: 3 }, headtag: { heading_level: 2 }, subhead: { heading_level: 1 }, sched: { scheduled: "2026-12-30 Wed" }, schedmid: { scheduled: "2026-12-30 Wed" } };
const sameCases = ({ picture }) => { const all = kinds(picture); return Object.keys(all).map((id, i) => ({
  name: id,
  async test(p) {
    await p.show(all, { facets: kindFacets, fresh: false });
    await p.center(id);
    await p.eval(by => { document.querySelector("main").scrollTop += by; }, i % 2 ? 0 : -60);
    await sleep(40);
    const word = id === "calc" ? "30" : "target", off = id === "calc" ? 0 : 2, a = await p.at(id, word, off), { head, doc } = await p.drag(a), at = await p.at(id, word, off);
    await sleep(120);
    const later = await p.at(id, word, off);
    await p.up();
    // A heading with a task and a priority is 1.6 px off in Chromium.
    return { ok: doc && head === doc.indexOf(word) + off && far(a, at) <= 2 && far(a, later) <= 2, seen: { head, want: doc?.indexOf(word) + off, moved: [far(a, at), far(a, later)] } };
  },
})); };

const more = { ...blocks, task2: "TODO wash the car today", macro: "Mac {{unknown a, b}} then target here", tail: "Short line" };
const moreFacets = { ...facets, task2: { marker: "TODO" } };
const change = (p, insert) => p.eval(insert => { const { view } = document.querySelector('[data-block-editor="cm6"] .cm-content').cmTile.root; view.dispatch({ changes: { from: view.state.doc.length, insert }, userEvent: "input.type" }); }, insert);
const moveAway = (p, at) => p.eval(([x, y]) => { for (const buttons of [0, 1]) document.dispatchEvent(new MouseEvent("mousemove", { bubbles: true, clientX: x, clientY: y, buttons })); }, [at.x, at.y]);
const edge = (name, test, engine = true) => ({ name, test: async p => { await p.show(more, { facets: moreFacets, engine }); return test(p); } });
const held = async (p, a, b) => { await p.drag(a, b); const now = await p.state(); await p.up(); return [now, await p.state()]; };
const edgeCases = ({ engine, picture }) => [
  edge("a press beside the text", async p => { await p.center("tail"); const a = await p.at("tail", "line", 3); const [now] = await held(p, { x: a.x + 200, y: a.y }); return { ok: now.head === 10 && now.text === "", seen: now }; }),
  edge("a drag from beside the text into it", async p => { await p.center("tail"); const b = await p.at("tail", "line", 1), [now, end] = await held(p, { x: b.x + 260, y: b.y }, b); return { ok: now.text === "ine" && end.text === "ine", seen: [now.text, end.text] }; }),
  edge("a drag from the priority label", async p => { await p.center("priority"); const [{ text }] = await held(p, await p.box("priority", ".block-priority"), await p.at("priority", "invoice", 2)); return { ok: text !== undefined && (!text || text.endsWith("pay the in")), seen: text }; }),
  { name: "a drag past an image", async test(p) { await p.show({ img: `Pic ![p](${picture}) then target here` }); const [{ text }] = await held(p, await p.at("img", "Pic", 1), await p.at("img", "target", 3)); return { ok: text === `ic ![p](${picture}) then tar`, seen: text }; } },
  edge("a press on a macro", async p => { await p.center("macro"); const [now] = await held(p, await p.at("macro", "unknown", 2)); return { ok: now.editing === "macro" && now.text === "", seen: now }; }),
  edge("the checkbox toggles and opens nothing", async p => { await p.center("task2"); await p.click(await p.box("task2", ".block-task-checkbox")); await sleep(60); const seen = await p.eval(() => [window.T.raw("task2"), window.T.editing()]); return { ok: /^DONE/.test(seen[0]) && seen[1] === null, seen }; }),
  edge("the right button opens nothing", async p => { await p.eval(([x, y]) => { for (const type of ["mousedown", "mouseup"]) document.elementFromPoint(x, y).dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, button: 2, clientX: x, clientY: y })); }, Object.values(await p.at("bold", "emphasised", 2)).slice(0, 2)); const seen = await p.state(); return { ok: seen.editing === null, seen }; }),
  ...[false, true].map(open => edge(`the text changes while the button is down, ${open ? "open" : "finished"}`, async p => {
    if (open) await p.open("plain", 0);
    const a = await p.at("plain", "brown", 2), b = await p.at("plain", "jumps", 3);
    await p.drag(a, { x: a.x + 20, y: a.y });
    const texts = [(await p.state()).text];
    await change(p, "!");
    await p.move(b.x, b.y);
    texts.push((await p.state()).text);
    await p.up();
    texts.push((await p.state()).text);
    return { ok: !!texts[0] && texts.every(text => text === texts[0]), seen: texts };
  })),
  edge("a click shows the markup on the release and keeps the caret", async p => { const [now, end] = await held(p, await p.at("bold", "emphasised", 3)); return { ok: now.head === 10 && end.head === 10 && !now.shown.includes("**") && end.shown.includes("**emph"), seen: [now.head, end.head, now.shown, end.shown] }; }),
  edge("a drag into other blocks selects blocks, also back over the text", async p => {
    const a = await p.at("plain", "brown", 2), c = await p.at("plain", "jumps", 1);
    await p.drag(a, await p.at("link", "words", 1), { steps: 6 });
    const now = await p.state();
    await p.move(c.x, c.y);
    await p.up();
    const end = await p.state();
    return { ok: now.editing === null && now.blocks.join() === "plain,bold,mixed,nested,link" && end.blocks.join() === "plain", seen: [now, end] };
  }),
  edge("two blocks one after the other", async p => { await p.click(await p.at("plain", "brown", 2)); await p.settled(); const b = await p.at("nested", "both", 1); const { editing, head } = await p.drag(b), moved = far(b, await p.at("nested", "both", 1)); await p.up(); return { ok: editing === "nested" && head === 15 && moved === 0, seen: [editing, head, moved] }; }),
  edge("the open block above gets shorter", async p => { await p.open("above", 40); const a = await p.at("bold", "emphasised", 3); await p.drag(a); const moved = far(a, await p.at("bold", "emphasised", 3)); await p.up(); return { ok: moved === 0, seen: moved }; }),
  edge("a move without the button ends the drag", async p => { const a = await p.at("plain", "brown", 2); await p.drag(a, { x: a.x + 30, y: a.y }); const { text } = await p.state(); await moveAway(p, { x: a.x + 160, y: a.y }); const end = await p.state(); await p.up(); return { ok: !!text && end.text === text, seen: [text, end.text] }; }),
  edge("shift and click extend the selection of the open editor", async p => { await p.click(await p.at("plain", "brown")); await p.settled(); const b = await p.at("plain", "jumps"); await p.keydown("Shift"); await p.click(b); await p.keyup("Shift"); const { text } = await p.state(); return { ok: text === "brown fox ", seen: text }; }),
  edge("shift and click on another block select blocks", async p => { await p.click(await p.at("plain", "brown")); await p.settled(); const b = await p.at("mixed", "One", 1); await p.keydown("Shift"); await p.click(b); await p.keyup("Shift"); const seen = await p.state(); return { ok: seen.blocks.join() === "plain,bold,mixed" && !seen.editing, seen }; }),
  edge("a letter typed while the button is down", async p => { await p.drag(await p.at("plain", "brown")); await p.type("x"); await p.up(); const { doc, head } = await p.state(); return { ok: doc.startsWith("The quick xbrown fox") && head === 11, seen: [doc, head] }; }),
  edge("letters typed right after a press in bold", async p => { await p.click(await p.at("bold", "emphasised", 3)); await p.type("xy"); const { doc, head } = await p.state(); return { ok: doc.startsWith("Some **empxyhasised") && head === 12, seen: [doc, head] }; }),
  edge("a block added above while the button is down", async p => {
    const a = await p.at("bold", "emphasised", 3), b = await p.at("bold", "here", 2);
    await p.drag(a, { x: a.x + 20, y: a.y });
    await p.eval(() => window.T.insertBefore("bold", "bold", "A new block from another device"));
    await sleep(60);
    const moved = far(a, await p.at("bold", "emphasised", 3));
    await p.move(b.x, b.y + (typeof moved === "number" ? moved : 0));
    const { text = "" } = await p.state();
    await p.up();
    return { ok: strip(text) === "hasised words he", seen: { moved, text } };
  }),
  edge("old text box: the caret of a held press", async p => { const [now] = await held(p, await p.at("nested", "both", 1)); return { ok: now.focus && now.head === 15 && now.text === "", seen: now }; }, false),
  edge("old text box: a drag from the press that opened it", async p => { await p.center("last"); const [now, end] = await held(p, await p.at("last", "last", 1), await p.at("last", "block", 2)); return { ok: now.text === "ast bl" && end.text === "ast bl", seen: [now.text, end.text] }; }, false),
  edge("old text box: out and back", async p => { await p.center("last"); const a = await p.at("last", "last", 1); await p.drag(a, await p.at("last", "block", 2)); await p.move(a.x, a.y); const { text } = await p.state(); await p.up(); return { ok: text === "", seen: text }; }, false),
  edge("old text box: a drag into another block", async p => { const [{ blocks }] = await held(p, await p.at("plain", "brown", 2), await p.at("bold", "Some", 1)); return { ok: blocks.join() === "plain,bold", seen: blocks }; }, false),
  ...(engine === "chromium" ? [
    ...[false, true].map(open => ({ name: `a tap in bold, ${open ? "open" : "finished"}`, async test(p) {
      const context = await p.raw.context().browser().newContext({ viewport: { width: 760, height: 1000 }, hasTouch: true }), page = await context.newPage();
      try {
        await page.goto(p.raw.url());
        await page.waitForFunction(() => window.ready);
        await page.evaluate(([blocks, open]) => { window.T.show(blocks); if (open) window.T.start("bold", 0); }, [{ bold: blocks.bold }, open]);
        await page.waitForTimeout(400);
        const at = await page.evaluate(() => { const text = document.createTreeWalker(document.querySelector('[data-block-id="bold"] strong'), 4).nextNode(), range = document.createRange(); range.setStart(text, 3); range.setEnd(text, 4); const box = range.getBoundingClientRect(); return { x: box.left + 1, y: box.top + 9 }; });
        await page.touchscreen.tap(at.x, at.y);
        await page.waitForTimeout(400);
        const seen = await page.evaluate(() => { const content = document.querySelector('[data-block-editor="cm6"] .cm-content'); return content && [content.cmTile.root.view.state.selection.main.head, content.innerText]; });
        return { ok: seen?.[0] === 10 && seen[1].includes("**emph"), seen };
      } finally { await context.close(); }
    } })),
  ] : []),
];

/** The faults a check of the prototype held, and the lost release. */
const top = { long: blocks.above, more: "One line and more", brown: "The quick brown fox", emoji: "Party \u{1F389}\u{1F389} time ... and -- so on", bold: blocks.bold, page: blocks.page, tall: "word ".repeat(900) };
const fault = (name, test) => ({ name, test: async p => { await p.show(top); return test(p); } });
/** What is typed after a press lands where the caret stood. `how` types; `lost`: no release reaches the page. */
const typed = (name, how, wanted, { lost = false, chromiumOnly = false } = {}) => ({ chromiumOnly, ...fault(name, async p => {
  await p.drag(await p.at("bold", "emphasised", 3));
  if (!lost) await p.up();
  await how(p);
  await sleep(60);
  const { doc } = await p.state();
  if (lost) await p.up();
  return { ok: doc === wanted, seen: doc };
}) });
const compose = async p => {
  const input = await p.raw.context().newCDPSession(p.raw);
  for (const text of ["\u4f60", "\u4f60\u597d"]) await input.send("Input.imeSetComposition", { text, selectionStart: text.length, selectionEnd: text.length });
  await input.send("Input.insertText", { text: "\u4f60\u597d" });
};
const put = text => blocks.bold.replace("emphasised", `emp${text}hasised`);
const faultCases = ({ engine }) => [
  fault("a double click near the top of a page stays in the block clicked", async p => {
    await p.open("long", 40);
    await p.click(await p.at("brown", "brown", 2), 2);
    const seen = await p.state();
    await p.type("red");
    const texts = await p.eval(() => ["more", "brown"].map(window.T.raw));
    return { ok: texts[0] === top.more && texts[1] === "The quick red fox", seen: [seen.editing, seen.text, texts] };
  }),
  ...[false, true].flatMap(open => ["\u{1F389}\u{1F389}", "...", "--"].map(run => fault(`a double click on ${run}, ${open ? "open" : "finished"}`, async p => {
    if (open) await p.open("emoji");
    // The view draws an emoji as an image, and a dash or an ellipsis for the two others. Not at the very edge.
    const image = run.length === 4 && await p.box("emoji", "img.emoji"), glyph = { "...": "\u2026", "--": "\u2013" }[run] ?? "";
    const at = image ? { x: image.left, y: image.y } : await p.at("emoji", glyph) ?? await p.at("emoji", run);
    await p.click({ x: at.x + 4, y: at.y }, 2);
    const { text } = await p.state();
    return { ok: text === run, seen: text };
  }))),
  ...[false, true].map(open => fault(`a triple click on a long paragraph does not scroll, ${open ? "open" : "finished"}`, async p => {
    if (open) await p.open("tall", 0);
    await p.eval(() => { document.querySelector("main").style.height = "300px"; document.querySelector('[data-block-id="tall"]').scrollIntoView({ block: "start" }); });
    await sleep(80);
    const before = await p.scroll();
    await p.click({ x: 300, y: 100 }, 3);
    await sleep(80);
    const after = await p.scroll();
    await p.eval(() => { document.querySelector("main").style.height = "100vh"; });
    return { ok: Math.abs(after - before) <= 1, seen: [before, after] };
  })),
  // The first block of the page: there is no room above it for the bar of formatting buttons.
  ...[false, true].map(open => ({ name: `a drag down from the first line of the page, ${open ? "open" : "finished"}`, async test(p) {
    await p.show({ first: "A line of text\n> a quoted line with words", rest: "More" });
    if (open) await p.open("first");
    const [now, end] = await held(p, await p.at("first", "line", 1), await p.at("first", "quoted", 2)), want = "ine of text\n> a qu";
    const bar = await p.eval(() => !!document.querySelector(".sel-toolbar"));
    return { ok: now.text === want && end.text === want && bar, seen: [now.text, end.text, bar] };
  } })),
  // The view hides the two properties, and the editor of the long link above is two lines taller than its block.
  ...[["covers no block above", "alpha title\nowner:: Ada\nplace:: Prague\nbravo **strong**", false], ["leaves no gap after Escape", "bravo **strong**", true]].map(([name, text, open]) => ({ name: `a press on a page that cannot scroll ${name}`, async test(p) {
    await p.show({ long: blocks.above, second: "Second line", pressed: text, last: "The last block" }, { fresh: true });
    await p.eval(() => { document.querySelector("main > div").style.paddingBottom = 0; });
    if (open) await p.open("long", 40);
    const rows = () => p.eval(() => ["long", "second", "pressed", "last"].map(id => { const box = document.querySelector(`[data-block-id="${id}"]`).getBoundingClientRect(); return [box.top, box.bottom]; }));
    const gaps = rows => rows.slice(1).map(([top], i) => Math.round(top - rows[i][1]));
    const a = await p.at("pressed", "strong", 2);
    await p.drag(a);
    const moved = far(a, await p.at("pressed", "strong", 2)), down = gaps(await rows());
    await p.up();
    await p.key("Escape");
    await sleep(60);
    const after = gaps(await rows());
    await p.eval(() => { document.querySelector("main > div").style.paddingBottom = "60vh"; });
    return { ok: moved === 0 && down.every(gap => gap >= 0) && after.every(gap => gap === 0), seen: { moved, down, after } };
  } })),
  fault("the text gets shorter between the clicks of a double click", async p => {
    const a = await p.at("brown", "brown", 2);
    await p.click(a);
    await p.eval(() => { const { view } = document.querySelector('[data-block-editor="cm6"] .cm-content').cmTile.root; view.dispatch({ changes: { from: 2, to: view.state.doc.length } }); });
    await p.drag(a, null, { clicks: 2 });
    await p.up(2);
    const { doc } = await p.state();
    return { ok: doc === "Th" && !p.errors.length, seen: [doc, p.errors] };
  }),
  fault("after a lost release an arrow key shows the markup at the caret", async p => {
    await p.drag(await p.at("bold", "emphasised", 1));
    await p.key("ArrowLeft");
    const { shown, head } = await p.state();
    await p.up();
    return { ok: shown.includes("**emph") && head === 7, seen: [shown, head] };
  }),
  ...[
    typed("a word composed right after a press", compose, put("\u4f60\u597d"), { chromiumOnly: true }),
    typed("a word composed after a lost release", compose, put("\u4f60\u597d"), { lost: true, chromiumOnly: true }),
    typed("letters after a lost release", p => p.type("xy"), put("xy"), { lost: true }),
    typed("Backspace after a lost release", p => p.key("Backspace"), blocks.bold.replace("emphasised", "emhasised"), { lost: true }),
  ].filter(entry => !entry.chromiumOnly || engine === "chromium"),
  // A selection in a finished block that a key hands to the editor: a formula's halves are not taken for its two ends.
  ...[["inside a formula opens nothing", true, null], ["from the text into a formula takes the formula", false, "fore $a+b+c+d+e+f$"]].map(([name, inside, wanted]) => fault(`a selection ${name}`, async p => {
    await p.show({ formula: "Before $a+b+c+d+e+f$ after" });
    await p.eval(inside => {
      const letters = [...document.querySelectorAll(".katex-html .mord")].map(el => el.firstChild), walk = document.createTreeWalker(document.querySelector(".block-content"), 4);
      let text = walk.nextNode();
      while (!text.data.includes("Before")) text = walk.nextNode();
      getSelection().setBaseAndExtent(inside ? letters[0] : text, inside ? 0 : 2, letters[inside ? 5 : 1], 1);
    }, inside);
    await p.eval(() => window.T.openSelection()); // as Delete and Backspace do
    await sleep(60);
    const { editing, text } = await p.state();
    return { ok: wanted === null ? !editing : text === wanted, seen: [editing, text] };
  })),
  // What an open editor draws of another block is a picture of it: the press is the open editor's.
  ...[["a task's checkbox in a reference", `see ((${uuid})) after`, ".block-ref .block-task-checkbox"], ["the text of a reference", `see ((${uuid})) after`, ".block-ref"],
    ["a block in an embed", `{{embed ((${uuid}))}}`, ".embed-block .block-content"], ["a task's checkbox in an embed", `{{embed ((${uuid}))}}`, ".embed-block .block-task-checkbox"],
    ["a block in an embed, moving", `{{embed ((${uuid}))}}`, ".embed-block .block-content", 30]].map(([name, line, selector, by = 0]) => fault(`in the open block, a press on ${name} edits the open block`, async p => {
    const raw = `Notes first\n${line}`, other = `TODO wash the car today\nid:: ${uuid}`;
    await p.show({ host: raw, [uuid]: other }, { facets: { [uuid]: { marker: "TODO" } } });
    await p.open("host", 0);
    for (let i = 0; i < 40 && !await p.box("host", selector); i++) await sleep(50);
    const at = await p.box("host", selector);
    if (!at) return { ok: false, seen: "not drawn" };
    const a = { x: Math.round(at.left) + 4, y: Math.round(at.top) + 8 };
    await p.drag(a, by ? { x: a.x + by, y: a.y } : null);
    const down = await p.state();
    await p.up();
    await sleep(80);
    const { editing, head, text, blocks } = await p.state(), raws = await p.eval(id => [window.T.raw("host"), window.T.raw(id)], uuid);
    return { ok: down.editing === "host" && editing === "host" && !blocks.length && head >= raw.indexOf(line.includes("embed") ? "{{" : "((") && (by || text === "") && raws[0] === raw && raws[1] === other, seen: { down: down.editing, editing, head, text, raws } };
  })),
  // A property's value names the nearer edge of its piece, which is not the character the editor draws there.
  ...[[1, 0], [3, 3], [-4, 0]].map(([dx, dy]) => fault(`a click on a property's value that moves by ${dx}, ${dy} selects nothing`, async p => {
    const raw = "Title long enough\nowner:: Ada Lovelace of London\nlast line";
    await p.show({ it: raw });
    const a = await p.at("it", "Lovelace", 3), pressed = await p.drag(a, { x: a.x + dx, y: a.y + dy }, { steps: 2 }), now = await p.state();
    await p.up();
    const end = await p.state();
    return { ok: pressed.head === raw.indexOf("Ada") && now.text === "" && end.text === "" && end.head === pressed.head, seen: [pressed.head, now.text, end.text, end.head] };
  })),
  ...["Some Page", "tagged"].map(word => fault(`the preview of ${word} opens over the open block`, async p => {
    await p.eval(() => window.T.pages(["Some Page", "tagged"]));
    await p.open("page", 0);
    const shown = () => p.eval(() => document.querySelectorAll(".peek-popup").length);
    await p.move(700, 900);
    const at = await p.at("page", word, 3);
    await p.move(at.x, at.y);
    for (let i = 0; i < 60 && !await shown(); i++) await sleep(50);
    const over = await shown();
    await p.move(700, 900);
    await sleep(400);
    const away = await shown();
    await p.move(at.x, at.y);
    await p.down(); await sleep(1500);
    const pressed = await shown();
    await p.up();
    return { ok: over === 1 && away === 0 && pressed === 0, seen: [over, away, pressed] };
  })),
  // Every fence of a block has its own characters, and its highlight ends where the selection does.
  ...[["the second fence", "fences", "Words", 1, "second", 3], ["the second fence from below", "fences", "Words below", 8, "second", 3], ["the first fence from between", "fences", "between", 3, "first", 2], ["a fence in a quote", "quoted", "Intro", 1, "second", 3],
    ["the calculator", "sum", "Before", 2, "b = a", 3]].map(([name, id, from, o1, to, o2]) => fault(`a drag into ${name}`, async p => {
    const raws = { fences: "Words above\n```js\nconst first = 1;\n```\nbetween\n```js\nconst second = 2;\n```\nWords below", quoted: "Intro here\n```js\nconst first = 1;\n```\n#+BEGIN_QUOTE\ntext\n```js\nconst second = 2;\n```\n#+END_QUOTE", sum: "Before it\n```calc\na = 1\nb = a * 2\nc = 3\n```" }, raw = raws[id];
    await p.show(raws);
    await p.drag(await p.at(id, from, o1), await p.at(id, to, o2));
    const { text, painted } = await painting(p), [a, b] = [raw.indexOf(from) + o1, raw.indexOf(to) + o2].sort((x, y) => x - y);
    await p.up();
    const markup = /```\w*|#\+\w+/g; // hidden while the button is down
    return { ok: text === raw.slice(a, b) && letters(painted) === letters(text.replace(markup, "")), seen: { text, painted } };
  })),
  fault("a letter after a press on an empty code card is code", async p => {
    await p.show({ it: "Words above\n```js\n\n```" });
    const card = await p.box("it", "pre.code-block");
    await p.click({ x: card.x, y: Math.round(card.bottom) - 6 });
    await p.type("x");
    await p.key("Escape");
    await p.eval(() => window.T.close());
    const seen = await p.eval(() => window.T.raw("it"));
    return { ok: seen === "Words above\n```js\nx\n```", seen };
  }),
  // The end of a line after hidden markup: the highlight stops at the last letter drawn before it.
  ...[["a list", "Groceries\n* first **bold**\n* second item\n* third item"], ["a quote", "Groceries\n> first **bold**\n> second item\n> third item"], ["a link in a list", "Groceries\n* first [bold](https://example.org)\n* second item"],
    ["a formula in a list", "Groceries\n* first bold $x$\n* second item"]].flatMap(([name, raw]) => [false, true].map(back => fault(`the highlight ends with the line, ${name}${back ? ", from the next line back" : ""}`, async p => {
    await p.show({ it: raw });
    const line = await p.at("it", "first"), beside = { x: 600, y: line.y };
    await p.drag(back ? await p.at("it", "second", 3) : await p.at("it", "Groceries", 2), beside);
    const { text, painted } = await painting(p);
    await p.up();
    const plain = letters(text.replace("(https://example.org)", ""));
    return { ok: !!text && text.includes("second") === false && letters(painted) === plain, seen: { text, painted } };
  }))),
  // A press beside a line whose end or start is hidden markup: the text stays put, and a drag from there ends at the pointer.
  ...Object.entries({ bold: "**bold**", code: "`bold`", link: "[bold](https://example.org)", reference: "[[bold]]", formula: "bold $x$", nested: "***bold***", "a box": "bold" }).flatMap(([end, markup]) =>
    [["list", "* ", "* "], ["numbered list", "1. ", "2. "], ["quote", "> ", "> "], ["quote with a gap", "> ", ">\n> "], ["nested list", "* ", "  * "], ["custom block", "", ""]].flatMap(([name, a, b]) => ["right", "left"].map(side => fault(`a press ${side} of a line that ends in ${end}, ${name}`, async p => {
      const box = end === "a box" ? name.endsWith("list") ? "[ ] " : "**x** " : "", lines = `${a}${box}first ${markup}\n${b}${box}second ${markup}\n${a}${box}third ${markup}`, raw = name === "custom block" ? `Intro\n#+BEGIN_TIP\n${lines}\n#+END_TIP` : `Intro\n${lines}`;
      await p.show({ it: raw, last: "The last block" });
      const line = await p.at("it", "first"), target = await p.at("it", "second", 3), row = await p.box("it", ".block-content-wrapper"), a1 = { x: side === "right" ? 600 : row.left + 2, y: line.y };
      const { head } = await p.drag(a1), now = [await p.at("it", "first"), await p.at("it", "second", 3)], moved = [far(line, now[0]), far(target, now[1])];
      await p.move(target.x, target.y);
      const { text, painted } = await painting(p), { to, from } = await p.state();
      await p.up();
      const first = raw.indexOf("first"), stop = raw.indexOf("second") + 3, plain = letters(text.replace("(https://example.org)", ""));
      return { ok: moved.every(by => by <= 1) && from === head && to === stop && (side === "left" ? head <= first : head > first && head <= raw.indexOf("\n", first)) && (end === "formula" || letters(painted) === plain.replace(/^\d|\d(?=\D*$)/g, "")), seen: { moved, head, to, stop, text, painted } };
    })))),
  ...[["a list", "* "], ["a quote", "> "], ["a paragraph", ""]].flatMap(([name, lead]) => [["words", "**" + "some words here ".repeat(20).trim() + "**"], ["one long word", "**" + "abcdefghij".repeat(30) + "**"]].map(([what, long]) => fault(`a press right of a wrapped line, ${what} in ${name}`, async p => {
    const raw = `Intro\n${lead}first ${long}\n${lead}second`;
    await p.show({ it: raw, last: "The last block" });
    const rows = await p.eval(() => { const range = document.createRange(); range.selectNodeContents(document.querySelector('[data-block-id="it"] strong')); return [...range.getClientRects()].filter(box => box.width > 2).map(box => box.top + box.height / 2); });
    const wrong = [];
    for (const y of rows) {
      const line = await p.at("it", "first");
      await p.drag({ x: 755, y });
      const moved = far(line, await p.at("it", "first"));
      await p.up();
      if (moved > 1) wrong.push([Math.round(y), moved]);
      await p.eval(() => window.T.close());
      await sleep(40);
      await p.settled();
    }
    return { ok: rows.length > 1 && !wrong.length, seen: [rows, wrong] };
  }))),
  // A key while the button is down never takes markup nobody saw selected; it shows it, and the next one acts.
  ...[["Backspace", p => p.key("Backspace")], ["Delete", p => p.key("Delete")], ["a letter", p => p.type("x")], ...(engine === "chromium" ? [["cutting", p => p.key("Control+x")]] : [])].map(([name, how]) => fault(`${name} during a drag back into a link keeps the address`, async p => {
    const raw = "Some [labelled text](https://example.org/a) words after it";
    await p.show({ it: raw });
    await p.drag(await p.at("it", "words", 2), await p.at("it", "labelled", 3));
    const down = await p.state();
    await how(p);
    const { doc, text, shown } = await p.state();
    await p.up();
    const released = await p.state();
    await how(p);
    const after = await p.state();
    return { ok: doc === raw && text === down.text && shown.includes("example.org") && released.text === text && !after.doc.includes("example.org"), seen: [doc, text, shown, after.doc] };
  })),
  // Nothing is hidden in a block shown as source, nor in a reference drawn with its brackets: the first key acts.
  ...[["from the text into the code", "fenced", "Words", 2, "first", 2], ["from the code past its closing fence", "fenced", "first", 2, "below", 2], ["back into a link", "fenced", "after", 2, "label", 2],
    ["back into a reference with its brackets", "brackets", "words", 2, "Page", 2]].flatMap(([name, id, from, o1, to, o2]) =>
    [["Backspace", "", p => p.key("Backspace")], ["a letter", "x", p => p.type("x")]].map(([key, put, how]) => fault(`${key} during a drag ${name} acts at once where nothing is hidden`, async p => {
      const raws = { fenced: "Words above\n```js\nconst first = 1;\n```\nWords below [label](https://example.org/a) after", brackets: "See [[Some Page]] words after it" }, raw = raws[id];
      await p.show(raws);
      await p.open(id, 0);
      await p.drag(await p.at(id, from, o1), await p.at(id, to, o2));
      const { text } = await p.state();
      await how(p);
      const { doc } = await p.state();
      await p.up();
      const [a, b] = [raw.indexOf(from) + o1, raw.indexOf(to) + o2].sort((x, y) => x - y);
      return { ok: text === raw.slice(a, b) && doc === raw.slice(0, a) + put + raw.slice(b), seen: [text, doc] };
    }))),
  // A key that writes nothing does what it does without a drag.
  ...[["ArrowRight", at => at], ["F4", () => null]].map(([key, caret]) => fault(`${key} during a drag back into a link acts at once`, async p => {
    const raw = "Some [labelled text](https://example.org/a) words after it", end = raw.indexOf("words") + 2;
    await p.show({ it: raw });
    await p.eval(() => { window.keys = []; document.addEventListener("keydown", event => window.keys.push(event.key)); });
    await p.drag(await p.at("it", "words", 2), await p.at("it", "labelled", 3));
    const down = await p.state();
    await p.key(key);
    const now = await p.state(), reached = await p.eval(() => window.keys);
    await p.up();
    const { text, head } = await p.state();
    return { ok: !!down.text && reached.includes(key) && (caret(end) === null ? now.text === down.text && now.shown === down.shown : now.text === "" && text === "" && head === end), seen: [reached, now.text, text, head] };
  })),
  fault("a letter during a drag in plain text or over a whole link replaces what is selected", async p => {
    const seen = [];
    for (const [from, o1, to, o2] of [["words", 2, "after", 1], ["Some", 2, "words", 2]]) {
      await p.show({ it: "Some [labelled text](https://example.org/a) words after it" });
      await p.settled();
      await p.drag(await p.at("it", from, o1), await p.at("it", to, o2));
      await p.type("x");
      await p.up();
      seen.push((await p.state()).doc);
    }
    return { ok: seen[0] === "Some [labelled text](https://example.org/a) woxfter it" && seen[1] === "Soxrds after it", seen };
  }),
  ...(engine === "chromium" ? [fault("a word composed during a drag back into a link keeps the address", async p => {
    await p.show({ it: "Some [labelled text](https://example.org/a) words after it" });
    await p.drag(await p.at("it", "words", 2), await p.at("it", "labelled", 3));
    await p.raw.context().newCDPSession(p.raw).then(input => input.send("Input.dispatchKeyEvent", { type: "rawKeyDown", windowsVirtualKeyCode: 229, key: "Process" }));
    await compose(p);
    await sleep(60);
    const { doc } = await p.state();
    await p.up();
    return { ok: doc === "Some [lab\u4f60\u597delled text](https://example.org/a) words after it", seen: doc };
  })] : []),
  fault("a move over a list of 1,000 items takes less than 50 ms", async p => {
    await p.show({ many: Array.from({ length: 1000 }, (_, i) => `* item ${i} with **bold**`).join("\n") });
    const from = await p.at("many", "item 1 ", 1), to = await p.at("many", "item 20 ", 3);
    await p.drag(from);
    await p.eval(() => { window.spent = []; let at; window.addEventListener("mousemove", () => { at = performance.now(); }, true); window.addEventListener("mousemove", () => window.spent.push(performance.now() - at)); });
    for (let i = 1; i <= 12; i++) await p.move(to.x, from.y + (to.y - from.y) * i / 12);
    const spent = (await p.eval(() => window.spent)).sort((a, b) => a - b);
    await p.up();
    return { ok: spent.length > 6 && spent[spent.length >> 1] < 50, seen: spent.map(ms => Math.round(ms)) };
  }),
  fault("the middle button on a reference in the open block opens its page and pastes nothing", async p => {
    await p.open("page", 0);
    await p.eval(() => { window.presses = []; for (const type of ["mousedown", "auxclick"]) window.addEventListener(type, event => { if (event.button === 1) window.presses.push([type, event.defaultPrevented]); }); });
    await p.click(await p.at("page", "Some Page", 3), 1, "middle");
    await sleep(60);
    const seen = await p.eval(() => [window.presses, window.T.raw("page")]);
    return { ok: seen[0].length > 0 && seen[0].every(([, prevented]) => prevented) && seen[1] === top.page, seen };
  }),
];

export const groups = { drags: dragCases, presses: pressCases, painted: paintCases, same: sameCases, edges: edgeCases, faults: faultCases, places, windows };
