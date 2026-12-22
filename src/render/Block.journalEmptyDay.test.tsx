import { describe, expect, it } from "vitest";
import { For } from "solid-js";
import { loadFeed, nextVisible, loadedPage } from "../document";
import { doc } from "../document/model";
import { editingId, startEditing } from "../document/editorController";
import { Block } from "./BlockView";
import { maybeEditorIn } from "../tests/editorDriver";
import { installBlockEditorLifecycle, mount, blk, journal } from "../tests/blockEditorTestkit";

installBlockEditorLifecycle();

describe("journal feed empty-day editing", () => {
  it("keeps the day's only empty root when Backspace sees the next feed block on another day", () => {
    loadFeed([
      journal("Today", [blk("today-empty", "")]),
      journal("Yesterday", [blk("yesterday-empty", "")]),
    ]);
    const today = loadedPage("Today")!;
    const yesterday = loadedPage("Yesterday")!;
    const todayRoot = today.roots[0];
    expect(nextVisible(todayRoot)).toBe(yesterday.roots[0]);

    startEditing(todayRoot, 0);
    const { root, dispose } = mount(() => (
      <For each={loadedPage("Today")?.roots ?? []}>{(id) => <Block id={id} />}</For>
    ));

    try {
      const textarea = maybeEditorIn(root);
      expect(textarea).not.toBeNull();
      textarea!.focus();
      textarea!.select(0, 0);
      textarea!.keydown({ key: "Backspace", bubbles: true, cancelable: true });

      expect(loadedPage("Today")!.roots).toEqual([todayRoot]);
      expect(doc.byId[todayRoot].raw).toBe("");
      expect(editingId()).toBe(todayRoot);
    } finally {
      dispose();
    }
  });
});
