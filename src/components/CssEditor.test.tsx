import { closeSettings } from "../ui";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setGraphMeta } from "../graphSession";
import type { GraphMeta } from "../types";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import { CssEditor } from "../settings/CssEditor";
import { openCssEditor, setCssEditorText, saveCssEditor, cssEditorText, cssEditorProblem, checkCssEditorDisk, leaveCssEditor, reloadCssEditor, cancelCssEditor } from "../prefs/cssEditor";
import { flushKeptTexts, loadKeptTexts, resetKeptTextsForTests, waitingTexts, dropText } from "../keptText";
import { installBackgroundFlush } from "../backgroundFlush";
import { dismissTopTransient } from "../actions/transientLayers";

// The CSS of a graph needs an open one.
beforeEach(() => { setGraphMeta({ key: "g", root: "/g" } as unknown as GraphMeta); });
afterEach(async () => {
  leaveCssEditor();
  await Promise.all(waitingTexts().map(({ id }) => dropText(id)));
  resetKeptTextsForTests();
  setGraphMeta(null);
  vi.restoreAllMocks();
  document.body.innerHTML = "";
});

describe("in-app stylesheet editor", () => {
  it.each([false, true])("what was typed (global: %s) comes back with its original revision after a restart, and no flush saves it", async (global) => {
    const read = vi.spyOn(backend(), "readCssFile").mockResolvedValue({ text: "before", revision: "base" });
    const save = vi.spyOn(backend(), "saveCssFile").mockRejectedValue(new Error("conflict"));
    await openCssEditor(global, closeSettings);
    setCssEditorText("recover me");
    const stop = installBackgroundFlush({ endEdit: () => {}, flushAll: async () => !(await flushKeptTexts()).length, closeInFlight: () => false, isHidden: () => true });
    document.dispatchEvent(new Event("freeze"));
    await vi.waitFor(async () => expect((await backend().keptTexts(global ? null : "g")).texts.map(({ text }) => text)).toEqual(["recover me"]));
    stop();
    expect(save).not.toHaveBeenCalled();
    leaveCssEditor();
    resetKeptTextsForTests();
    read.mockResolvedValue({ text: "external", revision: "changed" });
    await openCssEditor(global, closeSettings);
    expect(cssEditorText()).toBe("recover me");
    await saveCssEditor();
    expect(save).toHaveBeenLastCalledWith(global, "recover me", "base");
    expect(cssEditorText(), "a refused save keeps it").toBe("recover me");
  });
  it("a failed attempt to open the other file keeps the current editor usable", async () => {
    const read = vi.spyOn(backend(), "readCssFile").mockResolvedValue({ text: "before", revision: "base" });
    await openCssEditor(false, closeSettings);
    read.mockRejectedValueOnce(new Error("permission denied"));
    await openCssEditor(true, closeSettings);
    setCssEditorText("mine");
    const save = vi.spyOn(backend(), "saveCssFile").mockResolvedValue("next");
    expect(await saveCssEditor()).toBe(true);
    expect(save).toHaveBeenCalledWith(false, "mine", "base");
  });
  it.each([false, true])("reads, edits and guarded-saves the %s global layer", async (global) => {
    const read = vi.spyOn(backend(), "readCssFile").mockResolvedValue({ text: "before", revision: "base" });
    const save = vi.spyOn(backend(), "saveCssFile").mockImplementation(async () => {
      read.mockResolvedValue({ text: "after", revision: "next" });
      return "next";
    });
    await openCssEditor(global, closeSettings);
    const root = document.createElement("div");
    document.body.append(root);
    const dispose = render(() => <CssEditor />, root);
    const editor = document.querySelector("textarea")!;
    editor.value = "after";
    editor.dispatchEvent(new Event("input", { bubbles: true }));
    [...document.querySelectorAll("button")].find((button) => button.textContent === "Save")!.click();
    await vi.waitFor(() => expect(save).toHaveBeenCalledWith(global, "after", "base"));
    await vi.waitFor(() => expect(cssEditorProblem()).toBe(""));
    await saveCssEditor();
    expect(cssEditorText()).toBe("after");
    dispose();
  });

  it("retains the draft and original revision when an external change conflicts", async () => {
    const read = vi.spyOn(backend(), "readCssFile").mockResolvedValue({ text: "before", revision: "base" });
    await openCssEditor(false, closeSettings);
    setCssEditorText("mine");
    read.mockResolvedValue({ text: "external", revision: "changed" });
    await checkCssEditorDisk(false);
    expect(cssEditorProblem()).toContain("changed outside");
    const save = vi.spyOn(backend(), "saveCssFile").mockRejectedValue(new Error("conflict"));
    expect(await saveCssEditor()).toBe(false);
    expect(save).toHaveBeenCalledWith(false, "mine", "base");
    expect(cssEditorText()).toBe("mine");
    expect(cssEditorProblem()).toContain("could not be saved");
  });
});

