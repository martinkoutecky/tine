// "Unsaved work", the notice when a graph is opened, and the close, with typed text that waits for a button: custom
// CSS and a Quick Capture. The boxes themselves: components/CssEditor.test.tsx and capture.typedText.test.tsx; the
// real files and a real kill: src-tauri/src/kept_text_tests.rs.
import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { safeClose } from "./App";
import { backend } from "./interface/backend";
import { installDiskHost } from "./diskHost.test.support";
import { bindTestHost } from "./document/host/wiring.test.support";
import { loadSingle, resetStore } from "./document/workingSet";
import { flushAll } from "./document/host/wiring";
import { setRaw } from "./document";
import { setGraphMeta } from "./graphSession";
import { runGlobalCommand } from "./actions/keybindings";
import { initParser } from "./text/parse";
import { setToasts, toasts } from "./toasts";
import { UnsavedRecovery } from "./components/UnsavedRecovery";
import { CssEditor } from "./settings/CssEditor";
import { cancelCssEditor, leaveCssEditor, openCssEditor } from "./prefs/cssEditor";
import { closeUnsavedRecovery, openUnsavedRecovery } from "./unsavedRecovery";
import { announceKeptTexts, dropText, flushKeptTexts, keepText, loadKeptTexts, resetKeptTextsForTests, waitingTexts } from "./keptText";
import type { GraphMeta, PageRead } from "./types";

const page = { id: "pages/P.md", rev: "r0", name: "P", title: "P", kind: "page", format: "md", pre_block: null, has_id: false,
  blocks: [{ id: "row", raw: "Row one", collapsed: false, children: [] }] } as unknown as PageRead;
const $ = <E extends HTMLElement>(selector: string) => document.querySelector<E>(selector);
const wait = (ms: number) => new Promise((done) => setTimeout(done, ms));
const files = async (of: string | null = "g") => (await backend().keptTexts(of)).texts.map(({ text }) => text).sort();
const buttons = () => [...document.querySelectorAll<HTMLButtonElement>(".unsaved-recovery-panel button")].map((button) => button.textContent);
const views: Array<() => void> = [];
const draw = (view: Parameters<typeof render>[0]) => {
  const root = document.createElement("div");
  document.body.append(root);
  const close = render(view, root);
  views.push(close);
  return close;
};
const panel = () => { openUnsavedRecovery(); return draw(() => <UnsavedRecovery />); };
const css = ".css-editor textarea";
const openCss = async () => { draw(() => <CssEditor />); await openCssEditor(false, () => {}); };
const typeCss = (text: string) => { const box = $<HTMLTextAreaElement>(css)!; box.value = text; box.dispatchEvent(new Event("input", { bubbles: true })); };
const style = (text: string) => keepText(undefined, { kind: "css", global: false, saved: "" }, text);

beforeAll(initParser);
beforeEach(async () => {
  vi.spyOn(backend(), "graphBindingGeneration").mockReturnValue(11);
  const host = await bindTestHost();
  let file = structuredClone(page), writes = 0;
  loadSingle(structuredClone(file));
  installDiskHost(host, { read: () => structuredClone(file), write: (_, dto) => { file = { ...structuredClone(dto), id: page.id, rev: `w${++writes}` } as PageRead; return file.rev!; } });
  setGraphMeta({ key: "g", root: "/g" } as unknown as GraphMeta);
  await loadKeptTexts();
});
afterEach(async () => {
  leaveCssEditor(); safeClose.reset(); closeUnsavedRecovery();
  views.splice(0).forEach((close) => close());
  resetKeptTextsForTests(); resetStore(); document.body.replaceChildren(); vi.restoreAllMocks();
  for (const of of ["g", null]) for (const { id, rev } of (await backend().keptTexts(of)).texts) await backend().dropKeptText(of, id, [rev]);
  setToasts([]); setGraphMeta(null);
});

