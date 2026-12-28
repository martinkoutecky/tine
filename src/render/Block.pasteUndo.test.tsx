import { EditorView } from "@codemirror/view";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { For } from "solid-js";
import { render } from "solid-js/web";
import { editorIn, type EditorDriver, type EditorKind } from "../tests/editorDriver";
import { useEditorKind } from "../tests/editorKind";
import * as clipboard from "../actions/clipboard";
import { dispatchFocusedEditorCommand } from "../actions/editorCommandBridge";
import { endEdit, startEditing } from "../document/editorController";
import { loadedPage, redo, resetStore, setRaw, undo } from "../document";
import { historyStep } from "../document/history";
import { ensurePageLoaded, forgetPage, installPageContent, installPageIdentityNavigation, loadSingle, rekeyPageIdentityByPath, reloadPage } from "../document/workingSet";
import { doc } from "../document/model";
import { emptyPage } from "../document/convert";
import { facetsOf } from "../text";
import { initParser } from "../text/parse";
import type { BlockDto } from "../types";
import { Block } from "./BlockView";

// Text pasted, cut or dropped is an Undo step of its own; the typing before it and after it are others.

let dispose: (() => void) | undefined;
beforeAll(() => initParser());
beforeEach(() => { vi.spyOn(document, "hasFocus").mockReturnValue(true); });
afterEach(() => {
  dispose?.(); dispose = undefined;
  endEdit("page-navigation"); resetStore(); vi.restoreAllMocks(); document.body.replaceChildren();
});

const settle = async () => { for (let i = 0; i < 4; i++) await new Promise(resolve => setTimeout(resolve, 0)); };
const raw = () => doc.byId.a.raw;

