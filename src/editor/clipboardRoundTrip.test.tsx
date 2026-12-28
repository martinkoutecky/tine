import { afterEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import { loadBrowserCore } from "../interface/browserCore";
import { Block } from "../render/BlockView";
import { appendToTodayJournal, captureToPage, flushPage, loadFeed, resetStore } from "../document";
import { appendToSelectedJournalDay } from "../document/edits/capture";
import { admitJournalDay } from "../document/workingSet";
import { bindTestHost } from "../document/host/wiring.test.support";
import { installDiskHost } from "../diskHost.test.support";
import { startEditing } from "../document/editorController";
import { setGraphMeta } from "../graphSession";
import { localDayKey } from "../journal";
import { editorIn } from "../tests/editorDriver";
import { editorClipboard, type EditorClipboardAdapter } from "./editorClipboard";
import type { EditorOriginalKey } from "../actions";
import type { BlockDto, PageRead } from "../types";

const shape = (blocks: BlockDto[]): unknown[] => blocks.map(b => [b.raw, shape(b.children)]);
const bytes = (value: string) => new TextEncoder().encode(value);

async function openDiskPage(path: string, initial: string) {
  const { BrowserGraph } = await loadBrowserCore();
  const graph = new BrowserGraph([path], [bytes(initial)], '{"editable":true}');
  const read = (disk: InstanceType<typeof BrowserGraph>): PageRead => JSON.parse(disk.get_page_by_path_json(path)).page;
  const page = { ...read(graph), rev: "1" };
  let written: string | undefined;
  vi.spyOn(backend(), "getPage").mockImplementation(async (name) => name === page.name ? page : null);
  vi.spyOn(backend(), "journalDay").mockImplementation(async day => {
    const answer = JSON.parse(graph.get_page_by_path_json("", BigInt(day)));
    if (answer.page?.id === path) answer.page.rev = "1";
    return answer;
  });
  vi.spyOn(backend(), "resolveBlocks").mockImplementation(async ids => ids.map(() => null));
  loadFeed([page]);
  setGraphMeta({ root: "/graph" } as Parameters<typeof setGraphMeta>[0]);
  installDiskHost(await bindTestHost(), {
    read: key => key === path ? { ...read(graph), rev: String(graph.version(path)) } : null,
    write: (key, dto) => {
      const reply = JSON.parse(graph.submit_page_json(key, JSON.stringify(dto), graph.version(key)));
      expect(reply).toHaveProperty("written.text");
      written = reply.written.text;
      return String(graph.version(key));
    },
  });
  return {
    graph, page,
    /** The page a new start reads from the written bytes. */
    reopened() {
      const again = new BrowserGraph([path], [bytes(written!)]);
      try { return { text: written!, blocks: shape(read(again).blocks) }; } finally { again.free(); }
    },
    expectReload(file: string, blocks: readonly unknown[]) {
      const reloaded = new BrowserGraph([path], [bytes(written!)]);
      try {
        expect(shape(read(reloaded).blocks)).toEqual(blocks);
        expect(written).toBe(file);
      } finally { reloaded.free(); }
    },
  };
}

afterEach(() => {
  resetStore();
  setGraphMeta(null);
  vi.restoreAllMocks();
});

const literalCases = ([
  ["dash and flush backticks", "-", "```python", "```", "", "  ", ""],
  ["plus and shallow tilde fence", "+", "~~~python", "~~~", " ", "  ", " "],
  ["star and tabbed code", "*", "```python", "```", "", "\t", ""],
  ["numbered source directive", "1.", "#+BEGIN_SRC python", "#+END_SRC", " ", "  ", " "],
  ["numbered example directive", "2)", "#+BEGIN_EXAMPLE", "#+END_EXAMPLE", "", "\t", ""],
  ["dash and display math", "-", "$$", "$$", "", "  ", ""],
  ["outdented payload", "-", "```python", "```", "  ", "  ", ""],
  ["native body layout", "-", "```python", "```", "  ", "  ", "  "],
  ["dash and raw HTML", "-", "<div>", "</div>", "", "  ", ""],
] as const).map(([kind, marker, open, close, openerIndent, codeIndent, payloadIndent]) => {
  const literal = [openerIndent + open, payloadIndent + "if ready:", payloadIndent + codeIndent + "run()", openerIndent + close];
  // As in a page file: a `- ` bullet takes its own two columns off every line below it, and no other marker opens a
  // block, so that line is the text before the first bullet.
  const dash = marker === "-";
  const body = ["", ...literal].map(line => dash ? line.replace(/^\s{1,2}/, "") : line);
  const raw = [dash ? "Example" : `${marker} Example`, ...body].join("\n");
  return {
    kind, format: "md" as const, text: [`${marker} Example`, "", ...literal, "- Next"].join("\n"), html: "",
    file: `- ${raw.replace(/\n(?!\n)/g, "\n  ")}\n- Next\n`,
    blocks: [[raw, []], ["Next", []]],
  };
});

it.each([
  {
    kind: "plain", format: "md", text: "First line\nSecond line", html: "",
    file: "- First line\n  Second line\n", blocks: [["First line\nSecond line", []]],
  },
  {
    kind: "paragraphs", format: "md", text: "First paragraph\n\nSecond paragraph", html: "",
    file: "- First paragraph\n- Second paragraph\n", blocks: [["First paragraph", []], ["Second paragraph", []]],
  },
  {
    kind: "Markdown outline", format: "md", text: "- Parent č\n  - Child\n- Sibling", html: "",
    file: "- Parent č\n\t- Child\n- Sibling\n", blocks: [["Parent č", [["Child", []]]], ["Sibling", []]],
  },
  {
    kind: "HTML outline", format: "md", text: "Parent\nChild\nSibling",
    html: "<ul><li>Parent<ul><li><b>Child</b></li></ul></li><li>Sibling</li></ul>",
    file: "- Parent\n\t- **Child**\n- Sibling\n", blocks: [["Parent", [["**Child**", []]]], ["Sibling", []]],
  },
  {
    kind: "Org outline", format: "org", text: "* Parent ž\n** Child\n* Sibling", html: "",
    file: "* Parent ž\n** Child\n* Sibling\n", blocks: [["Parent ž", [["Child", []]]], ["Sibling", []]],
  },
  {
    kind: "Org body list", format: "org", text: "* Parent\n- List item\n* Sibling", html: "",
    file: "* Parent\n- List item\n* Sibling\n", blocks: [["Parent\n- List item", []], ["Sibling", []]],
  },
  {
    kind: "HTML paragraphs with literal stars into Org", format: "org", text: "Intro\n** second",
    html: "<h2>Intro</h2><p>** second</p>",
    file: "* ## Intro\n\n** second\n", blocks: [["## Intro\n", [["second", []]]]],
  },
  {
    kind: "HTML preamble and literal star lines into Org", format: "org", text: "Intro\n** > quote\n*** literal",
    html: "<h2>Intro</h2><div>** &gt; quote<br>*** literal</div>",
    file: "* ## Intro\n\n** > quote\n*** literal\n", blocks: [["## Intro\n", [["> quote\n*** literal", []]]]],
  },
  ...literalCases,
] as const)("pastes, saves and reloads $kind", async ({ format, text, html, file, blocks }) => {
  const { expectReload } = await pasteIntoEmptyBlock(format, text, html);
  expectReload(file, blocks);
});

/** One paste through the mounted editor into an empty block (or at the `^` in `draft`), saved by the page's own writer. */
async function pasteIntoEmptyBlock(format: "md" | "org", text: string, html = "", { draft = "^", plain = false } = {}) {
  const { graph, page, expectReload, reopened } = await openDiskPage(`pages/Clipboard.${format}`, format === "md" ? "- Placeholder\n" : "* Placeholder\n");
  const root = document.createElement("div");
  document.body.append(root);
  let dispose: (() => void) | undefined;
  try {
    const id = page.blocks[0].id;
    startEditing(id, 0);
    dispose = render(() => <Block id={id} />, root);
    const editor = editorIn(root);
    editor.input(draft.replace("^", ""), draft.indexOf("^"));
    if (plain) editor.keydown({ key: "v", code: "KeyV", ctrlKey: true, shiftKey: true });
    if (!editor.paste({ text, html }).defaultPrevented) editor.input(text, text.length, { inputType: "insertFromPaste" });
    expect(await flushPage(page.name)).toBe(true);
    return { expectReload, reopened };
  } finally {
    dispose?.();
    root.remove();
    graph.free();
  }
}

type Row = { row: string; format?: "md" | "org"; text: string; html?: string; blocks: unknown[] };
const li = (raw: string, ...children: unknown[]) => [raw, children];
const picture = (alt: string) => `![${alt}](https://images.example/static-rsc-4/a_B-c?purpose=inline)`;
const sampleTable = `| 1 | 2 |\n| --- | --- |\n| ${picture("Xi and Putin | CNA")} | Lorem ipsum. Ut enim |`;
const under = (body: string) => body.replace(/\n/g, "\n  ");
const savingsTable = "| Month | Savings |\n| --- | --- |\n| January | $250 |\n| February | $80 |";
const cells = (tag: string, ...values: string[]) => `<tr>${values.map(v => `<${tag}>${v}</${tag}>`).join("")}</tr>`;
const savingsRows = `${cells("td", "January", "$250")}${cells("td", "February", "$80")}`;
const savingsTsv = "Month\tSavings\nJanuary\t$250\nFebruary\t$80";
const fruit = [li("Apple"), li("Banana", li("Small"), li("Large")), li("Cherry")];
const word = (level: number, glyph: string, text: string) =>
  `<p class=MsoListParagraph style='mso-list:l0 level${level} lfo1'><span style='mso-list:Ignore'>${glyph}<span>&nbsp;&nbsp;&nbsp; </span></span>${text}</p>`;

// What a pasted text is after a save and a reopen, by the clipboard's source. The HTML of the browser rows is what
// Chromium wrote to the clipboard, without its style attributes; the Office and Google rows have the published shapes.
const rows: Row[] = [
  { row: "1: #1051 sample A", text: `\n- Lorem\n  Lorem\n- Lorem\n  \n  Lorem ipsum dolor sit amet,\n  \n  Lorem ipsum dolor sit amet,\n  ${under(sampleTable)}\n`,
    blocks: [li("Lorem\nLorem"), li(`Lorem\n\nLorem ipsum dolor sit amet,\n\nLorem ipsum dolor sit amet,\n${sampleTable}`)] },
  { row: "2: #1051 sample B", text: `\n- Lorem ipsum dolor sit amet\n  \n  Lorem ipsum dolor sit amet\n- Lorem ipsum dolor sit amet.\n  \n  🏁 Lorem ipsum dolor sit amet\n  \n  ${under(sampleTable)}\n`,
    blocks: [li("Lorem ipsum dolor sit amet\n\nLorem ipsum dolor sit amet"), li(`Lorem ipsum dolor sit amet.\n\n🏁 Lorem ipsum dolor sit amet\n\n${sampleTable}`)] },
  { row: "3: paragraphs under a bullet", text: "- A\n  B\n- C\n  \n  D\n  \n  E", blocks: [li("A\nB"), li("C\n\nD\n\nE")] },
  { row: "4: a table under a bullet", text: `- A\n  ${under(savingsTable)}`, blocks: [li(`A\n${savingsTable}`)] },
  { row: "5: an AI chat's bullets", text: "• Apple\n• Banana\n  ◦ Small\n  ◦ Large\n• Cherry", blocks: fruit },
  { row: "6: bullets under a heading line", text: "Shopping:\n• Apple\n• Banana", blocks: [li("Shopping:\n• Apple\n• Banana")] },
  { row: "7: plain lines", text: "Apple\nBanana\nCherry", blocks: [li("Apple\nBanana\nCherry")] },
  { row: "8: plain paragraphs", text: "First paragraph\nstill first\n\nSecond paragraph", blocks: [li("First paragraph\nstill first"), li("Second paragraph")] },
  { row: "9: a browser's list", text: "Apple\nBanana\nSmall\nLarge\nCherry",
    html: "<ul><li>Apple</li><li>Banana<ul><li>Small</li><li>Large</li></ul></li><li>Cherry</li></ul>", blocks: fruit },
  { row: "10: a browser's numbered list", text: "First\nSecond\nInner",
    html: "<ol><li>First</li><li>Second<ol><li>Inner</li></ol></li></ol>", blocks: [li("First"), li("Second", li("Inner"))] },
  { row: "11: paragraphs, a line break and a heading", text: "Para one line A\nline B\n\nPara two\n\nHeading\nAfter heading",
    html: "<p>Para one line A<br>line B</p><p>Para two</p><h2>Heading</h2><p>After heading</p>",
    blocks: [li("Para one line A\nline B\n\nPara two"), li("## Heading\n\nAfter heading")] },
  { row: "11b: paragraphs without a list or heading", text: "Para one line A\nline B\n\nPara two",
    html: "<p>Para one line A<br>line B</p><p>Para two</p>", blocks: [li("Para one line A\nline B"), li("Para two")] },
  { row: "12: a heading, text and a list", text: "Title\n\nIntro text.\n\nOne\nTwo\n\nOutro.",
    html: "<h1>Title</h1><p>Intro text.</p><ul><li>One</li><li>Two</li></ul><p>Outro.</p>",
    blocks: [li("# Title\n\nIntro text."), li("One"), li("Two\n\nOutro.")] },
  { row: "13: a browser's table", text: savingsTsv, html: `<table><thead>${cells("th", "Month", "Savings")}</thead><tbody>${savingsRows}</tbody></table>`, blocks: [li(savingsTable)] },
  { row: "14: a table without a header row", text: savingsTsv, html: `<table><tbody>${cells("td", "Month", "Savings")}${savingsRows}</tbody></table>`, blocks: [li(savingsTable)] },
  { row: "15: an Excel range", text: savingsTsv.replaceAll("\n", "\r\n") + "\r\n",
    html: `<html xmlns:x="urn:schemas-microsoft-com:office:excel"><head><style>td{mso-number-format:General}</style></head><body><table border=0 width=128 style='border-collapse:collapse'><!--StartFragment--><col width=64 span=2>${cells("td", "Month", "Savings")}${savingsRows}<!--EndFragment--></table></body></html>`, blocks: [li(savingsTable)] },
  { row: "16: a Google Sheets range", text: savingsTsv,
    html: `<google-sheets-html-origin><style type="text/css"><!--td {border: 1px solid #cccccc;}--></style><table dir="ltr" data-sheets-root="1"><colgroup><col width="100"/><col width="100"/></colgroup><tbody>${cells("td", "Month", "Savings")}${savingsRows}</tbody></table>`, blocks: [li(savingsTable)] },
  { row: "16b: a merged title, a cell of two lines and an empty cell", text: "Savings\nJanuary first\t$250\n\t$80",
    html: `<table><tr><td colspan=2>Savings</td></tr>${cells("td", "January<br>first", "$250")}${cells("td", "", "$80")}</table>`,
    blocks: [li("| Savings |  |\n| --- | --- |\n| January first | $250 |\n|  | $80 |")] },
  { row: "17: tab-separated text alone", text: savingsTsv, blocks: [li(savingsTsv)] },
  { row: "18: a Word list", text: "•\tApple\r\no\tSmall\r\n•\tCherry\r\n", html: `<html><body>${word(1, "·", "Apple")}${word(2, "o", "Small")}${word(1, "·", "Cherry")}</body></html>`,
    blocks: ["·\u00a0\u00a0\u00a0 Apple", "o\u00a0\u00a0\u00a0 Small", "·\u00a0\u00a0\u00a0 Cherry"].map(raw => li(raw)) },
  { row: "19: a Word list as text", text: "•\tApple\r\no\tSmall\r\n•\tCherry", blocks: [li("•\tApple\no\tSmall\n•\tCherry")] },
  { row: "20: Word paragraphs", text: "First paragraph line\r\n\r\nSecond paragraph\r\n",
    html: "<html><body><p class=MsoNormal>First paragraph line<o:p></o:p></p><p class=MsoNormal>Second paragraph<o:p></o:p></p></body></html>", blocks: [li("First paragraph line"), li("Second paragraph")] },
  { row: "21: a Google Docs list", text: "Apple\nSmall\nCherry",
    html: `<meta charset="utf-8"><b style="font-weight:normal;" id="docs-internal-guid-1"><ul><li dir="ltr"><p dir="ltr"><span>Apple</span></p></li><ul><li dir="ltr"><p dir="ltr"><span>Small</span></p></li></ul><li dir="ltr"><p dir="ltr"><span>Cherry</span></p></li></ul></b>`,
    blocks: [li("Apple", li("Small")), li("Cherry")] },
  { row: "22: Logseq's block copy", text: "- Parent\n\t- Child\n\t  with second line\n- Sibling\n  collapsed:: true\n\t- Hidden",
    blocks: [li("Parent", li("Child\nwith second line")), li("Sibling\ncollapsed:: true", li("Hidden"))] },
  { row: "23: an Obsidian list", text: "- Apple\n\t- Small\n- Cherry", blocks: [li("Apple", li("Small")), li("Cherry")] },
  { row: "24: an Obsidian numbered list", text: "1. First\n2. Second\n\t1. Inner", blocks: [li("1. First\n2. Second\n\t1. Inner")] },
  { row: "25: Markdown headings with text", text: "# Title\nIntro line\n\n## Part\nBody text", blocks: [li("# Title\nIntro line"), li("## Part\nBody text")] },
  { row: "26: a table without outer pipes", text: "Month | Savings\n--- | ---\nJanuary | $250", blocks: [li("Month | Savings\n--- | ---\nJanuary | $250")] },
  { row: "27: a Markdown table", text: savingsTable, blocks: [li(savingsTable)] },
  { row: "28: text before the first bullet", text: "Intro\n- a\n- b", blocks: [li("Intro"), li("a"), li("b")] },
  { row: "29: a list of stars", text: "* a\n* b\n  * c", blocks: [li("a"), li("b", li("c"))] },
  { row: "30: an Org outline", format: "org", text: "* A\nbody\n\nmore body\n* B", blocks: [li("A\nbody\n\nmore body"), li("B")] },
  { row: "31: an Org table", format: "org", text: "* A\n| 1 | 2 |\n|---+---|\n| x | y |\n* B", blocks: [li("A\n| 1 | 2 |\n|---+---|\n| x | y |"), li("B")] },
  { row: "32: bullets into Org", format: "org", text: "• Apple\n• Banana\n  ◦ Small\n  ◦ Large\n• Cherry", blocks: fruit },
  { row: "33: plain paragraphs into Org", format: "org", text: "First\n\nSecond", blocks: [li("First"), li("Second")] },
  { row: "a browser's list into Org", format: "org", text: "Apple\nBanana", html: "<ul><li><b>Apple</b></li><li><a href='https://example.com'>Banana</a></li></ul>",
    blocks: [li("*Apple*"), li("[[https://example.com][Banana]]")] },
  { row: "two line breaks part two paragraphs", text: "First\n\nSecond\nthird", html: "<span><b>First<br><br>Second</b><br>third</span>", blocks: [li("**First**"), li("**Second**\nthird")] },
  { row: "line breaks at a paragraph's edge", text: "First\n\nSecond", html: "<h2>First<br></h2><p>Second<br></p>", blocks: [li("## First\n\nSecond")] },
  { row: "line breaks in a list item, a heading and a quote", text: "A\n\nB\nH\n\nI\nQ\n\nR", html: "<ul><li>A<br><br>B<br></li></ul><h2>H<br><br>I</h2><blockquote>Q<br><br>R</blockquote>",
    blocks: [li("A\n\nB"), li("## H\n\nI\n\n> Q\n> \n> R")] },
  { row: "line breaks in a code block", text: "a\n\nb", html: "<pre><code>a<br><br>b</code></pre>", blocks: [li("```\na\n\nb\n```")] },
  { row: "a merged cell over rows", text: "Fruit\t1\n\t2\nNut\t3", html: `<table><tr><td rowspan=2>Fruit</td><td>1</td></tr>${cells("td", "2")}${cells("td", "Nut", "3")}</table>`,
    blocks: [li("| Fruit | 1 |\n| --- | --- |\n|  | 2 |\n| Nut | 3 |")] },
  { row: "merged cells over rows and columns, a covered row and a short first row", text: "T\na\tb\tc\nd\ne",
    html: `<table><tr><td>T</td></tr><tr><td>a</td><td rowspan=3 colspan=2>b</td><td>c</td></tr><tr><td rowspan=2>d</td><td>e</td></tr><tr></tr></table>`,
    blocks: [li("| T |  |  |\n| --- | --- | --- |\n| a | b | c |\n| d |  | e |\n|  |  |  |")] },
  { row: "a merged cell ends with its part of the table", text: "H\tI\na\tb", html: `<table><thead><tr><th rowspan=5>H</th><th>I</th></tr></thead><tbody>${cells("td", "a", "b")}</tbody></table>`,
    blocks: [li("| H | I |\n| --- | --- |\n| a | b |")] },
  { row: "pipes in cells", text: "N|M\tV\nA | B\t42\nx || y\tT|S https://e.x/a%7Cb\nP|Q\tz",
    html: `<table>${cells("td", "N|M", "V")}${cells("td", "A | B", "42")}${cells("td", "<code>x || y</code>", "<a href='https://e.x/a|b'>T|S</a>")}${cells("td", "<img src='https://e.x/p|q' alt='P|Q'>", "<pre><code>z</code></pre>")}</table>`,
    blocks: [li("| N\\vert{}M | V |\n| --- | --- |\n| A \\vert{} B | 42 |\n| `x `\\vert{}\\vert{}` y` | T\\vert{}S [https://e.x/a%7Cb](https://e.x/a%7Cb) |\n| ![P\\vert{}Q](https://e.x/p%7Cq) | `z` |")] },
  { row: "an empty line between paragraphs under a heading and in a list", text: "H\na\n\nb\nc\n\nd\ne",
    html: "<h2>H</h2><br><div>a</div><div><br></div><div>b</div><ul><li>c<br><br><p></p><br><p>d</p></li><li>e</li></ul>", blocks: [li("## H\n\na\n\nb"), li("c\n\nd"), li("e")] },
  { row: "line breaks in inline code", text: "a b\nk x - y", html: "<p><code>a<br><br>b</code></p><ul><li>k <code>x<br>- y</code></li></ul>", blocks: [li("`a b`"), li("k `x - y`")] },
  { row: "a footer wider than the table, written before the rows", text: "a\tb\nc\td\nend",
    html: `<table><tfoot><tr><td colspan="100">end</td></tr></tfoot><tbody>${cells("td", "a", "b")}${cells("td", "c", "d")}</tbody></table>`, blocks: [li("| a | b |\n| --- | --- |\n| c | d |\n| end |  |")] },
  { row: "a backslash before a pipe in a cell", text: "foo\\|bar\tx\\|y\na\\|b\tz", html: `<table>${cells("td", "foo\\|bar", "<b>x\\|y</b>")}${cells("td", "<code>a\\|b</code>", "z")}</table>`,
    blocks: [li("| foo\\ \\vert{}bar | **x**\\ \\vert{}**y** |\n| --- | --- |\n| `a\\`\\vert{}`b` | z |")] },
  { row: "links whose label holds a pipe", text: "Logo | Site https://e.x/u\t| https://e.x/d", html: `<table>${cells("td", "<a href='https://e.x/u'><img src='https://e.x/s' alt='Logo | Site'></a>", "<a href='https://e.x/d'>|</a>")}</table>`,
    blocks: [li("| ![Logo \\vert{} Site](https://e.x/s) [https://e.x/u](https://e.x/u) | \\vert{} [https://e.x/d](https://e.x/d) |\n| --- | --- |")] },
  { row: "code in cells", text: 'printf("a  b") x\ty\na  b c\t``d` e', html: `<table>${cells("td", '<pre><code>printf("a  b")\nx</code></pre>', "<pre>\ty</pre>")}${cells("td", "<code>a  b</code><code> c</code>", "<code>``d` e</code>")}</table>`,
    blocks: [li('| `printf("a  b") x` | `\ty` |\n| --- | --- |\n| `a  b c` | ``` ``d` e ``` |')] },
  { row: "code of several parts", text: "a\n\n\n\nb\nc\nd", html: "<pre>a<span>\n\n\n\n</span>b</pre><pre><code>c</code>\n<code>d</code></pre>", blocks: [li("a"), li("b"), li("```\nc\nd\n```")] },
  { row: "a table inside a cell", text: "a\tb\tc", html: `<table><tr><td><table>${cells("td", "a", "b")}</table></td><td>c</td></tr></table>`, blocks: [li("| a b | c |\n| --- | --- |")] },
  { row: "a Google Docs selection from a sub-item on", text: "a\na2\nb", html: "<b style='font-weight:normal'><ul><ul><li>a</li><li>a2</li></ul><li>b</li></ul></b>", blocks: [li("a"), li("a2"), li("b")] },
  { row: "a list from a third level on", text: "a\nb\nb2\nc", html: "<ul><ul><ul><li>a</li></ul><li>b</li><li>b2</li></ul><li>c</li></ul>", blocks: [li("a"), li("b"), li("b2"), li("c")] },
  // The 3 December attempt was held on these two. The first is how Tine reads the same page file.
  { row: "F2: a heading under a bullet", text: "- Parent\n  ## Heading\n- Next", blocks: [li("Parent", li("  ## Heading")), li("Next")] },
  { row: "F9: a flush-left fence under a bullet", text: "- Example\n\n```python\nif ready:\n  run()\n```\n- Next", blocks: [li("Example\n\n```python\nif ready:\nrun()\n```"), li("Next")] },
];

it.each(rows.flatMap(row => ["\n", "\r\n"].map(eol => ({ ...row, eol: JSON.stringify(eol), text: row.text.replace(/\r?\n/g, eol) }))))(
  "a paste is these blocks after a save and reopen, row $row ($eol)", async ({ format = "md", text, html, blocks }) => {
    const { reopened } = await pasteIntoEmptyBlock(format, text, html);
    expect(reopened().blocks).toEqual(blocks);
    // Nothing of the clipboard's text is lost: list and heading markers, quote and code marks, table rules and a link's address aside.
    const words = (value: string) => value.replace(/\[\[[^\]]*\]\[([^\]]*)\]\]/g, "$1")
      .replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1").replace(/\\vert\{\}|[\s|·•◦▪‣*#>`-]/g, "");
    expect(words(reopened().text)).toBe(words(text));
  });

