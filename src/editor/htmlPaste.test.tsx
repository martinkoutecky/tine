import { describe, expect, it } from "vitest";
import { HTML_PASTE_LIMITS, htmlAsMarkdown } from "./htmlPaste";
import { type OutlineNode, parseBody, pastedPlainBlocks } from "../text";
import type { Block, Inline, ListItem } from "../text/ast";

/** The blocks an HTML paste makes; text that goes in at the caret is one block here. */
const structuredHtmlOutline = (html: string, plain: string, format: "md" | "org" = "md") => {
  const pasted = htmlAsMarkdown(html, plain, format);
  return pasted && (pastedPlainBlocks(pasted.markdown, "md") ?? [{ raw: pasted.markdown, children: [] }]);
};

describe("structuredHtmlOutline", () => {
  it.each(["md", "org"] as const)("keeps the reporter's copied link in %s", (format) => {
    expect(structuredHtmlOutline(
      '<html><head></head><body><a href="https://example.com/page">Example page</a></body></html>',
      "Example page", format,
    )).toEqual([{ raw: format === "org" ? "[[https://example.com/page][Example page]]" : "[Example page](https://example.com/page)", children: [] }]);
  });

  it.each(["md", "org"] as const)("uses %s links inside paragraphs and ignores HTML titles like OG", (format) => {
    expect(structuredHtmlOutline('<p>See <a href="https://example.com" title="Title">site</a></p>', "See site", format))
      .toEqual([{ raw: format === "org" ? "See [[https://example.com][site]]" : "See [site](https://example.com)", children: [] }]);
    expect(structuredHtmlOutline('<a href="https://example.com">https://example.com</a>', "https://example.com", format))
      .toEqual([{ raw: format === "org" ? "[[https://example.com][https://example.com]]" : "[https://example.com](https://example.com)", children: [] }]);
  });

  it.each([
    ["strong", "md", "**word**"], ["em", "md", "_word_"], ["code", "md", "`word`"],
    ["strong", "org", "*word*"], ["em", "org", "/word/"], ["code", "org", "~word~"],
    ["b", "org", "*word*"], ["i", "org", "/word/"],
    ["del", "org", "+word+"], ["s", "org", "+word+"], ["strike", "org", "+word+"],
  ] as const)("preserves inline %s in %s", (tag, format, expected) => {
    expect(structuredHtmlOutline(`<${tag}>word</${tag}>`, "word", format))
      .toEqual([{ raw: expected, children: [] }]);
  });

  it.each(["javascript:steal()", "vbscript:steal()", "data:text/html,bad"])("declines an unsafe lone href %s", (href) => {
    expect(structuredHtmlOutline(`<a href="${href}">word</a>`, "word")).toBeNull();
  });

  it("preserves explicit nested lists", () => {
    expect(structuredHtmlOutline(
      "<ul><li>Parent<ul><li>Child <strong>bold</strong></li></ul></li><li>Sibling</li></ul>",
      "Parent\nChild bold\nSibling",
    )).toEqual([
      { raw: "Parent", children: [{ raw: "Child **bold**", children: [] }] },
      { raw: "Sibling", children: [] },
    ]);
  });

  it("keeps literal square brackets instead of backslash-escaping them (GH: Martin)", () => {
    // Multi-block matches outlineToHtml's own output for a multi-line block copy,
    // so the single-node plain-text bypass does not apply and the outline is asserted.
    expect(structuredHtmlOutline(
      "<ul><li>see [ref] here</li><li>and [two]</li></ul>",
      "see [ref] here\nand [two]",
    )).toEqual([
      { raw: "see [ref] here", children: [] },
      { raw: "and [two]", children: [] },
    ]);
  });

  it("keeps headings, quotes, links, emphasis, and fenced code", () => {
    const outline = structuredHtmlOutline([
      "<h2>Heading</h2>",
      "<p>A <a href='https://example.com/x'>link</a> and <em>note</em>.</p>",
      "<blockquote><p>Quoted</p></blockquote>",
      "<pre><code>const x = 1;</code></pre>",
    ].join(""), "Heading\nA link and note.\nQuoted\nconst x = 1;");
    expect(outline?.map((node) => node.raw)).toEqual([
      "## Heading\n\nA [link](https://example.com/x) and _note_.\n\n> Quoted\n\n```\nconst x = 1;\n```",
    ]);
  });

  it("converts a rendered table to one GFM table block", () => {
    const outline = structuredHtmlOutline(
      "<table><thead><tr><th>Name</th><th>Value</th></tr></thead><tbody><tr><td>Alpha</td><td>1</td></tr></tbody></table>",
      "Name Value\nAlpha 1",
    );
    expect(outline).toHaveLength(1);
    expect(outline![0].raw).toContain("| Name | Value |");
    expect(outline![0].raw).toContain("| Alpha | 1 |");
  });

  it("writes a table of one long row and many short ones in the size of its text", () => {
    const html = `<table><tr>${"<td>x</td>".repeat(3000)}</tr>${"<tr><td>x</td></tr>".repeat(3000)}</table>`;
    expect(htmlAsMarkdown(html, "x")!.markdown.length).toBeLessThan(html.length);
  });

  it("sanitizes active content and unsafe attributes before conversion", () => {
    const outline = structuredHtmlOutline(
      "<p onclick='steal()' style='color:red'>Safe <a href='javascript:steal()'>link</a><script>bad()</script></p>",
      "Safe link",
    );
    const raw = outline?.map((node) => node.raw).join("\n") ?? "";
    expect(raw).not.toMatch(/steal|script|style|onclick|javascript/i);
  });

  it("keeps surrounding text while converting safe images and declining unsafe encoded data URLs", () => {
    const outline = structuredHtmlOutline(
      [
        "<p>Before ",
        "<img src='https://example.com/cat.png' alt='Cat'>",
        " middle ",
        "<img src='data:image/svg+xml,%3Csvg%3E%3C/svg%3E' alt='Unsafe'>",
        " after.</p>",
      ].join(""),
      "Before Cat middle Unsafe after.",
    );
    const raw = outline?.map((node) => node.raw).join("\n") ?? "";
    expect(raw).toContain("Before");
    expect(raw).toContain("![Cat](https://example.com/cat.png)");
    expect(raw).toContain("middle");
    expect(raw).toContain("after.");
    expect(raw).not.toMatch(/data:image|Unsafe/);
  });

  it.each([
    ["md", "![Diagram](https://example.com/diagram.png)"],
    ["org", "[[https://example.com/diagram.png][Diagram]]"],
  ] as const)("converts an image-only %s payload with format-aware syntax", (format, expected) => {
    expect(structuredHtmlOutline(
      "<img src='https://example.com/diagram.png' alt='Diagram'>",
      "Diagram",
      format,
    )).toEqual([{ raw: expected, children: [] }]);
  });

  it("falls back for non-semantic, malformed, deep, and oversized payloads", () => {
    expect(structuredHtmlOutline("<span>plain</span>", "plain")).toBeNull();
    expect(structuredHtmlOutline("<p>plain</p>", "plain")).toBeNull();
    expect(structuredHtmlOutline("plain", "plain")).toBeNull();
    expect(() => structuredHtmlOutline("<ul><li>broken", "broken")).not.toThrow();
    const deep = "<div>".repeat(HTML_PASTE_LIMITS.depth + 2) + "x" + "</div>".repeat(HTML_PASTE_LIMITS.depth + 2);
    expect(structuredHtmlOutline(deep, "x")).toBeNull();
    const tooManyNodes = `<p>${"<span>x</span>".repeat(HTML_PASTE_LIMITS.nodes + 1)}</p>`;
    expect(structuredHtmlOutline(tooManyNodes, "x")).toBeNull();
    const oversized = `<p>${"x".repeat(HTML_PASTE_LIMITS.inputBytes + 1)}</p>`;
    expect(structuredHtmlOutline(oversized, "x")).toBeNull();
  });
});