it("a style that cannot be written holds a close, by name; one that is written does not", async () => {
  await openCss();
  const confirm = vi.spyOn(backend(), "confirm").mockResolvedValue(false);
  const full = vi.spyOn(backend(), "keepText").mockRejectedValue(new Error("no space left"));
  typeCss("mine");
  expect(await safeClose.prepare()).toBe("rejected");
  expect(confirm).toHaveBeenCalledTimes(1);
  expect(confirm.mock.calls[0][0]).toContain("custom.css");
  safeClose.reset(); closeUnsavedRecovery();
  expect($<HTMLTextAreaElement>(css)!.value).toBe("mine");
  full.mockRestore();
  expect(await safeClose.prepare()).toBe("accepted");
  expect(confirm).toHaveBeenCalledTimes(1);
  expect(await files()).toEqual(["mine"]);
});

it("typing in a block writes nothing to the store", async () => {
  const keep = vi.spyOn(backend(), "keepText");
  for (let n = 0; n < 100; n++) setRaw("row", `Row ${"x".repeat(n)}`);
  await flushAll();
  expect(keep).not.toHaveBeenCalled();
});

it("Throw away in the list asks, removes the one shown and leaves the other", async () => {
  style("one");
  keepText(undefined, { kind: "capture", title: "Later" }, "two");
  await flushKeptTexts();
  panel();
  await vi.waitFor(() => expect(document.querySelectorAll(".kept-text-entry")).toHaveLength(2));
  const entry = [...document.querySelectorAll(".kept-text-entry")].find((one) => one.querySelector("pre")!.textContent === "one")!;
  const confirm = vi.spyOn(backend(), "confirm").mockResolvedValueOnce(false).mockResolvedValue(true);
  [...entry.querySelectorAll("button")].at(-1)!.click();
  await wait(20);
  expect(await files()).toEqual(["one"]);
  [...entry.querySelectorAll("button")].at(-1)!.click();
  await vi.waitFor(async () => expect(await files()).toEqual([]));
  expect(await files(null)).toEqual(["two"]);
  expect(confirm).toHaveBeenCalledTimes(2);
});

it("the command Unsaved work opens the list", async () => {
  draw(() => <UnsavedRecovery />);
  expect($(".unsaved-recovery-panel")).toBeNull();
  expect(runGlobalCommand("ui/unsaved-work")).toBe(true);
  await vi.waitFor(() => expect($(".unsaved-recovery-panel")).not.toBeNull());
});

it("Unsaved work with only such texts speaks of no page that failed to save and offers no Retry; with none it does as before", async () => {
  style("mine");
  await flushKeptTexts();
  let close = panel();
  await wait(50);
  expect(document.querySelectorAll(".kept-text-entry")).toHaveLength(1);
  expect($(".unsaved-recovery-panel")!.textContent).not.toMatch(/affected page/);
  expect(buttons()).not.toContain("Retry saving");
  expect(buttons()).toContain("Keep working");
  close();
  await dropText(waitingTexts()[0].id);
  close = panel();
  await vi.waitFor(() => expect($(".unsaved-recovery-panel")!.textContent).toMatch(/affected page/));
  expect(buttons()).toContain("Retry saving");
  close();
});

it.each([["a newer format", null], ["a reply", { kind: "reply", at: { on: "block", page: "P", kind: "page", raw: "Row one" } }]])("%s: a text of a newer Tine, or of a kind this one does not know, is in the list with Copy and Throw away, and in no box", async (_what, place) => {
  await backend().keepText("g", { id: "newer.json", rev: "n", place, text: "from tomorrow", at: 1 }, []);
  await loadKeptTexts();
  await openCss();
  expect($<HTMLTextAreaElement>(css)!.value).not.toContain("from tomorrow");
  await cancelCssEditor();
  await announceKeptTexts();
  expect(toasts().map(({ message }) => JSON.stringify(message)).join(), "a notice names it").toContain("newer version of Tine");
  const close = panel();
  await vi.waitFor(() => expect($(".kept-text-entry pre")?.textContent).toBe("from tomorrow"));
  expect($(".unsaved-recovery-panel [role=alert]")).toBeNull();
  expect([...document.querySelectorAll(".kept-text-entry button")].map((button) => button.textContent)).toEqual(["Copy draft", "Throw away"]);
  vi.spyOn(backend(), "confirm").mockResolvedValue(true);
  [...document.querySelectorAll<HTMLButtonElement>(".kept-text-entry button")].at(-1)!.click();
  await vi.waitFor(async () => expect(await files()).toEqual([]));
  close();
});

