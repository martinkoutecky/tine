import { readNow } from "../tests/shownNow.test.support";
import { maybeEditorIn, focusedEditor } from "../tests/editorDriver";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import { editingId, endEdit } from "../document/editorController";
import { initParser } from "../text/parse";
import { resetStore, undo } from "../document";
import { loadSingle } from "../document/workingSet";
import { doc } from "../document/model";
import type { BlockDto, PageDto, RefGroup } from "../types";
import { Block } from "./BlockView";
import { LiveRefGroup } from "../references/view/LiveRefGroup";
import { dragId } from "../actions/blockGestures";

beforeAll(async () => {
  await initParser();
});

afterEach(() => {
  endEdit("page-navigation");
  resetStore();
  vi.restoreAllMocks();
  document.body.innerHTML = "";
});

function fixture(targetId: string): { page: PageDto; group: RefGroup } {
  const grandchild: BlockDto = {
    id: `${targetId}-grandchild`, raw: "Embedded grandchild", collapsed: false, children: [],
  };
  const child: BlockDto = {
    id: `${targetId}-child`, raw: "Embedded child", collapsed: false, children: [grandchild],
  };
  const target: BlockDto = {
    id: targetId,
    raw: `Embedded parent\nid:: ${targetId}`,
    collapsed: false,
    children: [child],
  };
  const page: PageDto = {
    name: "Block Embed Test",
    kind: "page",
    title: "Block Embed Test",
    pre_block: null,
    blocks: [target, { id: `${targetId}-host`, raw: `{{embed ((${targetId}))}}`, collapsed: false, children: [] }],
  };
  // Resolution/query membership is intentionally shallow; LiveRefGroup must
  // hydrate the hierarchy once from the source page rather than rely on an
  // overlapping subtree copy in every result row.
  return {
    page,
    group: { page: page.name, kind: page.kind, blocks: [{ ...target, children: [] }], ...readNow() },
  };
}

function renderFixture(targetId: string) {
  const { page, group } = fixture(targetId);
  vi.spyOn(backend(), "resolveBlocks").mockResolvedValue([group]);
  loadSingle(page);
  const hostId = `${targetId}-host`;
  const root = document.createElement("div");
  document.body.appendChild(root);
  const dispose = render(
    () => (
      <>
        <div class="main-source"><Block id={targetId} /></div>
        <Block id={hostId} />
      </>
    ),
    root,
  );
  return { root, dispose, hostId };
}

function mouseDownAndUp(element: Element): void {
  element.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 }));
  document.dispatchEvent(new MouseEvent("mouseup", { bubbles: true, button: 0 }));
}

