import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { WindowOverlays } from "./WindowOverlays";
import { overlayWindowId } from "../actions";
import { closeSettings, openSettings } from "../ui";
import { setSpellcheckEnabled } from "../prefs/state";

const tick = () => new Promise(resolve => setTimeout(resolve, 0));
let dispose = () => {};
beforeAll(() => import("../settings/Settings")); // its first transform can outlast a wait
afterEach(() => {
  dispose(); closeSettings(); vi.restoreAllMocks(); vi.unstubAllGlobals(); document.body.replaceChildren();
});

// Settings is mounted the way the app mounts it: loaded on demand, under WindowOverlays' Suspense.
function mount() {
  const root = document.createElement("div");
  document.body.append(root);
  dispose = render(() => <><button onClick={() => openSettings()}>Open Settings</button><WindowOverlays windowId={overlayWindowId()} /></>, root);
  return document.body; // a dialog stands at its end
}
async function open(root: HTMLElement, act: () => void = () => openSettings()) {
  act();
  await vi.waitFor(() => expect(box(root)).not.toBeNull());
  await tick();
}
const box = (root: HTMLElement) => root.querySelector<HTMLInputElement>(".settings-search-input")!;
async function type(root: HTMLElement, query: string) {
  box(root).value = query;
  box(root).dispatchEvent(new InputEvent("input", { bubbles: true }));
  await tick();
}
function press(root: HTMLElement, key: string) {
  const event = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true });
  box(root).dispatchEvent(event);
  return event;
}
function touch() {
  vi.stubGlobal("matchMedia", (query: string) => ({
    matches: query.includes("coarse"), addEventListener() {}, removeEventListener() {},
  }));
}

describe("Settings by keyboard", () => {
  it("puts the caret in the search box when opened by a command", async () => {
    const root = mount();
    await open(root);
    expect(document.activeElement).toBe(box(root));
  });

  it("puts the caret in the search box when opened by a button that had focus", async () => {
    const root = mount();
    const button = root.querySelector("button")!;
    button.focus();
    await open(root, () => button.click());
    expect(document.activeElement).toBe(box(root));
  });

  it("gives the focus back to the button when it closes", async () => {
    const root = mount();
    const button = root.querySelector("button")!;
    button.focus();
    await open(root, () => button.click());
    expect(document.activeElement).toBe(box(root));
    closeSettings();
    await tick();
    expect(document.activeElement).toBe(button);
  });

  it("leaves focus alone on a touch screen, so no keyboard comes up", async () => {
    touch();
    const root = mount();
    await open(root);
    expect(document.activeElement).not.toBe(box(root));
  });

  it("still opens a requested section, with the caret in the search box", async () => {
    const root = mount();
    await open(root, () => openSettings("plugins"));
    expect(root.querySelector('[data-settings-tab="plugins"]')?.classList.contains("active")).toBe(true);
    expect(document.activeElement).toBe(box(root));
    closeSettings();
    await open(root, () => openSettings("toolbar"));
    expect(root.querySelector('[data-setting-id="toolbar-title"]')).not.toBeNull();
    expect(document.activeElement).toBe(box(root));
  });

  it("moves through results with Up and Down, names the chosen one, and Enter opens it", async () => {
    const root = mount();
    await open(root);
    await type(root, "mode");
    const options = () => [...root.querySelectorAll<HTMLElement>('[role="listbox"] [role="option"]')];
    const chosen = () => root.ownerDocument.getElementById(box(root).getAttribute("aria-activedescendant")!);
    expect(options().length).toBeGreaterThan(2);
    expect(box(root).getAttribute("role")).toBe("combobox");
    expect(box(root).getAttribute("aria-controls")).toBe(root.querySelector('[role="listbox"]')!.id);
    expect(chosen()).toBe(options()[0]);
    expect(press(root, "ArrowDown").defaultPrevented).toBe(true);
    press(root, "ArrowDown");
    expect(chosen()).toBe(options()[2]);
    press(root, "ArrowUp");
    expect(chosen()).toBe(options()[1]);
    expect(options().map(option => option.getAttribute("aria-selected"))).toEqual(options().map((_, i) => String(i === 1)));
    press(root, "ArrowUp");
    press(root, "ArrowUp");
    expect(chosen()).toBe(options().at(-1));
    press(root, "ArrowDown");
    const target = options()[0].dataset.settingTarget;
    press(root, "Enter");
    await tick();
    expect(box(root).value).toBe("");
    expect(root.querySelector(`[data-setting-id="${target}"]`)).not.toBeNull();
  });

  it("starts again at the first result when the query changes", async () => {
    const root = mount();
    await open(root);
    await type(root, "mode");
    press(root, "ArrowDown");
    await type(root, "wide");
    const first = root.querySelector('[role="option"]')!;
    expect(box(root).getAttribute("aria-activedescendant")).toBe(first.id);
  });

  it("has no chosen result when nothing matches", async () => {
    const root = mount();
    await open(root);
    await type(root, "zzzzqqq");
    expect(box(root).hasAttribute("aria-activedescendant")).toBe(false);
    expect(press(root, "Enter").defaultPrevented).toBe(false);
  });
});

const AGENTS = {
  linux: "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15",
  windows: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Edg/130",
};

describe("spelling text per system", () => {
  async function editorTab(userAgent: string) {
    vi.stubGlobal("navigator", { userAgent, platform: "", language: "en-US", languages: ["en-US"] });
    setSpellcheckEnabled(true);
    const root = mount();
    await open(root, () => openSettings("editor"));
    return root;
  }
  const field = (root: HTMLElement) => root.querySelector('[data-setting-id="settings-ui-spellcheck-languages"]')!.textContent!;

  it("lists the hunspell dictionaries on Linux", async () => {
    const root = await editorTab(AGENTS.linux);
    expect(field(root)).toContain("hunspell");
    expect(root.querySelector(".spellcheck-rescan")).not.toBeNull();
  });

  it("says Windows does the checking, with no dictionary advice", async () => {
    const root = await editorTab(AGENTS.windows);
    expect(field(root)).toContain("Windows does the spell checking");
    expect(field(root)).not.toMatch(/hunspell|dictionar/i);
    expect(root.querySelector(".spellcheck-rescan")).toBeNull();
  });

  it("searching finds the Windows text, not the Linux one", async () => {
    const root = await editorTab(AGENTS.windows);
    await type(root, "spellcheck languages");
    expect(root.querySelector('[data-setting-target="settings-ui-spellcheck-languages"]')).not.toBeNull();
    expect(root.querySelector(".settings-search-results")!.textContent).not.toContain("hunspell");
    await type(root, "hunspell");
    expect(root.querySelector('[data-setting-target="settings-ui-spellcheck-languages"]')).toBeNull();
  });
});