it("another window names a capture anew while Throw away asks about the older one: the newer stays and is shown", async () => {
  const titled = (title: string) => ({ id: "c.json", rev: title, place: { kind: "capture", title }, text: "- milk", at: 1 });
  await backend().keepText(null, titled("Monday"), []);
  const close = panel();
  await vi.waitFor(() => expect($(".kept-text-entry h4")?.textContent).toContain("Monday"));
  let answer!: (sure: boolean) => void;
  vi.spyOn(backend(), "confirm").mockImplementationOnce(() => new Promise((done) => { answer = done; }));
  [...document.querySelectorAll<HTMLButtonElement>(".kept-text-entry button")].at(-1)!.click();
  await backend().keepText(null, titled("Tuesday"), ["Monday"]);
  await vi.waitFor(() => expect($(".kept-text-entry h4")!.textContent).toContain("Tuesday"), { timeout: 3000 });
  answer(true);
  await wait(50);
  expect((await backend().keptTexts(null)).texts.map(({ rev }) => rev)).toEqual(["Tuesday"]);
  expect($(".kept-text-entry h4")!.textContent).toContain("Tuesday");
  await backend().dropKeptText(null, "c.json", ["Tuesday"]);
  close();
});

it("while the pages are saved for a close the CSS box takes no key, and a text that changes then is in its file before the close goes on", async () => {
  await openCss();
  typeCss("A");
  await flushKeptTexts();
  setRaw("row", "Row two");
  const submit = backend().pageSaveNow.bind(backend());
  let typed = false;
  vi.spyOn(backend(), "pageSaveNow").mockImplementation(async (...args) => {
    await wait(30);
    const [text] = waitingTexts();
    if (!typed) { typed = true; expect($<HTMLTextAreaElement>(css)!.disabled).toBe(true); keepText(text.id, text.place, "AB"); }
    return submit(...args);
  });
  expect(await safeClose.prepare()).toBe("accepted");
  expect(typed).toBe(true);
  expect(await files()).toEqual(["AB"]);
});

it("two texts whose files have one name, of the graph and of the device, are two entries, and each is thrown away in its own folder", async () => {
  await backend().keepText("g", { id: "same.json", rev: "g", place: { kind: "css", global: false, saved: "" }, text: "of the graph", at: 1 }, []);
  await backend().keepText(null, { id: "same.json", rev: "d", place: { kind: "css", global: true, saved: "" }, text: "of the device", at: 2 }, []);
  await loadKeptTexts();
  await loadKeptTexts();
  expect(waitingTexts().map(({ text }) => text)).toEqual(["of the device", "of the graph"]);
  await dropText(waitingTexts()[1].id);
  expect(await files()).toEqual([]);
  expect((await backend().keptTexts(null)).texts.map(({ text }) => text)).toEqual(["of the device"]);
  await dropText(waitingTexts()[0].id);
  expect((await backend().keptTexts(null)).texts).toEqual([]);
});

it("when a graph is opened, a notice names a waiting capture and a file that cannot be read, and not a waiting style", async () => {
  style("mine");
  await flushKeptTexts();
  await announceKeptTexts();
  expect(toasts()).toEqual([]);
  keepText(undefined, { kind: "capture", title: "Later" }, "- milk");
  await flushKeptTexts();
  const real = backend().keptTexts.bind(backend());
  vi.spyOn(backend(), "keptTexts").mockImplementation(async (of) => ({ ...await real(of), unreadable: of === null ? ["kept-text/device/cut.json"] : [] }));
  await announceKeptTexts();
  const said = toasts().map(({ message }) => JSON.stringify(message));
  expect(said).toHaveLength(2);
  expect(said[0]).toContain("Later");
  expect(said[1]).toContain("cut.json");
});