describe("two texts typed for one stylesheet", () => {
  const draft = (text: string, revision: string, at: number) => backend().keepText(null, { id: `${text}.json`, rev: text, at, text, place: { kind: "css", global: true, saved: "before", revision } }, []);
  afterEach(async () => {
    await vi.waitFor(async () => { for (const { id, rev } of (await backend().keptTexts(null)).texts) await backend().dropKeptText(null, id, [rev]); });
  });

  it("Save shows what was saved; the older text comes with the next opening, on the version it was typed on, and is refused as a conflict", async () => {
    let file = { text: "before", revision: "base" };
    vi.spyOn(backend(), "readCssFile").mockImplementation(async () => file);
    const save = vi.spyOn(backend(), "saveCssFile").mockImplementation(async (_global, text, revision) => {
      if (revision !== file.revision) throw new Error("conflict");
      file = { text, revision: `after ${text}` };
      return file.revision;
    });
    await draft("older", "base", 1);
    await draft("newer", "base", 2);
    await openCssEditor(true, closeSettings);
    expect(cssEditorText()).toBe("newer");
    expect(await saveCssEditor()).toBe(true);
    expect(cssEditorText()).toBe("newer");
    expect(await saveCssEditor(), "there is nothing more to save").toBe(true);
    expect(save).toHaveBeenCalledTimes(1);
    setCssEditorText("newer still");
    expect(await saveCssEditor()).toBe(true);
    leaveCssEditor();
    await openCssEditor(true, closeSettings);
    expect(cssEditorText()).toBe("older");
    expect(await saveCssEditor()).toBe(false);
    expect(save).toHaveBeenLastCalledWith(true, "older", "base");
    expect([file.text, cssEditorText()]).toEqual(["newer still", "older"]);
  });

  it("Reload shows the file, not the other text; a file that cannot be read leaves what is typed", async () => {
    const read = vi.spyOn(backend(), "readCssFile").mockResolvedValue({ text: "before", revision: "base" });
    vi.spyOn(backend(), "confirm").mockResolvedValue(true);
    await draft("older", "base", 1);
    await draft("newer", "base", 2);
    await openCssEditor(true, closeSettings);
    read.mockRejectedValueOnce(new Error("the drive is gone"));
    await reloadCssEditor();
    expect(cssEditorText()).toBe("newer");
    expect(cssEditorProblem()).toContain("the drive is gone");
    await flushKeptTexts();
    expect((await backend().keptTexts(null)).texts.map(({ text }) => text).sort()).toEqual(["newer", "older"]);
    await reloadCssEditor();
    expect(cssEditorText()).toBe("before");
    await vi.waitFor(async () => expect((await backend().keptTexts(null)).texts.map(({ text }) => text)).toEqual(["older"]));
  });
});

