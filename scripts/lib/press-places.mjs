// Which character a press names, for every construct a block can draw. A press is written as "word:2" (the third
// character of the drawn word), "<word" or ">word" (beside the line that draws it, left or right), "[selector 0.2" (a part of
// that element, from its left edge) or "[selector 0.9 0.8" (and from its top). A link follows its page, so no press on one is here;
// presses inside the drawn links of the open block are the "presses" group. What a press names is written as a piece of the source with ¦ at the caret, or as "end".
import { readFileSync } from "node:fs";
import { sleep } from "./press-browsers.mjs";
import { mouseTrip, roundTrip } from "./press-trips.mjs";

const he = "\u05e9\u05dc\u05d5\u05dd", he2 = "\u05e2\u05d5\u05dc\u05dd", he3 = "\u05d8\u05d5\u05d1";
const long = "Words that go on and on until the row is full and the rest of them has to continue on the next row, which is also quite long, and then on one more";
const ref = "68000000-0000-0000-0000-000000000000";
// constructs it covers, source, [press, what it names]..., { facets, format, macros }
const table = [
  ["paragraph plain", "The quick brown fox", ["quick:2", "qu¦ick"], ["<quick", "¦The"], [">quick", "end"]],
  ["break", "First line\nSecond line\nThird line", ["<First", "¦First"], [">First", "First line¦"], ["<Second", "¦Second"], ["Second:3", "Sec¦ond"], [">Second", "Second line¦"], ["<Third", "¦Third"], [">Third", "end"]],
  ["paragraph", "One\n\nThree", [">One", "One¦"], ["<Three", "¦Three"], ["[br:nth-of-type(2) 0", "One\n¦\n"]],
  ["paragraph", long, ["<Words", "¦Words"], ["full:1", "f¦ull"], ["wrapped", ""]],
  ["emphasis", "Some **bold** and *slanted* and ~~gone~~ and ==lit==\n**whole line**\nlast", ["bold:2", "bo¦ld"], ["slanted:1", "s¦lanted"], ["gone:2", "go¦ne"], ["lit:1", "l¦it"], [">bold", "==lit==¦"], ["<whole", "**¦whole"], [">whole", "line**¦"]],
  ["code", "Run `npm install` and afterwards\nit is `code`\nlast", ["npm:1", "`n¦pm"], [">code", "`code`¦"], ["afterwards:6", "afterw¦ards"]],
  ["verbatim", "Run =npm= then", ["npm:1", "=n¦pm"], [">then", "end"], { format: "org" }],
  ["link", "[labelled text](https://example.org/a) goes first\nsome [more text](https://example.org/b)\nlast", ["first:2", "fi¦rst"], [">more", "org/b)¦"], ["<some", "¦some"]],
  ["link", "See [[Some Page]] here", ["here:1", "h¦ere"], [">Some Page", "end"]],
  ["nested_link", "See [[Some [[inner]] Page]] here", ["here:1", "h¦ere"]],
  ["tag", "See #tagged here\n#first", ["here:1", "h¦ere"], [">tagged", "here¦"], [">first", "end"]],
  ["target", "a <<goal>> b\nlast", ["goal:0", "<<¦goal"], [">goal", "b¦\n"]],
  ["subscript superscript", "H~2~O and x^2^ end\nlast", ["end:1", "e¦nd"], [">end", "end¦\n"], ["<end", "¦H~"], { format: "org" }],
  ["latex", "Before $\\frac{a+b}{c+d}$ after\n$x+y+z$\nlast", ["[.katex 0.1", "Before ¦$"], ["[.katex 0.9", "}$¦ after"], ["after:2", "af¦ter"]],
  ["timestamp", "on <2026-12-24 Thu> it\nlast", ["it:1", "i¦t"], [">it", "it¦\n"], { format: "org" }],
  ["fnref", "Text[^1] more\nlast", ["[.footnote-ref 0.1", "Text¦[^1]"], ["[.footnote-ref 0.95", "[^1]¦ more"], ["more:1", "m¦ore"]],
  ["footnote_def", "[^1]: the note\nlast", ["note:2", "no¦te"], ["<note", "¦[^1]:"]],
  ["inline_html", "a <u>under</u> b\nlast", ["b:0", "¦b\n"], [">under", "b¦\n"]],
  ["email", "write <someone@example.org> now\nlast", ["now:1", "n¦ow"], [">now", "now¦"], ["write:2", "wr¦ite"]],
  ["entity", "a &amp; b &alpha; c\nlast", ["c:0", "¦c\n"], [">c", "c¦\n"]],
  ["hardbreak", "one  \ntwo  \nthree", ["<two", "¦two"], ["two:1", "t¦wo"], [">three", "end"]],
  ["heading", "## A heading of **several** words\nand a line", ["heading:2", "he¦ading"], ["<heading", "## ¦A"], [">heading", "words¦\n"], [">line", "end"], { facets: { heading_level: 2 } }],
  ["bullet", "TODO [#A] call the plumber\nabout it", ["call:1", "c¦all"], ["[.block-priority 0.1", "¦[#A]"], ["[.block-priority 0.9", "[#A]¦ call"], [">call", "plumber¦\n"], { facets: { marker: "TODO", priority: "A" } }],
  ["paragraph", "Pay the bill\nSCHEDULED: <2026-12-24 Thu>", ["bill:1", "b¦ill"], ["[.date-chip 1.05", "end"], { facets: { scheduled: "2026-12-24" } }],
  ["list", "intro\n* first item\n* second **one**\n* third item", ["first:2", "fi¦rst"], ["<first", "* ¦first"], [">first", "first item¦"], ["<second", "* ¦second"], [">second", "**one**¦"], [">third", "end"]],
  ["list", "intro\n* [ ] first\n* [x] second", ["<second", "¦* [x]"], ["second:1", "s¦econd"], [">first", "first¦\n"]],
  ["list", "intro\n1. first item\n2. second item\nafter", ["<second", "2. ¦second"], [">second", "second item¦"]],
  ["quote", "> first line\n> second line\n> third line", ["second:2", "se¦cond"], ["<second", "> ¦second"], [">first", "first line¦"], [">second", "second line¦"], [">third", "end"]],
  ["quote", "> [!NOTE] The title\n> the body", ["body:1", "b¦ody"], [">title", "The title¦"], [">body", "end"]],
  ["custom", "#+BEGIN_TIP\nfirst line\nsecond line\n#+END_TIP", ["first:1", "f¦irst"], [">first", "first line¦"], ["second:2", "se¦cond"], [">second", "end"]],
  ["table", "| aa | bb |\n|---|---|\n| cc | dd **x** |\n| ee | ff |", ["cc:1", "c¦c"], ["dd:0", "¦dd"], ["ff:1", "f¦f"], ["[tbody tr:first-child td:first-child 0.95", "cc¦ |"], ["[tbody tr:first-child td:last-child 0.02", "| ¦dd"]],
  ["hr", "above\n\n---\n\nbelow", ["[hr 0.1", "¦---"], ["[hr 0.9", "---¦"], [">above", "above¦"], ["below:2", "be¦low"]],
  ["src", "```js\nconst first = 1;\nconst second = 2;\nconst third = 3;\n```", ["first:2", "fi¦rst"], [">first", "= 1;¦"], ["<second", "\n¦const second"], [">second", "= 2;¦"], ["third:1", "t¦hird"], [">third", "= 3;¦"], ["[pre.code-block > code 0.9 0.98", "= 3;¦"], ["[pre.code-block 0.9 0.995", "= 3;¦"]],
  ["src", "Words above\n```js\nconst first = 1;\n```\nbetween\n```js\nconst second = 2;\n```", ["second:2", "se¦cond"], [">first", "= 1;¦"], [">second", "= 2;¦"], ["[pre.code-block ~ pre.code-block > code 0.95", "= 2;¦"]],
  ["src", "before\n```calc\na = 1\nb = a * 2\n```", ["before:2", "be¦fore"], [">before", "before¦"], ["b = a:4", "b = ¦a"], ["<a = 1", "¦a = 1"], ["[.calc-out 0.9", "a = 1¦"], ["[.calc-block > :last-child 0.4", "a * 2¦"]],
  ["example", "#+BEGIN_EXAMPLE\none two\nthree\n#+END_EXAMPLE", ["two:1", "t¦wo"], [">two", "two¦\n"], ["<three", "\n¦three"], [">three", "three¦"], { format: "org" }],
  ["displayed_math", "Text before\n$$\na+b+c+d+e+f\n$$\ntext after", ["[.katex-html 0.1", "¦$$\na"], ["[.katex-html 0.48", "¦$$\na"], ["[.katex-html 0.52", "f\n$$¦"], ["[.katex-html 0.9", "f\n$$¦"], [">before", "before¦"], ["after:2", "af¦ter"]],
  ["latex_env", "\\begin{equation}\na+b+c\n\\end{equation}", ["[.katex-html 0.4", "¦\\begin"], ["[.katex-html 0.6", "end"]],
  ["raw_html", "<div>Raw markup drawn here</div>", ["markup:0", "¦<div>"], ["here:2", "end"]],
  ["hiccup", "[:div [:b \"hey\"] \"more of it\"]", ["hey:0", "¦[:div"], [">more", "end"]],
  ["export comment comment_block directive drawer", "Seen\n:LOGBOOK:\nCLOCK: [2026-10-21 Wed 08:54:45]\n:END:", ["Seen:2", "Se¦en"], [">Seen", "end"]],
  ["properties", "Title long enough to press\nowner:: Ada Lovelace\nstatus:: Open now", ["Title:2", "Ti¦tle"], [">Title", "press¦"], ["Ada:0", "owner:: ¦Ada"], ["Lovelace:6", "Lovelace¦\n"], [">Lovelace", "Lovelace¦\n"], ["Open:0", "status:: ¦Open"], [">Open", "end"]],
  ["macro", "Some **bold** {{unknownmacro a, b}} after\nlast", ["unknownmacro:1", "¦{{unk"], ["after:2", "af¦ter"]],
  ["macro", "Some **bold** {{grow a}} after\nlast", ["grown:1", "¦{{grow"], ["phrase:5", "a}}¦ after"], ["after:2", "af¦ter"], ["bold:2", "bo¦ld"], { macros: { grow: "a long grown inline phrase" } }],
  ["macro", "Text before\n{{query (page-property nothing-has-this)}}\ntext after", ["before:2", "be¦fore"], ["after:2", "af¦ter"], ["[.query-block 0.02 0.9", "end"]],
  ["macro", "{{query (page-property nothing-has-this)}}", ["[.query-block 0.02 0.9", "end"]],
  // Right to left: the line begins at its right edge.
  ["paragraph", `${he} ${he2} ${he3}\n${he2} ${he3}\n${he3} **${he}**`, [`>${he2} ${he3}`, `¦${he} ${he2}`], [`<${he2} ${he3}`, `${he} ${he2} ${he3}¦`], [`${he2} ${he3}:2`, `${he} ${he2.slice(0, 2)}¦`], [`<${he}`, `${he3}¦\n`]],
  ["list", `${he}\n* ${he2} ${he3}\n* ${he3} ${he}`, [`>${he2}`, `* ¦${he2}`], [`<${he2}`, `${he2} ${he3}¦`], [`<${he3} ${he}`, "end"]],
  ["paragraph", `Latin ${he}\n${he2} latin`, ["<Latin", "¦Latin"], [">Latin", `Latin ${he}¦`]],
];
// What the round trip adds: the same constructs one inside another, empty cells, marks the view draws otherwise, and what scrolls sideways.
const more = [
  ["quote", "> one **two** three\n> four `five`\n\nafter"], ["list", "intro\n* one **two**\n* [three](https://example.org) four\n  * nested `five`\nafter"], ["quote", `> ${he} **${he2}**\n> ${he3} ${he}`],
  ["table", `| ${he} | ${he2} |\n|---|---|\n| ${he3} | ${he} ${he2} |\n| aa | **bb** |`], ["table", "| aa | `bb` |\n|---|---|\n| **cc** | [dd](https://example.org) |\n| *ee* | `ff` |\nafter it"], ["table in a quote", "> | aa | bb |\n> |---|---|\n> | cc | dd |\n> | ee | ff |"],
  ["src", "See `const a` and [[Page]] #tag\n```js\nlet a = 1;\n\tlet b;\n```\nend"], ["glyph", "* from a -> b -- and => c ... d\n* it\\*s **x -> y**"], ["emoji", "* party \u{1F389} time \u{1F600}\n* end"], ["quote", "> [!TIP]\n> the body **here**"],
  ["custom", "#+BEGIN_NOTE\nfirst **line**\n#+END_NOTE\nafter it"], ["quote", "> " + long], ["list", `* ${long}\n* [ ] ${long}`], ["table", `| aa | bb |\n|---|---|\n| ${long} | short |\n| ee | ff |`], ["properties", "owner:: Ada Lovelace\nstatus:: Open now"],
  ["hiccup", "[:p \"one\"]"], ["directive", "Seen #+x: y"], ["heading", "### TODO [#A] a **heading** here\nand more", { facets: { heading_level: 3, marker: "TODO", priority: "A" } }], ["paragraph", "Due **soon**\nDEADLINE: <2026-12-24 Thu>\nand more", { facets: { deadline: "2026-12-24" } }],
];
const wide = [["src", "Words\n```js\nconst first = 'a line of code that is much longer than the card it is drawn in, so that the card scrolls sideways to its end';\nshort();\n```", {}],
  ["src", "```js\nconst first = 'a line of code that is much longer than the card it is drawn in, so that the card scrolls sideways to its end';\nshort();\n```", {}],
  ["table", `| ${Array.from({ length: 14 }, (_, i) => `column${i}`).join(" | ")} |\n|${"---|".repeat(14)}\n| ${Array.from({ length: 14 }, (_, i) => `entry${i} **b${i}**`).join(" | ")} |`, {}]];
