import { editorIn, focusedEditor, maybeEditorIn } from "../tests/editorDriver";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { For } from "solid-js";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import { editingId, endEdit, startEditing } from "../document/editorController";
import { clearSeededFacets } from "../text/facets";
import { installKeybindings } from "../actions/keybindings";
import { initParser } from "../text/parse";
import { resetStore, setCollapsed, undo } from "../document";
import { pageToDto } from "../document/convert";
import { loadSingle, loadFeed } from "../document/workingSet";
import { doc, loadedPage } from "../document/model";
import type { BlockDto, PageDto, WireGroup } from "../types";
import { Block } from "./BlockView";

// GH #477: a structural edit made INSIDE a block embed must leave the caret in
// the embed. Tab/Shift+Tab and Alt+Shift+Up/Down went through store operations
// that called `startEditing` without naming a surface; with no surface named,
// `editing()` (Block.tsx) deliberately prefers the NON-embed rendering, so the
// editor remounted on the source copy of the block further down the page and
// the user's caret jumped out of the embed mid-keystroke.
//
// The fixture renders the target block TWICE on purpose — once inside the
// embed, once as an ordinary root of the host page. That is the whole bug: with
// only one rendering there is no wrong surface to land on.

class AllNearObserver implements IntersectionObserver {
  readonly root = null;
  readonly rootMargin = "0px";
  readonly thresholds = [0];
  constructor(private readonly callback: IntersectionObserverCallback) {}
  disconnect(): void {}
  takeRecords(): IntersectionObserverEntry[] { return []; }
  unobserve(): void {}
  observe(target: Element): void {
    this.callback([{ isIntersecting: true, target } as IntersectionObserverEntry], this);
  }
}

beforeAll(async () => {
  await initParser();
});