describe("block embed hierarchy", () => {
  // D-20261030-EMB (back to 0.8): one bullet, the source root's row; beta.1
  // (GH #726) gave the host a second bullet beside it.
  it("shows one bullet for a whole-block embed: the embedded root's", async () => {
    const targetId = "embed-hierarchy-root";
    const { root, dispose, hostId } = renderFixture(targetId);

    try {
      const host = root.querySelector<HTMLElement>(`[data-block-id="${hostId}"]`);
      expect(host).not.toBeNull();
      await vi.waitFor(() => expect(host?.querySelectorAll(".bullet-container")).toHaveLength(3));
      expect(host?.querySelector(":scope > .block-main > .block-controls")).toBeNull();
      expect(host?.classList.contains("block-embed-host")).toBe(true);
      expect(host?.querySelector(".embed-block .bullet-container")).not.toBeNull();
    } finally {
      dispose();
    }
  });

  it("leaves the host rendered when a gap inside the embedded outline is pressed", async () => {
    const { root, dispose } = renderFixture("embed-gap");
    try {
      const gap = await vi.waitFor(() => {
        const row = root.querySelector('.embed-block [data-block-id="embed-gap"] > .block-main');
        expect(row).not.toBeNull();
        return row!;
      });
      mouseDownAndUp(gap);
      expect(editingId()).toBeNull();
      expect(root.querySelector(".embed-block")).not.toBeNull();
    } finally {
      dispose();
    }
  });

  // D-20261030-EMB: the embedded root's bullet drags the host (its position on
  // this page, as in 0.8); deeper bullets drag their own source rows.
  function dragFrom(element: Element): string | null {
    // jsdom has no elementFromPoint; the drag hit-test only needs "nothing there".
    Object.defineProperty(document, "elementFromPoint", { configurable: true, value: () => null });
    element.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0, clientX: 10, clientY: 10 }));
    document.dispatchEvent(new MouseEvent("mousemove", { bubbles: true, clientX: 10, clientY: 40 }));
    const dragging = dragId();
    document.dispatchEvent(new MouseEvent("mouseup", { bubbles: true, button: 0, clientX: 10, clientY: 40 }));
    Reflect.deleteProperty(document, "elementFromPoint");
    return dragging;
  }

  it("dragging the embedded root's bullet moves the host block", async () => {
    const targetId = "embed-drag-root";
    const { root, dispose, hostId } = renderFixture(targetId);
    try {
      const rootBullet = await vi.waitFor(() => {
        const el = root.querySelector(`.embed-block [data-block-id="${targetId}"] > .block-main .bullet-container`);
        expect(el).not.toBeNull();
        return el!;
      });
      expect(dragFrom(rootBullet)).toBe(hostId);
      // The source on its own page still drags itself.
      expect(dragFrom(root.querySelector(`.main-source [data-block-id="${targetId}"] > .block-main .bullet-container`)!)).toBe(targetId);
    } finally {
      dispose();
    }
  });

  it("dragging a nested embedded row's bullet still moves that source row", async () => {
    const targetId = "embed-drag-nested";
    const { root, dispose } = renderFixture(targetId);
    try {
      const childBullet = await vi.waitFor(() => {
        const el = root.querySelector(`.embed-block [data-block-id="${targetId}-child"] > .block-main .bullet-container`);
        expect(el).not.toBeNull();
        return el!;
      });
      expect(dragFrom(childBullet)).toBe(`${targetId}-child`);
    } finally {
      dispose();
    }
  });

  it("runs an embedded disclosure control through the real pointer sequence without editing the host", async () => {
    const targetId = "embed-pointer-collapse";
    const { root, dispose } = renderFixture(targetId);

    try {
      const toggle = await vi.waitFor(() => {
        const element = root.querySelector<HTMLElement>(
          `.embed-block [data-block-id="${targetId}"] > .block-main .collapse-toggle.has-children`,
        );
        expect(element).not.toBeNull();
        return element!;
      });

      mouseDownAndUp(toggle);

      // A real browser only sends click if the mousedown/mouseup target survives.
      // The regression entered the macro-host editor on mouseup and removed this
      // control before its click handler could run.
      expect(toggle.isConnected).toBe(true);
      expect(editingId()).toBeNull();
      toggle.dispatchEvent(new MouseEvent("click", { bubbles: true, button: 0 }));

      await vi.waitFor(() => expect(root.querySelector(".embed-block")?.textContent).not.toContain("Embedded child"));
      // Logseq keeps collapse state local to a reference/embed container; folding
      // the embed must not write collapsed:: onto the source block.
      expect(doc.byId[targetId].collapsed).toBe(false);
      const expand = root.querySelector<HTMLElement>(
        `.embed-block [data-block-id="${targetId}"] > .block-main .collapse-toggle.has-children`,
      );
      expect(expand).not.toBeNull();
      mouseDownAndUp(expand!);
      expect(expand!.isConnected).toBe(true);
      expand!.dispatchEvent(new MouseEvent("click", { bubbles: true, button: 0 }));
      await vi.waitFor(() => expect(root.querySelector(".embed-block")?.textContent).toContain("Embedded child"));
    } finally {
      dispose();
    }
  });

  // D-20261030-EMB: folds below a block embed's root are the source's own
  // (beta.1 kept them local to the embed surface).
  it("saves recursive guide collapse inside a block embed on the source", async () => {
    const targetId = "embed-guide-collapse";
    const { root, dispose } = renderFixture(targetId);
    const childId = `${targetId}-child`;

    try {
      const guide = await vi.waitFor(() => {
        const element = root.querySelector<HTMLButtonElement>(
          `.embed-block [data-block-id="${targetId}"] > .block-children-container > button.block-children-left-border`,
        );
        expect(element).not.toBeNull();
        return element!;
      });
      guide.click();

      await vi.waitFor(() =>
        expect(root.querySelector(".embed-block")?.textContent).not.toContain("Embedded grandchild")
      );
      expect(doc.byId[childId].collapsed).toBe(true);
      expect(doc.byId[childId].raw).toContain("collapsed:: true");
      expect(root.querySelector(".main-source")?.textContent).not.toContain("Embedded grandchild");

      guide.click();
      await vi.waitFor(() =>
        expect(root.querySelector(".embed-block")?.textContent).toContain("Embedded grandchild")
      );
      expect(doc.byId[childId].collapsed).toBe(false);
    } finally {
      dispose();
    }
  });

  it("keeps recursive guide collapse local to a reference surface", async () => {
    const targetId = "reference-guide-collapse";
    const { page, group } = fixture(targetId);
    loadSingle(page);
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(
      () => <LiveRefGroup readAt={readNow().readAt} page={page.name} kind={page.kind} blocks={group.blocks} surface="ref" />,
      root,
    );
    try {
      const guide = await vi.waitFor(() => {
        const element = root.querySelector<HTMLButtonElement>(
          `[data-block-id="${targetId}"] > .block-children-container > button.block-children-left-border`,
        );
        expect(element).not.toBeNull();
        return element!;
      });
      // Reference/query surfaces initialize the first descendant branch folded
      // (released OG default-open level 2), unlike embeds which retain source
      // disclosure. The guide expands that local copy without touching source.
      expect(root.textContent).not.toContain("Embedded grandchild");
      guide.click();
      await vi.waitFor(() => expect(root.textContent).toContain("Embedded grandchild"));
      expect(doc.byId[`${targetId}-child`].collapsed).toBe(false);
      expect(doc.byId[`${targetId}-child`].raw).not.toContain("collapsed:: true");
      guide.click();
      await vi.waitFor(() => expect(root.textContent).not.toContain("Embedded grandchild"));
    } finally {
      dispose();
    }
  });

  it("keeps Enter-created blocks and the caret in the visible embed surface", async () => {
    const targetId = "embed-enter-surface";
    const { root, dispose } = renderFixture(targetId);

    try {
      const embeddedContent = await vi.waitFor(() => {
        const element = root.querySelector<HTMLElement>(
          `.embed-block [data-block-id="${targetId}"] > .block-main .block-content`,
        );
        expect(element).not.toBeNull();
        return element!;
      });
      mouseDownAndUp(embeddedContent);

      const embeddedEditor = await vi.waitFor(() => {
        const editor = maybeEditorIn(root.querySelector<HTMLElement>(`.embed-block [data-block-id="${targetId}"]`)!);
        expect(editor).not.toBeNull();
        return editor!;
      });
      embeddedEditor.select(embeddedEditor.value().length, embeddedEditor.value().length);
      embeddedEditor.keydown(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));

      const createdId = editingId();
      expect(createdId).not.toBeNull();
      expect(createdId).not.toBe(targetId);
      await vi.waitFor(() => {
        const active = document.activeElement;
        expect(focusedEditor()).not.toBeNull();
        expect(active?.closest(".embed-block")).not.toBeNull();
        expect(active?.closest(`[data-block-id="${createdId}"]`)).not.toBeNull();
      });
      expect(doc.byId[createdId!].page).toBe("Block Embed Test");
      undo();
      expect(doc.byId[createdId!]).toBeUndefined();
    } finally {
      dispose();
    }
  });

  it("keeps ArrowUp and ArrowDown navigation in the visible embed surface", async () => {
    const targetId = "embed-arrow-surface";
    const childId = `${targetId}-child`;
    const { root, dispose } = renderFixture(targetId);

    try {
      const embeddedChild = await vi.waitFor(() => {
        const element = root.querySelector<HTMLElement>(
          `.embed-block [data-block-id="${childId}"] > .block-main .block-content`,
        );
        expect(element).not.toBeNull();
        return element!;
      });
      mouseDownAndUp(embeddedChild);

      const childEditor = await vi.waitFor(() => {
        const editor = maybeEditorIn(root.querySelector<HTMLElement>(`.embed-block [data-block-id="${childId}"]`)!);
        expect(editor).not.toBeNull();
        return editor!;
      });
      childEditor.select(0, 0);
      childEditor.keydown(new KeyboardEvent("keydown", { key: "ArrowUp", bubbles: true }));

      const parentEditor = await vi.waitFor(() => {
        const editor = maybeEditorIn(root.querySelector<HTMLElement>(`.embed-block [data-block-id="${targetId}"]`)!);
        expect(editor).not.toBeNull();
        expect(document.activeElement).toBe(editor?.element);
        return editor!;
      });
      expect(editingId()).toBe(targetId);

      parentEditor.select(parentEditor.value().length, parentEditor.value().length);
      parentEditor.keydown(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }));
      await vi.waitFor(() => {
        const editor = maybeEditorIn(root.querySelector<HTMLElement>(`.embed-block [data-block-id="${childId}"]`)!);
        expect(editor).not.toBeNull();
        expect(document.activeElement).toBe(editor?.element);
      });
      expect(editingId()).toBe(childId);
    } finally {
      dispose();
    }
  });

  it("keeps deletion and the empty-block Backspace destination in the visible embed", async () => {
    const targetId = "embed-delete-surface";
    const childId = `${targetId}-child`;
    const { root, dispose } = renderFixture(targetId);

    try {
      const embeddedChild = await vi.waitFor(() => {
        const element = root.querySelector<HTMLElement>(
          `.embed-block [data-block-id="${childId}"] > .block-main .block-content`,
        );
        expect(element).not.toBeNull();
        return element!;
      });
      mouseDownAndUp(embeddedChild);

      const editor = await vi.waitFor(() => {
        const element = maybeEditorIn(root.querySelector<HTMLElement>(`.embed-block [data-block-id="${childId}"]`)!);
        expect(element).not.toBeNull();
        return element!;
      });
      editor.select(0, editor.value().length);
      editor.input("", 0, { inputType: "deleteContentForward" });

      await vi.waitFor(() => {
        expect(doc.byId[childId].raw).toBe("");
        expect(editingId()).toBe(childId);
        expect(document.activeElement).toBe(editor?.element);
        expect(editor.element.closest(".embed-block")).not.toBeNull();
      });

      editor.select(0, 0);
      editor.keydown(new KeyboardEvent("keydown", { key: "Backspace", bubbles: true }));
      await vi.waitFor(() => {
        const parentEditor = maybeEditorIn(root.querySelector<HTMLElement>(`.embed-block [data-block-id="${targetId}"]`)!);
        expect(parentEditor).not.toBeNull();
        expect(document.activeElement).toBe(parentEditor?.element);
        expect(editingId()).toBe(targetId);
        expect(doc.byId[childId]).toBeUndefined();
      });
    } finally {
      dispose();
    }
  });
});
