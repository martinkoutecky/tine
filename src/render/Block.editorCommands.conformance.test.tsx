// The editor command table through both engines' adapters (`editorCommandTable`):
// every command, over three editor states, gives one outcome in the textarea and in
// CodeMirror, the outcome develop gave. Text commands are checked after Undo too.
import { For } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { backend } from "../interface/backend";
import { editingId, endEdit, startEditing } from "../document/editorController";
import { initParser } from "../text/parse";
import { node, loadedPage, resetStore, undo } from "../document";
import { loadSingle } from "../document/workingSet";
import { clearSelection, selectedIds } from "../actions";
import { setToasts } from "../toasts";
import type { BlockDto, PageDto, WireGroup } from "../types";
import { Block } from "./BlockView";
import { installKeybindings } from "../actions/keybindings";
import { useEditorKind } from "../tests/editorKind";
import { maybeEditorIn, type EditorKind } from "../tests/editorDriver";
import { dispatchFocusedEditorCommand, type MobileEditorCommandId } from "../actions/editorCommandBridge";

class AllNearObserver implements IntersectionObserver {
  readonly root = null; readonly rootMargin = "0px"; readonly thresholds = [0];
  constructor(private readonly callback: IntersectionObserverCallback) {}
  disconnect(): void {}
  takeRecords(): IntersectionObserverEntry[] { return []; }
  unobserve(): void {}
  observe(target: Element): void { this.callback([{ isIntersecting: true, target } as IntersectionObserverEntry], this); }
}

const leaf = (id: string, raw: string, children: BlockDto[] = []): BlockDto => ({ id, raw, collapsed: false, children });
const states = {
  "whole-selection": { children: false, embed: false, selection: [0, 10] },
  "children-unfolded": { children: true, embed: false, selection: [10, 10] },
  "embed-root": { children: true, embed: true, selection: [10, 10] },
} as const;
type StateName = keyof typeof states;
const keys: Record<string, KeyboardEventInit & { key: string }> = {
  "bold": { key: "b", ctrlKey: true }, "italics": { key: "i", ctrlKey: true },
  "strike-through": { key: "S", ctrlKey: true, shiftKey: true }, "highlight": { key: "H", ctrlKey: true, shiftKey: true },
  "insert-link": { key: "l", ctrlKey: true }, "cycle-todo": { key: "Enter", ctrlKey: true }, "comment": { key: "r", ctrlKey: true },
  "copy-embed": { key: "C", ctrlKey: true, shiftKey: true }, "select-all": { key: "a", ctrlKey: true },
  "collapse": { key: "ArrowUp", ctrlKey: true }, "expand": { key: "ArrowDown", ctrlKey: true },
  "move-block-up": { key: "ArrowUp", altKey: true, shiftKey: true }, "move-block-down": { key: "ArrowDown", altKey: true, shiftKey: true },
  "indent": { key: "Tab" }, "outdent": { key: "Tab", shiftKey: true }, "new-sibling-after-subtree": { key: "Enter", altKey: true },
  "select-block-up": { key: "ArrowUp", shiftKey: true }, "select-block-down": { key: "ArrowDown", shiftKey: true },
};
const textCommands = new Set(["bold", "italics", "strike-through", "highlight", "insert-link", "cycle-todo", "bridge:soft-newline"]);

