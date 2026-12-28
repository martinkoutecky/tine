import { afterEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import { loadBrowserCore } from "../interface/browserCore";
import { Block, CaptureCtx, type CaptureApi } from "../render/BlockView";
import { appendToTodayJournal, blockSubtreeMarkdown, captureToPage, flushPage, loadFeed, loadedPage, node, resetStore } from "../document";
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
/** The page as it stands in the window. */
const shownBlocks = (name: string) => loadedPage(name)!.roots.map(function block(id): unknown[] { return [node(id).raw, node(id).children.map(block)]; });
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
    file: "* ## Intro\n* ** second\n", blocks: [["## Intro", []], ["** second", []]],
  },
  {
    kind: "HTML preamble and literal star lines into Org", format: "org", text: "Intro\n** > quote\n*** literal",
    html: "<h2>Intro</h2><div>** &gt; quote<br>*** literal</div>",
    file: "* ## Intro\n* ** > quote\n* *** literal\n", blocks: [["## Intro", []], ["** > quote", []], ["*** literal", []]],
  },
  ...literalCases,
] as const)("pastes, saves and reloads $kind", async ({ format, text, html, file, blocks }) => {
  const { expectReload } = await pasteIntoEmptyBlock(format, text, html);
  expectReload(file, blocks);
});

/** One paste through the mounted editor into an empty block (or at the `^` in `draft`), saved by the page's own writer. */
async function pasteIntoEmptyBlock(format: "md" | "org", text: string, html = "", { draft = "^", plain = false, capture = null as CaptureApi | null } = {}) {
  const { graph, page, expectReload, reopened } = await openDiskPage(`pages/Clipboard.${format}`, format === "md" ? "- Placeholder\n" : "* Placeholder\n");
  const root = document.createElement("div");
  document.body.append(root);
  let dispose: (() => void) | undefined;
  try {
    const id = page.blocks[0].id;
    startEditing(id, 0);
    dispose = render(() => <CaptureCtx.Provider value={capture}><Block id={id} /></CaptureCtx.Provider>, root);
    const editor = editorIn(root);
    editor.input(draft.replace("^", ""), draft.indexOf("^"));
    if (plain) editor.keydown({ key: "v", code: "KeyV", ctrlKey: true, shiftKey: true });
    if (!editor.paste({ text, html }).defaultPrevented) editor.input(text, text.length, { inputType: "insertFromPaste" });
    const shown = shownBlocks(page.name);
    /** What Quick Capture files (`scratchMarkdown`). */
    const submitted = loadedPage(page.name)!.roots.map(id => blockSubtreeMarkdown(id)).join("\n");
    expect(await flushPage(page.name)).toBe(true);
    return { expectReload, reopened, shown, submitted };
  } finally {
    dispose?.();
    root.remove();
    graph.free();
  }
}

type Row = { row: string; format?: "md" | "org"; text: string; blocks: unknown[] };
const li = (raw: string, ...children: unknown[]) => [raw, children];
const picture = (alt: string) => `![${alt}](https://images.example/static-rsc-4/a_B-c?purpose=inline)`;
const sampleTable = `| 1 | 2 |\n| --- | --- |\n| ${picture("Xi and Putin | CNA")} | Lorem ipsum. Ut enim |`;
const under = (body: string) => body.replace(/\n/g, "\n  ");
const savingsTable = "| Month | Savings |\n| --- | --- |\n| January | $250 |\n| February | $80 |";
const savingsTsv = "Month\tSavings\nJanuary\t$250\nFebruary\t$80";
const fruit = [li("Apple"), li("Banana", li("Small"), li("Large")), li("Cherry")];

// What a pasted plain text is after a save and a reopen, by the clipboard's source.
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
  { row: "17: tab-separated text alone", text: savingsTsv, blocks: [li(savingsTsv)] },
  { row: "19: a Word list as text", text: "•\tApple\r\no\tSmall\r\n•\tCherry", blocks: [li("•\tApple\no\tSmall\n•\tCherry")] },
  { row: "20: Word paragraphs", text: "First paragraph line\r\n\r\nSecond paragraph\r\n", blocks: [li("First paragraph line"), li("Second paragraph")] },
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
  { row: "F2: a heading under a bullet", text: "- Parent\n  ## Heading\n- Next", blocks: [li("Parent", li("  ## Heading")), li("Next")] },
  { row: "F9: a flush-left fence under a bullet", text: "- Example\n\n```python\nif ready:\n  run()\n```\n- Next", blocks: [li("Example\n\n```python\nif ready:\nrun()\n```"), li("Next")] },
];

