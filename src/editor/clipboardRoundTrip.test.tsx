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
  const raw = literal.join("\n");
  const [opener, ...body] = literal;
  const nesting = openerIndent ? "\t" : "";
  return {
    kind, format: "md" as const, text: [`${marker} Example`, "", ...literal, "- Next"].join("\n"), html: "",
    file: ["- Example", `${nesting}- ${opener}`, ...body.map(line => `${nesting}  ${line}`), "- Next", ""].join("\n"),
    blocks: openerIndent ? [["Example", [[raw, []]]], ["Next", []]] : [["Example", []], [raw, []], ["Next", []]],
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
