import { afterEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../backend";
import { loadBrowserCore } from "../browserCore";
import { Block } from "../components/Block";
import { flushPage, loadFeed, resetStore } from "../document";
import { bindTestHost } from "../document/host/wiring.test.support";
import { installDiskHost } from "../diskHost.test.support";
import { startEditing } from "../editorController";
import { setGraphMeta } from "../graphSession";
import { editorIn } from "../tests/editorDriver";
import type { BlockDto, PageDto } from "../types";

const shape = (blocks: BlockDto[]): unknown[] => blocks.map(b => [b.raw, shape(b.children)]);

afterEach(() => {
  resetStore();
  setGraphMeta(null);
  vi.restoreAllMocks();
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
] as const)("pastes, saves and reloads $kind", async ({ format, text, html, file, blocks }) => {
  const { BrowserGraph } = await loadBrowserCore();
  const path = `pages/Clipboard.${format}`;
  const bytes = (value: string) => new TextEncoder().encode(value);
  const graph = new BrowserGraph([path], [bytes(format === "md" ? "- Placeholder\n" : "* Placeholder\n")], '{"editable":true}');
  const read = (disk: InstanceType<typeof BrowserGraph>): PageDto => JSON.parse(disk.get_page_by_path_json(path)).page;
  const page = { ...read(graph), rev: "1" };
  let written: string | undefined;
  const root = document.createElement("div");
  document.body.append(root);
  let dispose: (() => void) | undefined;
  try {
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
    const id = page.blocks[0].id;
    startEditing(id, 0);
    dispose = render(() => <Block id={id} />, root);
    const editor = editorIn(root);
    editor.input("");
    if (!editor.paste({ text, html }).defaultPrevented) editor.input(text, text.length, { inputType: "insertFromPaste" });
    expect(await flushPage(page.name)).toBe(true);
    expect(written).toBe(file);
    const reloaded = new BrowserGraph([path], [bytes(written!)]);
    try {
      expect(shape(read(reloaded).blocks)).toEqual(blocks);
    } finally { reloaded.free(); }
  } finally {
    dispose?.();
    root.remove();
    graph.free();
  }
});
