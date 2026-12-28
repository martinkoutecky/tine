// What both block editors do with each kind of key: a bare Tab, a Tab with a
// modifier, one of the webview's own reload keys, and a key someone else took.
// Driven through the real dispatcher and shortcut table.
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { For } from "solid-js";
import { render } from "solid-js/web";
import { editorIn } from "../tests/editorDriver";
import { onBothEditors } from "../tests/editorKind";
import { startEditing } from "../document/editorController";
import { installKeybindings } from "../actions/keybindings";
import { initParser } from "../text/parse";
import { loadedPage, resetStore } from "../document";
import { loadSingle } from "../document/workingSet";
import { doc } from "../document/model";
import { Block } from "../render/BlockView";

vi.mock("../interface/backend", async original => {
  const real = await original<typeof import("../interface/backend")>();
  return { ...real, isTauri: () => true };
});

beforeAll(async () => {
  await initParser();
  if (!Range.prototype.getClientRects) Range.prototype.getClientRects = () => [] as unknown as DOMRectList;
  if (!Range.prototype.getBoundingClientRect) Range.prototype.getBoundingClientRect = () => new DOMRect();
});

const cleanups: (() => void)[] = [];
afterEach(() => {
  cleanups.splice(0).reverse().forEach(run => run());
  resetStore();
  document.body.innerHTML = "";
});

function mount(raw = "hello", overrides: Record<string, string> = {}) {
  loadSingle({ name: "Keys", title: "Keys", kind: "page", pre_block: null, blocks: [
    { id: "previous", raw: "parent", collapsed: false, children: [] },
    { id: "current", raw, collapsed: false, children: [] },
  ] });
  cleanups.push(installKeybindings(overrides));
  startEditing("current", raw.length);
  const root = document.createElement("div");
  document.body.append(root);
  cleanups.push(render(() => <For each={loadedPage("Keys")?.roots ?? []}>{id => <Block id={id} />}</For>, root));
  return () => editorIn(root);
}

const press = (editor: ReturnType<typeof mount>, key: string, init: KeyboardEventInit = {}) =>
  editor().keydown({ key, code: init.code ?? (key === "Tab" ? "Tab" : ""), ...init });
const superKey = (type: "keydown" | "keyup") =>
  window.dispatchEvent(new KeyboardEvent(type, { key: "Super", code: "SuperLeft", bubbles: true }));

const MODIFIED = [
  ["Ctrl", { ctrlKey: true }],
  ["Ctrl+Shift", { ctrlKey: true, shiftKey: true }],
  ["Alt", { altKey: true }],
  ["Meta", { metaKey: true }],
] as const;

describe("what an editor does with each kind of key", () => {
  onBothEditors(() => {
    it.each(["Tab", "Unidentified"])("Tab indents and Shift+Tab outdents (Shift+Tab reported as %s)", async shiftKeyName => {
      const editor = mount();
      expect(press(editor, "Tab").defaultPrevented).toBe(true);
      await vi.waitFor(() => expect(doc.byId.current.parent).toBe("previous"));
      expect(press(editor, shiftKeyName, { code: "Tab", shiftKey: true }).defaultPrevented).toBe(true);
      await vi.waitFor(() => expect(doc.byId.current.parent).toBeNull());
      expect(doc.byId.current.raw).toBe("hello");
    });

    it.each(MODIFIED)("Tab with %s does nothing", (_, init) => {
      const editor = mount();
      expect(press(editor, "Tab", init).defaultPrevented).toBe(false);
      expect(doc.byId.current.parent).toBeNull();
      expect(editor().value()).toBe("hello");
    });

    it("Tab with Super held does nothing", () => {
      const editor = mount();
      superKey("keydown");
      cleanups.push(() => void superKey("keyup"));
      expect(press(editor, "Tab").defaultPrevented).toBe(false);
      expect(doc.byId.current.parent).toBeNull();
    });

    it("a command bound to a modified Tab runs in CM6 only", async () => {
      const editor = mount("hello", { "editor/bold": "alt+tab" });
      editor().select(0, 5);
      const event = press(editor, "Tab", { altKey: true });
      expect(event.defaultPrevented).toBe(editor().kind === "cm6");
      expect(editor().value()).toBe(editor().kind === "cm6" ? "**hello**" : "hello");
    });

    it("Tab takes the chosen completion, and a modified Tab leaves it open", async () => {
      const editor = mount("```js");
      editor().element.focus();
      editor().select(5);
      editor().reportInput({ bubbles: true, inputType: "insertText", data: "s" });
      if (editor().kind === "cm6") editor().input("```js", 5);
      await vi.waitFor(() => expect(document.querySelector(".autocomplete .ac-item")).not.toBeNull());
      for (const [, init] of MODIFIED) {
        press(editor, "Tab", init);
        expect(doc.byId.current.raw).toBe("```js");
        expect(document.querySelector(".autocomplete .ac-item")).not.toBeNull();
      }
      expect(press(editor, "Tab").defaultPrevented).toBe(true);
      await vi.waitFor(() => expect(doc.byId.current.raw).toBe("```javascript"));
      expect(doc.byId.current.parent).toBeNull();
    });

    it.each([
      ["f5", "F5", {}],
      ["mod+r", "r", { code: "KeyR", ctrlKey: true }],
      ["mod+shift+r", "R", { code: "KeyR", ctrlKey: true, shiftKey: true }],
    ] as const)("the reload key %s runs the command bound to it", async (binding, key, init) => {
      const editor = mount("hello", { "editor/bold": binding });
      editor().select(0, 5);
      expect(press(editor, key, init).defaultPrevented).toBe(true);
      await vi.waitFor(() => expect(editor().value()).toBe("**hello**"));
    });

    it.each([
      ["F5", {}],
      ["R", { code: "KeyR", ctrlKey: true, shiftKey: true }],
    ] as const)("the unbound reload key %s does nothing", (key, init) => {
      const editor = mount();
      editor().select(0, 5);
      expect(press(editor, key, init).defaultPrevented).toBe(true);
      expect(editor().value()).toBe("hello");
      expect(loadedPage("Keys")!.roots).toEqual(["previous", "current"]);
    });

    it("a key taken before it reaches the editor is left alone", () => {
      const editor = mount();
      const take = (e: KeyboardEvent) => { e.preventDefault(); e.stopImmediatePropagation(); };
      window.addEventListener("keydown", take, true);
      cleanups.push(() => window.removeEventListener("keydown", take, true));
      press(editor, "Enter");
      press(editor, "Tab");
      expect(editor().value()).toBe("hello");
      expect(doc.byId.current.parent).toBeNull();
      expect(loadedPage("Keys")!.roots).toEqual(["previous", "current"]);
    });

    it("a cancelled Enter splits in the textarea editor only", () => {
      const editor = mount();
      const take = (e: KeyboardEvent) => e.preventDefault();
      window.addEventListener("keydown", take, true);
      cleanups.push(() => window.removeEventListener("keydown", take, true));
      press(editor, "Enter");
      expect(loadedPage("Keys")!.roots.length).toBe(editor().kind === "cm6" ? 2 : 3);
    });
  });
});