it("HTML paste keeps blank code lines", () => {
  expect(structuredHtmlOutline("<pre><code>a\n\n\nb</code></pre>", "a\n\n\nb")).toEqual([{ raw: "```\na\n\n\nb\n```", children: [] }]);
  const code = "  a  \n\n\n\tb | c ";
  expect(structuredHtmlOutline(`<br><p>x<br></p><pre><code>${code}</code></pre>`, "")).toEqual([
    { raw: "x", children: [] }, { raw: `\`\`\`\n${code}\n\`\`\``, children: [] }]);
});

// What Tine reads from the Markdown says what the HTML says. The HTML side is worked out here from the DOM.
const BLOCK = "p,div,h2,ul,ol,li,pre,blockquote,table";
/** Text as compared: a space for any whitespace between words. Left out are marks, and backslashes, which the parser
 * drops before some letters; the file's own are counted in `compare`. */
const tidy = (text: string) => text.replace(/##? |[*_~!`\\]/g, "").replace(/\s+/g, " ").trim();

function htmlSays(root: Node) {
  const addresses: string[] = [];
  const text = (node: Node): string => {
    if (node.nodeType === 3) return node.textContent!;
    const element = node as Element, address = element.getAttribute?.(element.nodeName === "IMG" ? "src" : "href");
    if (element.nodeName === "BR") return " ";
    if (element.nodeName === "IMG") { addresses.push(address!); return element.getAttribute("alt")!; }
    const items = element.closest?.("blockquote,td,th") && element.nodeName === "OL";
    const inside = [...node.childNodes].map((child, i) => items ? ` ${i + 1}. ${text(child)}` : text(child)).join("");
    if (address) addresses.push(address);
    return element.matches?.(BLOCK) ? ` ${inside} ` : inside;
  };
  return { text: tidy(text(root)), addresses };
}

function tineSays(parts: readonly (Block | Inline)[]) {
  const addresses: string[] = [];
  const read = (part: Block | Inline): string => {
    if ("k" in part) switch (part.k) {
      case "break": case "hardbreak": return " ";
      case "code": return part.text;
      case "entity": return part.unicode;
      case "link": {
        let label = part.label!.map(read).join("");
        if (/!\[|\[\[/.test(label)) { // the parser leaves an image in a label to the renderer
          const image = tineSays(parseBody(label, label.includes("![") ? "md" : "org"));
          label = image.text;
          addresses.push(...image.addresses);
        }
        addresses.push(/https:\/\/[^\s)\]]+(?=\)$|\]\[|\]\]$)/.exec(part.full)![0]);
        return label;
      }
      default: return "text" in part ? part.text as string : "children" in part ? part.children.map(read).join("") : "";
    }
    const item = (one: ListItem): string => ` ${one.number === undefined ? "" : `${one.number}. `}${one.content.map(read).join("")} ${one.items.map(item).join("")}`;
    if (part.kind === "list") return part.items.map(item).join("");
    return ` ${"code" in part ? part.code : "inline" in part ? (part.inline as Inline[]).map(read).join("")
      : "children" in part ? (part.children as Block[]).map(read).join("") : ""} `;
  };
  return { text: tidy(parts.map(read).join("")), addresses };
}

