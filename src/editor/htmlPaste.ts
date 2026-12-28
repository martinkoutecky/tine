import DOMPurify from "dompurify";
import TurndownService from "turndown";
import { highlightedCodeBlock } from "turndown-plugin-gfm";
import type { Format } from "../types";

export const HTML_PASTE_LIMITS = {
  inputBytes: 2 * 1024 * 1024,
  nodes: 20_000,
  depth: 80,
  outputBytes: 2 * 1024 * 1024,
} as const;

const TAGS = [
  "p", "div", "br", "h1", "h2", "h3", "h4", "h5", "h6",
  "ul", "ol", "li", "blockquote", "pre", "code", "a", "strong", "b",
  "em", "i", "del", "s", "strike", "hr", "table", "thead", "tbody",
  "tfoot", "tr", "th", "td", "caption", "span", "img",
];
const ATTRS = ["href", "title", "colspan", "rowspan", "src", "alt", "style"];
const STRUCTURAL = "p,h1,h2,h3,h4,h5,h6,ul,ol,li,blockquote,pre,table,img";
const OWN_LINES = "blockquote,pre,table,hr";

function withinDomBounds(root: ParentNode): boolean {
  let count = 0;
  const stack: Array<{ node: Node; depth: number }> = [...root.childNodes].map((node) => ({ node, depth: 1 }));
  while (stack.length) {
    const { node, depth } = stack.pop()!;
    count += 1;
    if (count > HTML_PASTE_LIMITS.nodes || depth > HTML_PASTE_LIMITS.depth) return false;
    for (const child of node.childNodes) stack.push({ node: child, depth: depth + 1 });
  }
  return true;
}

/** A `<br>` in the text being converted. Turndown merges neighbouring newlines; HTML text cannot hold this character. */
const BREAK = "\0";
/** The text's lines: a break ends one, unless its paragraph ends there too. Blank lines around the text go; the first
 * line keeps its indentation, which is a list item's depth. */
const lines = (content: string) => content.replace(/[ \t]*\0(?=[ \t]*(?:\n|$))/g, "").replace(/[ \t]*\0[ \t]*/g, "\n")
  .replace(/^(?:[^\S\n]*\n)+/, "").trimEnd();
const oneLine = (content: string) => content.replace(/\s*[\n\0]\s*/g, " ").trim();
const indented = (content: string) => content.replace(/\n/g, "\n  ");
/** A `|` in a table cell would end the cell; Logseq and Tine show this as `|`, except in emphasis, link labels, code and addresses. */
const spellPipes = (content: string) => content.replace(/\|/g, "\\vert{}");
/** Emphasis does not reach over a line break, nor in a cell over a pipe, nor does a link there: each part has its own. */
const eachPart = (content: string, cell: boolean, write: (part: string) => string) => content.split(cell ? /(\s*[\0|]\s*)/ : /(\s*\0\s*)/)
  .map((part, i) => i % 2 || !part.trim() ? part : write(part)).join("");
const isList = (node: Node | null) => node?.nodeName === "UL" || node?.nodeName === "OL";
const inCell = (node: Node) => !!node.parentElement?.closest("th,td");

/** Gives every place of the table a cell of its own, as the browser lays it out: one that a merged cell covers, or that
 * a short row lacks, gets an empty cell. Throws when the merged cells claim more places than a paste may have nodes. */
