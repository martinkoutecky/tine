import { describe, expect, it } from "vitest";
import { HTML_PASTE_LIMITS, htmlAsMarkdown } from "./htmlPaste";
import { type OutlineNode, labelText, parseBody, pastedPlainBlocks } from "../text";
import type { Block, Inline } from "../text/ast";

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

  it.each(["md", "org"] as const)("reads a pipe in a cell back as text of that cell in %s", (format) => {
    const [{ raw }] = structuredHtmlOutline("<table><tr><td>N|M</td><td><b>A | B</b></td></tr><tr><td><a href='https://e.x/a|b'>T|S</a></td><td><code>x|y</code></td></tr><tr><td><b><i>c|d</i></b></td><td><b><a href='https://e.x/'>U|V</a></b></td></tr></table>", "", format)!;
    const table = parseBody(raw, format).find(block => block.kind === "table")!;
    const rows = [table.header!, ...table.rows].map(row => row.map(cell => labelText(cell, "bare")));
    expect(rows[0]).toEqual(["N|M", "A | B"]);
    expect(rows[1]).toEqual(["T|S https://e.x/a%7Cb", "x|y"]);
    expect(rows[2]).toEqual(["c|d", "U|V https://e.x/"]);
  });

  it("leaves a table to the plain text when its merged cells would fill too many places", () => {
    const stairs = (rows: number) => `<table>${"<tr><td colspan=40 rowspan=0>x</td></tr>".repeat(rows)}</table>`;
    expect(structuredHtmlOutline(stairs(200), "x")).toBeNull();
    expect(structuredHtmlOutline(stairs(20), "x")).toHaveLength(1);
    // Only the places that are there count: 30 columns, not 30,000.
    expect(structuredHtmlOutline(`<table><tr>${"<td colspan=1000>x</td>".repeat(30)}</tr></table>`, "x")).toHaveLength(1);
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
/** Text as compared: a space for any whitespace between words, while a space or tab in a cell's code is visible. Left out
 * are marks, and backslashes, which the parser drops before some letters; the file's own are counted in `compare`. */
const tidy = (text: string) => text.replace(/\\ (?=\|)/g, "").replace(/##? |[*_~!\\]/g, "").replace(/\s+/g, " ").trim();
const visible = (code: string) => code.split("|").map(part => part.trim() ? part.replace(/ |\n/g, "␣").replace(/\t/g, "⇥") : part).join("|");

function htmlSays(root: Node, cell = false) {
  const addresses: string[] = [], written = (address: string) => cell ? address.replace(/\|/g, "%7C") : address;
  const text = (node: Node, code = false): string => {
    if (node.nodeType === 3) return code && cell ? visible(node.textContent!) : node.textContent!;
    const element = node as Element, address = element.getAttribute?.(element.nodeName === "IMG" ? "src" : "href");
    if (element.nodeName === "BR") return code && cell ? "␣" : " ";
    if (element.nodeName === "IMG") { addresses.push(written(address!)); return element.getAttribute("alt")!; }
    const inside = [...node.childNodes].map(child => text(child, code || /^(CODE|PRE)$/.test(node.nodeName))).join("");
    if (address) addresses.push(written(address));
    if (address && cell && inside.includes("|")) return `${inside} ${addresses.at(-1)}`;
    return element.matches?.(BLOCK) ? ` ${inside} ` : inside;
  };
  return { text: tidy(text(root)), addresses };
}

function tineSays(parts: readonly (Block | Inline)[], cell = false) {
  const addresses: string[] = [];
  const read = (part: Block | Inline): string => {
    if ("k" in part) switch (part.k) {
      case "break": case "hardbreak": return " ";
      case "code": return cell ? visible(part.text) : part.text;
      case "entity": return part.unicode;
      case "link": {
        let label = part.label!.map(read).join("").replace(/\\vert\{\}/g, "|"); // the parser leaves an image's text as it is written
        if (/!\[|\[\[/.test(label)) { // the parser leaves an image in a label to the renderer
          const image = tineSays(parseBody(label, label.includes("![") ? "md" : "org"), cell);
          label = image.text;
          addresses.push(...image.addresses);
        }
        addresses.push(/https:\/\/[^\s)\]]+(?=\)$|\]\[|\]\]$)/.exec(part.full)![0]);
        return label;
      }
      default: return "text" in part ? part.text as string : "children" in part ? part.children.map(read).join("") : "";
    }
    if (part.kind === "table") return ` ${[part.header ?? [], ...part.rows].flat().map(content => content.map(read).join("")).join(" ")} `;
    return ` ${"code" in part ? part.code : "inline" in part ? (part.inline as Inline[]).map(read).join("")
      : "children" in part ? (part.children as Block[]).map(read).join("") : ""} `;
  };
  return { text: tidy(parts.map(read).join("")), addresses };
}

/** The table's rows as a browser draws them, without the columns in which no cell begins. */
function drawnRows(table: HTMLTableElement) {
  const grid: (Element | "covered" | undefined)[][] = [...table.rows].map(() => []);
  let above = 0;
  for (const part of ["thead", "tbody", "tfoot"]) for (const section of table.querySelectorAll<HTMLTableSectionElement>(part)) {
    [...section.rows].forEach((row, y) => [...row.cells].forEach(cell => {
      let x = 0;
      while (grid[above + y][x]) x++;
      for (let down = y; down < section.rows.length && down < y + (cell.rowSpan || Infinity); down++)
        for (let right = x; right < x + cell.colSpan; right++) grid[above + down][right] ??= "covered";
      grid[above + y][x] = cell;
    }));
    above += section.rows.length;
  }
  const columns = Array.from({ length: 1000 }, (_, x) => x).filter(x => grid.some(row => row[x] && row[x] !== "covered"));
  return grid.map(row => columns.map(x => row[x] && row[x] !== "covered" ? htmlSays(row[x] as Element, true) : { text: "", addresses: [] }));
}

function compare(html: string, format: "md" | "org") {
  const { body } = new DOMParser().parseFromString(html, "text/html");
  const { markdown } = htmlAsMarkdown(html, "", format)!;
  const flat = (blocks: readonly OutlineNode[]): string[] => blocks.flatMap(block => [block.raw, ...flat(block.children)]);
  const raws = flat(pastedPlainBlocks(markdown, "md") ?? [{ raw: markdown, children: [] }]);
  const parsed = raws.flatMap(raw => parseBody(raw, format));

  const tables = parsed.filter(block => block.kind === "table");
  expect(tables.map(table => [table.header!, ...table.rows].filter(row => labelText(row[0], "bare") !== "---").map(row => row.map(content => tineSays(content, true)))))
    .toEqual([...body.querySelectorAll("table")].map(drawnRows));

  const slashes = (text: string) => text.replace(/\\vert/g, "").split("\\").length;
  expect(slashes(markdown)).toBe(slashes(body.textContent! + [...body.querySelectorAll("img")].map(image => image.alt).join("")));

  // The rest of the page, without its tables.
  let rest = markdown;
  for (const pre of body.querySelectorAll("pre")) if (!pre.closest("td,th")) {
    for (const br of pre.querySelectorAll("br")) br.replaceWith("\n");
    const code = pre.innerHTML.startsWith("<code>") ? pre.textContent!.replace(/\n$/, "") : pre.textContent!.replace(/^\n+|\s+$/g, "");
    expect([markdown, ...raws].some(text => text.includes(code)), `the lines of ${JSON.stringify(code)}`).toBe(true);
    for (const depth of ["", "  ", "    ", "      "]) rest = rest.replace(code.replace(/\n/g, `\n${depth}`), "code");
  }
  expect(rest).not.toMatch(/\n[ >]*\n[ >]*\n/);
  for (const table of body.querySelectorAll("table")) table.remove();
  expect(tineSays(parsed.filter(block => block.kind !== "table"))).toEqual(htmlSays(body));

  // A paragraph or list item is in one block; two breaks part a paragraph unless a list or heading holds the text together.
  const words = (text: string) => [...text.matchAll(/w\d+/g)].map(String);
  const blockOf = (word: string) => raws.findIndex(raw => words(raw).includes(word));
  const openers = body.querySelector("li,h2") !== null;
  const items = [...body.querySelectorAll("li")].map(item => {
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
  const text = (cell: boolean) => some(3, () => one(word, word, () => `${word()}\\${word()}`, () => `${word()}  ${word()}`,
    () => `${word()}|${word()}`, () => cell ? one("|", "| |", `${word()}\\|${word()}`, `${word()} || ${word()}`) : word())(), " ");
  const address = () => `https://e.x/${word()}${one("", "", "|b")}`;
  const image = (cell: boolean) => `<img src="${address()}" alt="${text(cell)}">`;
  const code = (cell: boolean) => some(3, () => cell ? one(word(), `${word()}  ${word()}`, `\t${word()}`, `${word()}|${word()}`, "<br>") : one(word(), "<br>", "<br><br>")) + word();
  const inline = (cell: boolean, depth = 0): string => some(4, () => one(
    () => text(cell), () => text(cell), () => " ", () => one("<br>", "<br><br>", "<br> <br>\n<br>"), () => image(cell),
    () => depth && format === "org" ? word() : ` <code>${code(cell)}</code> `, // in Org the parser reads no code in bold
    () => cell && !depth ? ` <code>${word()} <a href="${address()}">${word()}</a>  ${word()}</code> ` : word(),
    () => depth > 1 ? word() : ` <b>${word()}${inline(cell, depth + 1)}</b> `,
    () => depth > 0 ? word() : `<a href="${address()}">${one(() => text(cell), () => image(cell), () => `${word()}<br>`, () => cell ? "|" : word(), () => `<b>${text(cell)}</b>`)()}</a>`,
  )());
  const pre = () => {
    const lines = () => some(4, () => one(word(), `  ${word()}`, `<span>\n\n\n</span>`, "\n", "\n\n\n", "<br>", `<span>${word()}\n</span>`));
    return one(`<pre><code>${word()}${lines()}</code></pre>`, `<pre>${word()}${lines()}${word()}</pre>`, `<pre><code>${word()}</code>\n<code>${word()}</code></pre>`);
  };
  const list = (depth = 0): string => {
    const tag = one("ul", "ol");
    return `<${tag}>${some(3, () => `<li>${word()} ${one(() => inline(false), () => `<p>${inline(false)}</p><p>${inline(false)}</p>`, () => `<pre><code>${word()}\n\n\n  ${word()}</code></pre>`)()}${depth < 2 && random() < 0.3 ? list(depth + 1) : ""}</li>`)}</${tag}>`;
  };
  const table = () => {
    const tag = one("td", "th");
    const row = () => `<tr><${tag}${one("", ' colspan="2"', ' rowspan="2"')}>${word()}</${tag}>${some(3, () => `<${tag}${one("", "", ' colspan="2"', ' rowspan="2"', ' rowspan="0"', ' colspan="3" rowspan="3"')}>${one(
      () => inline(true), () => inline(true), () => "", () => `<pre>${code(true)}\n  ${word()}</pre>`, () => `<pre><code>${code(true)}</code></pre>`,
      () => `<p>${inline(true)}</p><br><p>${word()}</p>`)()}</${tag}>`)}</tr>`;
    const foot = one("", `<tfoot><tr><td colspan="100">${word()}</td></tr></tfoot>`);
    return `<table>${one("", `<thead>${row()}</thead>`)}${one("", foot)}<tbody>${some(4, row)}</tbody>${foot}</table>`;
  };
  return some(5, () => one(
    () => `<p>${inline(false)}</p>`, () => `<p>${inline(false)}</p>`, () => `<div>${inline(false)}</div>`, () => one("<p></p>", "<p><br></p>", "<div><br></div>", "<p>&nbsp;</p>", "<br>"),
    () => `<h2>${word()}</h2>`, () => list(), pre, table, () => `<blockquote><p>${inline(false)}</p><br><p>${word()}</p></blockquote>`,
  )());
}

it.each(["md", "org"] as const)("says in Markdown what random HTML says, in %s", (format) => {
  for (let seed = 0; seed < 250; seed++) {
    const html = randomHtml(seed, format);
    if (!new DOMParser().parseFromString(html, "text/html").body.textContent!.trim()) continue;
    try { compare(html, format); } catch (error) { (error as Error).message = `seed ${seed}: ${html}\n${(error as Error).message}`; throw error; }
  }
});