describe("Enter after a collapsed embed host (GH #642)", () => {
  it.each([false, true])("creates a host sibling from the collapsed block occurrence; terminal=%s", async terminal => {
    loadFixture();
    // Occurrence-local collapse: the source stays expanded and unchanged.
    const host = leaf("host", "{{embed ((target))}}\ncollapsed:: true");
    const source = pageToDto("HostPage")!.blocks[1];
    loadSingle({ name: "HostPage", title: "HostPage", kind: "page", pre_block: null,
      blocks: terminal ? [source, host] : [host, source] });
    clearSeededFacets();
    const before = pageToDto("HostPage");
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <For each={loadedPage("HostPage")!.roots}>{id => <Block id={id} />}</For>, root);
    try {
      const content = await vi.waitFor(() => {
        const element = root.querySelector('.embed-block [data-block-id="target"] > .block-main .block-content');
        expect(element).not.toBeNull(); return element!;
      });
      mouseDownAndUp(content);
      const editor = await vi.waitFor(() => {
        const element = maybeEditorIn(root.querySelector<HTMLElement>('.embed-block')!);
        expect(element).not.toBeNull(); return element!;
      });
      editor.select(editor.value().length, editor.value().length);
      editor.keydown(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
      const roots = loadedPage("HostPage")!.roots;
      expect(roots).toHaveLength(3);
      const newId = roots[roots.indexOf("host") + 1];
      expect(newId).not.toBe("target");
      expect(doc.byId[newId].raw).toBe("");
      expect(doc.byId[newId].parent).toBeNull();
      expect(editingId()).toBe(newId);
      expect(pageToDto("HostPage")!.blocks.find(b => b.id === "target")).toEqual(source);
      undo();
      expect(pageToDto("HostPage")).toEqual(before);
    } finally { dispose(); }
  });

  it.each([
    ["a Markdown host folds an Org block", "md", "org", "collapsed:: true", "Embedded Org block", false, "HostPage"],
    ["a Markdown host follows a folded Org block", "md", "org", "label:: Markdown property", "Embedded Org block", true, "HostPage"],
    ["an Org host keeps its own text around a folded Markdown block", "org", "md",
      "plain:: visible\n:PROPERTIES:\n:id: 33333333-3333-4333-8333-333333333333\n:END:",
      "Embedded Markdown block\ncollapsed:: true", true, "SourcePage"],
  ] as const)("Enter uses the rendered row when %s", async (_, hostFormat, sourceFormat, hostRest, sourceRaw, sourceFolded, destination) => {
    const host = leaf("host", `{{embed ((target))}}\n${hostRest}`);
    const source = { ...leaf("target", sourceRaw, [leaf("child", "Source child")]), collapsed: sourceFolded };
    const hostPage: PageDto = { name: "HostPage", title: "HostPage", kind: "page", pre_block: null, format: hostFormat,
      blocks: [host, leaf("host-next", "Next host block")] };
    const sourcePage: PageDto = { name: "SourcePage", title: "SourcePage", kind: "page", pre_block: null, format: sourceFormat,
      blocks: [source, leaf("source-next", "Next source block")] };
    vi.spyOn(backend(), "resolveBlocks").mockResolvedValue([{ page: sourcePage.name, kind: "page", format: sourceFormat,
      blocks: [{ ...source, children: [] }] }]);
    loadFeed([hostPage, sourcePage]);
    const other = destination === "HostPage" ? "SourcePage" : "HostPage";
    const before = pageToDto(destination), otherBefore = pageToDto(other);
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <For each={loadedPage("HostPage")!.roots}>{id => <Block id={id} />}</For>, root);
    try {
      const content = await vi.waitFor(() => {
        const element = root.querySelector('.embed-block [data-block-id="target"] > .block-main .block-content');
        expect(element).not.toBeNull();
        return element!;
      });
      expect(root.querySelector('.embed-block [data-block-id="child"]')).toBeNull();
      mouseDownAndUp(content);
      const editor = await vi.waitFor(() => {
        const element = maybeEditorIn(root, "target");
        expect(element).not.toBeNull();
        return element!;
      });
      editor.select(editor.value().length, editor.value().length);
      editor.keydown({ key: "Enter", bubbles: true, cancelable: true });

      const added = editingId();
      expect(loadedPage(destination)!.roots).toEqual([before!.blocks[0].id, added, before!.blocks[1].id]);
      expect(doc.byId[added!].raw).toBe("");
      expect(pageToDto(destination)!.blocks.filter(b => b.id !== added)).toEqual(before!.blocks);
      expect(pageToDto(other)).toEqual(otherBefore);
      undo();
      expect(pageToDto(destination)).toEqual(before);
      expect(pageToDto(other)).toEqual(otherBefore);
    } finally { dispose(); }
  });

  it("Enter keeps the new sibling visible when editing the inner link of a folded self-embed", async () => {
    const id = "11111111-1111-4111-8111-111111111111";
    const host = { ...leaf(id, `{{embed ((${id}))}}\nid:: ${id}\ncollapsed:: true`, [leaf("child", "Host child")]), collapsed: true };
    const page: PageDto = { name: "HostPage", title: "HostPage", kind: "page", pre_block: null, blocks: [host, leaf("next", "Next host block")] };
    vi.spyOn(backend(), "resolveBlocks").mockResolvedValue([{ page: page.name, kind: "page", blocks: [{ ...host, children: [] }] }]);
    loadSingle(page);
    const before = pageToDto("HostPage");
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <For each={loadedPage("HostPage")!.roots}>{id => <Block id={id} />}</For>, root);
    try {
      const editLink = await vi.waitFor(() => {
        const element = root.querySelector<HTMLButtonElement>(".embed-block .embed-block .embed-action-edit");
        expect(element).not.toBeNull();
        return element!;
      });
      editLink.click();
      const editor = editorIn(root, id);
      expect(editor.element.closest(".embed-block")).not.toBeNull();
      editor.select(editor.value().length, editor.value().length);
      editor.keydown({ key: "Enter" });

      const added = editingId();
      expect(loadedPage("HostPage")!.roots).toEqual([id, added, "next"]);
      expect(pageToDto("HostPage")!.blocks.filter(b => b.id !== added)).toEqual(before!.blocks);
      await vi.waitFor(() => expect(focusedEditor()?.blockId).toBe(added));
      expect(focusedEditor()!.element.closest(".embed-block")).toBeNull();
      undo();
      expect(pageToDto("HostPage")).toEqual(before);
    } finally { dispose(); }
  });

  it.each([false, true])("Enter in a collapsed page-embed host creates a sibling; terminal=%s", terminal => {
    const host = { ...leaf("host", "{{embed [[SourcePage]]}}"), collapsed: true };
    const after = leaf("after", "after");
    const source = { id: "source-page", name: "SourcePage", title: "SourcePage", kind: "page" as const, pre_block: null,
      blocks: [leaf("source", "source text", [leaf("child", "child text")])] };
    vi.spyOn(backend(), "getPage").mockResolvedValue(source);
    loadFeed([{ name: "HostPage", title: "HostPage", kind: "page", pre_block: null,
      blocks: terminal ? [host] : [host, after] }, source]);
    const sourceBefore = pageToDto("SourcePage");
    const before = pageToDto("HostPage");
    startEditing("host", host.raw.length);
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <For each={loadedPage("HostPage")!.roots}>{id => <Block id={id} />}</For>, root);
    try {
      const editor = maybeEditorIn(root)!;
      editor.select(editor.value().length, editor.value().length);
      editor.keydown(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
      const roots = loadedPage("HostPage")!.roots;
      expect(roots).toHaveLength(terminal ? 2 : 3);
      expect(doc.byId[roots[1]].raw).toBe("");
      expect(doc.byId[roots[1]].parent).toBeNull();
      expect(pageToDto("SourcePage")).toEqual(sourceBefore);
      undo(); expect(pageToDto("HostPage")).toEqual(before);
      expect(pageToDto("SourcePage")).toEqual(sourceBefore);
    } finally { dispose(); }
  });

  it("Enter genuinely inside the embedded source keeps editing the source", async () => {
    await withHostPage(async root => {
      const editor = await editInsideEmbed(root);
      editor.select(editor.value().length, editor.value().length);
      editor.keydown(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
      expect(loadedPage("HostPage")!.roots).toEqual(["host", "target"]);
      expect(doc.byId.target.children).toHaveLength(3);
    });
  });

  it("Enter in a folded source root of a page embed stays source-scoped", async () => {
    const host = leaf("host", "{{embed [[SourcePage]]}}");
    const source = { id: "source-page", name: "SourcePage", title: "SourcePage", kind: "page" as const, pre_block: null,
      blocks: [{ ...leaf("source", "source text", [leaf("child", "child text")]), collapsed: true }] };
    vi.spyOn(backend(), "getPage").mockResolvedValue(source);
    loadFeed([{ name: "HostPage", title: "HostPage", kind: "page", pre_block: null, blocks: [host] }, source]);
    const root = document.createElement("div"); document.body.appendChild(root);
    const dispose = render(() => <Block id="host" />, root);
    try {
      const content = await vi.waitFor(() => {
        const element = root.querySelector('.embed-block [data-block-id="source"] > .block-main .block-content');
        expect(element).not.toBeNull(); return element!;
      });
      mouseDownAndUp(content);
      const editor = await vi.waitFor(() => {
        const element = maybeEditorIn(root.querySelector<HTMLElement>('.embed-block')!);
        expect(element).not.toBeNull(); return element!;
      });
      editor.select(editor.value().length, editor.value().length);
      editor.keydown(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
      expect(loadedPage("HostPage")!.roots).toEqual(["host"]);
      expect(loadedPage("SourcePage")!.roots).toHaveLength(2);
      expect(doc.byId.source.children).toEqual(["child"]);
      undo(); expect(pageToDto("SourcePage")!.blocks).toEqual(source.blocks);
    } finally { dispose(); }
  });
});