const named = ([covers, raw], kind) => `${kind}, ${covers}: ${raw.slice(0, 28).replaceAll("\n", " / ")}`;
const shown = async (p, [, raw, ...rest], extra = {}) => {
  const options = Array.isArray(rest.at(-1)) ? {} : rest.at(-1) ?? {};
  if (options.macros) await p.eval(macros => window.T.macros(macros), options.macros);
  await p.show({ first: "The block above", it: raw, last: "The block below" }, { facets: facetsOf(options), format: options.format, ...extra });
  return options.format ?? "md";
};
export const trips = ({ painting }) => [
  ...[...table, ...more].map(row => ({ name: named(row, "round trip"), async test(p) { const { tried, wrong } = await roundTrip(p, "it", await shown(p, row)); return { ok: tried > 0 && !Object.keys(wrong).length, seen: { tried, ...wrong } }; } })),
  ...wide.flatMap(row => [0, 0.4, 1].map(across => ({ name: `${named(row, "round trip")}, scrolled ${across}`, async test(p) { const { tried, wrong } = await roundTrip(p, "it", await shown(p, row), across); return { ok: tried > 20 && !Object.keys(wrong).length, seen: { tried, ...wrong } }; } }))),
  // The editor draws a date at the end of its own line, the finished block after the last one.
  ...[...table, ...more].filter(([, raw]) => !/DEADLINE.*\n/.test(raw)).map(row => ({ name: named(row, "mouse"), async test(p) { return mouseTrip(p, "it", await shown(p, row), painting); } })),
];
const facetsOf = options => ({ it: options.facets ?? {} });

