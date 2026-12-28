import { maybeEditorIn } from "./tests/editorDriver";
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { Block, SurfaceContext } from "./render/BlockView";
import { doc } from "./document/model";
import { startEditing } from "./document/editorController";
import { backend } from "./interface/backend";
import { initParser } from "./text/parse";
import { loadedPage, resetStore } from "./document";
import { loadSingle } from "./document/workingSet";
import { installFileDrop } from "./filedrop";

const drag = vi.hoisted(() => ({ listener: null as null | ((event: any) => Promise<void>) }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    onDragDropEvent: async (listener: (event: any) => Promise<void>) => {
      drag.listener = listener;
      return () => { drag.listener = null; };
    },
  }),
}));

beforeAll(() => initParser());
afterEach(() => { vi.restoreAllMocks(); resetStore(); document.body.innerHTML = ""; });

it("binds the second file of a drop to the generation captured at drop time", async () => {
  loadSingle({ name: "Drop", title: "Drop", kind: "page", pre_block: null,
    blocks: [{ id: "drop-host", raw: "host", collapsed: false, children: [] }] });
  expect(loadedPage("Drop")?.roots).toContain("drop-host");
  const host = document.createElement("div"); host.dataset.blockId = "drop-host";
  Object.defineProperty(document, "elementFromPoint", { configurable: true, value: () => host });
  let generation = 1;
  vi.spyOn(backend(), "graphBindingGeneration").mockImplementation(() => generation);
  let finishFirst!: (name: string) => void;
  const first = new Promise<string>((resolve) => { finishFirst = resolve; });
  const writes: number[] = [];
  vi.spyOn(backend(), "importAsset").mockImplementation(async (_path, _name, requested) => {
    const target = requested ?? generation; // old TauriBackend leased current graph
    writes.push(target);
    if (writes.length === 1) return first;
    if (target !== generation) throw new Error("stale-graph-binding");
    return "second.png";
  });
  const uninstall = await installFileDrop();
  try {
    const dropped = drag.listener!({ payload: { type: "drop", paths: ["/tmp/first.png", "/tmp/second.png"], position: { x: 1, y: 1 } } });
    await vi.waitFor(() => expect(writes).toEqual([1])); // the file's name is asked first
    generation = 2;
    finishFirst("first.png");
    await dropped;
    expect(writes).toEqual([1, 1]);
  } finally { uninstall(); }
});

it.each(["main", "pane:split", "sidebar:item"])("%s drops land beside the target without replacing its live edit", async surface => {
  loadSingle({ name: "Drop", title: "Drop", kind: "page", pre_block: null,
    blocks: [{ id: "drop-host", raw: "host", collapsed: false, children: [] }] });
  startEditing("drop-host", 4, null, surface);
  const root = document.createElement("div"); document.body.append(root);
  const dispose = render(() => <SurfaceContext.Provider value={surface}><Block id="drop-host" /></SurfaceContext.Provider>, root);
  Object.defineProperty(document, "elementFromPoint", { configurable: true, value: () => root.querySelector("[data-block-id]") });
  let finish!: (name: string) => void;
  vi.spyOn(backend(), "importAsset").mockReturnValue(new Promise(r => { finish = r; }));
  const uninstall = await installFileDrop();
  try {
    const dropped = drag.listener!({ payload: { type: "drop", paths: ["/tmp/photo.jpg"], position: { x: 1, y: 1 } } });
    const ta = maybeEditorIn(root)!; ta.input("host edited");
    expect(loadedPage("Drop")!.roots).toHaveLength(1); // data precedes reference
    finish("saved.jpg"); await dropped;
    expect(doc.byId["drop-host"].raw).toBe("host edited");
    expect(loadedPage("Drop")!.roots.map(id => doc.byId[id].raw)).toEqual(["host edited", "![](../assets/saved.jpg)"]);
    expect(ta.value()).toBe("host edited");
  } finally { uninstall(); dispose(); }
});