// Tab and Alt+Shift+Up reach the editor through the configurable binding table,
// which is empty until the keymap is installed.
let disposeKeys: (() => void) | null = null;

beforeEach(() => {
  vi.stubGlobal("IntersectionObserver", AllNearObserver);
  disposeKeys = installKeybindings();
});

afterEach(() => {
  disposeKeys?.();
  disposeKeys = null;
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  endEdit("page-navigation");
  resetStore();
  document.body.innerHTML = "";
});

function leaf(id: string, raw: string, children: BlockDto[] = []): BlockDto {
  return { id, raw, collapsed: false, children };
}

// Two children under the embedded root, so the SECOND can be indented under the
// first (Tab needs a previous sibling) and outdented back again.
function loadFixture() {
  const target = leaf("target", "embedded root", [
    leaf("kid-one", "child one"),
    leaf("kid-two", "child two"),
  ]);
  const host = leaf("host", "{{embed ((target))}}");
  const page: PageDto = {
    name: "HostPage",
    kind: "page",
    title: "HostPage",
    pre_block: null,
    blocks: [host, target],
  };
  const group: WireGroup = { page: page.name, kind: page.kind, blocks: [{ ...target, children: [] }] };
  vi.spyOn(backend(), "resolveBlocks").mockImplementation(async (ids) =>
    ids.map((id) => (id === "target" ? group : null))
  );
  loadSingle(page);
  return page;
}