/** A table's HTML with a space for a line end that shows as one. */
function shownTable(table: Element) {
  const copy = table.cloneNode(true) as Element, texts = document.createTreeWalker(copy, NodeFilter.SHOW_TEXT);
  while (texts.nextNode()) if (!texts.currentNode.parentElement!.closest("pre")) texts.currentNode.textContent = texts.currentNode.textContent!.replace(/\n/g, " ");
  return copy.outerHTML;
}
const kinds = { table: 0, raw_html: 0 };

/** Either the same cells in the same columns with the same text, or the same table as HTML in one line. */
function compareTable(table: HTMLTableElement, block: Block, raws: string[]) {
  if (block.kind === "raw_html") {
    expect(block.text).not.toContain("\n");
    expect(shownTable(new DOMParser().parseFromString(block.text, "text/html").querySelector("table")!)).toBe(shownTable(table));
  } else if (block.kind === "table") {
    expect(table.querySelector('[colspan]:not([colspan="1"]), [rowspan]:not([rowspan="1"])')).toBeNull();
    const width = Math.max(...[...table.rows].map(row => row.cells.length)), blank = { text: "", addresses: [] };
    const full = <T,>(row: T[]) => [...row, ...Array(width - row.length).fill(blank)];
    // The parser reads the rule under a table's only row as a row.
    const rows = table.rows.length > 1 ? block.rows : block.rows.filter(row => !row.every(cell => tineSays(cell).text === "---"));
    expect([block.header!, ...rows].map(row => full(row.map(cell => tineSays(cell))))).toEqual([...table.rows].map(row => full([...row.cells].map(htmlSays))));
    const texts = document.createTreeWalker(table, NodeFilter.SHOW_TEXT);
    while (texts.nextNode()) if (texts.currentNode.parentElement!.closest("pre")) expect(raws.join("\n")).toContain(texts.currentNode.textContent!.trim());
  } else throw new Error(`a table is read as ${block.kind}`);
  kinds[block.kind] += 1;
}

