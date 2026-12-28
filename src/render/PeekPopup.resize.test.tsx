import { readNow } from "../tests/shownNow.test.support";
import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { PeekPopup } from "./PeekPopup";

// A bottom sheet belongs to the window: Android's keyboard, a rotation and a split screen resize it and may scroll
// the page behind it. A popup beside its words closes, because its words have moved.
let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); document.body.replaceChildren(); vi.unstubAllGlobals(); });
const frame = () => new Promise(resolve => requestAnimationFrame(resolve));
const events: Record<string, () => void> = {
  "the window is resized": () => window.dispatchEvent(new Event("resize")),
  "the visible part is resized": () => window.visualViewport!.dispatchEvent(new Event("resize")),
  "the page behind scrolls": () => document.dispatchEvent(new Event("scroll")),
};
describe.each([["bottom sheet", true, 0], ["popup beside its words", false, 1]] as const)("a %s", (_name, bottomSheet, closes) => {
  it.each(Object.keys(events))("%s", async (name) => {
    vi.stubGlobal("visualViewport", Object.assign(new EventTarget(), { width: 390, height: 400, offsetTop: 0, offsetLeft: 0, scale: 1 }));
    const anchor = document.body.appendChild(document.createElement("span")), dismiss = vi.fn();
    dispose = render(() => <PeekPopup readAt={readNow().readAt} anchor={() => anchor} blocks={() => []} bottomSheet={bottomSheet} content={<p>thread</p>}
      onPointerEnter={() => {}} onPointerLeave={() => {}} onDismiss={dismiss} />, document.body);
    await frame(); await frame();
    events[name]();
    expect(dismiss).toHaveBeenCalledTimes(closes);
  });
});
