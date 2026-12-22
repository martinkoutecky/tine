// Margin dialogue (vision §3.7): right-clicking words selected in a block's
// rendered text offers "Comment on selection" in the block menu, the same
// comment as Ctrl/Cmd+R. The editor keeps its native menu; nothing is offered
// without a selection inside this block.
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { For, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { ContextMenu } from "../actions/ContextMenu";
import { Block } from "../render/BlockView";
import { backend } from "../interface/backend";
import { blockRegions, initParser, editBlock } from "../text/parse";
import { loadSingle } from "../document/workingSet";
import { doc } from "../document/model";
import { loadedPage, resetStore, undo } from "../document";
import { openContextMenu, closeContextMenu } from "../ui";
import { setGraphMeta } from "../graphSession";
import { clearTransientLayersForTest } from "../actions/transientLayers";
import { editingId, endEdit } from "../document/editorController";
import type { BlockDto } from "../types";
import { bindTestHost } from "../document/host/wiring.test.support";

const PAGE = "CommentMenu";
let dispose: (() => void) | undefined;

function block(id: string, raw: string, children: BlockDto[] = []): BlockDto {
  const properties = blockRegions(raw, "md").properties.filter((p) => p.primary).map((p): [string, string] => [p.key, p.value]);
  return { id, raw, collapsed: false, children, ...(properties.length ? { properties } : {}) };
}

beforeAll(() => initParser());
beforeEach(async () => {
  await bindTestHost();
  vi.spyOn(backend(), "resolveBlocks").mockImplementation(async (ids) => ids.map(() => null));
});
afterEach(() => {
  dispose?.(); dispose = undefined;
  endEdit("page-navigation");
  closeContextMenu(); resetStore(); setGraphMeta(null); clearTransientLayersForTest(); vi.restoreAllMocks();
  document.body.innerHTML = "";
  window.getSelection()?.removeAllRanges();
});

function mount(blocks: BlockDto[], format: "md" | "org" = "md"): HTMLDivElement {
  loadSingle({ name: PAGE, kind: "page", title: PAGE, format, pre_block: null, blocks });
  setGraphMeta({ root: "/fixture" } as any);
  const root = document.createElement("div");
  document.body.append(root);
  dispose = render((): JSX.Element => (
    <>
      <For each={loadedPage(PAGE)?.roots ?? []}>{(id) => <Block id={id} />}</For>
      <ContextMenu />
    </>
  ), root);
  return root;
}

/** Select [from, to) of the rendered text node inside block `id`. */
function selectRendered(root: HTMLElement, id: string, phrase: string, nth = 0): void {
  const content = root.querySelector(`[data-block-id="${id}"] .block-content`)!;
  const walker = document.createTreeWalker(content, NodeFilter.SHOW_TEXT);
  let seen = 0;
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    const text = n.textContent ?? "";
    for (let at = text.indexOf(phrase); at !== -1; at = text.indexOf(phrase, at + 1)) {
      if (seen++ !== nth) continue;
      const range = document.createRange();
      range.setStart(n, at);
      range.setEnd(n, at + phrase.length);
      const selection = window.getSelection()!;
      selection.removeAllRanges();
      selection.addRange(range);
      return;
    }
  }
  throw new Error(`no ${phrase} #${nth} in ${id}`);
}

const items = () => [...document.querySelectorAll<HTMLElement>(".ctx-item")].map((el) => el.textContent?.trim());
const commentItem = () => [...document.querySelectorAll<HTMLElement>(".ctx-item")].find((el) => el.textContent?.trim() === "Comment on selection");

