// Quick Capture as one window through its life: what an earlier Tine left is shown when it opens, and what is
// typed ends only by being filed or by "Throw away". One mount, in order: the window is one for a whole start.
import { expect, it, vi } from "vitest";
import { backend } from "./interface/backend";
import { mountCapture } from "./tests/captureApp";
import { maybeEditorIn } from "./tests/editorDriver";
import { loadedPage, node } from "./document";
import { CAPTURE_SCRATCH_NAME } from "./captureSeed";

const h = vi.hoisted(() => ({
  hide: vi.fn(), listeners: new Map<string, (event: { payload?: unknown }) => void>(),
  emitted: [] as Array<{ event: string; payload: { id: string; text: string; title: string } }>,
}));
vi.mock("./interface", async (original) => ({ ...await original<typeof import("./interface")>(), invokeNative: async () => 1 }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, run: never) => { h.listeners.set(name, run); return () => {}; },
  emitTo: async (_target: string, event: string, payload: never) => { h.emitted.push({ event, payload }); },
}));
vi.mock("@tauri-apps/api/window", () => ({ LogicalSize: class {}, getCurrentWindow: () => ({ label: "capture",
  isVisible: async () => true, setSize: async () => {}, setFocus: async () => {}, onCloseRequested: async () => () => {},
  onFocusChanged: async () => () => {}, hide: h.hide }) }));

const files = async () => (await backend().keptTexts(null)).texts.map(({ place, text }) => ({ title: (place as { title: string }).title, text }));
const raws = () => {
  const walk = (ids: readonly string[]): unknown[] => ids.map((id) => [node(id).raw, ...walk(node(id).children)]);
  return walk(loadedPage(CAPTURE_SCRATCH_NAME)?.roots ?? []);
};
const title = () => document.querySelector<HTMLInputElement>(".capture-title")!;
const typeTitle = (text: string) => { title().value = text; title().dispatchEvent(new Event("input", { bubbles: true })); };
const typeText = async (text: string) => { const editor = await vi.waitFor(() => { const it = maybeEditorIn(document.body); expect(it).toBeTruthy(); return it!; }); editor.focus(); editor.input(text); };
const throwAway = () => [...document.querySelectorAll<HTMLButtonElement>(".capture-actions button")].find((button) => button.textContent === "Throw away");
const escape = () => title().dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));

it("shows, whole, what an earlier start left: title, blocks and their nesting", async () => {
  await backend().keepText(null, { id: "earlier.json", rev: "r", at: 1, text: "- one\n\t- two\n- three", place: { kind: "capture", title: "Later" } }, []);
  await mountCapture();
  await vi.waitFor(() => expect(raws()).toEqual([["one", ["two"]], ["three"]]));
  expect(title().value).toBe("Later");
  expect(await files()).toEqual([{ title: "Later", text: "- one\n\t- two\n- three" }]);
});

it("Throw away empties the window and the text does not come back", async () => {
  throwAway()!.click();
  await vi.waitFor(async () => expect(await files()).toEqual([]));
  expect(raws()).toEqual([[""]]);
  expect(title().value).toBe("");
  expect(throwAway(), "nothing to throw away").toBeUndefined();
});

it("the window losing the focus writes text and title at that moment", async () => {
  await typeText("a");
  await vi.waitFor(async () => expect(await files()).toHaveLength(1));
  await typeText("a thought");
  typeTitle("Its page");
  window.dispatchEvent(new Event("blur"));
  await vi.waitFor(async () => expect(await files()).toEqual([{ title: "Its page", text: "- a thought" }]), { timeout: 400 });
});

it("Escape hides the window and keeps the text; it is there when the window is shown again", async () => {
  h.hide.mockClear();
  escape();
  await vi.waitFor(() => expect(h.hide).toHaveBeenCalled());
  expect(raws()).toEqual([["a thought"]]);
  expect(await files()).toEqual([{ title: "Its page", text: "- a thought" }]);
});

it("a full disk keeps the window open, with the text and a message", async () => {
  h.hide.mockClear();
  const full = vi.spyOn(backend(), "keepText").mockRejectedValue(new Error("no space left"));
  await typeText("a longer thought");
  escape();
  await vi.waitFor(() => expect(document.querySelector(".capture-shell")!.textContent).toContain("Couldn't keep a copy"));
  expect(h.hide).not.toHaveBeenCalled();
  expect(raws()).toEqual([["a longer thought"]]);
  full.mockRestore();
  escape();
  await vi.waitFor(() => expect(h.hide).toHaveBeenCalled());
  expect(await files()).toEqual([{ title: "Its page", text: "- a longer thought" }]);
});

it("shown again after another window gave the capture a new title, it shows that one, and the next key keeps it", async () => {
  const [file] = (await backend().keptTexts(null)).texts;
  await backend().keepText(null, { ...file, rev: "theirs", place: { kind: "capture", title: "Their page" } }, [file.rev]);
  h.listeners.get("capture-shown")!({ payload: 2 });
  await vi.waitFor(() => expect(title().value).toBe("Their page"));
  expect(raws()).toEqual([["a longer thought"]]);
  await typeText("a longer thought");
  typeTitle("Its page");
  await vi.waitFor(async () => expect(await files()).toEqual([{ title: "Its page", text: "- a longer thought" }]), { timeout: 2000 });
});

it("a capture that is sent stays kept until the graph window says it is saved", async () => {
  title().dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", code: "Enter", ctrlKey: true, shiftKey: true, bubbles: true, cancelable: true }));
  const sent = await vi.waitFor(() => { const it = h.emitted.find(({ event }) => event === "quick-capture"); expect(it).toBeTruthy(); return it!.payload; });
  expect(sent).toMatchObject({ text: "- a longer thought", title: "Its page" });
  expect(await files()).toHaveLength(1);
  h.listeners.get("quick-capture-ack")!({ payload: { id: sent.id, ok: true } });
  await vi.waitFor(async () => expect(await files()).toEqual([]));
});
