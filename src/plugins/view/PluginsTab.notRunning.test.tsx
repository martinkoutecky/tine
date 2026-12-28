import { afterEach, describe, expect, it, vi } from "vitest";

// An enabled plugin that is not running (still starting, or held by the registry).
const tick = () => new Promise((resolve) => setTimeout(resolve, 0));


const plugin = {
  manifest: {
    id: "test.plugin", name: "Test Plugin", version: "1.0.0", description: "d", author: "a", license: "MIT",
    platforms: ["desktop"], capabilities: [], source: "https://example.test", settings: [],
  },
  storageId: "s", storageVersion: "1", sha256: "x", selected: true, enabled: true, running: false, settings: {},
};

async function mount(opts: { confirm: () => Promise<boolean>; enable: () => Promise<void>; disable: () => Promise<void>; uninstall: () => Promise<void> }) {
  vi.resetModules();
  vi.doMock("../manager", () => ({
    installedPlugins: () => [plugin],
    pluginManager: { enable: opts.enable, disable: opts.disable, uninstall: opts.uninstall },
  }));
  vi.doMock("../registry", () => ({
    COMMUNITY_REGISTRY_ENABLED: false,
    communityPlugins: () => [],
    installCommunityPlugin: vi.fn(),
    loadSafetyReport: vi.fn(),
    refreshCommunityRegistry: vi.fn(),
    registryPersistenceError: () => null,
    registryState: () => "ready",
  }));
  vi.doMock("../../interface/backend", () => ({ backend: () => ({ confirm: opts.confirm, openExternal: vi.fn() }), isTauri: () => false }));
  vi.doMock("../../platform", () => ({ platformKind: async () => "desktop" }));
  const { render } = await import("solid-js/web");
  const { PluginsTab } = await import("./PluginsTab");
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <PluginsTab />, root);
  await tick();
  [...root.querySelectorAll<HTMLButtonElement>('[role="tab"]')].find((b) => b.textContent?.startsWith("Installed"))!.click();
  await tick();
  const uninstall = () => [...root.querySelectorAll<HTMLButtonElement>("button")].find((b) => /Uninstall/.test(b.textContent ?? ""))!;
  const toggle = () => root.querySelector<HTMLButtonElement>("button.settings-toggle")!;
  return { root, dispose, uninstall, toggle };
}

afterEach(() => {
  document.body.innerHTML = "";
  vi.resetModules();
});

describe("Plugins tab switch of an enabled plugin that is not running", () => {
  it("shows On, and one press turns it off", async () => {
    const disable = vi.fn(async () => {});
    const enable = vi.fn(async () => {});
    const ui = await mount({ confirm: async () => true, enable, disable, uninstall: async () => {} });
    expect(ui.toggle().getAttribute("aria-checked")).toBe("true"); // the plugin IS switched on
    expect(ui.root.textContent).toContain("Starting…");
    ui.toggle().click();
    await tick();
    expect(disable).toHaveBeenCalledTimes(1);
    expect(enable).not.toHaveBeenCalled();
    ui.dispose();
  });
});
