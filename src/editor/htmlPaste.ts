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

/** A `<br>`, and a line end of a `<pre>`, in the text being converted: Turndown merges the newlines it meets. */
const BREAK = "\0", PRE_LINE = "\x01";
/** Between two texts stands one line end or one blank line, however many breaks and block edges lie there. Blank lines
 * around the text go; the first line keeps its indentation, which is a list item's depth. */
const lines = (content: string) => content.replace(/\0 /g, BREAK).replace(/[\s\0]+/g, run =>
  !run.includes(BREAK) ? run : (/\n[^]*\n|\0[^]*\0/.test(run) ? "\n\n" : "\n") + /[^\n\0]*$/.exec(run)![0])
  .replaceAll(PRE_LINE, "\n").replace(/^(?:[^\S\n]*\n)+/, "").trimEnd();
const oneLine = (content: string) => content.replace(/\s*[\n\0][\s\0]*/g, " ").trim();
const indented = (content: string) => content.replace(/\n/g, "\n  ");
/** A `|` in a table cell would end the cell; Logseq and Tine show this as `|`, but not after a backslash. */
const spellPipes = (content: string) => content.replace(/(\\?)\|/g, (_, slash) => `${slash && "\\ "}\\vert{}`);
const inCell = (node: Node) => !!node.parentElement?.closest("th,td");

/** Lays the table out as the browser does and gives every place a cell: an empty one where a merged cell reaches or a
 * short row ends. A column in which no cell begins is not there. Throws at more places than a paste may have nodes. */
function layOutTable(table: HTMLTableElement): void {
  const rows = [...table.rows], begins = new Set<number>();
  let reaching: { from: number; to: number; rows: number }[] = []; // the merged cells above that reach into this row, by column
  const placed = rows.map((row, i) => {
    if (row.parentElement !== rows[i - 1]?.parentElement) reaching = []; // no cell reaches out of its `<tbody>`
    const cells = new Map<number, Element>(), begun: typeof reaching = [];
    let column = 0, next = 0;
    for (const cell of row.cells) {
      for (; next < reaching.length && reaching[next].from <= column; next++) column = Math.max(column, reaching[next].to);
      cells.set(column, cell);
      begins.add(column);
      begun.push({ from: column, to: column += cell.colSpan, rows: cell.rowSpan || Infinity });
    }
    if (begins.size * rows.length > HTML_PASTE_LIMITS.nodes) throw new RangeError("table too large");
    reaching = [...reaching, ...begun].filter(cell => --cell.rows > 0).sort((a, b) => a.from - b.from);
    return cells;
  });
  const columns = [...begins].sort((a, b) => a - b);
  rows.forEach((row, i) => row.replaceChildren(...columns.map(column => placed[i].get(column) ?? table.ownerDocument.createElement("td"))));
  table.replaceChildren(...table.caption ? [table.caption] : [], ...rows); // as drawn: a `<tfoot>` is last wherever it is written
  rows[0]?.after(rows[0].cloneNode(true)); // the first row is the header, and a rule follows it
  for (const cell of table.rows[1]?.cells ?? []) cell.textContent = "---";
}

/** Readies a cell for its one line: its code, `<code>` and `<pre>` alike, becomes pieces that hold their exact text in
 * `title`, parted by pipes and links, and a table inside it becomes text. */
