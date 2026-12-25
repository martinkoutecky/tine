import { blockNow } from "../tests/shownNow.test.support";
import { maybeEditorIn, type EditorDriver } from "../tests/editorDriver";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { For, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import { copyBlockOutline } from "../actions/clipboard";
import { clearClipboardPayload, peekClipboardPayload } from "../document";
import { startEditing } from "../document/editorController";
import { initParser } from "../text/parse";
import { AstBody } from "./body";
import { buildClipboardPayload, deleteBlock, ensurePageLoaded, loadedPage, resetStore } from "../document";
import * as documentApi from "../document";
import { setToasts, toasts } from "../toasts";
import { loadSingle } from "../document/workingSet";
import { doc } from "../document/model";
import type { BlockDto } from "../types";
import { setGraphMeta } from "../graphSession";
import { Block } from "./BlockView";
import { bindTestHost } from "../document/host/wiring.test.support";
import { openAsLoaded } from "../components/hostConflict.test.support";

beforeAll(() => initParser());

afterEach(() => {
  clearClipboardPayload();
  resetStore();
  setGraphMeta(null);
  vi.restoreAllMocks();
  document.body.innerHTML = "";
  setToasts([]);
});

function mount(node: () => JSX.Element) {
  const root = document.createElement("div");
  document.body.appendChild(root);
  return { root, dispose: render(node, root) };
}

function paste(textarea: EditorDriver, text: string): Event {
  const event = new Event("paste", { bubbles: true, cancelable: true });
  Object.defineProperty(event, "clipboardData", {
    value: {
      files: [],
      items: [],
      types: ["text/plain"],
      getData: (type: string) => type === "text/plain" ? text : "",
    },
  });
  textarea.paste(event);
  return event;
}

function seedHost(id: string): void {
  const host: BlockDto = { id, raw: "", collapsed: false, children: [] };
  loadSingle({ name: "Paste", kind: "page", title: "Paste", pre_block: null, blocks: [host], format: "md" });
  startEditing(id, 0);
}

describe("private block payload paste necessity", () => {
  it("reports a failed structured paste with fixed text", async () => {
    const host = "77777777-7777-4777-8777-777777777777";
    seedHost(host);
    setGraphMeta({ root: "/graph" } as any);
    vi.spyOn(backend(), "writeRich").mockResolvedValue();
    await copyBlockOutline("copy", "- payload", {
      blocks: [{ raw: "payload", sourceFormat: "md", children: [], marks: blockNow() }],
      sourcePages: [],
    });
    vi.spyOn(documentApi, "pasteClipboardPayload").mockRejectedValueOnce(new Error("private graph path"));
    const { root, dispose } = mount(() => (
      <For each={loadedPage("Paste")?.roots ?? []}>{(id) => <Block id={id} />}</For>
    ));
    try {
      paste(maybeEditorIn(root)!, "- payload");
      await vi.waitFor(() => expect(toasts().some((toast) => toast.message === "Couldn't paste these blocks.")).toBe(true));
      expect(toasts().map((toast) => toast.message).join(" ")).not.toContain("private graph path");
    } finally {
      dispose();
    }
  });
  it("preserves a cut id and resolves a seeded live reference through the renderer path", async () => {
    const host = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    const preserved = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
    // A cut keeps its ids only once the cut source is published, through the
    // page host; the host read the pages the window shows.
    openAsLoaded(await bindTestHost());
    seedHost(host);
    ensurePageLoaded({
      name: "Source", kind: "page", title: "Source", pre_block: null, format: "md",
      blocks: [{ id: preserved, raw: `identity\nid:: ${preserved}`, collapsed: false, children: [] }],
    });
    ensurePageLoaded({
      name: "References", kind: "page", title: "References", pre_block: null, format: "md",
      blocks: [{ id: "referrer", raw: `See ((${preserved}))`, collapsed: false, children: [] }],
    });
    setGraphMeta({ root: "/graph" } as any);
    vi.spyOn(backend(), "writeRich").mockResolvedValue();
    const resolveBlocks = vi.spyOn(backend(), "resolveBlocks")
      .mockResolvedValueOnce([null])
      .mockImplementation(async (ids) => ids.map((id) => id === preserved && doc.byId[id]
        ? {
            page: doc.byId[id].page,
            kind: "page" as const,
            blocks: [{ id, raw: doc.byId[id].raw, collapsed: doc.byId[id].collapsed, children: [] }],
          }
        : null));
    await copyBlockOutline("cut", "- identity", buildClipboardPayload([preserved])!);
    deleteBlock(preserved);

    const { root, dispose } = mount(() => (
      <For each={loadedPage("Paste")?.roots ?? []}>{(id) => <Block id={id} />}</For>
    ));
    try {
      paste(maybeEditorIn(root)!, "- identity");
      await vi.waitFor(() => {
        expect(doc.byId[preserved]?.raw).toBe(`identity\nid:: ${preserved}`);
        expect(doc.byId[preserved]).toBeDefined();
      });
    } finally {
      dispose();
    }

    const referenceRaw = doc.byId.referrer.raw;
    const rendered = mount(() => <AstBody raw={referenceRaw} blockId="referrer" format="md" />);
    try {
      await vi.waitFor(() => {
        expect(rendered.root.querySelector(".block-ref")?.textContent).toBe("identity");
        expect(rendered.root.querySelector(".block-ref-missing")).toBeNull();
      });
      expect(resolveBlocks).toHaveBeenLastCalledWith([preserved]);
      expect(resolveBlocks).toHaveBeenCalledTimes(2);
    } finally {
      rendered.dispose();
    }
  });

  it("keeps collapsed metadata and applies it immediately on copy-paste", async () => {
    const host = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";
    seedHost(host);
    setGraphMeta({ root: "/graph" } as any);
    vi.spyOn(backend(), "writeRich").mockResolvedValue();
    await copyBlockOutline("copy", "- folded\n\t- child", {
      blocks: [{
        raw: "folded\ncollapsed:: true",
        sourceFormat: "md",
        children: [{ raw: "child", sourceFormat: "md", children: [], marks: blockNow() }], marks: blockNow(),
      }],
      sourcePages: [],
    });

    const { root, dispose } = mount(() => (
      <For each={loadedPage("Paste")?.roots ?? []}>{(id) => <Block id={id} />}</For>
    ));
    try {
      paste(maybeEditorIn(root)!, "- folded\n\t- child");
      await vi.waitFor(() => {
        const pasted = doc.byId[loadedPage("Paste")!.roots[0]];
        expect(pasted.raw).toBe("folded\ncollapsed:: true");
        expect(pasted.collapsed).toBe(true);
      });
    } finally {
      dispose();
    }
  });

  it("replays the private full subtree for foreign equal text", async () => {
    const host = "dddddddd-dddd-4ddd-8ddd-dddddddddddd";
    seedHost(host);
    setGraphMeta({ root: "/graph" } as any);
    vi.spyOn(backend(), "writeRich").mockResolvedValue();
    await copyBlockOutline("copy", "- parent", {
      blocks: [{
        raw: "parent\ncollapsed:: true",
        sourceFormat: "md",
        children: [{ raw: "private child", sourceFormat: "md", children: [], marks: blockNow() }], marks: blockNow(),
      }],
      sourcePages: [],
    });
    const { root, dispose } = mount(() => (
      <For each={loadedPage("Paste")?.roots ?? []}>{(id) => <Block id={id} />}</For>
    ));
    try {
      paste(maybeEditorIn(root)!, "- parent");
      await vi.waitFor(() => {
        const replayed = doc.byId[loadedPage("Paste")!.roots[0]];
        expect(doc.byId[replayed.children[0]].raw).toBe("private child");
        expect(replayed.collapsed).toBe(true);
      });
    } finally {
      dispose();
    }
  });

  it("does not consult or consume the slot for the raw-paste latch", async () => {
    const host = "eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee";
    seedHost(host);
    setGraphMeta({ root: "/graph" } as any);
    vi.spyOn(backend(), "writeRich").mockResolvedValue();
    await copyBlockOutline("cut", "- payload", {
      blocks: [{ raw: `payload\nid:: bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb`, sourceFormat: "md", children: [], marks: blockNow() }],
      sourcePages: [],
    });
    const { root, dispose } = mount(() => (
      <For each={loadedPage("Paste")?.roots ?? []}>{(id) => <Block id={id} />}</For>
    ));
    try {
      const textarea = maybeEditorIn(root)!;
      textarea.keydown(new KeyboardEvent("keydown", {
        key: "v", code: "KeyV", ctrlKey: true, shiftKey: true, bubbles: true, cancelable: true,
      }));
      paste(textarea, "- payload");
      expect(doc.byId[host].raw).toBe("- payload");
      expect(peekClipboardPayload()?.op).toBe("cut");
      expect(doc.byId["bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb"]).toBeUndefined();
    } finally {
      dispose();
    }
  });

  it("clears the slot on a non-matching non-empty paste", async () => {
    const host = "ffffffff-ffff-4fff-8fff-ffffffffffff";
    seedHost(host);
    setGraphMeta({ root: "/graph" } as any);
    vi.spyOn(backend(), "writeRich").mockResolvedValue();
    await copyBlockOutline("copy", "- payload", {
      blocks: [{ raw: "payload", sourceFormat: "md", children: [], marks: blockNow() }],
      sourcePages: [],
    });
    const { root, dispose } = mount(() => (
      <For each={loadedPage("Paste")?.roots ?? []}>{(id) => <Block id={id} />}</For>
    ));
    try {
      paste(maybeEditorIn(root)!, "foreign text");
      expect(peekClipboardPayload()).toBeNull();
    } finally {
      dispose();
    }
  });

  it("bypasses the payload branch inside a syntax-sensitive fence", async () => {
    const host = "99999999-9999-4999-8999-999999999999";
    const fenced: BlockDto = { id: host, raw: "```\n\n```", collapsed: false, children: [] };
    loadSingle({ name: "Paste", kind: "page", title: "Paste", pre_block: null, blocks: [fenced], format: "md" });
    startEditing(host, 4);
    setGraphMeta({ root: "/graph" } as any);
    vi.spyOn(backend(), "writeRich").mockResolvedValue();
    await copyBlockOutline("cut", "- payload", {
      blocks: [{ raw: `payload\nid:: bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb`, sourceFormat: "md", children: [], marks: blockNow() }],
      sourcePages: [],
    });
    const { root, dispose } = mount(() => (
      <For each={loadedPage("Paste")?.roots ?? []}>{(id) => <Block id={id} />}</For>
    ));
    try {
      const textarea = maybeEditorIn(root)!;
      textarea.select(4, 4);
      paste(textarea, "- payload");
      expect(peekClipboardPayload()?.op).toBe("cut");
      expect(doc.byId["bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb"]).toBeUndefined();
    } finally {
      dispose();
    }
  });

  it("clears a stale slot on mismatching text pasted inside a syntax-sensitive fence", async () => {
    const host = "88888888-8888-4888-8888-888888888888";
    const fenced: BlockDto = { id: host, raw: "```\n\n```", collapsed: false, children: [] };
    loadSingle({ name: "Paste", kind: "page", title: "Paste", pre_block: null, blocks: [fenced], format: "md" });
    startEditing(host, 4);
    setGraphMeta({ root: "/graph" } as any);
    vi.spyOn(backend(), "writeRich").mockResolvedValue();
    await copyBlockOutline("cut", "- payload", {
      blocks: [{ raw: `payload\nid:: bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb`, sourceFormat: "md", children: [], marks: blockNow() }],
      sourcePages: [],
    });
    const { root, dispose } = mount(() => (
      <For each={loadedPage("Paste")?.roots ?? []}>{(id) => <Block id={id} />}</For>
    ));
    try {
      const textarea = maybeEditorIn(root)!;
      textarea.select(4, 4);
      paste(textarea, "foreign text");
      expect(peekClipboardPayload()).toBeNull();
    } finally {
      dispose();
    }
  });
});
