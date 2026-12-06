import { createRoot } from "solid-js";
import { expect, vi } from "vitest";
import { backend, type Backend, type GraphAnswersChange } from "../backend";
import { invalidateBinding } from "../binding";
import { loadBrowserCore } from "../browserCore";
import { applyNameDelta, installNameIndex, resolveName } from "../nameIndex";
import { setGraphMeta } from "../graphSession";
import type { GraphMeta, PageInventory, PageKind, PageRead } from "../types";

export async function publishNames(files: Record<string, string>, name: string) {
  const { BrowserGraph } = await loadBrowserCore();
  const encode = (text: string) => new Uint8Array(new TextEncoder().encode(text));
  const graph = new BrowserGraph(Object.keys(files), Object.values(files).map(encode), JSON.stringify({ editable: true }));
  const api = backend() as Backend & { nameSnapshot: NonNullable<Backend["nameSnapshot"]> };
  vi.spyOn(api, "graphBindingGeneration").mockReturnValue(1);
  vi.spyOn(api, "nameSnapshot").mockImplementation(async () => graph.name_snapshot_json(1n));
  setGraphMeta(JSON.parse(graph.graph_meta_json()) as GraphMeta);
  const dispose = createRoot(dispose => {
    installNameIndex();
    return dispose;
  });
  await vi.waitFor(() => expect(resolveName(name).kind).not.toBe("unknown"));
  return {
    inventory: (): PageInventory => JSON.parse(graph.page_inventory_json()),
    readName: (name: string, kind: PageKind): PageRead | null => JSON.parse(graph.get_page_json(name, kind === "journal")),
    replace(changes: Record<string, string | null>) {
      const { answers } = JSON.parse(graph.replace_files(Object.keys(changes), Object.values(changes).map(text => text === null ? null : encode(text)))) as { answers: GraphAnswersChange };
      expect(typeof answers.nameDelta).toBe("string");
      applyNameDelta(answers.nameDelta!);
    },
    close() {
      dispose();
      invalidateBinding();
      graph.free();
    },
  };
}
