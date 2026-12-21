import { expect, it, vi } from "vitest";
import { createRoot } from "solid-js";
import { createPageSeen } from "./pageSeen";
import { resetSeenForTests } from "./seenState";
import { backend } from "../interface/backend";
import { loadSingle } from "../document/workingSet";
import { resetStore } from "../document";

it("Next and Previous reveal a late changed row and the removal marker without editing", async () => {
  const sc = document.createElement("div");
  sc.getBoundingClientRect = () => ({ top: 0, bottom: 800, height: 800 } as DOMRect);
  Object.defineProperty(sc, "clientHeight", { value: 800 });
  document.body.append(sc);
  const frames: FrameRequestCallback[] = [];
  vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => frames.push(cb));
  const read = vi.spyOn(backend(), "getPageChanges").mockResolvedValue({
    available: true, reason: null, head_commit: "h", baseline_commit: "b", current_text_sha256: "",
    identity_known: true, unattributed: false, blocks: [{ block_path: [0], persisted_id: null }],
    removed: [{ text: "gone", baseline_block_path: [1], parent_path: null, previous_sibling_path: [0] }],
  });
  const page = { name: "Reader", kind: "page" as const, title: "Reader", pre_block: null, id: "pages/Reader.md",
    blocks: [{ id: "edit", raw: "changed", children: [], collapsed: false }] };
  loadSingle(page);
  const [seen, dispose] = createRoot(dispose => [createPageSeen(() => page), dispose] as const);
  try {
    await vi.waitFor(() => expect(seen.count()).toBe(2));
    for (const [direction, key, index] of [[1, "edit", 1], [-1, "a:edit:0", 2]] as const) {
      const step = seen.step(direction, sc);
      frames.shift()!(0);
      await Promise.resolve();
      const el = document.createElement("div");
      if (index === 1) { el.className = "ls-block"; el.dataset.blockId = key; }
      else el.dataset.seenItem = key;
      let y = 1100;
      el.getBoundingClientRect = () => ({ top: y, bottom: y + 40, height: 40 } as DOMRect);
      el.scrollIntoView = () => { y = 260; };
      sc.append(el);
      for (let i = 0; i < 30; i++) {
        for (const fn of frames.splice(0)) fn(i);
        await Promise.resolve();
      }
      await step;
      expect(seen.position()?.index).toBe(index);
      expect(y).toBe(260);
      expect(el.classList.contains("block-flash")).toBe(true);
      expect(document.activeElement).not.toBe(el);
    }
    expect(read).toHaveBeenCalledTimes(1);
  } finally {
    dispose(); resetStore(); resetSeenForTests(); sc.remove(); vi.restoreAllMocks(); vi.unstubAllGlobals();
  }
});
