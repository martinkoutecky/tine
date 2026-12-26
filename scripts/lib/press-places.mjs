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
  ["inline_html", 'Some <span class="katex">words of the user</span> after\nlast', ["words:1", "Some ¦<span"], ["user:3", "</span>¦ after"], ["after:2", "af¦ter"]],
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
  ["macro", "Some {{share}} after\nlast", ["[.katex 0.2 0.2", "Some ¦{{"], ["[.katex 0.8 0.2", "}}¦ after"], ["[.katex 0.2 0.8", "Some ¦{{"], ["[.katex 0.8 0.8", "}}¦ after"], { macros: { share: "$\\frac{ab}{cd}$" } }],
  ["macro", "Some {{share}} after\nlast", ["part:1", "Some ¦{{"], ["[.katex 0.2 0.2", "}}¦ after"], ["[.katex 0.8 0.8", "}}¦ after"], { macros: { share: "a part of it $\\frac{ab}{cd}$" } }],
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

const [RLO, LRO, RLI, LRI, FSI, PDF, PDI] = ["\u202e", "\u202d", "\u2067", "\u2066", "\u2068", "\u202c", "\u2069"], persian = "\u06f1\u06f2\u06f3\u06f4\u06f5", nko = "\u07c1\u07c2\u07c3", adlam = "\u{1E951}\u{1E952}\u{1E953}";
/** Text of two directions: what stands before the first run and after the last says the block's. "L", "R": how a run is drawn, by the Unicode rules; "": not looked at. */
const inLtr = (...runs) => ["ltr", ["Latin ", "L"], ...runs, [" end", "L"]], inRtl = (...runs) => ["rtl", [`${he} `, "R"], ...runs, [` ${he3}`, "R"]];
const directions = {
  "Latin words and what is between them, right to left": inRtl(["abc d-e, f!g", "L"]), "Hebrew words and what is between them, left to right": inLtr([`${he} ${he2}, ${he3}-${he}!${he2}`, "R"]),
  "one Latin letter, right to left": inRtl(["a", "L"]), "one Hebrew letter, left to right": inLtr([he[0], "R"]), "one digit, right to left": inRtl(["5", "L"]), "digits, right to left": inRtl(["123", "L"]), "Persian digits, right to left": inRtl([persian, "L"]),
  "N'Ko digits, left to right": inLtr([nko, "R"]), "N'Ko digits, right to left": inRtl([nko, "R"]), "Adlam digits, left to right": inLtr([adlam, "R"]), "Adlam digits, right to left": inRtl([adlam, "R"]),
  "letters with marks, left to right": inLtr(["\u0645\u064e\u0631\u0652\u062d\u064e\u0628", "R"]), "letters with marks, right to left": inRtl(["e\u0301a\u0302", "L"]),
  ...Object.fromEntries([["left to right", inLtr], ["right to left", inRtl]].flatMap(([block, within]) => [["digits", "123"], ["Persian digits", persian], ["Latin letters", "abc"], ["Hebrew letters", he], ["one letter", "a"], ["one Hebrew letter", he[0]]].flatMap(([what, text]) => [
    [`${what} in a right-to-left override, ${block}`, within([RLO, ""], [text, "R"], [PDF, ""])], [`${what} in a left-to-right override, ${block}`, within([LRO, ""], [text, "L"], [PDF, ""])],
    ...[["a right-to-left", RLI], ["a left-to-right", LRI], ["a first-strong", FSI]].map(([name, mark]) => [`${what} in ${name} isolate, ${block}`, within([mark, ""], [text, /Hebrew/.test(what) ? "R" : "L"], [PDI, ""])]),
  ]))),
};
/** Each half of each character names the side of it that was pressed, and a caret for that place is drawn there; and with the
 *  mouse, a letter typed after a press on the first, a middle and the last character of a run goes there. */
