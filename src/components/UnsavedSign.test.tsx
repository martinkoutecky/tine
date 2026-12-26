// The "not saved" sign as a window shows it (GH #1146): a separate Tine window
// has it too, and a recovered page nobody opened is named.

import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { readFileSync } from "node:fs";
import { backend } from "../interface/backend";
import { initParser } from "../text/parse";
import { resetStore } from "../document";
import { bindTestHost } from "../document/host/wiring.test.support";
import { createWindowLayout, current, dropWindowLayout } from "../navigation";
import { closeUnsavedRecovery, unsavedRecoveryOpen } from "../unsavedRecovery";
import { UnsavedSign } from "./UnsavedSign";
import { WorkspaceWindowShell } from "./WorkspaceWindowShell";

const KEY = "pages/Lost.md";
beforeAll(async () => { await initParser(); });
let dispose: (() => void)[] = [];
afterEach(() => {
  for (const stop of dispose.splice(0)) stop();
  closeUnsavedRecovery();
  vi.useRealTimers();
  resetStore();
  vi.restoreAllMocks();
  document.body.replaceChildren();
});

function mount(node: () => Parameters<typeof render>[0] extends () => infer R ? R : never): HTMLElement {
  const root = document.body.appendChild(document.createElement("div"));
  dispose.push(render(node, root));
  return root;
}
const sign = (root: HTMLElement) => root.querySelector(".unsaved-sign")!;

it("names a recovered page nobody has opened, in the main window and a separate one", async () => {
  await bindTestHost();
  vi.spyOn(backend(), "pageUnsaved").mockResolvedValue([{ key: KEY, path: KEY, version: 1, recovered: true, conflict: true, failing: false, page: null }]);
  vi.spyOn(backend(), "pageOwed").mockResolvedValue([{ key: KEY, version: 3 }]);
  vi.spyOn(backend(), "pageWait").mockResolvedValue({ refused: [KEY] });
  vi.useFakeTimers();
  createWindowLayout("w-sign", { tabs: [{ history: [{ kind: "journals" }], pos: 0, pinned: false }], activeIndex: 0 });
  dispose.push(() => dropWindowLayout("w-sign"));
  const main = mount(() => <UnsavedSign />);
  const other = mount(() => <WorkspaceWindowShell windowId="w-sign" />);

  // The region is there before its text, so a screen reader reads what is added.
  expect(sign(main).getAttribute("role")).toBe("status");
  expect(sign(main).textContent).toBe("");
  await vi.advanceTimersByTimeAsync(75_000);
  for (const root of [main, other]) {
    expect(sign(root).textContent).toContain(`“${KEY}”`);
    // Recovered text was typed before this window looked: no time is claimed.
    expect(sign(root).textContent).toContain("text typed earlier is not saved to its file");
    expect(sign(root).textContent).not.toContain("since");
  }
  const said = sign(main).querySelector("li")!;
  await vi.advanceTimersByTimeAsync(180_000);
  expect(sign(main).querySelector("li")).toBe(said);

  // The button opens the recovery panel in the window it was pressed in.
  sign(other).querySelector("button")!.click();
  expect(unsavedRecoveryOpen("w-sign")).toBe(true);
  expect(unsavedRecoveryOpen()).toBe(false);

  // Its "Open page" acts in that window, not in the main one.
  vi.useRealTimers();
  const openPage = await vi.waitFor(() => {
    // The panel is a floating box: it stands at the end of the page, not inside its window's shell.
    const button = [...document.querySelectorAll("button")].find((b) => b.textContent?.startsWith("Open page"));
    expect(button).toBeTruthy();
    return button!;
  });
  const mainRoute = JSON.stringify(current("main").route());
  openPage.click();
  expect(current("w-sign").route()).toMatchObject({ name: KEY });
  expect(JSON.stringify(current("main").route())).toBe(mainRoute);
});

it("sits above the editing dock while it is up", async () => {
  await bindTestHost();
  vi.spyOn(backend(), "pageUnsaved").mockResolvedValue([{ key: KEY, path: KEY, version: 1, recovered: true, conflict: true, failing: false, page: null }]);
  vi.spyOn(backend(), "pageOwed").mockResolvedValue([{ key: KEY, version: 3 }]);
  vi.spyOn(backend(), "pageWait").mockResolvedValue({ refused: [KEY] });
  vi.useFakeTimers();
  const main = mount(() => <UnsavedSign />);
  await vi.advanceTimersByTimeAsync(75_000);
  const style = document.head.appendChild(document.createElement("style"));
  style.textContent = readFileSync("src/styles/unsavedSign.css", "utf8");
  // The sign is a row of the window's column and knows nothing of the dock: the page ends above it (app.css), which
  // scripts/check-mobile-bottom.mjs measures in a real layout.
  expect(getComputedStyle(sign(main)).position).not.toBe("fixed");
  style.remove();
  const shell = readFileSync("src/styles/app.css", "utf8").match(/html\[data-mobile-editing-dock\] body \{([^}]*)\}/)?.[1];
  expect(shell).toContain("height: calc(100% - var(--editing-dock-height, 0px));");
  expect(shell).toContain("contain: layout;");
});

it("does not name a recovered page whose text the host saves", async () => {
  await bindTestHost();
  vi.spyOn(backend(), "pageUnsaved").mockResolvedValue([{ key: KEY, path: KEY, version: 1, recovered: true, conflict: false, failing: false, page: null }]);
  vi.spyOn(backend(), "pageOwed").mockResolvedValue([{ key: KEY, version: 3 }]);
  vi.spyOn(backend(), "pageWait").mockResolvedValue([{ key: KEY, path: KEY, version: 3, rev: "r" }]);
  vi.useFakeTimers();
  const main = mount(() => <UnsavedSign />);
  for (let i = 0; i < 24; i += 1) {
    await vi.advanceTimersByTimeAsync(5_000);
    expect(sign(main).textContent).toBe("");
  }
});