// Develop's outcome: each page's outline, the edited block and the selected blocks; for a text command, the outline after Undo.
const expected: Record<string, string> = {
  "whole-selection | bold": "P: above:plain above target:**alpha beta** below:plain below @target  undo P: above:plain above target:alpha beta below:plain below",
  "whole-selection | italics": "P: above:plain above target:*alpha beta* below:plain below @target  undo P: above:plain above target:alpha beta below:plain below",
  "whole-selection | strike-through": "P: above:plain above target:~~alpha beta~~ below:plain below @target  undo P: above:plain above target:alpha beta below:plain below",
  "whole-selection | highlight": "P: above:plain above target:==alpha beta== below:plain below @target  undo P: above:plain above target:alpha beta below:plain below",
  "whole-selection | insert-link": "P: above:plain above target:[alpha beta]() below:plain below @target  undo P: above:plain above target:alpha beta below:plain below",
  "whole-selection | cycle-todo": "P: above:plain above target:LATER alpha beta below:plain below @target  undo P: above:plain above target:alpha beta below:plain below",
  "whole-selection | comment": "P: above:plain above target:alpha beta[new:\ntine.quote:: alpha beta\ntine.quote-prefix:: \ntine.quote-suffix:: \ntine.date:: DATE] below:plain below @new ",
  "whole-selection | copy-embed": "P: above:plain above target:alpha beta below:plain below @target ",
  "whole-selection | select-all": "P: above:plain above target:alpha beta below:plain below @none target",
  "whole-selection | collapse": "P: above:plain above target:alpha beta below:plain below @target ",
  "whole-selection | expand": "P: above:plain above target:alpha beta below:plain below @target ",
  "whole-selection | move-block-up": "P: target:alpha beta above:plain above below:plain below @target ",
  "whole-selection | move-block-down": "P: above:plain above below:plain below target:alpha beta @target ",
  "whole-selection | indent": "P: above:plain above[target:alpha beta] below:plain below @target ",
  "whole-selection | outdent": "P: above:plain above target:alpha beta below:plain below @target ",
  "whole-selection | new-sibling-after-subtree": "P: above:plain above target:alpha beta new: below:plain below @new ",
  "whole-selection | select-block-up": "P: above:plain above target:alpha beta below:plain below @none target",
  "whole-selection | select-block-down": "P: above:plain above target:alpha beta below:plain below @none target",
  "whole-selection | bridge:select-embedding-block": "P: above:plain above target:alpha beta below:plain below @target ",
  "whole-selection | bridge:soft-newline": "P: above:plain above target:\n below:plain below @target  undo P: above:plain above target:alpha beta below:plain below",
  "children-unfolded | bold": "P: above:plain above target:alpha beta****[c1:child one c2:child two] below:plain below @target  undo P: above:plain above target:alpha beta[c1:child one c2:child two] below:plain below",
  "children-unfolded | italics": "P: above:plain above target:alpha beta**[c1:child one c2:child two] below:plain below @target  undo P: above:plain above target:alpha beta[c1:child one c2:child two] below:plain below",
  "children-unfolded | strike-through": "P: above:plain above target:alpha beta~~~~[c1:child one c2:child two] below:plain below @target  undo P: above:plain above target:alpha beta[c1:child one c2:child two] below:plain below",
  "children-unfolded | highlight": "P: above:plain above target:alpha beta====[c1:child one c2:child two] below:plain below @target  undo P: above:plain above target:alpha beta[c1:child one c2:child two] below:plain below",
  "children-unfolded | insert-link": "P: above:plain above target:alpha beta[]()[c1:child one c2:child two] below:plain below @target  undo P: above:plain above target:alpha beta[c1:child one c2:child two] below:plain below",
  "children-unfolded | cycle-todo": "P: above:plain above target:LATER alpha beta[c1:child one c2:child two] below:plain below @target  undo P: above:plain above target:alpha beta[c1:child one c2:child two] below:plain below",
  "children-unfolded | comment": "P: above:plain above target:alpha beta[c1:child one c2:child two new:\ntine.quote:: \ntine.date:: DATE] below:plain below @new ",
  "children-unfolded | copy-embed": "P: above:plain above target:alpha beta\nid:: <uuid>[c1:child one c2:child two] below:plain below @target ",
  "children-unfolded | select-all": "P: above:plain above target:alpha beta[c1:child one c2:child two] below:plain below @target ",
  "children-unfolded | collapse": "P: above:plain above target+:alpha beta\ncollapsed:: true[c1:child one c2:child two] below:plain below @target ",
  "children-unfolded | expand": "P: above:plain above target:alpha beta[c1:child one c2:child two] below:plain below @target ",
  "children-unfolded | move-block-up": "P: target:alpha beta[c1:child one c2:child two] above:plain above below:plain below @target ",
  "children-unfolded | move-block-down": "P: above:plain above below:plain below target:alpha beta[c1:child one c2:child two] @target ",
  "children-unfolded | indent": "P: above:plain above[target:alpha beta[c1:child one c2:child two]] below:plain below @target ",
  "children-unfolded | outdent": "P: above:plain above target:alpha beta[c1:child one c2:child two] below:plain below @target ",
  "children-unfolded | new-sibling-after-subtree": "P: above:plain above target:alpha beta[c1:child one c2:child two] new: below:plain below @new ",
  "children-unfolded | select-block-up": "P: above:plain above target:alpha beta[c1:child one c2:child two] below:plain below @none target,c1,c2",
  "children-unfolded | select-block-down": "P: above:plain above target:alpha beta[c1:child one c2:child two] below:plain below @none target,c1,c2",
  "children-unfolded | bridge:select-embedding-block": "P: above:plain above target:alpha beta[c1:child one c2:child two] below:plain below @target ",
  "children-unfolded | bridge:soft-newline": "P: above:plain above target:alpha beta\n[c1:child one c2:child two] below:plain below @target  undo P: above:plain above target:alpha beta[c1:child one c2:child two] below:plain below",
  "embed-root | bold": "Src: first:first on src target:alpha beta****[c1:child one c2:child two] | HostPage: above:plain above host:{{embed ((target))}} below:plain below @target  undo Src: first:first on src target:alpha beta[c1:child one c2:child two] | HostPage: above:plain above host:{{embed ((target))}} below:plain below",
  "embed-root | italics": "Src: first:first on src target:alpha beta**[c1:child one c2:child two] | HostPage: above:plain above host:{{embed ((target))}} below:plain below @target  undo Src: first:first on src target:alpha beta[c1:child one c2:child two] | HostPage: above:plain above host:{{embed ((target))}} below:plain below",
  "embed-root | strike-through": "Src: first:first on src target:alpha beta~~~~[c1:child one c2:child two] | HostPage: above:plain above host:{{embed ((target))}} below:plain below @target  undo Src: first:first on src target:alpha beta[c1:child one c2:child two] | HostPage: above:plain above host:{{embed ((target))}} below:plain below",
  "embed-root | highlight": "Src: first:first on src target:alpha beta====[c1:child one c2:child two] | HostPage: above:plain above host:{{embed ((target))}} below:plain below @target  undo Src: first:first on src target:alpha beta[c1:child one c2:child two] | HostPage: above:plain above host:{{embed ((target))}} below:plain below",
  "embed-root | insert-link": "Src: first:first on src target:alpha beta[]()[c1:child one c2:child two] | HostPage: above:plain above host:{{embed ((target))}} below:plain below @target  undo Src: first:first on src target:alpha beta[c1:child one c2:child two] | HostPage: above:plain above host:{{embed ((target))}} below:plain below",
  "embed-root | cycle-todo": "Src: first:first on src target:LATER alpha beta[c1:child one c2:child two] | HostPage: above:plain above host:{{embed ((target))}} below:plain below @target  undo Src: first:first on src target:alpha beta[c1:child one c2:child two] | HostPage: above:plain above host:{{embed ((target))}} below:plain below",
  "embed-root | comment": "Src: first:first on src target:alpha beta[c1:child one c2:child two new:\ntine.quote:: \ntine.date:: DATE] | HostPage: above:plain above host:{{embed ((target))}} below:plain below @new ",
  "embed-root | copy-embed": "Src: first:first on src target:alpha beta\nid:: <uuid>[c1:child one c2:child two] | HostPage: above:plain above host:{{embed ((target))}} below:plain below @target ",
  "embed-root | select-all": "Src: first:first on src target:alpha beta[c1:child one c2:child two] | HostPage: above:plain above host:{{embed ((target))}} below:plain below @target ",
  "embed-root | collapse": "Src: first:first on src target:alpha beta[c1:child one c2:child two] | HostPage: above:plain above host:{{embed ((target))}}\ncollapsed:: true below:plain below @target ",
  "embed-root | expand": "Src: first:first on src target:alpha beta[c1:child one c2:child two] | HostPage: above:plain above host:{{embed ((target))}} below:plain below @target ",
  "embed-root | move-block-up": "Src: first:first on src target:alpha beta[c1:child one c2:child two] | HostPage: host:{{embed ((target))}} above:plain above below:plain below @target ",
  "embed-root | move-block-down": "Src: first:first on src target:alpha beta[c1:child one c2:child two] | HostPage: above:plain above below:plain below host:{{embed ((target))}} @target ",
  "embed-root | indent": "Src: first:first on src target:alpha beta[c1:child one c2:child two] | HostPage: above:plain above[host:{{embed ((target))}}] below:plain below @target ",
  "embed-root | outdent": "Src: first:first on src target:alpha beta[c1:child one c2:child two] | HostPage: above:plain above host:{{embed ((target))}} below:plain below @target ",
  "embed-root | new-sibling-after-subtree": "Src: first:first on src target:alpha beta[c1:child one c2:child two] new: | HostPage: above:plain above host:{{embed ((target))}} below:plain below @new ",
  "embed-root | select-block-up": "Src: first:first on src target:alpha beta[c1:child one c2:child two] | HostPage: above:plain above host:{{embed ((target))}} below:plain below @none host",
  "embed-root | select-block-down": "Src: first:first on src target:alpha beta[c1:child one c2:child two] | HostPage: above:plain above host:{{embed ((target))}} below:plain below @none host",
  "embed-root | bridge:select-embedding-block": "Src: first:first on src target:alpha beta[c1:child one c2:child two] | HostPage: above:plain above host:{{embed ((target))}} below:plain below @none host",
  "embed-root | bridge:soft-newline": "Src: first:first on src target:alpha beta\n[c1:child one c2:child two] | HostPage: above:plain above host:{{embed ((target))}} below:plain below @target  undo Src: first:first on src target:alpha beta[c1:child one c2:child two] | HostPage: above:plain above host:{{embed ((target))}} below:plain below",
};