function fillTable(table: HTMLTableElement): void {
  let room: number = HTML_PASTE_LIMITS.nodes;
  const claim = (places: number) => { if ((room -= places) < 0) throw new RangeError("table too large"); };
  const empty = (count: number) => { claim(count); return Array.from({ length: count }, () => table.ownerDocument.createElement("td")); };
  for (const row of table.rows) for (const cell of row.cells) claim(cell.colSpan - 1); // before any cell is made
  room = HTML_PASTE_LIMITS.nodes;
  for (const section of table.querySelectorAll<HTMLTableSectionElement>(":scope > thead, :scope > tbody, :scope > tfoot")) {
    const covered: number[] = []; // per column: the rows below that a cell above still covers
    for (const row of section.rows) {
      let column = 0;
      for (const cell of [...row.cells]) {
        for (; covered[column] > 0; column++) { covered[column]--; cell.before(...empty(1)); }
        const { colSpan, rowSpan } = cell;
        cell.after(...empty(colSpan - 1));
        for (const end = column + colSpan; column < end; column++) covered[column] = Math.max(rowSpan || Infinity, covered[column] ?? 0) - 1;
      }
      row.append(...empty(covered.length - column));
      for (; column < covered.length; column++) if (covered[column] > 0) covered[column]--;
    }
  }
  const width = Math.max(...[...table.rows].map(row => row.cells.length));
  for (const row of table.rows) row.append(...empty(width - row.cells.length));
}

/** Makes a cell's code and addresses hold no `|`: it stands between two pieces of code, and is `%7C` in an address. */
function movePipes(cell: Element): void {
  // A cell is one line, where a code block is a piece of code.
  for (const pre of cell.querySelectorAll("pre")) pre.replaceWith(BREAK, ...pre.childNodes, BREAK);
  for (const code of cell.querySelectorAll("code")) {
    if (!code.textContent!.includes("|")) continue;
    code.replaceWith(...code.textContent!.split(/(\|)/).filter(Boolean).map(part => {
      if (part === "|") return part;
      const piece = code.ownerDocument.createElement("code");
      piece.textContent = part;
      return piece;
    }));
  }
  for (const name of ["href", "src"]) for (const node of cell.querySelectorAll(`[${name}*="|"]`))
    node.setAttribute(name, node.getAttribute(name)!.replace(/\|/g, "%7C"));
}

/** Clipboard HTML written as Markdown, with links and emphasis in the page's
 * format; what it becomes is the paste reader's answer (`pastedPlainBlocks`, as
 * Markdown). `ownLines`: it holds a table, code block, quote or rule, which text on
 * the same line would break. Null when HTML is absent, unsafe/oversized, or no
 * richer than the plain flavor. */
