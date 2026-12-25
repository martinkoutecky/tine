import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";

vi.mock("../platform", () => ({
  platformKind: async () => "ios" as const,
}));

const { Settings } = await import("../settings/Settings");
const { closeSettings, openSettings } = await import("../ui");

const tick = () => new Promise((resolve) => setTimeout(resolve, 0));

afterEach(() => {
  closeSettings();
  document.body.innerHTML = "";
  localStorage.clear();
});

describe("Settings iOS plugin boundary (ADR 0052)", () => {
  it("does not expose or initialize the plugin package surface", async () => {
    const root = document.createElement("div");
    document.body.append(root);
    const dispose = render(() => <Settings />, root);

    openSettings("plugins");
    await tick();
    await tick();

    const tabs = [...document.querySelectorAll(".settings-nav-item")].map((item) => item.textContent);
    expect(tabs).not.toContain("Plugins");
    expect(document.body.textContent).not.toContain("Install a local package");
    expect(document.body.textContent).toContain("Theme");
    dispose();
  });

  it("neither shows nor finds the settings of the desktop-only Quick Capture window", async () => {
    const root = document.createElement("div");
    document.body.append(root);
    const dispose = render(() => <Settings />, root);
    openSettings("journals");
    await tick();
    await tick();
    document.querySelector<HTMLElement>(".settings-advanced-toggle")?.click();
    await tick();
    expect(root.querySelector('[data-setting-id="settings-ui-quick-capture-enter-key"]')).toBeNull();
    expect(root.querySelector('[data-setting-id="settings-capture-ready"]')).toBeNull();
    const search = document.querySelector<HTMLInputElement>(".settings-search-input")!;
    for (const title of ["Keep Quick Capture ready", "Quick-capture: Enter key"]) {
      search.value = title;
      search.dispatchEvent(new InputEvent("input", { bubbles: true }));
      await tick();
      expect([...document.querySelectorAll(".settings-search-result")].map((row) => row.textContent)
        .filter((text) => text?.includes(title))).toEqual([]);
    }
    dispose();
  });
});