describe("a draft typed on A while the file is B now", () => {
  const A = { text: "a{}", revision: "A" }, B = { text: "b{}", revision: "B" };
  const files = async () => (await backend().keptTexts(null)).texts.map(({ text }) => text);
  async function recovered(of: { text: string; revision: string | null } = A) {
    await backend().keepText(null, { id: "draft.json", rev: "r", at: 1, text: `${of.text} more`, place: { kind: "css", global: true, saved: of.text, revision: of.revision } }, []);
    let file: { text: string; revision: string | null } = B;
    vi.spyOn(backend(), "readCssFile").mockImplementation(async () => file);
    const save = vi.spyOn(backend(), "saveCssFile").mockImplementation(async (_global, text, revision) => {
      if (revision !== file.revision) throw new Error("conflict");
      file = { text, revision: `after ${text}` };
      return `after ${text}`;
    });
    await openCssEditor(true, closeSettings);
    expect([cssEditorText(), cssEditorProblem()]).toEqual([`${of.text} more`, expect.stringContaining("Recovered")]);
    return { save, disk: () => file, outside: (next: typeof A) => { file = next; } };
  }

  it.each([[A.text, "A"], ["", null]])("brought back to the version it was typed on (%j), it is shown and kept, and Save is refused", async (text, revision) => {
    const { save, disk } = await recovered({ text, revision });
    setCssEditorText(text);
    expect(cssEditorText()).toBe(text);
    await flushKeptTexts();
    expect(await files()).toEqual([text]);
    expect(await saveCssEditor()).toBe(false);
    expect(save).toHaveBeenLastCalledWith(true, text, revision);
    expect([cssEditorText(), disk()]).toEqual([text, B]);
    expect(cssEditorProblem()).toContain("could not be saved");
    setCssEditorText(`${text}x`);
    expect(await saveCssEditor(), "still typed on its own version").toBe(false);
  });

  it("made exactly the file, nothing waits and the notices go; what is typed next is typed on the file", async () => {
    const { save, disk } = await recovered();
    await checkCssEditorDisk(true);
    expect(cssEditorProblem()).toContain("changed outside");
    setCssEditorText(B.text);
    expect([cssEditorText(), cssEditorProblem()]).toEqual([B.text, ""]);
    await flushKeptTexts();
    expect(await files()).toEqual([]);
    await checkCssEditorDisk(true);
    expect(cssEditorProblem()).toBe("");
    expect(await saveCssEditor(), "there is nothing to save").toBe(true);
    expect(save).not.toHaveBeenCalled();
    setCssEditorText("b{} on");
    expect(await saveCssEditor()).toBe(true);
    expect(save).toHaveBeenLastCalledWith(true, "b{} on", "B");
    expect(disk().text).toBe("b{} on");
  });

  it("made exactly the file as it was read, while that changed once more: the conflict is said again", async () => {
    const { outside } = await recovered();
    outside({ text: "c{}", revision: "C" });
    setCssEditorText(B.text);
    await vi.waitFor(() => expect(cssEditorProblem()).toContain("changed outside"));
    setCssEditorText("b{} on");
    expect(await saveCssEditor()).toBe(false);
    expect(cssEditorText()).toBe("b{} on");
  });
});

describe("another window types on in the text that is open here", () => {
  it.each(["Save", "Cancel", "Reload"])("while %s is under way: what it typed stays", async (which) => {
    let file = { text: "before", revision: "base" }, go!: () => void;
    const held = new Promise<void>((done) => { go = done; });
    const asked = vi.fn(() => held);
    vi.spyOn(backend(), "readCssFile").mockImplementation(async () => file);
    vi.spyOn(backend(), "saveCssFile").mockImplementation(async (_global, text) => { await asked(); file = { text, revision: "next" }; return "next"; });
    vi.spyOn(backend(), "confirm").mockImplementation(async () => { await asked(); return true; });
    await openCssEditor(false, closeSettings);
    setCssEditorText("mine");
    await flushKeptTexts();
    const [kept] = (await backend().keptTexts("g")).texts;
    const done = which === "Save" ? saveCssEditor() : which === "Cancel" ? cancelCssEditor() : reloadCssEditor();
    await vi.waitFor(() => expect(asked).toHaveBeenCalled());
    expect(await backend().keepText("g", { ...kept, rev: "theirs", text: "mine, and more", at: kept.at + 1 }, [kept.rev])).toBe(true);
    await loadKeptTexts();
    go();
    await done;
    await flushKeptTexts();
    expect((await backend().keptTexts("g")).texts.map(({ text }) => text)).toEqual(["mine, and more"]);
    leaveCssEditor();
    await loadKeptTexts();
  });
});

