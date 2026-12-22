import { maybeEditorIn } from "../tests/editorDriver";
import { expect, it, vi } from "vitest";

it("cold capture Block mounts before parser init and publishes identity when ready", async () => {
  // Capture paints its seeded empty editor before this WebView initializes wasm.
  vi.resetModules();
  await import("../shell/installRenderSlots");
  const { render } = await import("solid-js/web");
  const { Block } = await import("../render/BlockView");
  const { cm6EditorEnabled } = await import("./cm6Setting");
  if (cm6EditorEnabled()) await (await import("./EditorGate")).preloadCm6Editor();
  const { ensurePageLoaded, resetStore } = await import("../document/workingSet");
  const { startEditing, endEdit } = await import("../document/editorController");
  const { initParser, parserReady } = await import("../text/parse");
  expect(parserReady()).toBe(false);
  ensurePageLoaded({ name: "ColdCapture", title: "ColdCapture", kind: "page", pre_block: null,
    blocks: [{ id: "scratch", raw: "", collapsed: false, children: [] }] });
  startEditing("scratch", 0);
  const root = document.createElement("div");
  document.body.append(root);
  let dispose: (() => void) | undefined;
  try {
    dispose = render(() => Block({ id: "scratch" }), root);
    expect(maybeEditorIn(root)).not.toBeNull();
    expect(root.querySelector(".ls-block")?.hasAttribute("data-block-ref")).toBe(false);
    await initParser();
    expect(root.querySelector(".ls-block")?.getAttribute("data-block-ref")).toBe("scratch");
    expect(maybeEditorIn(root)).not.toBeNull();
  } finally {
    dispose?.();
    endEdit("page-navigation");
    resetStore();
    root.remove();
  }
});

// Quick Capture takes keys before the parser is there: `#` offers nothing yet, and `::` lists the graph's keys.
it("a cold editor takes a typed trigger without an error", async () => {
  vi.resetModules();
  await import("../shell/installRenderSlots");
  const { backend } = await import("../interface");
  const { editorCompletions } = await import("./editorCompletions");
  const { parserReady } = await import("../text/parse");
  const { createRoot } = await import("solid-js");
  expect(parserReady()).toBe(false);
  vi.spyOn(backend(), "queryFacets").mockResolvedValue([["status", []]]);
  let text = "";
  const { completion, dispose } = createRoot(dispose => ({ dispose, completion: editorCompletions({
    id: "scratch", format: () => "md", current: () => true, composing: () => false, suppressTriggers: () => false,
    text: () => text, selection: () => [text.length, text.length], caret: () => text.length,
    rawBeforeCommit: () => text, visible: () => text, element: () => document.body, closed: () => {},
    languagePicker: () => {}, resultTarget: () => undefined,
  } as unknown as Parameters<typeof editorCompletions>[0]) }));
  try {
    for (text of ["#", "#a", "::"]) await completion.updateAutocomplete();
    expect(completion.acItems().map(item => item.label)).toEqual(["status"]);
  } finally { dispose(); }
});