describe("block menu: Comment on selection", () => {
  it("comments on words selected in the rendered text, as Ctrl+R does", async () => {
    const root = mount([block("p", "An agent wrote a phrase worth disputing here."), block("q", "A second block stays.")]);
    selectRendered(root, "p", "a phrase worth disputing");
    openContextMenu(10, 10, "p");
    await vi.waitFor(() => expect(commentItem()).toBeDefined());
    commentItem()!.click();
    const parent = doc.byId["p"];
    expect(parent.children).toHaveLength(1);
    expect(editBlock(doc.byId[parent.children[0]].raw, "md", { kind: "property", key: "tine.date", value: null })).toBe("\ntine.quote:: a phrase worth disputing\ntine.quote-prefix:: An agent wrote\ntine.quote-suffix:: here.");
    expect(editingId()).toBe(parent.children[0]);
    expect(doc.byId["q"].children).toHaveLength(0);
    undo();
    expect(doc.byId["p"].children).toHaveLength(0);
  });

  it("anchors a repeated phrase at the occurrence that was selected", async () => {
    const root = mount([block("p", "it is true that it is true.")]);
    selectRendered(root, "p", "it is true", 1);
    openContextMenu(10, 10, "p");
    await vi.waitFor(() => expect(commentItem()).toBeDefined());
    commentItem()!.click();
    const raw = doc.byId[doc.byId["p"].children[0]].raw;
    expect(raw).toContain("tine.quote:: it is true");
    expect(raw).toContain("tine.quote-prefix:: it is true that");
  });

  it.each([["md", "**bold**"], ["org", "*bold*"]] as const)("quotes a %s selection across inline formatting", async (format, bold) => {
    const raw = `before ${bold} after`;
    const root = mount([block("p", raw)], format);
    const spans = root.querySelectorAll('[data-block-id="p"] .block-content [data-se]');
    const first = spans[0].firstChild!;
    const last = spans[spans.length - 1].lastChild!;
    window.getSelection()!.setBaseAndExtent(first, 0, last, last.textContent!.length);
    openContextMenu(10, 10, "p");
    await vi.waitFor(() => expect(commentItem()).toBeDefined());
    commentItem()!.click();
    expect(doc.byId.p.raw).toBe(raw);
    expect(doc.byId[doc.byId.p.children[0]].raw).toContain(raw);
  });

  it.each([
    ["md", "**word**", "strong"], ["md", "*word*", "em"], ["md", "~~word~~", "del"],
    ["md", "`word`", "code"], ["md", "==word==", "mark"], ["md", "[word](https://example.org)", "a"],
    ["org", "*word*", "strong"], ["org", "/word/", "em"], ["org", "+word+", "del"],
    ["org", "~word~", "code"], ["org", "=word=", "code"], ["org", "^^word^^", "mark"], ["org", "[[https://example.org][word]]", "a"],
  ] as const)("omits the %s comment action for boundary spaces around %s", async (format, markup, tag) => {
    const raw = `left ${markup} right`;
    const root = mount([block("p", raw)], format);
    const content = root.querySelector('[data-rendered-block="p"]')!;
    const leaves = document.createTreeWalker(content, NodeFilter.SHOW_TEXT);
    const text = new Map<string, Node>();
    for (let leaf = leaves.nextNode(); leaf; leaf = leaves.nextNode()) text.set(leaf.textContent!, leaf);
    const first = text.get("left ")!, word = text.get("word")!, last = text.get(" right")!;
    expect(content.querySelector(tag)!.contains(word)).toBe(true);
    const selection = window.getSelection()!;
    const readMenu = async () => {
      expect(selection.toString()).toBe(" ");
      openContextMenu(10, 10, "p");
      await vi.waitFor(() => expect(items().length).toBeGreaterThan(3));
      const offered = !!commentItem();
      closeContextMenu();
      return offered;
    };
    selection.setBaseAndExtent(first, 4, word, 0);
    const before = await readMenu();
    selection.setBaseAndExtent(last, 1, word, 4);
    const after = await readMenu();
    expect([before, after]).toEqual([false, false]);
    expect(doc.byId.p.children).toHaveLength(0);
  });

  it.each(["block reference", "user macro"])("keeps a repeated host word separate from a %s expansion", async (source) => {
    const uuid = "46111357-6e45-4a63-b860-dc0602dbce8c";
    const prefix = source === "block reference" ? `((${uuid}))` : "{{same}}";
    const original = `${prefix} needle first, then needle second`;
    const other = block("q", `needle\nid:: ${uuid}`);
    const root = mount([block("p", original), other]);
    vi.mocked(backend().resolveBlocks).mockResolvedValue([{ page: PAGE, kind: "page", blocks: [other] }]);
    setGraphMeta({ root: "/fixture", macros: { same: "needle" } } as never);
    await vi.waitFor(() => expect(root.querySelector('[data-block-id="p"] .block-content')?.textContent).toMatch(/needle.*needle first/));

    selectRendered(root, "p", "needle");
    openContextMenu(10, 10, "p");
    await vi.waitFor(() => expect(items().length).toBeGreaterThan(3));
    expect(commentItem()).toBeUndefined();
    closeContextMenu();

    selectRendered(root, "p", "needle", 1);
    openContextMenu(10, 10, "p");
    await vi.waitFor(() => expect(commentItem()).toBeDefined());
    commentItem()!.click();
    expect(doc.byId[doc.byId.p.children[0]].raw).toContain("tine.quote-suffix:: first, then needle second");
    expect(doc.byId.p.raw).toBe(original);
    expect(doc.byId.q.children).toHaveLength(0);
  });

  it.each([
    ["page reference", "a [[coarse label]] follows", "coarse label"],
    ["tag", "a #coarse follows", "coarse"],
    ["code card", "```\ncode body\n```", "ode bod"],
    ["calc block", "```calc\n2 + 3\n```", "2 + 3"],
    ["annotation", "selected highlight\nls-type:: annotation\nhl-page:: 1", "selected"],
  ])("omits a comment action when a %s lacks exact source endpoints", async (_label, raw, selected) => {
    const root = mount([block("p", raw)]);
    selectRendered(root, "p", selected);
    openContextMenu(10, 10, "p");
    await vi.waitFor(() => expect(items().length).toBeGreaterThan(3));
    expect(commentItem()).toBeUndefined();
    expect(doc.byId.p.children).toHaveLength(0);
  });

  it("is absent without a selection inside this block", async () => {
    const root = mount([block("p", "First block text."), block("q", "Second block text.")]);
    openContextMenu(10, 10, "p");
    await vi.waitFor(() => expect(items().length).toBeGreaterThan(3));
    expect(commentItem()).toBeUndefined();
    closeContextMenu();
    selectRendered(root, "q", "Second");
    openContextMenu(10, 10, "p");
    await vi.waitFor(() => expect(items().length).toBeGreaterThan(3));
    expect(commentItem()).toBeUndefined();
  });
});