function fixture(state: StateName): string {
  const { children, embed } = states[state];
  const target = leaf("target", "alpha beta", children ? [leaf("c1", "child one"), leaf("c2", "child two")] : []);
  if (!embed) {
    loadSingle({ name: "P", kind: "page", title: "P", pre_block: null, blocks: [leaf("above", "plain above"), target, leaf("below", "plain below")] });
    return "P";
  }
  const src: PageDto = { name: "Src", kind: "page", title: "Src", pre_block: null, blocks: [leaf("first", "first on src"), target] };
  const group: WireGroup = { page: "Src", kind: "page", blocks: [{ ...target, children: [] }] };
  vi.spyOn(backend(), "resolveBlocks").mockImplementation(async ids => ids.map(id => (id === "target" ? group : null)));
  vi.spyOn(backend(), "getPage").mockResolvedValue(src as never);
  loadSingle(src);
  loadSingle({ name: "HostPage", kind: "page", title: "HostPage", pre_block: null,
    blocks: [leaf("above", "plain above"), leaf("host", "{{embed ((target))}}"), leaf("below", "plain below")] });
  return "HostPage";
}
const outline = (ids: readonly string[]): string => ids.map(id => {
  const n = node(id);
  return `${id}${n.collapsed ? "+" : ""}:${n.raw}${n.children.length ? `[${outline(n.children)}]` : ""}`;
}).join(" ");
// UUIDs first: one that starts `b…-1234-` also matches the temporary-id shape.
const generated = (text: string) => text.replace(/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/g, "<uuid>")
  .replace(/\bb[0-9a-z]{6,}-\d+\b/g, "new").replace(/\d{4}-\d\d-\d\dT\d\d:\d\dZ/g, "DATE");
