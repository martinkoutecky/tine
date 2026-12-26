import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";

// PROBE A14o (P10): Settings search finds a setting exactly where its field is shown.
// A Linux desktop build: the platform probe says desktop, the shell is Tauri, the system is not a Mac.
vi.mock("../platform", () => ({ platformKind: async () => "desktop" as const }));
vi.mock("../interface", async (importOriginal) => ({ ...(await importOriginal<typeof import("../interface")>()), isTauri: () => true }));
vi.mock("../nativeChrome", async (importOriginal) => ({ ...(await importOriginal<typeof import("../nativeChrome")>()), isMac: false }));

const { Settings } = await import("../settings/Settings");
const { closeSettings, openSettings } = await import("../ui");

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
afterEach(() => { closeSettings(); document.body.innerHTML = ""; localStorage.clear(); });

describe("Settings search on Linux", () => {
  it("finds the title-bar setting (control) and not the macOS-only one", async () => {
    const root = document.createElement("div");
    document.body.append(root);
    const dispose = render(() => <Settings />, root);
    openSettings("appearance");
    await wait(50);
    // The field of each setting, as shown on this system.
    const shown = (id: string) => document.querySelector(`[data-setting-id="${id}"]`) !== null;
    expect(shown("settings-ui-system-title-bar-window-controls")).toBe(true); // control: Linux shows it
    expect(shown("settings-ui-window-controls")).toBe(false); // macOS only
    const search = document.querySelector<HTMLInputElement>(".settings-search-input")!;
    search.value = "window controls";
    search.dispatchEvent(new InputEvent("input", { bubbles: true }));
    await wait(50);
    const found = [...document.querySelectorAll<HTMLElement>(".settings-search-result")].map((button) => button.textContent ?? "");
    expect(found.some((text) => text.startsWith("System title bar")), "control: the setting Linux shows is found").toBe(true);
    expect(found.some((text) => text.startsWith("Window controls"))).toBe(false);
    dispose();
  });
});
