import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { For, onMount } from "solid-js";
import { render } from "solid-js/web";

// Whether the CM6 code was ever asked for: it starts absent, as in a window that has just opened.
const engine = vi.hoisted(() => ({ requested: vi.fn() }));
vi.mock("../editor/Cm6BlockEditor", async original => { engine.requested(); return original(); });
vi.mock("../appIdentity", () => ({ APP_UPDATE_CHANNEL: "beta", APP_PRODUCT_NAME: "Tine" }));
// Own the real preference. Off at import keeps the setup hooks from loading the CM6 code.
vi.mock("../editor/cm6Setting", async original => {
  const setting = await original<typeof import("../editor/cm6Setting")>();
  setting.setCm6EditorEnabled(false);
  return setting;
});

import { Block, SurfaceContext } from "./BlockView";
import { backend } from "../interface/backend";
import { loadedPage, resetStore } from "../document";
import { loadSingle } from "../document/workingSet";
import { endEdit, startEditing } from "../document/editorController";
import { maybeEditorIn } from "../tests/editorDriver";
import { preloadChosenEditor } from "../editor";
import { preloadCm6Editor } from "../editor/EditorGate";
import { cm6EditorEnabled, initCm6EditorSetting, setCm6EditorEnabled } from "../editor/cm6Setting";

let dispose: (() => void) | undefined;
const flush = () => new Promise<void>(resolve => setTimeout(resolve, 0));
const kind = (host: HTMLElement) => maybeEditorIn(host)?.kind ?? "none";

beforeEach(() => {
  vi.spyOn(document, "hasFocus").mockReturnValue(true);
  if (!Range.prototype.getClientRects) Range.prototype.getClientRects = () => [] as unknown as DOMRectList;
  if (!Range.prototype.getBoundingClientRect) Range.prototype.getBoundingClientRect = () => new DOMRect();
  vi.spyOn(backend(), "setAppBool").mockResolvedValue();
  vi.spyOn(backend(), "getBacklinks").mockResolvedValue({ rev: "0", answer: [] });
  vi.spyOn(backend(), "getUnlinkedRefs").mockResolvedValue({ rev: "0", answer: [] });
  vi.spyOn(backend(), "getBlockRefCounts").mockResolvedValue({ rev: "0", answer: {} });
});

afterEach(async () => {
  dispose?.(); dispose = undefined;
  endEdit("page-navigation");
  resetStore();
  setCm6EditorEnabled(false);
  await flush();
  document.body.replaceChildren();
  vi.restoreAllMocks();
});

function show(start?: () => void): HTMLElement {
  loadSingle({ name: "Slow load", title: "Slow load", kind: "page", format: "md", pre_block: null,
    blocks: [{ id: "only", raw: "hello", collapsed: false, children: [] }] });
  const host = document.createElement("div"); document.body.append(host);
  dispose = render(() => {
    start?.();
    return <SurfaceContext.Provider value="main">
      <For each={loadedPage("Slow load")?.roots}>{id => <Block id={id} />}</For>
    </SurfaceContext.Provider>;
  }, host);
  return host;
}

// Off runs first: the CM6 code, once asked for, stays for the rest of the file.
it.each([false, true])("an edit during the window's first read of the choice %s has the text box at once", async stored => {
  setCm6EditorEnabled(true); // the value before anything is read
  await flush();
  // A big graph keeps the backend busy at launch: the reply to the startup read lands after the first click.
  let reply!: (value: boolean) => void;
  vi.spyOn(backend(), "getAppBool").mockReturnValue(new Promise<boolean>(resolve => { reply = resolve; }));
  let loading!: Promise<void>;
  let loaded!: () => Promise<void> | undefined;
  // App.tsx's start order.
  const host = show(() => {
    onMount(() => { loading = initCm6EditorSetting(); });
    loaded = preloadChosenEditor();
  });
  await flush();
  startEditing("only", 0, null);
  expect.soft(kind(host)).toBe("textarea");

  reply(stored);
  await loading;
  await loaded();
  await flush();
  expect(cm6EditorEnabled()).toBe(stored);
  expect(kind(host)).toBe("textarea"); // this edit keeps its editor
  expect(maybeEditorIn(host)!.value()).toBe("hello");
  expect(maybeEditorIn(host)!.selection()).toEqual([0, 0]);
  expect(engine.requested).toHaveBeenCalledTimes(stored ? 1 : 0);

  endEdit("page-navigation");
  startEditing("only", 0, null);
  expect(kind(host)).toBe(stored ? "cm6" : "textarea");
});

it.each([false, true])("an edit during a read again, after another window's change, has the choice %s it has, at once", async known => {
  await preloadCm6Editor();
  vi.spyOn(backend(), "getAppBool").mockResolvedValue(known);
  await initCm6EditorSetting();
  vi.spyOn(backend(), "getAppBool").mockReturnValue(new Promise<boolean>(() => {}));
  void initCm6EditorSetting();
  const host = show();
  startEditing("only", 0, null);
  expect(kind(host)).toBe(known ? "cm6" : "textarea");
});
