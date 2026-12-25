// GH #1007: moving the caret into Settings takes it out of the block being
// edited. The typed text stays, and Escape still works from the search box.
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { For } from "solid-js";
import { render } from "solid-js/web";
import { maybeEditorIn } from "../tests/editorDriver";
import { initParser } from "../text/parse";
import { loadedPage, resetStore } from "../document";
import { loadSingle } from "../document/workingSet";
import { doc } from "../document/model";
import { editingId, endEdit, startEditing } from "../document/editorController";
import { installKeybindings } from "../actions/keybindings";
import { overlayWindowId } from "../actions";
import { Block } from "../render/BlockView";
import { WindowOverlays } from "./WindowOverlays";
import { closeSettings, openSettings, settingsOpen } from "../ui";

const ID = "10070000-1111-4111-8111-111111111111";
let dispose = () => {};
let keys = () => {};

beforeAll(() => initParser());
beforeAll(() => import("../settings/Settings")); // its first transform can outlast a wait
afterEach(() => {
  dispose(); keys(); closeSettings(); endEdit("page-navigation"); resetStore(); vi.restoreAllMocks(); document.body.replaceChildren();
});

it("keeps the typed text when Settings opens over an edit, and Escape clears the query, then closes", async () => {
  // The app window keeps focus while focus moves inside it (jsdom says otherwise mid-blur).
  vi.spyOn(document, "hasFocus").mockReturnValue(true);
  keys = installKeybindings();
  loadSingle({ name: "Notes", kind: "page", title: "Notes", pre_block: null, blocks: [
    { id: ID, raw: "before", collapsed: false, children: [] },
  ] });
  startEditing(ID, 6);
  const root = document.createElement("div");
  document.body.append(root);
  dispose = render(() => <><For each={loadedPage("Notes")?.roots ?? []}>{(id) => <Block id={id} />}</For><WindowOverlays windowId={overlayWindowId()} /></>, root);
  const editor = maybeEditorIn(root, ID)!;
  editor.focus();
  editor.input("before and after");

  openSettings();
  const box = () => document.querySelector<HTMLInputElement>(".settings-search-input")!;
  await vi.waitFor(() => expect(box()).not.toBeNull());
  await new Promise((resolve) => setTimeout(resolve, 0));
  expect(document.activeElement).toBe(box());
  expect(doc.byId[ID].raw).toBe("before and after");
  expect(editingId()).toBeNull();

  box().value = "mode";
  box().dispatchEvent(new InputEvent("input", { bubbles: true }));
  const escape = () => box().dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
  escape();
  expect(box().value).toBe("");
  expect(settingsOpen()).toBe(true);
  escape();
  expect(settingsOpen()).toBe(false);
  expect(doc.byId[ID].raw).toBe("before and after");
});
