import { describe, expect, it } from "vitest";
import { HTML_PASTE_LIMITS, htmlAsMarkdown } from "./htmlPaste";
import { labelText, parseBody, pastedPlainBlocks } from "../text";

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
    expect(rows[1]).toEqual(["T|S", "x|y"]);
    expect(rows[2]).toEqual(["c|d", "U|V"]);
  });

  it("leaves a table to the plain text when its merged cells would fill too many places", () => {
    const row = `<tr>${"<td colspan=1000>x</td>".repeat(30)}</tr>`;
    expect(structuredHtmlOutline(`<table>${row}</table>`, "x")).toBeNull();
    const stairs = "<tr><td colspan=40 rowspan=0>x</td></tr>".repeat(60);
    expect(structuredHtmlOutline(`<table>${stairs}</table>`, "x")).toBeNull();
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
