import { afterEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../backend";
import { loadBrowserCore } from "../browserCore";
import { Block } from "../components/Block";
import { appendToJournalDay, appendToTodayJournal, captureToPage, flushPage, loadFeed, loadRoutedPage, resetStore } from "../document";
import { bindTestHost } from "../document/host/wiring.test.support";
import { installDiskHost } from "../diskHost.test.support";
import { startEditing } from "../editorController";
import { setGraphMeta } from "../graphSession";
import { localDayKey } from "../journal";
import { copySheetSelection, sheetSelectionText, splatStructuralSheetSelection } from "../sheet/mutations";
import { editorIn } from "../tests/editorDriver";
import type { BlockDto, PageDto, PageRead } from "../types";

const shape = (blocks: BlockDto[]): unknown[] => blocks.map(b => [b.raw, shape(b.children)]);
const bytes = (value: string) => new TextEncoder().encode(value);

async function openDiskPage(path: string, initial: string) {
  const { BrowserGraph } = await loadBrowserCore();
  const graph = new BrowserGraph([path], [bytes(initial)], '{"editable":true}');
  const read = (disk: InstanceType<typeof BrowserGraph>): PageRead => JSON.parse(disk.get_page_by_path_json(path)).page;
  const page = { ...read(graph), rev: "1" };
  let written: string | undefined;
  vi.spyOn(backend(), "getPage").mockImplementation(async (name) => name === page.name ? page : null);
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

const literalCases = [
  ["dash and flush backticks", "-", "```python", "```", "", "  ", ""],
  ["plus and shallow tilde fence", "+", "~~~python", "~~~", " ", "  ", " "],
  ["star and tabbed code", "*", "```python", "```", "", "\t", ""],
  ["numbered source directive", "1.", "#+BEGIN_SRC python", "#+END_SRC", " ", "  ", " "],
  ["numbered example directive", "2)", "#+BEGIN_EXAMPLE", "#+END_EXAMPLE", "", "\t", ""],
  ["dash and display math", "-", "$$", "$$", "", "  ", ""],
  ["outdented payload", "-", "```python", "```", "  ", "  ", ""],
  ["native body layout", "-", "```python", "```", "  ", "  ", "  "],
].map(([kind, marker, open, close, openerIndent, codeIndent, base]) => {
  const literal = [openerIndent + open, base + "if ready:", base + codeIndent + "run()", openerIndent + close];
  const raw = ["Example", "", ...literal.map(line => line.slice(base.length))];
  return {
    kind, format: "md" as const, text: [`${marker} Example`, "", ...literal, "- Next"].join("\n"), html: "",
    file: ["- Example", "", ...raw.slice(2).map(line => "  " + line), "- Next", ""].join("\n"),
    blocks: [[raw.join("\n"), []], ["Next", []]],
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
    kind: "Markdown body lines", format: "md", text: "- Parent\nDetails\n- Sibling", html: "",
    file: "- Parent\n  Details\n- Sibling\n", blocks: [["Parent\nDetails", []], ["Sibling", []]],
  },
  {
    kind: "Org body list", format: "org", text: "* Parent\n- List item\n* Sibling", html: "",
    file: "* Parent\n- List item\n* Sibling\n", blocks: [["Parent\n- List item", []], ["Sibling", []]],
  },
  {
    kind: "HTML with literal stars into Org", format: "org", text: "Intro\n** second\nNext",
    html: "<ul><li>Intro<br>** second</li><li>Next</li></ul>",
    file: "* Intro\n* ** second\n* Next\n", blocks: [["Intro", []], ["** second", []], ["Next", []]],
  },
  ...literalCases,
] as const)("pastes, saves and reloads $kind", async ({ format, text, html, file, blocks }) => {
  const path = `pages/Clipboard.${format}`;
  const { graph, page, expectReload } = await openDiskPage(path, format === "md" ? "- Placeholder\n" : "* Placeholder\n");
  const root = document.createElement("div");
  document.body.append(root);
  let dispose: (() => void) | undefined;
  try {
    const id = page.blocks[0].id;
    startEditing(id, 0);
    dispose = render(() => <Block id={id} />, root);
    const editor = editorIn(root);
    editor.input("");
    if (!editor.paste({ text, html }).defaultPrevented) editor.input(text, text.length, { inputType: "insertFromPaste" });
    expect(await flushPage(page.name)).toBe(true);
    expectReload(file, blocks);
  } finally {
    dispose?.();
    root.remove();
    graph.free();
  }
});

it.each([
  { route: "page", prefix: "", line: "** second" },
  { route: "page", prefix: "- ", line: "** second" },
  { route: "today", prefix: "", line: "****\tsecond" },
  { route: "share", prefix: "- ", line: "***" },
] as const)("captures literal stars into Org via $route ($prefix / $line)", async ({ route, prefix, line }) => {
  const day = String(localDayKey()).replace(/^(\d{4})(\d{2})(\d{2})$/, "$1_$2_$3");
  const path = route === "page" ? "pages/Inbox.org" : `journals/${day}.org`;
  const { graph, page, expectReload } = await openDiskPage(path, "* Earlier\n");
  try {
    const markdown = `${prefix}Intro\n${line}`;
    const saved = route === "page" ? await captureToPage(page.name, markdown)
      : route === "today" ? await appendToTodayJournal(markdown)
      : await appendToJournalDay(page.name, markdown, async () => true);
    expect(saved).toBe(true);
    expectReload(`* Earlier\n* Intro\n* ${line}\n`, [["Earlier", []], ["Intro", []], [line, []]]);
  } finally { graph.free(); }
});

it("keeps indented stars and literal source in one captured Org block", async () => {
  const { graph, page, expectReload } = await openDiskPage("pages/Inbox.org", "* Earlier\n");
  const raw = "Intro\n  ** indented\n#+BEGIN_SRC\n** code\n#+END_SRC";
  try {
    expect(await captureToPage(page.name, raw)).toBe(true);
    expectReload(`* Earlier\n* ${raw}\n`, [["Earlier", []], [raw, []]]);
  } finally { graph.free(); }
});

it("keeps a captured Org fragment before the source block's children", async () => {
  const { graph, page, expectReload } = await openDiskPage("pages/Inbox.org", "* Earlier\n");
  try {
    expect(await captureToPage(page.name, "- Parent\n** literal stars\n  - Child")).toBe(true);
    expectReload("* Earlier\n* Parent\n** ** literal stars\n** Child\n",
      [["Earlier", []], ["Parent", [["** literal stars", []], ["Child", []]]]]);
  } finally { graph.free(); }
});

it("keeps literal stars and column positions when a Markdown sheet is pasted into Org", async () => {
  const { graph, page, expectReload } = await openDiskPage(
    "pages/Clipboard.org", "* Target\n:PROPERTIES:\n:tine.view: grid\n:END:\n**\n*** Old first\n*** Old second\n",
  );
  const sourcePath = "pages/Source.md";
  const { BrowserGraph } = await loadBrowserCore();
  const source = new BrowserGraph([sourcePath], [bytes("- Source\n  tine.view:: grid\n\t-\n\t\t- First\n\t\t  ** second\n\t\t- Neighbor\n")]);
  try {
    const sourcePage: PageDto = JSON.parse(source.get_page_by_path_json(sourcePath)).page;
    expect(loadRoutedPage(sourcePage)).toBeNull();
    vi.spyOn(backend(), "writeRich").mockResolvedValue();
    const selection = {
      kind: "range", gridId: sourcePage.blocks[0].id, anchor: { row: 0, col: 0 }, focus: { row: 0, col: 1 },
    } as const;
    const { text } = sheetSelectionText(selection);
    await copySheetSelection(selection);
    expect(splatStructuralSheetSelection({ kind: "cell", gridId: page.blocks[0].id, row: 0, col: 0 }, text))
      .toMatchObject({ kind: "range", focus: { row: 0, col: 1 } });
    expect(await flushPage(page.name)).toBe(true);
    const root = "Target\n:PROPERTIES:\n:tine.view: grid\n:END:";
    expectReload(`* ${root}\n**\n*** First\n**** ** second\n*** Neighbor\n`,
      [[root, [["", [["First", [["** second", []]]], ["Neighbor", []]]]]]]);
  } finally {
    source.free();
    graph.free();
  }
});