/** The drawn lines of the first text of block `it`: the first and last visible character of each. */
const linesOf = p => p.eval(() => {
  const node = document.createTreeWalker(document.querySelector('[data-block-id="it"] .block-content'), 4).nextNode(), range = document.createRange(), rows = [];
  for (let i = 0; i < node.length; i++) {
    range.setStart(node, i); range.setEnd(node, i + 1);
    const box = range.getClientRects()[0];
    if (!box?.width || node.data[i] === " ") continue;
    const y = box.top + box.height / 2;
    if (rows.at(-1)?.y === y) rows.at(-1).end = i + 1; else rows.push({ start: i, end: i + 1, y });
  }
  return rows;
});

async function pointOf(p, press, id = "it", rowOf = ".block-content-wrapper") {
  const row = await p.box(id, rowOf);
  if (press[0] === "[") {
    const [, selector, x, y = 0.5] = /^\[(.*?)((?: [\d.]+){1,2})$/.exec(press).flatMap((part, i) => i === 2 ? part.trim().split(" ").map(Number) : [part]), box = await p.box(id, selector);
    return box && { x: box.left + (box.right - box.left) * x, y: box.top + (box.bottom - box.top) * y };
  }
  if (press[0] === "<" || press[0] === ">") { const at = await p.at(id, press.slice(1)); return at && { x: press[0] === "<" ? row.left + 1 : row.right - 2, y: at.y }; }
  const [, word, off] = /^(.*):(\d+)$/.exec(press);
  return p.at(id, word, Number(off));
}

/** The caret as an offset in the source: an editor that hides the fences counts from the first line it shows. */
async function caretIn(p, raw) {
  await sleep(30);
  const { from, to, doc } = await p.state();
  if (doc === undefined || from !== to) return null;
  return from === doc.length && raw.startsWith(doc) ? raw.length : from + Math.max(0, raw.indexOf(doc)); // the end of what it shows
}
const wanted = (raw, named) => { if (named === "end") return raw.length; const at = raw.indexOf(named.replace("¦", "")); if (at < 0) throw new Error(`not in the source: ${named}`); return at + named.indexOf("¦"); };
const marked = (raw, at) => typeof at === "number" ? `${raw.slice(Math.max(0, at - 12), at)}¦${raw.slice(at, at + 12)}` : at;

const pressAll = async (p, raw, presses, press) => {
  const wrong = [];
  for (const [how, named] of presses) {
    await p.eval(() => window.T.close());
    await sleep(20);
    await p.settled();
    const lines = how === "wrapped" ? await linesOf(p) : null, row = lines && await p.box("it", ".block-content-wrapper");
    const points = lines ? lines.flatMap(({ start, end, y }, i) => [[{ x: row.left + 1, y }, start], [{ x: row.right - 2, y }, i === lines.length - 1 ? raw.length : end]]) : [[await pointOf(p, how), wanted(raw, named)]];
    for (const [point, offset] of points) {
      if (!point) { wrong.push([how, "not drawn"]); continue; }
      const seen = await press(point);
      if (seen !== offset) wrong.push([how, marked(raw, seen), marked(raw, offset)]);
      if (lines) { await p.eval(() => window.T.close()); await p.settled(); }
    }
  }
  return { ok: !wrong.length, seen: wrong };
};

/** Every kind of construct in the parser's contract; a new one must get a row here. */
const kinds = [...readFileSync(new URL("../../src/text/ast.ts", import.meta.url), "utf8").matchAll(/^  k(?:ind)?: "(\w+)";/gm)].map(([, kind]) => kind);

export const places = () => [
  { name: "every construct has a row", async test() { const missing = kinds.filter(kind => !table.some(([covers]) => covers.split(" ").includes(kind))); return { ok: kinds.length > 30 && !missing.length, seen: missing }; } },
  ...[true, false].flatMap(engine => table.map(([covers, raw, ...rest]) => {
    const options = Array.isArray(rest.at(-1)) ? {} : rest.at(-1), presses = rest.filter(Array.isArray);
    return { name: `${engine ? "new" : "old"} editor, ${covers}: ${raw.slice(0, 30)}`, async test(p) {
      if (options.macros) await p.eval(macros => window.T.macros(macros), options.macros);
      await p.show({ first: "The block above", it: raw, last: "The block below" }, { facets: facetsOf(options), format: options.format, engine });
      return pressAll(p, raw, presses, async at => { await p.click(at); return caretIn(p, raw); });
    } };
  })),
  { name: "a reference's copy names the same characters as its block", async test(p) {
    const raw = "## Some **bold** words\nowner:: Ada";
    await p.show({ it: raw, last: "The block below" }, { facets: { it: { heading_level: 2 } } });
    const wrong = [];
    for (const [how, named] of [["bold:2", "bo¦ld"], [">words", "words¦"], ["<Some", "## ¦Some"], [">Ada", "end"]]) {
      await p.eval(() => { window.T.close(); window.T.copy(["it"]); });
      await sleep(40); await p.settled();
      const row = await p.eval(() => { const box = document.querySelector(".ref-block .block-content-wrapper").getBoundingClientRect(); return { left: box.left, right: box.right }; });
      const at = await p.at("it", how.replace(/^[<>]/, "").split(":")[0], Number(how.split(":")[1] ?? 0)); // the copy stands first
      await p.click({ x: how[0] === "<" ? row.left + 1 : how[0] === ">" ? row.right - 2 : at.x, y: at.y });
      const seen = await caretIn(p, raw);
      if (seen !== wanted(raw, named)) wrong.push([how, marked(raw, seen)]);
    }
    return { ok: !wrong.length, seen: wrong };
  } },
];