function mouseDownAndUp(element: Element): void {
  element.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 }));
  document.dispatchEvent(new MouseEvent("mouseup", { bubbles: true, button: 0 }));
}

/** Mount the host page and put the caret in `kid-two` INSIDE the embed. */
async function editInsideEmbed(root: HTMLElement) {
  const content = await vi.waitFor(() => {
    const element = root.querySelector<HTMLElement>(
      `.embed-block [data-block-id="kid-two"] > .block-main .block-content`,
    );
    expect(element).not.toBeNull();
    return element!;
  });
  mouseDownAndUp(content);
  const editor = await vi.waitFor(() => {
    const element = maybeEditorIn(root.querySelector<HTMLElement>(`.embed-block [data-block-id="kid-two"]`)!);
    expect(element).not.toBeNull();
    return element!;
  });
  editor.select(0, 0);
  return editor;
}

/** The caret is on the embedded copy, not the source copy further down. */
async function expectCaretStayedInTheEmbed() {
  await vi.waitFor(() => {
    const active = document.activeElement;
    expect(focusedEditor()).not.toBeNull();
    expect(focusedEditor()!.value()).toBe("child two");
    expect(active!.closest(".embed-block")).not.toBeNull();
  });
}

async function withHostPage(body: (root: HTMLElement) => Promise<void>) {
  loadFixture();
  const root = document.createElement("div");
  document.body.appendChild(root);
  const dispose = render(() => (
    <For each={loadedPage("HostPage")?.roots ?? []}>{(id) => <Block id={id} />}</For>
  ), root);
  try {
    await body(root);
  } finally {
    dispose();
  }
}

it("GH #1023: Enter adds the first child in an expanded embed of a folded source", async () => {
  await withHostPage(async root => {
    setCollapsed("target", true);
    const target = await vi.waitFor(() => {
      const row = root.querySelector<HTMLElement>('.embed-block [data-block-id="target"]');
      expect(row).not.toBeNull();
      return row!;
    });
    expect(target.querySelector('[data-block-id="kid-one"]')).toBeNull();
    target.querySelector<HTMLButtonElement>(".collapse-toggle")!.click();
    expect(target.querySelector('[data-block-id="kid-one"]')).not.toBeNull();
    expect(doc.byId.target.collapsed).toBe(true);
    const before = pageToDto("HostPage");

    mouseDownAndUp(target.querySelector(".block-content")!);
    const editor = await vi.waitFor(() => {
      const element = maybeEditorIn(target);
      expect(element).not.toBeNull();
      return element!;
    });
    editor.select(editor.value().length, editor.value().length);
    editor.keydown(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));

    expect(loadedPage("HostPage")!.roots).toEqual(["host", "target"]);
    const firstChild = editingId();
    expect(firstChild).not.toBeNull();
    expect(doc.byId.target.children).toEqual([firstChild, "kid-one", "kid-two"]);
    expect(doc.byId.target.collapsed).toBe(true);
    await vi.waitFor(() => {
      expect(target.querySelector(`[data-block-id="${firstChild}"]`)?.contains(document.activeElement)).toBe(true);
      const active = focusedEditor()!;
      expect(active.value()).toBe("");
      expect(active.selection()).toEqual([0, 0]);
    });

    undo();
    expect(pageToDto("HostPage")).toEqual(before);
    expect(target.querySelector(`[data-block-id="${firstChild}"]`)).toBeNull();
  });
});