/** The text without space and list and heading markers: what a paste may not lose. */
const words = (value: string) => value.replace(/[\s•◦▪‣*#+-]/g, "");

it.each(rows.flatMap(row => ["\n", "\r\n"].map(eol => ({ ...row, eol: JSON.stringify(eol), text: row.text.replace(/\r?\n/g, eol) }))))(
  "a paste is these blocks after a save and reopen, row $row ($eol)", async ({ format = "md", text, blocks }) => {
    const { reopened } = await pasteIntoEmptyBlock(format, text);
    expect(reopened().blocks).toEqual(blocks);
    expect(words(reopened().text)).toBe(words(text));
  });

const LINES = ["", "text", "  body", "- a", "  - b", "\t- c", "# H", "  ## Sub", "* s", "** t", "+ p", "• x", "  ◦ y", "1. n", "| a | b |", "k:: v", "```\n- code\n```", "#+BEGIN_SRC\n* h\n#+END_SRC"];
/** Made-up texts of two to six lines. Without a `> ` line: in an Org file the parser reads the next headline as part of
 *  such a quote, however the text came there. And with text other than a property on the first line that has any: a
 *  page's first block of properties alone is the page's properties after a reopen, and a blank page has no block. And without a
 *  literal block or heading together with a `+`, `*` or `1.` item: the parser reads those after such an item otherwise
 *  inside a bullet than at the page's edge, however the block came there. */
function madeUpTexts(count: number): string[] {
  let seed = 7;
  const pick = (n: number) => { seed = (seed * 1664525 + 1013904223) >>> 0; return Math.floor(seed / 2 ** 32 * n); };
  return Array.from({ length: count }, (_, i) => Array.from({ length: 2 + pick(5) }, () => LINES[pick(LINES.length)]).join(i % 2 ? "\r\n" : "\n"))
    .filter(text => /^\s*(?!k::)\S/.test(text) && !(/^(\+|\*|1\.) /m.test(text) && /```|#\+BEGIN|^ *#+ /m.test(text)));
}

it.each(["md", "org"] as const)("a paste shows the blocks a reopened page has and loses no text, in %s", async (format) => {
  // Blank lines at a block's end are the file's layout.
  const trimmed = (blocks: unknown[]): unknown[] => (blocks as [string, unknown[]][]).map(([raw, children]) => [raw.trimEnd(), trimmed(children)]);
  for (const text of madeUpTexts(300)) {
    const { reopened, shown } = await pasteIntoEmptyBlock(format, text);
    const saved = reopened();
    expect(trimmed(shown), JSON.stringify(text)).toEqual(trimmed(saved.blocks));
    expect(words(saved.text), JSON.stringify(text)).toBe(words(text));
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

const captureWindow: CaptureApi = { submit() {}, cancel() {}, enterFiles: () => false, quickSwitch: async () => [] };

// The submit reads the window's outline from text again, so a paste there makes the blocks that reading makes.
it.each([
  ["Intro:\n\n* a\n* b", [li("Intro:"), li("a"), li("b")]],
  ["- A\n\nB", [li("A"), li("B")]],
  ["Para1\n\nPara2\n- a", [li("Para1"), li("Para2"), li("a")]],
  ["# Title\n\nBody text", [li("# Title"), li("Body text")]],
  ["# H\n1. one", [li("# H"), li("one")]],
  ["• Apple\n• Banana", [li("• Apple\n• Banana")]],
] as [string, unknown[]][])("Quick Capture files the blocks its window shows for the paste %j", async (text, blocks) => {
  const { shown, submitted } = await pasteIntoEmptyBlock("md", text, "", { capture: captureWindow });
  expect(shown).toEqual(blocks);
  resetStore();
  vi.restoreAllMocks();
  const { graph, page, reopened } = await openDiskPage("pages/Inbox.md", "- Earlier\n");
  try {
    expect(await captureToPage(page.name, submitted)).toBe(true);
    expect(reopened().blocks).toEqual([li("Earlier"), ...blocks]);
  } finally { graph.free(); }
});

const captureStarCases = [
  ["Intro", "** second"],
  ["- Intro", "** second"],
  ["Intro", "****\tsecond"],
  ["- Intro", "***"],
  ...[["> quote"], ["```text", "```"], ["~~~text", "~~~"], ["$$", "$$"],
    ["#+BEGIN_SRC", "#+END_SRC"], ["#+BEGIN_EXAMPLE", "#+END_EXAMPLE"],
    ["#+BEGIN_QUOTE", "#+END_QUOTE"], ["\\begin{align}", "\\end{align}"], ["<div>", "</div>"],
  ].map(([open, close]) => ["- Intro", `** ${open}`, "*** literal", ...(close ? [close] : [])]),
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

it("keeps a captured star line and its following child in Org", async () => {
  const { graph, page, expectReload } = await openDiskPage("pages/Inbox.org", "* Earlier\n");
  try {
    expect(await captureToPage(page.name, "- Parent\n** literal stars\n  - Child")).toBe(true);
    expectReload("* Earlier\n* Parent\n* ** literal stars\n** Child\n",
      [["Earlier", []], ["Parent", []], ["** literal stars", [["Child", []]]]]);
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
