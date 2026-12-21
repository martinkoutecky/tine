import { expect, it } from "vitest";
import { startEditing, editingId, endEdit, registerEditExitGuard, takeCaretFor } from "./document/editorController";
import { renderedBlocks } from "./modeHooks";
import { registerOutlineWindow } from "./navigation/outlineViewport";

it("reveal and latch before selection installs and skip a refused target", () => {
  const events: (string | null)[] = [];
  const dispose = registerOutlineWindow(["cold", "refused"], {} as HTMLElement, () => events.push(editingId()));
  startEditing("cold", 3);
  expect(events).toEqual([null]);
  expect(renderedBlocks.has("cold")).toBe(true);
  const allow = registerEditExitGuard(() => false);
  startEditing("refused", 1);
  expect(renderedBlocks.has("refused")).toBe(false);
  expect(events).toEqual([null]);
  expect(takeCaretFor("cold")).toBe(3);
  expect(editingId()).toBe("cold");
  allow();
  endEdit("blur");
  dispose();
});