describe("a structural edit inside a block embed keeps the caret there (GH #477)", () => {
  it.each([false, true])("GH #766: Backspace deletes an emptied embedded child; source folded=%s", async folded => {
    await withHostPage(async root => {
      if (folded) {
        setCollapsed("target", true);
        const toggle = await vi.waitFor(() => {
          const button = root.querySelector<HTMLButtonElement>('.embed-block [data-block-id="target"] > .block-main .collapse-toggle');
          expect(button).not.toBeNull(); return button!;
        });
        toggle.click();
      }
      const editor = await editInsideEmbed(root);
      const hostRaw = doc.byId.host.raw;
      editor.input("", 0);
      editor.keydown(new KeyboardEvent("keydown", { key: "Backspace", bubbles: true, cancelable: true }));
      await vi.waitFor(() => expect(doc.byId["target"].children).toEqual(["kid-one"]));
      expect(editingId()).toBe("kid-one");
      expect(doc.byId.host.raw).toBe(hostRaw);
      expect(doc.byId.target.collapsed).toBe(folded);
      undo();
      expect(doc.byId.target.children).toEqual(["kid-one", "kid-two"]);
    });
  });
  it("keeps Tab (indent) in the embed", async () => {
    await withHostPage(async (root) => {
      const editor = await editInsideEmbed(root);
      editor.select(2, 7, "backward");
      editor.keydown(new KeyboardEvent("keydown", { key: "Tab", bubbles: true, cancelable: true }));
      await vi.waitFor(() => expect(doc.byId["kid-two"]?.parent).toBe("kid-one"));
      expect(editingId()).toBe("kid-two");
      await expectCaretStayedInTheEmbed();
      const active = focusedEditor()!;
      expect([active.selection()[0], active.selection()[1], active.direction()]).toEqual([2, 7, "backward"]);
    });
  });

  it("keeps Shift+Tab (outdent) in the embed", async () => {
    await withHostPage(async (root) => {
      const editor = await editInsideEmbed(root);
      // Indent first: `kid-two` starts as a direct child of the embed root, and
      // outdenting a direct child out of the embed root is refused by design.
      editor.keydown(new KeyboardEvent("keydown", { key: "Tab", bubbles: true, cancelable: true }));
      await vi.waitFor(() => expect(doc.byId["kid-two"]?.parent).toBe("kid-one"));
      const nested = await vi.waitFor(() => {
        const element = maybeEditorIn(root.querySelector<HTMLElement>(`.embed-block [data-block-id="kid-two"]`)!);
        expect(element).not.toBeNull();
        return element!;
      });
      nested.select(2, 7, "forward");
      nested.keydown(new KeyboardEvent("keydown", { key: "Tab", shiftKey: true, bubbles: true, cancelable: true }));
      await vi.waitFor(() => expect(doc.byId["kid-two"]?.parent).toBe("target"));
      expect(editingId()).toBe("kid-two");
      await expectCaretStayedInTheEmbed();
      const active = focusedEditor()!;
      expect([active.selection()[0], active.selection()[1], active.direction()]).toEqual([2, 7, "forward"]);
    });
  });

  it("keeps Alt+Shift+Up (move block up) in the embed", async () => {
    await withHostPage(async (root) => {
      const editor = await editInsideEmbed(root);
      editor.keydown(new KeyboardEvent("keydown", { key: "ArrowUp", altKey: true, shiftKey: true, bubbles: true, cancelable: true }));
      await vi.waitFor(() => expect(doc.byId["target"]?.children).toEqual(["kid-two", "kid-one"]));
      expect(editingId()).toBe("kid-two");
      await expectCaretStayedInTheEmbed();
    });
  });
});