const directionCases = [...Object.keys(directions).map(name => [name, false]), ...["Hebrew words and what is between them, left to right", "Persian digits in a right-to-left override, right to left", "Adlam digits, left to right", "letters with marks, left to right", "letters with marks, right to left"].map(name => [name, true])].map(([name, plain]) => ({ plain, name: `two directions, ${name}${plain ? ", without Intl.Segmenter" : ""}`, async test(p) {
  const [block, ...runs] = directions[name], split = runs.map(([text, way]) => [text, way, way ? [...new Intl.Segmenter().segment(text)].map(({ index, segment }) => ({ index, segment })) : []]);
  const raw = runs.map(([text]) => text).join(""), wrong = [];
  await p.show({ first: "The block above", it: raw, last: "The block below" });
  const { direction, places } = await p.eval(runs => {
    const { content, press, caret } = window.T.drawing("it"), walk = document.createTreeWalker(content, 4), range = document.createRange(), places = [];
    let node = walk.nextNode(), from = 0;
    while (node.length < 6) node = walk.nextNode();
    for (const [text, way, all] of runs) {
      for (const [nth, { index, segment }] of all.entries()) {
        const start = from + index, end = start + segment.length;
        range.setStart(node, start); range.setEnd(node, end);
        const box = [...range.getClientRects()].filter(box => box.width).at(-1), y = box.top + box.height / 2;
        for (const left of [true, false]) {
          const x = left ? box.left + box.width / 4 : box.right - box.width / 4, named = press({ clientX: x, clientY: y, target: document.elementFromPoint(x, y) });
          places.push({ x, y, segment, left, want: left === (way === "L") ? start : end, at: named?.at, off: named && Math.abs(caret(named).left - (left ? box.left : box.right)), mouse: [0, all.length >> 1, all.length - 1].includes(nth) });
        }
      }
      from += text.length;
    }
    return { direction: getComputedStyle(node.parentElement).direction, places };
  }, split);
  // Without it a mark is a character of its own: a place between the two is accepted, which the editor moves past the mark.
  const cut = ({ at, want, segment }) => plain && /\p{M}/u.test(segment) && Math.abs(at - want) <= segment.length;
  for (const place of places) { const { segment, left, want, at, off } = place; if (!cut(place) && (at !== want || off > 1.6)) wrong.push([segment, left ? "left" : "right", want, at, off]); }
  for (const { x, y, segment, left, want } of places.filter(({ mouse }, i) => mouse && i >= 2 && i < places.length - 2)) {
    await p.show({ first: "The block above", it: raw, last: "The block below" });
    await p.settled();
    await p.click({ x: /\s/.test(segment) ? x : left ? Math.ceil(x) : Math.floor(x), y }); // WebKit's boxes of two letters share a pixel
    await p.type("x");
    const { doc } = await p.state();
    if (doc !== `${raw.slice(0, want)}x${raw.slice(want)}` && !cut({ at: doc.indexOf("x"), want, segment })) wrong.push(["typed", segment, left ? "left" : "right", want, doc]);
  }
  return { ok: direction === block && places.length > 8 && !wrong.length, seen: [direction, wrong.length, ...wrong.slice(0, 4)] };
} }));

/** A press on a character at the end of a text asks the browser for boxes a few times, not once for each character: the most is a halving of the text. */
const askedCase = { name: "a press at the end of a long text asks the browser a few times only", async test(p) {
  const most = [];
  for (const times of [20, 640]) {
    await p.show({ it: `Latin ${he} ${he2} 12 words `.repeat(times).trim() });
    most.push(await p.eval(() => {
      const { content, press } = window.T.drawing("it"), walk = document.createTreeWalker(content, 4), range = document.createRange(), rects = Range.prototype.getClientRects, points = [];
      let node = walk.nextNode();
      while (node.length < 120) node = walk.nextNode();
      document.querySelector("main").scrollTop = 1e6;
      for (let i = node.length - 30; i < node.length; i++) { range.setStart(node, i); range.setEnd(node, i + 1); const box = [...range.getClientRects()].findLast(box => box.width); if (box) for (const x of [box.left + 0.5, box.right - 0.5]) points.push([x, box.top + box.height / 2]); }
      let asked = 0;
      Range.prototype.getClientRects = function () { asked++; return rects.call(this); };
      try { return Math.max(...points.map(([clientX, clientY]) => { asked = 0; press({ clientX, clientY, target: document.elementFromPoint(clientX, clientY) }); return asked; })); } finally { Range.prototype.getClientRects = rects; }
    }));
  }
  return { ok: most.every(asked => asked > 0 && asked <= 30), seen: most };
} };

/** What the view draws elsewhere or not at all above a formula does not move the formula from under the pointer. */
const heldFormulas = Object.entries({ "a property": "owner:: Ada", "two properties": "owner:: Ada\nstatus:: Open", "a hidden property": `id:: ${ref}`, "a blank line": "", "three blank lines": "\n\n" }).flatMap(([name, above]) => [["left", 0.2, "¦$a+b$"], ["right", 0.85, "$a+b$¦"]].map(([half, part, place]) => ({
  name: `the ${half} half of a formula below ${name} stays under the pointer`, async test(p) {
    const raw = `First line\n${above}\n$a+b$ and words`, top = async () => (await p.at("it", "words", 1)).top;
    await p.show({ first: "The block above", it: raw, last: "The block below" });
    await p.settled();
    const before = await top(), at = await pointOf(p, `[.katex ${part}`);
    await p.drag(at);
    await sleep(120);
    const moved = [await top() - before];
    await p.up();
    await sleep(120);
    moved.push(await top() - before);
    await p.type("x");
    const { doc } = await p.state();
    return { ok: moved.every(by => Math.abs(by) <= 1.6) && doc.endsWith(`${place.replace("¦", "x")} and words`), seen: [moved, doc] };
  } })));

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
  ...directionCases, askedCase, ...heldFormulas,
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