// Text of its own lines never joins the line at the caret: it is a block after the one that was typed in.
it.each([
  ["a table", `<table>${cells("td", "a", "b")}</table>`, "a\tb", "| a | b |\n| --- | --- |"],
  ["a code block", "<pre><code>- literal\n- another</code></pre>", "- literal\n- another", "```\n- literal\n- another\n```"],
  ["a quote", "<blockquote>said</blockquote>", "said", "> said"],
  ["a rule", "<hr>", "\n", "---"],
])("pastes %s into a line of text as its own block", async (_kind, html, text, raw) => {
  for (const [draft, typed] of [["See:^", "See:"], ["See ^ below", "See  below"]]) {
    const { reopened } = await pasteIntoEmptyBlock("md", text, html, { draft });
    expect(reopened().blocks).toEqual([li(typed), li(raw)]);
    resetStore();
    vi.restoreAllMocks();
  }
});

it.each([
  ["row 34: Ctrl+Shift+V", "^", true, "- Apple\n- Banana"],
  ["row 35: a code fence", "Code\n```\n^\n```", false, "Code\n```\n- Apple\n- Banana\n```"],
  ["row 35: display math", "Math\n$$\n^\n$$", false, "Math\n$$\n- Apple\n- Banana\n$$"],
])("inserts the clipboard's text as it is: %s", async (_row, draft, plain, raw) => {
  const { reopened } = await pasteIntoEmptyBlock("md", "- Apple\n- Banana", "<ul><li>Apple</li><li>Banana</li></ul>", { draft, plain });
  const { text, blocks } = reopened();
  expect(text).toBe(`- ${raw.replace(/\n/g, "\n  ")}\n`);
  if (!plain) expect(blocks).toEqual([[raw, []]]);
});

