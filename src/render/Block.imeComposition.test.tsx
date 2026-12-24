import { maybeEditorIn, type EditorDriver } from "../tests/editorDriver";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { For, type JSX } from "solid-js";
import { render } from "solid-js/web";

const { setRawSpy } = vi.hoisted(() => ({ setRawSpy: vi.fn() }));

vi.mock("../document", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../document")>();
  return {
    ...actual,
    setRaw: (...args: Parameters<typeof actual.setRaw>) => {
      setRawSpy(...args);
      return actual.setRaw(...args);
    },
  };
});

import { backend } from "../interface/backend";
import { startEditing } from "../document/editorController";
import { initParser } from "../text/parse";
import { isDirty, loadedPage, resetStore } from "../document";
import { loadSingle } from "../document/workingSet";
import { doc } from "../document/model";
import type { BlockDto, PageDto } from "../types";
import type { CompletionPageEntry } from "../interface/ipc.gen";
import { Block } from "./BlockView";
import { autoPairing, setAutoPairing } from "../ui";
import { onBothEditors } from "../tests/editorKind";

beforeAll(() => initParser());

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
  setRawSpy.mockReset();
  resetStore();
  document.body.innerHTML = "";
});

function mount(node: () => JSX.Element) {
  const root = document.createElement("div");
  document.body.append(root);
  return { root, dispose: render(node, root) };
}

function page(raw: string): PageDto {
  const block: BlockDto = { id: "ime-composition", raw, collapsed: false, children: [] };
  return { name: "IME composition", kind: "page", title: "IME composition", pre_block: null, blocks: [block] };
}

function composingInput(textarea: EditorDriver, value: string, caret = value.length) {
  textarea.input(value, caret, {
    inputType: "insertCompositionText",
    data: value[caret - 1] ?? null,
    isComposing: true,
  });
}

function input(textarea: EditorDriver, value: string, caret = value.length) {
  textarea.input(value, caret, {
    inputType: "insertText",
    data: value[caret - 1] ?? null,
  });
}

function compositionStart(textarea: EditorDriver) {
  textarea.compositionStart(new CompositionEvent("compositionstart", { bubbles: true }));
}

async function compositionEnd(textarea: EditorDriver) {
  textarea.compositionEnd(new CompositionEvent("compositionend", { bubbles: true }));
  // CM first reconciles the final native composition mutation, then commits.
  await Promise.resolve();
}

function pageEntry(name: string): CompletionPageEntry {
  return { name, kind: "page", date_key: null, match_class: "prefix", path: `pages/${name}.md` };
}

function composingEnter(textarea: EditorDriver) {
  const event = new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true });
  Object.defineProperty(event, "isComposing", { value: true });
  textarea.keydown(event);
  return event;
}

function legacyImeEnter(textarea: EditorDriver) {
  const event = new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true });
  Object.defineProperty(event, "keyCode", { value: 229 });
  textarea.keydown(event);
  return event;
}

