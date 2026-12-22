import { editorIn } from "../tests/editorDriver";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { For } from "solid-js";
import { render } from "solid-js/web";
import { startEditing } from "../document/editorController";
import { initParser } from "../text/parse";
import { loadedPage, resetStore } from "../document";
import { loadSingle } from "../document/workingSet";
import { holdReadingPlace } from "../navigation/readingPlace";
import { Block } from "./BlockView";

function observe(scroller: HTMLElement) {
  let resize!: ResizeObserverCallback;
  const win = scroller.ownerDocument.defaultView!;
  const descriptor = Object.getOwnPropertyDescriptor(win, "ResizeObserver");
  Object.defineProperty(win, "ResizeObserver", { configurable: true, value: class {
    constructor(cb: ResizeObserverCallback) { resize = cb; }
    observe() {}
    disconnect() {}
  } });
  const release = holdReadingPlace(scroller);
  if (descriptor) Object.defineProperty(win, "ResizeObserver", descriptor);
  else Reflect.deleteProperty(win, "ResizeObserver");
  return { release, resized: () => resize([], {} as ResizeObserver) };
}

beforeAll(async () => { await initParser(); });
let dispose = () => {};
afterEach(() => { dispose(); resetStore(); vi.unstubAllGlobals(); document.body.innerHTML = ""; });

// master 45d1be1cb (GH #515), K21: typing into an editor whose live mirror sits above
// it (an embed of the same block) grows content above the caret. The pane's reading-place
// hold absorbs that displacement; a user scroll wins.
describe("live growth above the active editor", () => {
  for (const gesture of [null, "wheel"] as const) {
    it(gesture ? `yields to a ${gesture} gesture` : "keeps the editor still", () => {
      const frames: FrameRequestCallback[] = [];
      vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => { frames.push(cb); return frames.length; });
      vi.stubGlobal("cancelAnimationFrame", () => {});
      loadSingle({ name: "Probe", kind: "page", title: "Probe", pre_block: null, blocks: [
        { id: "a", raw: "above", collapsed: false, children: [] },
        { id: "b", raw: "typed", collapsed: false, children: [] },
      ] });
      startEditing("b", 5);
      const scroller = document.createElement("div");
      scroller.style.overflowY = "auto";
      Object.defineProperty(scroller, "scrollHeight", { value: 2000, configurable: true });
      Object.defineProperty(scroller, "clientHeight", { value: 500, configurable: true });
      scroller.getBoundingClientRect = () => ({ top: 0, bottom: 500, height: 500 } as DOMRect);
      document.body.append(scroller);
      dispose = render(() => <For each={loadedPage("Probe")?.roots ?? []}>{(id) => <Block id={id} />}</For>, scroller);
      const editor = editorIn(scroller);
      editor.focus();
      scroller.scrollTop = 50;
      let top = 300;
      editor.element.getBoundingClientRect = () => ({ top, bottom: top + 30, height: 30 } as DOMRect);
      const hold = observe(scroller);
      try {
        editor.input("typed!", 6, { inputType: "insertText", data: "!" });
        top = 340; // the mirror above grew by 40px during this keystroke
        if (gesture) {
          scroller.scrollTop = 70;
          scroller.dispatchEvent(new Event(gesture));
          scroller.dispatchEvent(new Event("scroll"));
        }
        hold.resized();
        while (frames.length) frames.shift()!(0);
        expect(scroller.scrollTop).toBe(gesture ? 70 : 90);
      } finally { hold.release(); }
    });
  }
});