function compare(html: string, format: "md" | "org") {
  const { body } = new DOMParser().parseFromString(html, "text/html");
  const { markdown } = htmlAsMarkdown(html, "", format)!;
  const flat = (blocks: readonly OutlineNode[]): string[] => blocks.flatMap(block => [block.raw, ...flat(block.children)]);
  const raws = flat(pastedPlainBlocks(markdown, "md") ?? [{ raw: markdown, children: [] }]);
  const parsed = raws.flatMap(raw => parseBody(raw, format));

  const isTable = (block: Block) => block.kind === "table" || block.kind === "raw_html";
  const tables = [...body.querySelectorAll("table")].filter(table => !table.parentElement!.closest("table")), read = parsed.filter(isTable);
  expect(read.length, "tables").toBe(tables.length);
  tables.forEach((table, i) => compareTable(table, read[i], raws));

  const slashes = (text: string) => text.split("\\").length;
  expect(slashes(markdown)).toBe(slashes(body.textContent! + [...body.querySelectorAll("img")].map(image => image.alt).join("")));

  // The rest of the page, without its tables.
  for (const table of tables) table.remove();
  let rest = markdown;
  for (const pre of body.querySelectorAll("pre")) if (!pre.querySelector("img,div,p")) {
    for (const br of pre.querySelectorAll("br")) br.replaceWith("\n");
    const code = pre.textContent!.replace(/\n$/, "");
    expect([markdown, ...raws].some(text => text.includes(`\`\`\`\n${code}\n`)), `the lines of ${JSON.stringify(code)}`).toBe(true);
    for (const depth of ["", "  ", "    ", "      "]) rest = rest.replace(code.replace(/\n/g, `\n${depth}`), "code");
  }
  expect(rest).not.toMatch(/\n[ >]*\n[ >]*\n/);
  expect(tineSays(parsed.filter(block => !isTable(block)))).toEqual(htmlSays(body));

  // A paragraph or list item is in one block; two breaks part a paragraph unless a list or heading holds the text together.
  const words = (text: string) => [...text.matchAll(/w\d+/g)].map(String);
  const blockOf = (word: string) => raws.findIndex(raw => words(raw).includes(word));
  const opening = [...body.querySelectorAll("li")].filter(item => !item.closest("blockquote"));
  const openers = opening.length > 0 || body.querySelector("h2") !== null;
  const items = opening.map(item => {
    const own = item.cloneNode(true) as Element;
    own.querySelectorAll("ul,ol").forEach(list => list.remove());
    return words(own.textContent!);
  });
  for (const br of body.querySelectorAll("code br")) br.replaceWith(" ");
  const paragraphs = [...body.querySelectorAll("p")].flatMap(p => openers ? [words(p.textContent!)]
    : p.innerHTML.split(/(?:<br>\s*(?:<\/?\w+>\s*)*){2,}/).map(part => words(part.replace(/<[^>]*>/g, " "))));
  for (const own of [...items, ...paragraphs]) expect(new Set(own.map(blockOf)).size).toBeLessThanOrEqual(1);
  const homes = items.filter(own => own.length).map(own => blockOf(own[0]));
  expect(new Set(homes).size).toBe(homes.length);
}