describe("IME composition", () => {
  for (const pairing of [false, true]) {
    for (const composition of [false, true]) {
      for (const [opener, normalized, caret] of [["（（", "(())", 2], ["【【", "[[]]", 2], ["《〈", "<", 1]] as const) {
        it(`opens matching completion for ${opener}, composition=${composition}, autoPairing=${pairing}`, async () => {
          vi.useFakeTimers();
          const previousPairing = autoPairing();
          setAutoPairing(pairing);
          const search = vi.spyOn(backend(), "search").mockResolvedValue([]);
          const quickSwitch = vi.spyOn(backend(), "quickSwitch").mockResolvedValue([pageEntry("Parity Target")]);
          loadSingle(page(""));
          startEditing("ime-composition", 0);
          const { root, dispose } = mount(() => <Block id="ime-composition" />);
          try {
            const textarea = maybeEditorIn(root) as EditorDriver;
            setRawSpy.mockClear();
            if (composition) {
              compositionStart(textarea);
              composingInput(textarea, opener);
              expect(textarea.value()).toBe(opener);
              expect(doc.byId["ime-composition"].raw).toBe(opener); // stored as composed, normalized at the end
              await compositionEnd(textarea);
            } else {
              input(textarea, opener[0]);
              input(textarea, opener);
            }
            expect(textarea.value()).toBe(normalized);
            expect(textarea.selection()[0]).toBe(caret);
            expect(doc.byId["ime-composition"].raw).toBe(normalized);
            await vi.advanceTimersByTimeAsync(100);
            if (opener === "（（") {
              expect(search).toHaveBeenCalledWith("", 20, "block-picker");
              expect(document.body.querySelector(".autocomplete")).not.toBeNull();
            } else if (opener === "【【") {
              // Blank page search has no rows, exactly like ASCII [[. A query
              // proves the normalized opener retained the active page trigger.
              input(textarea, "[[P]]", 3);
              await vi.advanceTimersByTimeAsync(100);
              expect(quickSwitch).toHaveBeenCalled();
              expect(document.body.querySelector(".autocomplete .ac-label")?.textContent).toBe("Parity Target");
            } else {
              expect(document.body.querySelector(".autocomplete .ac-label")).not.toBeNull();
            }
          } finally {
            dispose();
            setAutoPairing(previousPairing);
          }
        });
      }
    }
  }

  for (const opener of ["（", "【"]) {
    it(`wraps a selection with ${opener} through the existing keyboard path`, async () => {
      loadSingle(page("hello"));
      startEditing("ime-composition", 0);
      const { root, dispose } = mount(() => <Block id="ime-composition" />);
      try {
        const textarea = maybeEditorIn(root) as EditorDriver;
        textarea.select(1, 4);
        textarea.keydown(new KeyboardEvent("keydown", { key: opener, bubbles: true, cancelable: true }));
        await Promise.resolve();
        expect(textarea.value()).toBe(opener === "（" ? "h(ell)o" : "h[ell]o");
        expect(textarea.value().slice(textarea.selection()[0], textarea.selection()[1])).toBe("ell");
      } finally {
        dispose();
      }
    });
  }

  it("enters the composition transaction from a composing input when compositionstart never fired", async () => {
    loadSingle(page(""));
    startEditing("ime-composition", 0);
    const { root, dispose } = mount(() => (
      <For each={loadedPage("IME composition")?.roots ?? []}>{(id) => <Block id={id} />}</For>
    ));
    try {
      const textarea = maybeEditorIn(root) as EditorDriver;
      setRawSpy.mockClear();

      // No compositionstart: the composing flag on the input is the only signal.
      composingInput(textarea, "n");
      composingInput(textarea, "ni");
      expect(doc.byId["ime-composition"].raw).toBe("ni");
      // The engine may interleave a plain input before compositionend; the
      // transaction is still open and the text is already stored.
      input(textarea, "ni");
      expect(setRawSpy).toHaveBeenCalledTimes(2);

      await compositionEnd(textarea);
      expect(doc.byId["ime-composition"].raw).toBe("ni");
      expect(setRawSpy).toHaveBeenCalledTimes(2);
    } finally {
      dispose();
    }
  });

  onBothEditors(() => {
    it("stores each step of a composed page reference, writes nothing more on its end, and ignores the trailing duplicate input", async () => {
      vi.useFakeTimers();
      const quickSwitch = vi.spyOn(backend(), "quickSwitch").mockResolvedValue([]);
      loadSingle(page(""));
      startEditing("ime-composition", 0);
      const { root, dispose } = mount(() => (
        <For each={loadedPage("IME composition")?.roots ?? []}>{(id) => <Block id={id} />}</For>
      ));

      try {
        const textarea = maybeEditorIn(root) as EditorDriver;
        setRawSpy.mockClear();
        const autosize = vi.spyOn(window, "requestAnimationFrame");

        compositionStart(textarea);
        composingInput(textarea, "[[P");
        composingInput(textarea, "[[Pa");

        expect(textarea.value()).toBe("[[Pa");
        expect(doc.byId["ime-composition"].raw).toBe("[[Pa");
        expect(setRawSpy).toHaveBeenCalledTimes(2);
        if (textarea.kind === "textarea") expect(autosize).not.toHaveBeenCalled();
        await vi.advanceTimersByTimeAsync(100);
        expect(quickSwitch).not.toHaveBeenCalled();

        await compositionEnd(textarea);
        expect(doc.byId["ime-composition"].raw).toBe("[[Pa");
        expect(setRawSpy).toHaveBeenCalledTimes(2);
        if (textarea.kind === "textarea") expect(autosize).toHaveBeenCalledTimes(1);
        await vi.advanceTimersByTimeAsync(100);
        expect(quickSwitch).toHaveBeenLastCalledWith("Pa", 100, { pageName: "IME composition", blockId: "ime-composition", originalRaw: "", session: expect.any(String) }, false);

        input(textarea, "[[Pa");
        expect(setRawSpy).toHaveBeenCalledTimes(2);
        if (textarea.kind === "textarea") expect(autosize).toHaveBeenCalledTimes(1);
        await vi.advanceTimersByTimeAsync(100);
        expect(quickSwitch).toHaveBeenCalledTimes(1);

        input(textarea, "[[Par");
        expect(doc.byId["ime-composition"].raw).toBe("[[Par");
        expect(setRawSpy).toHaveBeenCalledTimes(3);
        if (textarea.kind === "textarea") expect(autosize).toHaveBeenCalledTimes(2);
        await vi.advanceTimersByTimeAsync(100);
        expect(quickSwitch).toHaveBeenLastCalledWith("Par", 100, { pageName: "IME composition", blockId: "ime-composition", originalRaw: "", session: expect.any(String) }, false);
      } finally {
        dispose();
      }
    });
  });

  it("normalizes a full-width reference once at composition end and retains it through immediate blur", async () => {
    loadSingle(page(""));
    startEditing("ime-composition", 0);
    const { root, dispose } = mount(() => (
      <For each={loadedPage("IME composition")?.roots ?? []}>{(id) => <Block id={id} />}</For>
    ));

    try {
      const textarea = maybeEditorIn(root) as EditorDriver;
      setRawSpy.mockClear();

      compositionStart(textarea);
      composingInput(textarea, "【");
      composingInput(textarea, "【【");
      expect(doc.byId["ime-composition"].raw).toBe("【【");
      expect(setRawSpy).toHaveBeenCalledTimes(2);

      const finished = compositionEnd(textarea);
      textarea.element.blur();
      await finished;

      expect(textarea.value()).toBe("[[]]");
      expect(textarea.selection()[0]).toBe(2);
      expect(doc.byId["ime-composition"].raw).toBe("[[]]");
      expect(setRawSpy).toHaveBeenCalledTimes(3);
    } finally {
      dispose();
    }
  });

  it("keeps a composing Enter out of autocomplete and structural handling until composition end", async () => {
    vi.useFakeTimers();
    vi.spyOn(backend(), "quickSwitch").mockResolvedValue([pageEntry("Parity Target")]);
    loadSingle(page("[[P]]"));
    startEditing("ime-composition", 3);
    const { root, dispose } = mount(() => (
      <For each={loadedPage("IME composition")?.roots ?? []}>{(id) => <Block id={id} />}</For>
    ));

    try {
      const textarea = maybeEditorIn(root) as EditorDriver;
      input(textarea, "[[P]]", 3);
      await vi.advanceTimersByTimeAsync(100);
      await Promise.resolve();
      expect(document.body.querySelector(".autocomplete .ac-label")?.textContent).toBe("Parity Target");
      setRawSpy.mockClear();
      expect(isDirty("IME composition")).toBe(false);

      compositionStart(textarea);
      composingInput(textarea, "[[Pa]]", 4);
      const event = composingEnter(textarea);

      expect(event.defaultPrevented).toBe(false);
      expect(textarea.value()).toBe("[[Pa]]");
      expect(doc.byId["ime-composition"].raw).toBe("[[Pa]]");
      expect(loadedPage("IME composition")?.roots).toEqual(["ime-composition"]);
      expect(setRawSpy).toHaveBeenCalledTimes(1);
      expect(isDirty("IME composition")).toBe(true);
      expect(document.body.querySelector(".autocomplete .ac-label")?.textContent).toBe("Parity Target");

      await compositionEnd(textarea);

      expect(doc.byId["ime-composition"].raw).toBe("[[Pa]]");
      expect(loadedPage("IME composition")?.roots).toEqual(["ime-composition"]);
      expect(setRawSpy).toHaveBeenCalledTimes(1);
      expect(isDirty("IME composition")).toBe(true);
    } finally {
      dispose();
    }
  });

  it("uses legacy keyCode 229 to preserve the IME transaction when compositionstart is absent", async () => {
    vi.useFakeTimers();
    vi.spyOn(backend(), "quickSwitch").mockResolvedValue([pageEntry("Parity Target")]);
    loadSingle(page("[[P]]"));
    startEditing("ime-composition", 3);
    const { root, dispose } = mount(() => (
      <For each={loadedPage("IME composition")?.roots ?? []}>{(id) => <Block id={id} />}</For>
    ));

    try {
      const textarea = maybeEditorIn(root) as EditorDriver;
      input(textarea, "[[P]]", 3);
      await vi.advanceTimersByTimeAsync(100);
      await Promise.resolve();
      expect(document.body.querySelector(".autocomplete .ac-label")?.textContent).toBe("Parity Target");
      setRawSpy.mockClear();
      expect(isDirty("IME composition")).toBe(false);

      composingInput(textarea, "[[Pa]]", 4);
      const event = legacyImeEnter(textarea);

      expect(event.defaultPrevented).toBe(false);
      expect(textarea.value()).toBe("[[Pa]]");
      expect(doc.byId["ime-composition"].raw).toBe("[[Pa]]");
      expect(loadedPage("IME composition")?.roots).toEqual(["ime-composition"]);
      expect(setRawSpy).toHaveBeenCalledTimes(1);
      expect(isDirty("IME composition")).toBe(true);
      expect(document.body.querySelector(".autocomplete .ac-label")?.textContent).toBe("Parity Target");

      await compositionEnd(textarea);

      expect(doc.byId["ime-composition"].raw).toBe("[[Pa]]");
      expect(loadedPage("IME composition")?.roots).toEqual(["ime-composition"]);
      expect(setRawSpy).toHaveBeenCalledTimes(1);
      expect(isDirty("IME composition")).toBe(true);
    } finally {
      dispose();
    }
  });
});
