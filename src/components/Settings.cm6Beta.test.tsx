import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { preloadCm6Editor } from "../editor/EditorGate";
beforeAll(preloadCm6Editor);
import { render } from "solid-js/web";
// Exercise the Beta identity even when the source identity changes later.
vi.mock("../appIdentity", () => ({ APP_UPDATE_CHANNEL: "beta", APP_PRODUCT_NAME: "Tine" }));
// This test owns the switch itself, including during the switch-on census.
vi.unmock("../editor/cm6Setting");
import { backend } from "../interface/backend";
import { Settings } from "../settings/Settings";
import { Block } from "../render/BlockView";
import { closeSettings, openSettings } from "../ui";
import { cm6EditorEnabled, initCm6EditorSetting, setCm6EditorEnabled } from "../editor/cm6Setting";
import { loadSingle } from "../document/workingSet";
import { node, resetStore } from "../document";
import { endEdit, startEditing } from "../document/editorController";
import { editorIn } from "../tests/editorDriver";

afterEach(() => {
  endEdit("page-navigation"); resetStore(); closeSettings();
  setCm6EditorEnabled(false); document.body.innerHTML = ""; vi.restoreAllMocks();
});

it("the Quick Capture switch is off when unstored, stores on or off, and re-reads a first use on focus", async () => {
  let stored: string | undefined;
  const save = vi.spyOn(backend(), "setAppString").mockImplementation(async (_key, value) => { stored = value ?? undefined; });
  vi.spyOn(backend(), "getAppString").mockImplementation(async (key, fallback) => key === "keep_capture_ready" ? stored ?? fallback : fallback);
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <Settings />, root);
  try {
    openSettings("journals");
    const search = await vi.waitFor(() => {
      const input = document.querySelector<HTMLInputElement>(".settings-search-input");
      expect(input).toBeTruthy();
      return input!;
    });
    search.value = "Keep Quick Capture ready";
    search.dispatchEvent(new InputEvent("input", { bubbles: true }));
    (await vi.waitFor(() => { // The row waits for the host to say it is a desktop.
      const result = document.querySelector<HTMLButtonElement>(".settings-search-result");
      expect(result).toBeTruthy();
      return result!;
    })).click();
    const toggle = await vi.waitFor(() => {
      const found = document.querySelector<HTMLButtonElement>('[data-setting-id="settings-capture-ready"] [role="switch"]');
      expect(found?.getAttribute("aria-checked")).toBe("false");
      return found!;
    });
    stored = "on"; // Quick Capture's first show, while Settings stays open.
    window.dispatchEvent(new Event("focus"));
    await vi.waitFor(() => expect(toggle.getAttribute("aria-checked")).toBe("true"));
    for (const value of ["off", "on", "off"]) {
      toggle.click();
      await vi.waitFor(() => expect(save).toHaveBeenLastCalledWith("keep_capture_ready", value));
    }
    expect(save.mock.calls.map(call => call[1])).not.toContain(null);
  } finally { dispose(); }
});

it("Beta search explains the classic opt-out and switching back mounts a document-backed CM6 editor", async () => {
  const save = vi.spyOn(backend(), "setAppBool").mockResolvedValue();
  vi.spyOn(backend(), "getAppBool").mockImplementation(async (_key, fallback) => fallback);
  await initCm6EditorSetting();
  const settings = document.createElement("div"); document.body.append(settings);
  const disposeSettings = render(() => <Settings />, settings);
  let disposeBlock: (() => void) | undefined;
  try {
    expect(cm6EditorEnabled()).toBe(true);
    openSettings("editor");
    await new Promise(resolve => setTimeout(resolve, 0));
    const search = document.querySelector<HTMLInputElement>(".settings-search-input")!;
    search.value = "CodeMirror";
    search.dispatchEvent(new InputEvent("input", { bubbles: true }));
    document.querySelector<HTMLButtonElement>(".settings-search-result")!.click();
    await new Promise(resolve => setTimeout(resolve, 0));
    const field = document.querySelector('[data-setting-id="settings-cm6-label"]')!;
    expect(field.textContent).toContain("Use classic editor");
    expect(field.textContent).toContain("CodeMirror is the default");
    expect(field.textContent).toContain("classic editor is planned to be retired");
    expect(field.textContent).toContain("please report it (About → Report an issue)");
    expect(field.querySelector("a")).toBeNull();
    const toggle = field.querySelector<HTMLButtonElement>('[role="switch"]')!;
    expect(toggle.getAttribute("aria-checked")).toBe("false");
    toggle.click();
    await new Promise(resolve => setTimeout(resolve, 0));
    expect(save).toHaveBeenCalledWith("experimental_cm6_editor", false);
    expect(cm6EditorEnabled()).toBe(false);
    expect(toggle.getAttribute("aria-checked")).toBe("true");
    toggle.click();
    await new Promise(resolve => setTimeout(resolve, 0));
    expect(save).toHaveBeenCalledWith("experimental_cm6_editor", true);
    closeSettings();
    loadSingle({ name: "Beta CM6", title: "Beta CM6", kind: "page", pre_block: null,
      blocks: [{ id: "beta-cm6", raw: "original", collapsed: false, children: [] }] });
    const root = document.createElement("div"); document.body.append(root);
    disposeBlock = render(() => <Block id="beta-cm6" />, root);
    startEditing("beta-cm6", 8);
    const editor = editorIn(root);
    expect(editor.kind).toBe("cm6");
    editor.type(" edited");
    expect(node("beta-cm6").raw).toBe("original edited");
  } finally { disposeBlock?.(); disposeSettings(); }
});