const captureStarCases = [
  ["Intro", "** second"],
  ["Intro", "****\tsecond"],
  ["Intro", "***"],
  ...[["> quote"], ["```text", "```"], ["~~~text", "~~~"], ["$$", "$$"],
    ["#+BEGIN_SRC", "#+END_SRC"], ["#+BEGIN_EXAMPLE", "#+END_EXAMPLE"],
    ["#+BEGIN_QUOTE", "#+END_QUOTE"], ["\\begin{align}", "\\end{align}"], ["<div>", "</div>"],
  ].map(([open, close]) => ["Intro", `** ${open}`, "*** literal", ...(close ? [close] : [])]),
];

it.each(captureStarCases.map((lines, index) => ({
  route: (["page", "today", "share"] as const)[index % 3], lines,
})))("captures literal stars into Org via $route ($lines)", async ({ route, lines }) => {
  const day = String(localDayKey()).replace(/^(\d{4})(\d{2})(\d{2})$/, "$1_$2_$3");
  const path = route === "page" ? "pages/Inbox.org" : `journals/${day}.org`;
  const { graph, page, expectReload } = await openDiskPage(path, "* Earlier\n");
  try {
    const markdown = lines.join("\n");
    const saved = route === "page" ? await captureToPage(page.name, markdown)
      : route === "today" ? await appendToTodayJournal(markdown)
      : await appendToSelectedJournalDay((await admitJournalDay(localDayKey(), () => true, "Nothing was captured into it."))!, markdown, async () => true);
    expect(saved).toBe(true);
    const body = lines.at(-1) === "```" ? [lines[1], lines.slice(2).join("\n")] : lines.slice(1);
    const roots = ["Earlier", "Intro", ...body];
    expectReload(roots.map(raw => `* ${raw}\n`).join(""), roots.map(raw => [raw, []]));
  } finally { graph.free(); }
});

