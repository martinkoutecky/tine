import DOMPurify from "dompurify";
import TurndownService from "turndown";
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
const NOT_CODE = "img,p,div,h1,h2,h3,h4,h5,h6,li," + OWN_LINES;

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

/** A `<br>` in the text being converted, a character no HTML parser delivers: Turndown merges the newlines it meets. */
const BREAK = "\0";
/** Between two texts stands one line end or one blank line, however many breaks and block edges lie there. Blank lines
 * around the text go; the first line keeps its indentation, which is a list item's depth. */
const lines = (content: string) => content.replace(/[\s\0]+/g, run =>
  !run.includes(BREAK) ? run : (/\n[^]*\n|\0[^]*\0/.test(run) ? "\n\n" : "\n") + /[^\n\0]*$/.exec(run)![0])
  .replace(/^(?:[^\S\n]*\n)+/, "").trimEnd();
const indented = (content: string) => content.replace(/\n/g, "\n  ");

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
  service.addRule("break", { filter: "br", replacement: (_, node) => node.closest("pre") ? "\n" : node.closest("code") ? " " : BREAK });
  // The file reader's own bullet: `- ` for every item, two spaces per depth. A list may also stand directly in a list
  // (Google Docs), where only its place gives the depth. In a quote or a cell a marker opens no block: Turndown's stays.
  const inOutline = (selector: string) => (node: Node) => (node as Element).matches(selector) && !node.parentElement!.closest("blockquote,th,td");
  service.addRule("listItem", { filter: inOutline("li"), replacement: content => `- ${indented(lines(content).trimStart())}\n` });
  service.addRule("listInList", { filter: inOutline("ul > ul, ul > ol, ol > ul, ol > ol"), replacement: content => `\n  ${indented(lines(content))}\n` });
  service.addRule("quote", { filter: "blockquote", replacement: content => `\n\n${lines(content).replace(/^/gm, "> ")}\n\n` });
  // A table is Markdown when it is plain: no merged cell, and every cell one line without a pipe. Any other stays
  // HTML, which Logseq and Tine show as it is.
  const cells = new Map<Node, string>();
  service.addRule("tableCell", { filter: ["th", "td"], replacement: (content, node) => { cells.set(node, lines(content).trim()); return ""; } });
  service.addRule("table", { filter: "table", replacement: (caption, node) => {
    const all = [...(node as HTMLTableElement).rows].map(row => [...row.cells]), width = Math.max(0, ...all.map(row => row.length));
    if (all.flat().some(cell => cell.colSpan !== 1 || cell.rowSpan !== 1 || /[\n|]/.test(cells.get(cell)!))) return `\n\n${node.title}\n\n`;
    const [first = "", ...rest] = all.map((row, i) => `| ${Array.from({ length: i ? row.length : width }, (_, x) => cells.get(row[x]) ?? "").join(" | ")} |`);
    return `\n\n${caption}\n\n${[first, `|${" --- |".repeat(width)}`, ...rest].join("\n")}\n\n`;
  } });
  // OG 0.10.9 html_parser.cljs:138-148 emits format-aware labelled links,
  // including URL-equals-label, and ignores the optional HTML title.
  service.addRule("formattedLink", {
    filter: "a",
    replacement: (content, node) => {
      const href = node.getAttribute("href");
      if (!href) return content;
      const [, before, inner, after] = /^([\s\0]*)([^]*?)([\s\0]*)$/.exec(content)!, label = inner.replace(/\s*[\n\0][\s\0]*/g, " ");
      return before + (format === "org" ? `[[${href}][${label}]]` : `[${label}](${href})`) + after;
    },
  });
  // Emphasis does not reach over a line end, and a backslash would undo its closing mark.
  for (const [tags, md, org] of [["strong,b", "**", "*"], ["em,i", "_", "/"], ["del,s,strike", "~", "+"]])
    service.addRule(tags, { filter: node => node.matches(tags), replacement: (content, node) => {
      const mark = node.parentElement?.closest(tags) ? "" : format === "org" ? org : md;
      return content.split(/(\\*(?:\s*[\0\n]\s*|$))/).map((part, i) => i % 2 || !part.trim() ? part : mark + part + mark).join("");
    } });
  if (format === "org") service.addRule("orgInlineCode", {
    filter: node => node.nodeName === "CODE" && node.parentNode?.nodeName !== "PRE",
    replacement: content => content.replace(/^(\s*)([^]*\S)(\s*)$/, "$1~$2~$3"),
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
    // Google Docs wraps every copy in a `<b>` that is not bold. No other style is written.
    for (const node of doc.querySelectorAll<HTMLElement>("[style]"))
      if (node.nodeName === "B" && node.style.fontWeight === "normal") node.replaceWith(...node.childNodes);
      else node.removeAttribute("style");
    // One line of the file, so no line of it opens a block; from the first `<pre>` to the last a line end is spelled out.
    for (const table of doc.querySelectorAll("table")) if (!table.parentElement!.closest("table"))
      table.title = table.outerHTML.replace(/<pre[^]*<\/pre>/, pre => pre.replace(/\r\n?|\n/g, "&#10;")).replace(/[\r\n]+/g, " ");
    // Code beside code is one piece: the closing and the opening mark would read as another mark.
    for (const code of doc.querySelectorAll("code")) if (code.previousSibling?.nodeName === "CODE") code.prepend(...code.previousSibling.childNodes);
    // Turndown makes a code block of a `<pre>` that starts with `<code>`: of one that holds only text, and of no other.
    for (const pre of doc.querySelectorAll("pre"))
      if (pre.querySelector(pre.firstChild?.nodeName === "CODE" ? NOT_CODE : ":not(span):not(code):not(br)")) pre.prepend("");
      else {
        for (const br of pre.querySelectorAll("br")) br.replaceWith("\n");
        pre.replaceChildren(Object.assign(doc.createElement("code"), { textContent: pre.textContent }));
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