const pages = () => ["P", "Src", "HostPage"].filter(name => loadedPage(name)).map(name => `${name}: ${outline(loadedPage(name)!.roots)}`).join(" | ");
const settle = async () => { for (let i = 0; i < 6; i++) await new Promise(resolve => setTimeout(resolve, 5)); };

let uninstallKeys = () => {};
beforeAll(async () => { await initParser(); });
beforeEach(() => {
  vi.stubGlobal("IntersectionObserver", AllNearObserver);
  vi.spyOn(backend(), "writeText").mockResolvedValue(undefined);
  uninstallKeys = installKeybindings();
});
afterEach(() => {
  uninstallKeys(); vi.restoreAllMocks(); vi.unstubAllGlobals();
  endEdit("page-navigation"); clearSelection(); resetStore(); setToasts([]); document.body.innerHTML = "";
});

describe.each<EditorKind>(["textarea", "cm6"])("editor commands, one outcome in both engines (%s editor)", kind => {
  useEditorKind(kind);
  it.each(Object.keys(expected))("%s", async cell => {
    const [state, command] = cell.split(" | ") as [StateName, string];
    const page = fixture(state);
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <For each={loadedPage(page)?.roots ?? []}>{id => <Block id={id} />}</For>, root);
    try {
      const row = states[state].embed ? `.embed-block [data-block-id="target"]` : `[data-block-id="target"]`;
      await vi.waitFor(() => expect(root.querySelector(row)).not.toBeNull());
      if (states[state].embed) {
        root.querySelector<HTMLElement>(`${row} > .block-main .block-content`)!.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 }));
        document.dispatchEvent(new MouseEvent("mouseup", { bubbles: true, button: 0 }));
      } else startEditing("target", 0);
      const editor = await vi.waitFor(() => { const found = maybeEditorIn(root.querySelector<HTMLElement>(row)!); expect(found).not.toBeNull(); return found!; });
      const [start, end] = states[state].selection;
      editor.focus();
      editor.select(start, end, start === end ? "none" : "forward");
      await settle();
      if (command.startsWith("bridge:")) dispatchFocusedEditorCommand(`editor/${command.slice(7)}` as MobileEditorCommandId);
      else editor.keydown({ ...keys[command], bubbles: true, cancelable: true });
      await settle();
      let outcome = `${pages()} @${editingId() ?? "none"} ${selectedIds().join(",")}`;
      if (textCommands.has(command)) { undo(); await settle(); outcome += ` undo ${pages()}`; }
      expect(generated(outcome)).toBe(expected[cell]);
    } finally {
      dispose();
    }
  });

  // A toolbar command never acts while an input method is composing: the composition owns the text.
  it.each(["cycle-todo", "soft-newline", "indent", "move-block-down"])("toolbar %s is refused while an input method composes, writing nothing", async command => {
    fixture("whole-selection");
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <For each={loadedPage("P")?.roots ?? []}>{id => <Block id={id} />}</For>, root);
    try {
      startEditing("target", 10);
      const editor = await vi.waitFor(() => { const found = maybeEditorIn(root.querySelector<HTMLElement>(`[data-block-id="target"]`)!); expect(found).not.toBeNull(); return found!; });
      editor.focus();
      await settle();
      editor.compositionStart("x");
      expect(dispatchFocusedEditorCommand(`editor/${command}` as MobileEditorCommandId)).toBe(false);
      await settle();
      expect(pages()).toBe("P: above:plain above target:alpha beta below:plain below");
    } finally {
      dispose();
    }
  });
});