export function htmlAsMarkdown(html: string, plain: string, format: Format = "md"): { markdown: string; ownLines: boolean } | null {
  if (!html.trim() || new TextEncoder().encode(html).byteLength > HTML_PASTE_LIMITS.inputBytes) return null;
  const safe = DOMPurify.sanitize(html, {
    ALLOWED_TAGS: TAGS,
    ALLOWED_ATTR: ATTRS,
    ALLOW_DATA_ATTR: false,
    // The switch (names HTML-SANITIZER): an address is written as the clipboard
    // spells it, as OG's paste does (`html_parser.cljs:139-158`); opening it is the
    // link gate's answer. Script and non-image data addresses still drop here.
    ALLOW_UNKNOWN_PROTOCOLS: true,
  });
  const doc = new DOMParser().parseFromString(`<body>${safe}</body>`, "text/html");
  if (!withinDomBounds(doc.body)) return null;

  const service = new TurndownService({
    bulletListMarker: "-",
    codeBlockStyle: "fenced",
    headingStyle: "atx",
    hr: "---",
  });
  service.use(highlightedCodeBlock);
  // The file reader's own bullet: `- ` for every item, two spaces per depth. A list may also stand directly in a
  // list (Google Docs), where only its place gives the depth.
  service.addRule("listItem", { filter: "li", replacement: content => `- ${indented(lines(content).trimStart())}\n` });
  service.addRule("listInList", {
    filter: node => isList(node) && isList(node.parentNode),
    replacement: content => `\n  ${indented(lines(content))}\n`,
  });
  service.addRule("quote", { filter: "blockquote", replacement: content => `\n\n${lines(content).replace(/^/gm, "> ")}\n\n` });
  // A table is always a pipe table, its first row the header; a cell is one line, also when it holds a table.
  service.addRule("tableCell", {
    filter: ["th", "td"],
    replacement: (content, node) => ` ${spellPipes(oneLine(content))}${inCell(node) ? "" : " |"}`,
  });
  service.addRule("tableRow", {
    filter: "tr",
    replacement: (content, node) => inCell(node) ? content
      : `\n|${content}${node.closest("table")?.rows[0] === node ? `\n|${" --- |".repeat((node as HTMLTableRowElement).cells.length)}` : ""}`,
  });
  service.addRule("tableSection", { filter: ["thead", "tbody", "tfoot"], replacement: content => content });
  // OG 0.10.9 html_parser.cljs:138-148 emits format-aware labelled links,
  // including URL-equals-label, and ignores the optional HTML title.
  service.addRule("formattedLink", {
    filter: "a",
    replacement: (content, node) => {
      const href = node.getAttribute("href");
      if (!href) return content;
      const label = oneLine(content), link = (text: string) => format === "org" ? `[[${href}][${text}]]` : `[${text}](${href})`;
      return inCell(node) && label.includes("|") ? eachPart(label, true, link) : link(label);
    },
  });
  for (const [tags, md, org] of [["STRONG B", "**", "*"], ["EM I", "_", "/"], ["DEL S STRIKE", "~", "+"]] as const)
    service.addRule(tags, {
      filter: node => tags.split(" ").includes(node.nodeName),
      replacement: (content, node) => {
        const mark = format === "org" ? org : md;
        return eachPart(content, inCell(node), part => mark + part + mark);
      },
    });
  if (format === "org") service.addRule("orgInlineCode", {
    filter: (node) => node.nodeName === "CODE" && node.parentNode?.nodeName !== "PRE",
    replacement: (_content, node) => eachPart(node.textContent ?? "", false, part => `~${part}~`),
  });
  // Google Docs wraps every copy in a `<b>` that is not bold.
  service.addRule("notBold", {
    filter: node => node.nodeName === "B" && node.style.fontWeight === "normal",
    replacement: content => content,
  });
  service.addRule("safeImage", {
    filter: "img",
    replacement: (_content, node) => {
      const src = node.getAttribute("src") ?? "";
      const alt = node.getAttribute("alt") ?? "";
      // OG 6e7afa8eb src/main/frontend/extensions/html_parser.cljs:149-158:
      // decline non-base64 `data:` images (URL-/UTF-8-encoded SVG included),
      // while retaining ordinary sources and base64 data URLs.
      const unsafeDataUrl = src.startsWith("data:") && !/^data:.*?;base64,/.test(src);
      if (!src || unsafeDataUrl) return "";
      return format === "org" ? `[[${src}][${alt}]]` : `![${alt}](${src})`;
    },
  });
  // Tine's clipboard HTML is round-tripped Markdown (our own block copy, or a
  // rendered Logseq block), so Turndown's default text-node escaping would
  // double-escape already-literal punctuation — e.g. `a [b] c` -> `a \[b\] c`
  // (GH: Martin). Keep `[ ] * _ \` # ~` literal; real structure (headings,
  // lists, links, code) is emitted by dedicated rules, not this text escaper.
  service.escape = (value: string) => value;
  let markdown: string;
  try {
    for (const br of doc.querySelectorAll("br")) br.replaceWith(br.closest("pre") ? "\n" : BREAK);
    for (const table of doc.querySelectorAll("table")) if (!inCell(table)) {
      fillTable(table);
      for (const row of table.rows) for (const cell of row.cells) movePipes(cell);
    }
    markdown = lines(service.turndown(doc.body));
  } catch {
    return null;
  }
  if (!markdown || new TextEncoder().encode(markdown).byteLength > HTML_PASTE_LIMITS.outputBytes) return null;
  // A lone wrapper that converts to the exact plain text adds no useful
  // semantics; retain the browser/native plain path in that case.
  if (doc.body.querySelectorAll(STRUCTURAL).length <= 1 && markdown.trim() === plain.trim()) return null;
  return { markdown, ownLines: doc.body.querySelector(OWN_LINES) !== null };
}