describe("CSS editor action placement (D-20261018-UI2b)", () => {
  async function mount(text = "before") {
    vi.spyOn(backend(), "readCssFile").mockResolvedValue({ text, revision: "base" });
    const save = vi.spyOn(backend(), "saveCssFile").mockResolvedValue("next");
    await openCssEditor(false, closeSettings);
    const root = document.createElement("div");
    document.body.append(root);
    const dispose = render(() => <CssEditor />, root);
    const type = (value: string) => {
      const editor = document.querySelector("textarea")!;
      editor.value = value;
      editor.dispatchEvent(new Event("input", { bubbles: true }));
    };
    const labels = () => [...document.querySelectorAll(".dialog-actions button")].map((button) => button.textContent?.trim());
    const button = (label: string) => [...document.querySelectorAll<HTMLButtonElement>(".dialog-actions button")].find((b) => b.textContent?.trim() === label)!;
    return { root, dispose, type, labels, button, save };
  }

  it("reads [Reload] ... [Cancel][Save & close], with the primary last", async () => {
    const { labels, button, dispose } = await mount();
    const all = labels();
    expect(all.at(-2)).toBe("Cancel");
    expect(all.at(-1)).toBe("Save & close");
    expect(all[0]).toBe("Reload");
    expect(button("Save & close").classList.contains("settings-btn-primary")).toBe(true);
    dispose();
  });

  it.each(["escape", "back", "a click beside"] as const)("%s closes the editor without a question, keeps the text and never saves the file", async (way) => {
    const { dispose, type, save } = await mount();
    const ask = vi.spyOn(backend(), "confirm");
    type("changed");
    if (way === "a click beside") document.querySelector<HTMLElement>(".modal-overlay")!.click();
    else expect(dismissTopTransient(way)).toBe(true);
    await vi.waitFor(() => expect(document.querySelector(".modal-overlay")).toBeNull());
    await openCssEditor(false, closeSettings);
    expect(cssEditorText()).toBe("changed");
    expect([ask.mock.calls.length, save.mock.calls.length]).toEqual([0, 0]);
    dispose();
  });

  it("Cancel on a clean editor closes without asking; with edits it asks, and declining keeps them", async () => {
    const { dispose, type, button, save } = await mount();
    const ask = vi.spyOn(backend(), "confirm").mockResolvedValue(false);
    type("changed");
    button("Cancel").click();
    await vi.waitFor(() => expect(ask).toHaveBeenCalledOnce());
    expect(ask.mock.calls[0][1]).toMatchObject({ okLabel: "Discard changes", cancelLabel: "Keep editing" });
    await Promise.resolve();
    expect(document.querySelector(".modal-overlay")).not.toBeNull();
    expect(cssEditorText()).toBe("changed");
    type("before");
    button("Cancel").click();
    await vi.waitFor(() => expect(document.querySelector(".modal-overlay")).toBeNull());
    expect(ask).toHaveBeenCalledOnce();
    expect(save).not.toHaveBeenCalled();
    dispose();
  });

  it("confirmed Cancel throws the text away without saving, also where it was kept", async () => {
    const { dispose, type, button, save } = await mount();
    vi.spyOn(backend(), "confirm").mockResolvedValue(true);
    type("changed");
    expect(await flushKeptTexts()).toEqual([]);
    button("Cancel").click();
    await vi.waitFor(() => expect(document.querySelector(".modal-overlay")).toBeNull());
    expect(save).not.toHaveBeenCalled();
    await vi.waitFor(async () => expect((await backend().keptTexts("g")).texts).toEqual([]));
    dispose();
  });

  it("Reload asks with explicit labels before discarding edits", async () => {
    const { dispose, type, button } = await mount();
    const ask = vi.spyOn(backend(), "confirm").mockResolvedValue(false);
    type("changed");
    button("Reload").click();
    await vi.waitFor(() => expect(ask).toHaveBeenCalledOnce());
    expect(ask.mock.calls[0][1]).toMatchObject({ okLabel: "Discard and reload", cancelLabel: "Keep editing" });
    dispose();
  });
});
