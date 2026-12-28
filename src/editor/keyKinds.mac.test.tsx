// On a Mac `mod` is Command, so Ctrl+Tab must still not read as a bare Tab.
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { editorIn } from "../tests/editorDriver";
import { onBothEditors } from "../tests/editorKind";
import { startEditing } from "../document/editorController";
import { eventToBindingString } from "../actions";
import { installKeybindings } from "../actions/keybindings";
import { initParser } from "../text/parse";
import { resetStore } from "../document";
import { loadSingle } from "../document/workingSet";
import { doc } from "../document/model";
import { Block } from "../render/BlockView";

vi.hoisted(() => { Object.defineProperty(navigator, "platform", { value: "MacIntel", configurable: true }); });

beforeAll(async () => { await initParser(); });
let dispose: (() => void)[] = [];
afterEach(() => {
  dispose.splice(0).forEach(run => run());
  resetStore();
  document.body.innerHTML = "";
});

describe("Tab with a modifier on a Mac", () => {
  it("reads Command as mod here", () => {
    expect(eventToBindingString(new KeyboardEvent("keydown", { key: "k", code: "KeyK", metaKey: true }))).toBe("mod+k");
  });
  onBothEditors(() => {
    it.each([{ ctrlKey: true }, { ctrlKey: true, shiftKey: true }, { metaKey: true }])("does nothing (%o)", init => {
      loadSingle({ name: "Mac", title: "Mac", kind: "page", pre_block: null, blocks: [
        { id: "previous", raw: "parent", collapsed: false, children: [] },
        { id: "current", raw: "hello", collapsed: false, children: [] },
      ] });
      dispose.push(installKeybindings());
      startEditing("current", 0);
      const root = document.createElement("div");
      document.body.append(root);
      dispose.push(render(() => <Block id="current" />, root));
      const event = editorIn(root).keydown({ key: "Tab", code: "Tab", ...init });
      expect(event.defaultPrevented).toBe(false);
      expect(doc.byId.current.parent).toBeNull();
    });
  });
});