it("keeps indented stars and literal source in the Org capture's original grouping", async () => {
  const { graph, page, expectReload } = await openDiskPage("pages/Inbox.org", "* Earlier\n");
  const raw = "Intro\n  ** indented\n#+BEGIN_SRC\n** code\n#+END_SRC";
  try {
    expect(await captureToPage(page.name, raw)).toBe(true);
    const literal = "#+BEGIN_SRC\n** code\n#+END_SRC";
    expectReload(`* Earlier\n* Intro\n** ** indented\n* ${literal}\n`,
      [["Earlier", []], ["Intro", [["** indented", []]]], [literal, []]]);
  } finally { graph.free(); }
});

// Under a bullet a line is the bullet's text, in a capture as in a paste, and Org reads such a line as a headline.
it("reads a captured star line under a bullet as an Org headline after a reopen", async () => {
  const { graph, page, expectReload } = await openDiskPage("pages/Inbox.org", "* Earlier\n");
  try {
    expect(await captureToPage(page.name, "- Parent\n** literal stars\n  - Child")).toBe(true);
    expectReload("* Earlier\n* Parent\n** literal stars\n** Child\n",
      [["Earlier", []], ["Parent", [["literal stars", []], ["Child", []]]]]);
  } finally { graph.free(); }
});

it("takes a clipboard snapshot only for copy", () => {
  let snapshots = 0;
  const clip = editorClipboard({
    snapshot: () => { snapshots++; return { from: 0, to: 1, text: "a", hasFocus: true }; },
  } as EditorClipboardAdapter);
  const event = (key: string, ctrlKey = false, altKey = false, shiftKey = false) =>
    new KeyboardEvent("keydown", { key, ctrlKey, altKey, shiftKey }) as EditorOriginalKey;
  for (const e of [event("x"), event("c"), event("ArrowRight"), event("c", true, true), event("c", true, false, true)])
    expect(clip.keydown(e)).toBe(false);
  const ordinary = snapshots;
  expect(clip.keydown(event("c", true))).toBe(false);
  clip.dispose();
  expect([ordinary, snapshots - ordinary]).toEqual([0, 1]);
});
