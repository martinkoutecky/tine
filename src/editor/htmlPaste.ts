import DOMPurify from "dompurify";
import TurndownService from "turndown";
import { highlightedCodeBlock, strikethrough } from "turndown-plugin-gfm";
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
const ATTRS = ["href", "title", "colspan", "src", "alt", "style"];
const STRUCTURAL = "p,h1,h2,h3,h4,h5,h6,ul,ol,li,blockquote,pre,table,img";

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

const indented = (content: string) => content.trim().replace(/\n/g, "\n  ");
const isList = (node: Node | null) => node?.nodeName === "UL" || node?.nodeName === "OL";

/** Clipboard HTML written as Markdown, with links and emphasis in the page's
 * format; what it becomes is the paste reader's answer (`pastedPlainBlocks`, as
 * Markdown). Null when HTML is absent, unsafe/oversized, or no richer than the
 * plain flavor. */
export function htmlAsMarkdown(html: string, plain: string, format: Format = "md"): string | null {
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
    emDelimiter: "_",
    strongDelimiter: "**",
    hr: "---",
    br: "",
  });
  service.use([highlightedCodeBlock, strikethrough]);
  // The file reader's own bullet: `- ` for every item, two spaces per depth. A list may also stand directly in a
  // list (Google Docs), where only its place gives the depth.
  service.addRule("listItem", { filter: "li", replacement: content => `- ${indented(content)}\n` });
  service.addRule("listInList", {
    filter: node => isList(node) && isList(node.parentNode),
    replacement: content => `\n  ${indented(content)}\n`,
  });
  // A table is always a pipe table, its first row the header; a cell is one line.
  service.addRule("tableCell", {
    filter: ["th", "td"],
    replacement: (content, node) => ` ${content.trim().replace(/\s*\n\s*/g, " ")} |${"  |".repeat((node as HTMLTableCellElement).colSpan - 1)}`,
  });
  service.addRule("tableRow", {
    filter: "tr",
    replacement: (content, node) => {
      const cells = [...(node as HTMLTableRowElement).cells].reduce((n, cell) => n + cell.colSpan, 0);
      return `\n|${content}${node.closest("table")?.rows[0] === node ? `\n|${" --- |".repeat(cells)}` : ""}`;
    },
  });
  service.addRule("tableSection", { filter: ["thead", "tbody", "tfoot"], replacement: content => content });
  // OG 0.10.9 html_parser.cljs:138-148 emits format-aware labelled links,
  // including URL-equals-label, and ignores the optional HTML title.
  service.addRule("formattedLink", {
    filter: "a",
    replacement: (content, node) => {
      const href = node.getAttribute("href");
      if (!href) return content;
      const label = content.trim();
      return format === "org" ? `[[${href}][${label}]]` : `[${label}](${href})`;
    },
  });
  if (format === "org") {
    service.addRule("orgStrong", {
      filter: ["strong", "b"],
      replacement: (content) => `*${content}*`,
    });
    service.addRule("orgEmphasis", {
      filter: ["em", "i"],
      replacement: (content) => `/${content}/`,
    });
    service.addRule("orgInlineCode", {
      filter: (node) => node.nodeName === "CODE" && node.parentNode?.nodeName !== "PRE",
      replacement: (_content, node) => `~${node.textContent}~`,
    });
    service.addRule("orgStrike", {
      filter: (node) => ["DEL", "S", "STRIKE"].includes(node.nodeName),
      replacement: (content) => `+${content}+`,
    });
  }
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
    markdown = service.turndown(doc.body).trim();
  } catch {
    return null;
  }
  if (!markdown || new TextEncoder().encode(markdown).byteLength > HTML_PASTE_LIMITS.outputBytes) return null;
  // A lone wrapper that converts to the exact plain text adds no useful
  // semantics; retain the browser/native plain path in that case.
  return doc.body.querySelectorAll(STRUCTURAL).length <= 1 && markdown === plain.trim() ? null : markdown;
}