function readyCell(cell: Element): void {
  for (const inner of cell.querySelectorAll("tr, th, td")) inner.replaceWith(BREAK, ...inner.childNodes, BREAK);
  for (const code of cell.querySelectorAll("pre, code")) {
    for (const inner of code.querySelectorAll(":not(a, img)")) inner.replaceWith(...inner.childNodes);
    code.normalize();
    for (const holder of [code, ...code.querySelectorAll("a")]) for (const text of [...holder.childNodes]) if (text.nodeType === Node.TEXT_NODE)
      text.replaceWith(...text.textContent!.split(/(\|)/).map(part => part === "|" || !part.trim() ? part
        : Object.assign(cell.ownerDocument.createElement("code"), { title: part.replace(/\n/g, " "), textContent: "x" })));
    code.replaceWith(...code.nodeName === "PRE" ? [BREAK, ...code.childNodes, BREAK] : code.childNodes);
  }
  for (const name of ["href", "src", "alt"]) for (const node of cell.querySelectorAll(`[${name}*="|"]`))
    node.setAttribute(name, name === "alt" ? spellPipes(node.getAttribute(name)!) : node.getAttribute(name)!.replaceAll("|", "%7C"));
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
    filter: node => node.matches("ul > ul, ul > ol, ol > ul, ol > ol"),
    replacement: content => `\n  ${indented(lines(content))}\n`,
  });
  service.addRule("quote", { filter: "blockquote", replacement: content => `\n\n${lines(content).replace(/^/gm, "> ")}\n\n` });
  service.addRule("tableCell", { filter: ["th", "td"], replacement: content => ` ${spellPipes(oneLine(content))} |` });
  service.addRule("tableRow", { filter: "tr", replacement: content => `\n|${content}` });
  // OG 0.10.9 html_parser.cljs:138-148 emits format-aware labelled links,
  // including URL-equals-label, and ignores the optional HTML title.
  service.addRule("formattedLink", {
    filter: "a",
    replacement: (content, node) => {
      const href = node.getAttribute("href");
      if (!href) return content;
      const link = (text?: string) => format === "org" ? `[[${href}]${text === undefined ? "" : `[${text}]`}]` : `[${text ?? href}](${href})`;
      const [, before, inner, after] = /^([\s\0]*)([^]*?)([\s\0]*)$/.exec(content)!, label = oneLine(inner);
      // A label cannot hold a pipe: it stands as the cell's text, and the address follows it.
      return before + (inCell(node) && /\||\\vert\{\}/.test(label) ? `${label} ${link()}` : link(label)) + after;
    },
  });
  // Emphasis does not reach over a line end, nor in a cell over a pipe, and a backslash would undo its closing mark.
  for (const [tags, md, org] of [["strong,b", "**", "*"], ["em,i", "_", "/"], ["del,s,strike", "~", "+"]])
    service.addRule(tags, {
      filter: node => node.matches(tags),
      replacement: (content, node) => {
        const mark = node.parentElement?.closest(tags) ? "" : format === "org" ? org : md;
        return content.split(inCell(node) ? /(\\*(?:\s*[\0|]\s*|$))/ : /(\\*(?:\s*[\0\x01]\s*|$))/)
          .map((part, i) => i % 2 || !part.trim() ? part : mark + part + mark).join("");
      },
    });
  service.addRule("inlineCode", {
    filter: node => node.nodeName === "CODE" && node.parentNode?.nodeName !== "PRE" && (format === "org" || inCell(node)),
    replacement: (_content, node) => {
      const text = inCell(node) ? node.title : node.textContent!.trim();
      if (format === "org") return `~${text}~`;
      const ticks = "`".repeat(1 + text.split(/[^`]+/).reduce((most, run) => Math.max(most, run.length), 0));
      return /^`|`$/.test(text) ? `${ticks} ${text} ${ticks}` : ticks + text + ticks;
    },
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
    // Google Docs wraps every copy in a `<b>` that is not bold.
    for (const bold of doc.querySelectorAll("b")) if (bold.style.fontWeight === "normal") bold.replaceWith(...bold.childNodes);
    for (const br of doc.querySelectorAll("br")) br.replaceWith(br.closest("pre") ? "\n" : br.closest("code") ? " " : BREAK);
    // Code beside code is one piece: the closing and the opening mark would read as another mark.
    for (const code of doc.querySelectorAll("code")) if (code.previousSibling?.nodeName === "CODE") code.prepend(...code.previousSibling.childNodes);
    for (const table of doc.querySelectorAll("table")) if (!inCell(table)) layOutTable(table);
    for (const cell of doc.querySelectorAll("th, td")) if (!inCell(cell)) readyCell(cell);
    for (const pre of doc.querySelectorAll("pre")) {
      const first = [...pre.childNodes].find(node => node.textContent!.trim());
      if (first?.nodeName === "CODE") { first.textContent = pre.textContent; pre.replaceChildren(first); }
      else pre.innerHTML = pre.innerHTML.replaceAll("\n", PRE_LINE);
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