describe.each<EditorKind>(["textarea", "cm6"])("%s", kind => {
  useEditorKind(kind);
  describe.each(["md", "org"] as const)("%s", format => {
    const mount = async (text = "ad") => {
      loadSingle({ ...emptyPage("Paste", "page"), format, blocks: [{ id: "a", raw: text, collapsed: false, children: [] }] });
      startEditing("a", 1);
      const root = document.createElement("div"); document.body.append(root);
      dispose = render(() => <For each={loadedPage("Paste")?.roots ?? []}>{id => <Block id={id} />}</For>, root);
      await settle();
      const editor = editorIn(root);
      expect(editor.kind).toBe(kind);
      editor.focus(); editor.select(1);
      return editor;
    };
    const type = (editor: EditorDriver, text: string) => { for (const letter of text) editor.type(letter); };
    /** What the browser does to the selection by itself. */
    const native = (editor: EditorDriver, inputType: string, text = "") => {
      const value = editor.value(), [from, to] = editor.selection();
      editor.input(value.slice(0, from) + text + value.slice(to), from + text.length, { inputType, data: null });
    };
    const paste = async (editor: EditorDriver, text: string) => {
      if (!editor.paste({ text }).defaultPrevented) native(editor, "insertFromPaste", text);
      await settle();
    };
    const seen = () => { const e = editorIn(); return [raw(), e.value(), ...e.selection()]; };
    /** Runs the steps, then Undo takes back each and Redo brings each back, text and selection. */
    const eachIsOneStep = async (...steps: (() => unknown)[]) => {
      const states = [seen()];
      for (const step of steps) { await step(); await settle(); states.push(seen()); }
      for (const state of states.slice(0, -1).reverse()) { expect(undo()).toBe(true); await settle(); expect(seen()).toEqual(state); }
      expect(historyStep("undo")).toBeUndefined();
      for (const state of states.slice(1)) { redo(); await settle(); expect(seen()).toEqual(state); }
      expect(historyStep("redo")).toBeUndefined();
    };

    it.each([["without", 0], ["with", 700]])("typing, a paste and typing are three steps, %s a pause", async (_name, ms) => {
      const editor = await mount(), pause = () => new Promise(resolve => setTimeout(resolve, ms));
      await eachIsOneStep(() => type(editor, "bc"), async () => { await pause(); await paste(editor, "PASTED"); await pause(); }, () => type(editor, "xy"));
      expect(raw()).toBe("abcPASTEDxyd");
    });

    it("several lines put in as they are, a link over a selection and a video link are steps", async () => {
      const editor = await mount();
      await eachIsOneStep(
        () => type(editor, "bc"),
        async () => { editor.keydown({ key: "V", code: "KeyV", ctrlKey: true, shiftKey: true }); await paste(editor, "one\n- two"); },
        () => type(editor, "xy"),
        () => paste(editor, "https://www.youtube.com/watch?v=dQw4w9WgXcQ"),
        () => type(editor, "z"));
      expect(raw()).toContain("{{video");
    });

    it("a link pasted over a selection gives the selection back", async () => {
      const editor = await mount("a word d");
      editor.select(2, 6);
      await eachIsOneStep(() => paste(editor, "https://example.com"), () => type(editor, "xy"));
      expect(raw()).toContain("https://example.com");
    });

    it("the menu's plain paste and a text the paste event withheld are steps", async () => {
      vi.spyOn(clipboard, "readClipboardText").mockResolvedValue("READ");
      const editor = await mount();
      await eachIsOneStep(
        () => type(editor, "bc"),
        () => { expect(dispatchFocusedEditorCommand("editor/paste-plain")).toBe(true); },
        () => type(editor, "xy"),
        () => { editor.paste({ text: "" }); },
        () => type(editor, "z"));
      expect(raw()).toBe("abcREADxyREADzd");
    });

    it("cut and dropped text are steps", async () => {
      let editor = await mount();
      await eachIsOneStep(
        () => type(editor, "bcd"),
        () => { native(editor, "insertFromDrop", "DROP"); },
        () => type(editor, "xy"));
      editor = editorIn(); // Undo may have mounted another
      editor.select(1, 4);
      const before = seen();
      native(editor, "deleteByCut"); await settle();
      const cut = seen();
      type(editor, "z"); await settle();
      undo(); await settle(); expect(seen()).toEqual(cut);
      undo(); await settle(); expect(seen()).toEqual(before);
    });

    it("the state key between typing and a paste is a step of its own", async () => {
      const editor = await mount();
      await eachIsOneStep(
        () => type(editor, "bc"),
        () => { expect(dispatchFocusedEditorCommand("editor/cycle-todo")).toBe(true); },
        () => type(editorIn(), "xy"),
        () => paste(editorIn(), "PASTED"),
        () => { expect(dispatchFocusedEditorCommand("editor/cycle-todo")).toBe(true); });
      expect(raw()).toMatch(/^NOW abcxyPASTEDd\n/);
    });

    it("text dragged to another place in the block is one step", async () => {
      const editor = await mount("one two");
      editor.select(0, 3);
      await eachIsOneStep(() => {
        if (kind === "cm6") {
          EditorView.findFromDOM(editor.element)!.dispatch({ changes: [{ from: 0, to: 3 }, { from: 7, insert: "one" }],
            selection: { anchor: 4, head: 7 }, userEvent: "move.drop" });
        } else {
          native(editor, "deleteByDrag");
          editor.select(4);
          native(editor, "insertFromDrop", "one");
        }
        editor.select(7);
      }, () => type(editor, "x"));
      expect(raw()).toBe(" twoonex");
    });

    it("two pastes are two steps, and one that changes nothing is none", async () => {
      const editor = await mount();
      await eachIsOneStep(() => paste(editor, "P"), async () => { await paste(editor, "P"); editor.select(1, 2); await paste(editor, "P"); });
      expect(raw()).toBe("aPPd");
    });

    it("typing without a paste is one step, composed words too", async () => {
      const editor = await mount();
      await eachIsOneStep(() => {
        type(editor, "bc");
        editor.compositionStart();
        editor.input("abcnid", 5, { inputType: "insertCompositionText", isComposing: true });
        editor.compositionEnd();
        type(editor, "x");
      });
    });

    it("what Tine puts in order when you leave the block belongs to the paste", async () => {
      const editor = await mount("");
      editor.keydown({ key: "V", code: "KeyV", ctrlKey: true, shiftKey: true });
      await paste(editor, "TODO x\nnote\nSCHEDULED: <2026-12-28 Mon>");
      const pasted = raw();
      editor.blur(); await settle();
      expect(raw()).not.toBe(pasted);
      undo(); await settle();
      expect(raw()).toBe("");
      expect(historyStep("undo")).toBeUndefined();
    });

    it.each([
      ["a line left empty at the end", "TODO x\nSCHEDULED: <2026-12-28 Mon>\n"],
      ["a planning line out of place", "TODO x\nnote\nSCHEDULED: <2026-12-28 Mon>"],
    ])("leaving the block after Undo keeps Redo, with %s", async (_name, untidy) => {
      const editor = await mount("");
      type(editor, "q"); await settle();
      editor.select(0, 1);
      editor.keydown({ key: "V", code: "KeyV", ctrlKey: true, shiftKey: true });
      await paste(editor, untidy);
      editor.select(6);
      await paste(editor, "LINK");
      type(editorIn(), "z"); await settle();
      const all = raw();
      undo(); await settle(); undo(); await settle();
      expect(raw()).toBe(untidy);
      editorIn().blur(); await settle();
      const tidy = raw();
      expect(tidy).not.toBe(untidy);
      redo(); redo(); await settle();
      expect(raw()).toBe(all);
      undo(); undo(); await settle();
      expect(raw()).toBe(tidy);
      undo(); await settle();
      expect(raw()).toBe("q");
    });

    it("an editor that Undo closes writes nothing when the browser blurs it", async () => {
      const editor = await mount("");
      editor.keydown({ key: "V", code: "KeyV", ctrlKey: true, shiftKey: true });
      await paste(editor, "TODO x\nnote\nSCHEDULED: <2026-12-28 Mon>");
      const untidy = raw();
      editor.select(6);
      await paste(editor, "LINK");
      // Chromium blurs a focused element that is taken out of the page; jsdom does not.
      const remove = Element.prototype.remove, element = editor.element;
      const observer = vi.spyOn(Node.prototype, "removeChild").mockImplementation(function (this: Node, child) {
        if (child.contains(element)) element.dispatchEvent(new FocusEvent("blur"));
        remove.call(child as Element);
        return child;
      });
      const replace = Node.prototype.replaceChild;
      vi.spyOn(Node.prototype, "replaceChild").mockImplementation(function (this: Node, next, child) {
        if (child.contains(element)) element.dispatchEvent(new FocusEvent("blur"));
        return replace.call(this, next, child) as typeof child;
      });
      undo(); observer.mockRestore(); await settle();
      expect(raw()).toBe(untidy);
      expect(historyStep("redo")).toBeDefined();
    });

    it("a paste of 1 MB keeps only the text from before it", async () => {
      const editor = await mount();
      type(editor, "b"); await settle();
      const typed = historyStep("undo");
      await paste(editor, "x".repeat(1_000_000));
      expect(historyStep("undo")).toMatchObject({ kind: "raw", raw: "abd" });
      undo(); await settle();
      expect(historyStep("undo")).toBe(typed);
    });
  });

  describe("Escape in a sheet cell", () => {
    const openCard = async (group = "state") => {
      const read = (id: string, text: string, children: BlockDto[] = []): BlockDto => {
        const { marker, tags, properties } = facetsOf(text, "md");
        return { id, raw: text, collapsed: false, children, marker: marker ?? undefined, tags, properties };
      };
      loadSingle({ ...emptyPage("Paste", "page"), blocks: [read("board", `Board\ntine.view:: board\ntine.group-by:: ${group}`, [read("a", "TODO card")])] });
      const root = document.createElement("div"); document.body.append(root);
      dispose = render(() => <Block id="board" />, root);
      await settle();
      return open();
    };
    const open = async () => {
      document.querySelector(".sheet-board-card")!.dispatchEvent(new MouseEvent("dblclick", { bubbles: true, cancelable: true, button: 0 }));
      await settle();
      const editor = editorIn();
      editor.focus(); editor.select(editor.value().length);
      return editor;
    };
    const paste = async (editor: EditorDriver) => {
      if (!editor.paste({ text: "PASTED" }).defaultPrevented) editor.input(`${editor.value()}PASTED`, undefined, { inputType: "insertFromPaste" });
      await settle();
    };
    const escape = async () => { editorIn().keydown({ key: "Escape" }); await settle(); };

    it.each([["typing", "y"], ["the paste", ""]])("takes back all that was typed and pasted there, %s last, and Undo does not bring it back", async (_name, last) => {
      const editor = await openCard();
      editor.type("x");
      await paste(editor);
      if (last) editor.type(last);
      expect(raw()).toBe(`TODO cardxPASTED${last}`);
      await escape();
      expect(raw()).toBe("TODO card");
      expect(historyStep("undo")).toBeUndefined();
      expect(historyStep("redo")).toBeUndefined();
    });

    it("takes back a state set there too, and Undo does not bring it back", async () => {
      const editor = await openCard("priority"); // by state, the card would leave its column and the editor
      editor.type("x");
      expect(dispatchFocusedEditorCommand("editor/cycle-todo")).toBe(true); await settle();
      expect(raw()).toMatch(/^DOING cardx\n/);
      await paste(editorIn());
      await escape();
      expect(raw()).toBe("TODO card");
      expect(historyStep("undo")).toBeUndefined();
    });

    it("leaves the steps from before that edit", async () => {
      let editor = await openCard();
      await paste(editor);
      editor.type("k");
      editor.keydown({ key: "Enter" }); await settle();
      const kept = raw();
      expect(kept).toBe("TODO cardPASTEDk");
      editor = await open();
      editor.type("x");
      await paste(editor);
      await escape();
      expect(raw()).toBe(kept);
      undo(); await settle();
      expect(raw()).toBe("TODO cardPASTED");
      undo(); await settle();
      expect(raw()).toBe("TODO card");
    });

    const other = (text: string) => ({ ...emptyPage("Other", "page"), id: "pages/Other.md", blocks: [{ id: "o", raw: text, collapsed: false, children: [] }] });
    it.each<[string, () => unknown]>([
      ["its page is reloaded", () => reloadPage(other("from outside"))],
      ["its page is renamed", () => { installPageIdentityNavigation(() => {}); expect(rekeyPageIdentityByPath("pages/Other.md", "Renamed", true)).toBe(true); }],
      ["its page is forgotten", () => forgetPage("Other")],
      ["an own save reshapes its page", () => installPageContent("Other", { ...other("changed"), blocks: [...other("changed").blocks, { id: "p", raw: "split off", collapsed: false, children: [] }] }, null, true)],
    ])("keeps the steps of earlier edits when the step before this one goes: %s", async (_name, goes) => {
      let editor = await openCard();
      await paste(editor);
      editor.type("k");
      editor.keydown({ key: "Enter" }); await settle();
      const kept = raw();
      expect(ensurePageLoaded(other("first"))).toBeNull();
      setRaw("o", "changed");
      const before = historyStep("undo");
      editor = await open();
      goes(); await settle();
      expect(historyStep("undo")).not.toBe(before);
      editor = editorIn();
      editor.type("x");
      await paste(editor);
      await escape();
      expect(raw()).toBe(kept);
      const undone = [];
      while (historyStep("undo") && undone.length < 9) { undo(); await settle(); undone.push(raw()); }
      expect(undone.slice(-2)).toEqual(["TODO cardPASTED", "TODO card"]);
    });
  });
});