function randomHtml(seed: number, format: "md" | "org"): string {
  const random = () => { seed = (seed * 1664525 + 1013904223) >>> 0; return seed / 2 ** 32; };
  const one = <T,>(...choices: T[]) => choices[Math.floor(random() * choices.length)];
  const some = (most: number, make: () => string, join = "") => Array.from({ length: 1 + Math.floor(random() * most) }, make).join(join);
  let count = 0;
  const word = () => `w${++count}`;
  /** `plain`: for a cell of a plain table, without what cannot stand in one line between pipes. */
  const text = (plain: boolean) => some(3, () => one(word, word, () => `${word()}\\${word()}`, () => `${word()}  ${word()}`,
    () => `${word()}\u0001${word()}`, () => plain ? word() : `${word()}|${word()}`)(), " ");
  const address = (plain: boolean) => `https://e.x/${word()}${plain ? "" : one("", "", "|b")}`;
  const image = (plain: boolean) => `<img src="${address(plain)}" alt="${text(plain)}">`;
  const code = (plain: boolean) => some(3, () => one(word(), `${word()}  ${word()}`, plain ? word() : one("<br>", "<br><br>", `${word()}|${word()}`))) + word();
  const inline = (plain: boolean, depth = 0): string => some(4, () => one(
    () => text(plain), () => text(plain), () => " ", () => plain ? " " : one("<br>", "<br><br>", "<br> <br>\n<br>"), () => image(plain),
    () => depth && format === "org" ? word() : ` <code>${code(plain)}</code> `, // in Org the parser reads no code in bold
    () => depth > 1 ? word() : ` <b>${word()}${inline(plain, depth + 1)}</b> `,
    () => depth > 0 ? word() : `<a href="${address(plain)}">${one(() => text(plain), () => image(plain), () => plain ? word() : `${word()}<br>`, () => `<b>${text(plain)}</b>`)()}</a>`,
  )());
  const pre = () => {
    const more = () => some(4, () => one(word(), `  ${word()}`, `<span>\n\n\n</span>`, "\n", "\n\n\n", "<br>", `<span>${word()}\n</span>`, `\u0001\t${word()}`));
    return one(() => `<pre><code>${word()}${more()}</code></pre>`, () => `<pre>${word()}${more()}${word()}</pre>`, () => `<pre><code>${word()}</code>\n<code>${word()}</code></pre>`,
      () => `<pre>${some(3, () => `<div>${word()} ${word()}</div>`)}</pre>`, () => `<pre><code>${some(3, () => `<div>${word()}</div>`)}</code></pre>`,
      () => `<pre>${image(true)} <code>${word()}</code>\n${word()}</pre>`, () => `<pre><code>${word()}</code> ${image(true)}</pre>`)();
  };
  const list = (depth = 0): string => {
    const tag = one("ul", "ol");
    return `<${tag}>${some(3, () => `<li>${word()} ${one(() => inline(false), () => `<p>${inline(false)}</p><p>${inline(false)}</p>`, () => `<pre><code>${word()}\n\n\n  ${word()}</code></pre>`)()}${depth < 2 && random() < 0.3 ? list(depth + 1) : ""}</li>`)}</${tag}>`;
  };
  const numbered = () => `<ol>${some(3, () => `<li>${word()}</li>`)}</ol>`;
  const table = (nested = false): string => {
    const tag = one("td", "th"), plain = random() < 0.5;
    const span = () => plain ? "" : one("", "", ' colspan="2"', ' rowspan="2"', ' rowspan="0"', ' colspan="3" rowspan="3"');
    const cell = () => one(() => inline(plain), () => inline(plain), () => "", () => `<ol><li>${word()}</li></ol>`, () => plain ? word() : one(
      () => `<pre>${code(false)}\n  ${word()}</pre>`, () => `<pre>${word()}|${one("  ", "\t\t")}|${word()}</pre>`, pre, numbered, () => nested ? word() : table(true),
      () => `<p>${inline(false)}</p><br><p>${word()}</p>`)())();
    const row = () => `<tr><${tag}${span()}>${word()}</${tag}>${some(3, () => `<${tag}${span()}>${cell()}</${tag}>`)}</tr>`;
    const foot = () => `<tfoot><tr><td${plain ? "" : ' colspan="100"'}>${word()}</td></tr></tfoot>`;
    return `<table>${one("", `<thead>${row()}</thead>`)}<tbody>\n${some(4, row)}</tbody>${one("", foot())}</table>`;
  };
  return some(5, () => one(
    () => `<p>${inline(false)}</p>`, () => `<p>${inline(false)}</p>`, () => `<div>${inline(false)}</div>`, () => one("<p></p>", "<p><br></p>", "<div><br></div>", "<p>&nbsp;</p>", "<br>"),
    () => `<h2>${word()}</h2>`, () => list(), pre, table, () => `<blockquote><p>${inline(false)}</p>${one("<br>", numbered())}<p>${word()}</p></blockquote>`,
  )());
}

it.each(["md", "org"] as const)("says in Markdown what random HTML says, in %s", (format) => {
  for (let seed = 0; seed < 250; seed++) {
    const html = randomHtml(seed, format);
    if (!/w\d/.test(html)) continue;
    try { compare(html, format); } catch (error) { (error as Error).message = `seed ${seed}: ${html}\n${(error as Error).message}`; throw error; }
  }
  expect(Math.min(kinds.table, kinds.raw_html)).toBeGreaterThan(20);
});

it.each([
  ["a numbered list in a quote", "<blockquote><ol><li>w1</li><li>w2</li></ol></blockquote>"],
  ["lines of a cell's code", "<table><tr><td><pre><div>w1</div><div>w2</div></pre></td></tr></table>"],
  ["spaces between pipes in a cell's code", "<table><tr><td><pre>w1|  |w2</pre></td></tr></table>"],
  ["an image before code", '<pre><img src="https://e.x/w1" alt="w2"><code>w3</code></pre>'],
  ["a control character", "<p>w1\u0001w2</p><pre>w3\u0001w4</pre>"],
])("says in Markdown what the page says: %s", (_kind, html) => { for (const format of ["md", "org"] as const) compare(html, format); });
