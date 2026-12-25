// @vitest-environment jsdom
import { afterEach, describe, expect, it } from "vitest";
import { captureContentHeight } from "./captureFit";

function el(cls: string, bottom: number): HTMLElement {
  const node = document.createElement("div");
  node.className = cls;
  node.getBoundingClientRect = () => ({ bottom } as DOMRect);
  document.body.append(node);
  return node;
}

afterEach(() => { document.body.innerHTML = ""; });

describe("captureContentHeight", () => {
  it("fits the one-block shell alone", () => {
    el("capture-shell", 100);
    expect(captureContentHeight(document)).toBe(118);
  });

  // tine#985: the consent prompt after a link in a one-block Capture; and the date picker, any menu and any list.
  it("grows for every floating box, by the room the box says it needs", () => {
    el("capture-shell", 100);
    el("export-modal link-scheme-prompt", 110).dataset.needsBottom = "300";
    el("autocomplete", 90).dataset.needsBottom = "240.5";
    expect(captureContentHeight(document)).toBe(318);
  });
});
