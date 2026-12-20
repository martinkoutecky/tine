import { beforeEach, describe, expect, it, vi } from "vitest";
import { backend } from "./interface/backend";
import { CUSTOM_CSS_STYLE_ID, LS_SHIM_STYLE_ID } from "./prefs/lsShim";
import {
  THEME_GALLERY_STYLE_ID,
  applyTheme,
  applyThemeColors,
  applyThemeStyle,
  ensureThemeStyle,
  selectedThemeColors,
  selectedThemePresentation,
  selectedThemeStyle,
  initThemeGallery,
} from "./prefs/themeGallery";
import {
  applyThemeRevocations,
  initThemePackages,
  installThemePackage,
  uninstallThemePackage,
} from "./prefs/themes/manager";

function managedStyleIds(): string[] {
  return Array.from(document.head.children)
    .map((el) => el.id)
    .filter((id) => id === LS_SHIM_STYLE_ID || id === THEME_GALLERY_STYLE_ID || id === CUSTOM_CSS_STYLE_ID);
}

describe("theme gallery style layer", () => {
  beforeEach(() => {
    document.head.innerHTML = "";
    document.body.innerHTML = "";
    applyTheme("");
    applyThemeRevocations(new Set());
  });

  it("inserts #tine-theme between the shim and custom.css", () => {
    const custom = document.createElement("style");
    custom.id = CUSTOM_CSS_STYLE_ID;
    custom.textContent = "html { --ls-primary-background-color: hotpink; }";
    document.head.appendChild(custom);

    const theme = ensureThemeStyle();

    expect(theme?.id).toBe(THEME_GALLERY_STYLE_ID);
    expect(managedStyleIds()).toEqual([
      LS_SHIM_STYLE_ID,
      THEME_GALLERY_STYLE_ID,
      CUSTOM_CSS_STYLE_ID,
    ]);
  });

  it("applies a bundled theme and Default clears the managed node", () => {
    applyTheme("nord");

    expect(selectedThemeColors()).toBe("nord");

    const theme = document.getElementById(THEME_GALLERY_STYLE_ID);
    if (theme) theme.textContent = "html { --scratch-theme: 1; }";

    applyTheme("");

    expect(selectedThemeColors()).toBe("");
    expect(theme?.textContent).toBe("");
  });

  it("applies an installed token theme without moving it after custom.css", async () => {
    const installed = await installThemePackage({
      schemaVersion: 1,
      id: "page.tine.theme.test",
      name: "Test tokens",
      version: "1.0.0",
      apiVersion: "0.1",
      description: "A test theme.",
      author: "Tine",
      license: "MIT",
      source: "https://example.invalid/theme",
      modes: { dark: { "--ls-primary-background-color": "#010203" } },
      screenshots: [],
    });
    const custom = document.createElement("style");
    custom.id = CUSTOM_CSS_STYLE_ID;
    document.head.appendChild(custom);

    applyTheme(installed.key);

    expect(selectedThemeColors()).toBe(installed.key);
    expect(document.getElementById(THEME_GALLERY_STYLE_ID)?.textContent).toContain("#010203");
    expect(managedStyleIds()).toEqual([LS_SHIM_STYLE_ID, THEME_GALLERY_STYLE_ID, CUSTOM_CSS_STYLE_ID]);
    await uninstallThemePackage(installed.key);
    applyTheme("");
  });

  it("applies and clears API 0.2 host-owned presentation attributes", async () => {
    const installed = await installThemePackage({
      schemaVersion: 1,
      id: "page.tine.theme.editorial",
      name: "Editorial",
      version: "1.0.0",
      apiVersion: "0.2",
      description: "A bounded presentation test.",
      author: "Tine",
      license: "MIT",
      source: "https://example.invalid/theme",
      modes: { light: { "--ls-primary-background-color": "#fefefe" } },
      presentation: {
        contentTypography: "editorial-serif",
        journalHeader: "editorial",
        todayTaskSummary: "compact",
      },
      screenshots: [],
    });

    applyTheme(installed.key);

    expect(selectedThemeStyle()).toBe(installed.key);
    expect(selectedThemeColors()).toBe(installed.key);
    expect(selectedThemePresentation()).toEqual(installed.manifest.presentation);
    expect(document.documentElement.getAttribute("data-theme-content-typography")).toBe("editorial-serif");
    expect(document.documentElement.getAttribute("data-theme-journal-header")).toBe("editorial");
    expect(document.documentElement.getAttribute("data-theme-today-task-summary")).toBe("compact");

    applyTheme("");
    expect(selectedThemePresentation()).toEqual({});
    expect(document.documentElement.hasAttribute("data-theme-content-typography")).toBe(false);
    expect(document.documentElement.hasAttribute("data-theme-journal-header")).toBe(false);
    expect(document.documentElement.hasAttribute("data-theme-today-task-summary")).toBe(false);
    await uninstallThemePackage(installed.key);
  });

  it("composes an installed presentation with an independent bundled palette", async () => {
    const installed = await installThemePackage({
      schemaVersion: 1,
      id: "page.tine.theme.composed",
      name: "Composed editorial",
      version: "1.0.0",
      apiVersion: "0.2",
      description: "A bounded composition test.",
      author: "Tine",
      license: "MIT",
      source: "https://example.invalid/theme",
      modes: { light: { "--ls-primary-background-color": "#fefefe" } },
      presentation: {
        contentTypography: "editorial-serif",
        journalHeader: "editorial",
      },
      screenshots: [],
    });

    applyTheme(installed.key);
    expect(document.getElementById(THEME_GALLERY_STYLE_ID)?.textContent).toContain("#fefefe");
    applyThemeColors("gruvbox");

    expect(selectedThemeStyle()).toBe(installed.key);
    expect(selectedThemeColors()).toBe("gruvbox");
    expect(document.documentElement.getAttribute("data-theme-content-typography")).toBe("editorial-serif");
    expect(document.getElementById(THEME_GALLERY_STYLE_ID)?.textContent).not.toContain("#fefefe");

    applyThemeStyle("");
    expect(selectedThemeColors()).toBe("gruvbox");
    expect(document.documentElement.hasAttribute("data-theme-content-typography")).toBe(false);
    await uninstallThemePackage(installed.key);
    applyTheme("");
  });


  it("refuses to apply or reinstall a theme version revoked by the signed registry", async () => {
    const manifest = {
      schemaVersion: 1 as const,
      id: "page.tine.theme.revoked",
      name: "Revoked tokens",
      version: "1.0.0",
      apiVersion: "0.1" as const,
      description: "A revoked test theme.",
      author: "Tine",
      license: "MIT",
      source: "https://example.invalid/theme",
      modes: { dark: { "--ls-primary-background-color": "#010203" } },
      screenshots: [],
    };
    const installed = await installThemePackage(manifest);
    applyTheme(installed.key);
    applyThemeRevocations(new Set([installed.key]));
    applyTheme(installed.key);

    expect(selectedThemeColors()).toBe("");
    expect(document.getElementById(THEME_GALLERY_STYLE_ID)?.textContent).toBe("");
    await expect(installThemePackage(manifest)).rejects.toThrow(/revoked/);
    await uninstallThemePackage(installed.key);
  });

  it("seeds cached revocations before restoring a selected installed theme", async () => {
    const installed = await installThemePackage({
      schemaVersion: 1,
      id: "page.tine.theme.startup-revoked",
      name: "Startup revoked tokens",
      version: "1.0.0",
      apiVersion: "0.1",
      description: "A startup ordering fixture.",
      author: "Tine",
      license: "MIT",
      source: "https://example.invalid/theme",
      modes: { dark: { "--ls-primary-background-color": "#010203" } },
      screenshots: [],
    });
    applyTheme(installed.key);
    applyThemeRevocations(new Set());

    await initThemePackages(new Set([installed.key]));
    await initThemeGallery();

    expect(selectedThemeColors()).toBe("");
    expect(document.getElementById(THEME_GALLERY_STYLE_ID)?.textContent).toBe("");
    await uninstallThemePackage(installed.key);
  });

  it("migrates the previous single theme setting into style and colors", async () => {
    const get = vi.spyOn(backend(), "getAppString").mockImplementation(async (key, fallback) => {
      if (key === "theme.composition.v1") return "";
      if (key === "theme.gallery") return "nord";
      return fallback;
    });

    await initThemeGallery();

    expect(selectedThemeStyle()).toBe("");
    expect(selectedThemeColors()).toBe("nord");
    get.mockRestore();
  });

  it("persists the selection as one theme.composition.v1 record", async () => {
    const set = vi.spyOn(backend(), "setAppString");
    applyThemeColors("nord");
    await vi.waitFor(() => expect(set).toHaveBeenCalledWith(
      "theme.composition.v1", JSON.stringify({ style: "", colors: "nord" })));
    expect(set.mock.calls.some(([key]) => key === "theme.gallery")).toBe(false);
    set.mockRestore();
  });
});

// L7s8-03: the registry's startup refresh can beat the local read of the saved theme.
describe("a registry refresh before the saved theme is read", () => {
  it("does not overwrite the saved theme", async () => {
    vi.resetModules();
    const { backend: fresh } = await import("./interface/backend");
    const gallery = await import("./prefs/themeGallery");
    const saved = JSON.stringify({ style: "", colors: "", typography: "" });
    const get = vi.spyOn(fresh(), "getAppString").mockResolvedValue(saved);
    const write = vi.spyOn(fresh(), "setAppString").mockResolvedValue();
    gallery.reapplyThemeSelection();
    await gallery.initThemeGallery();
    expect(get).toHaveBeenCalled();
    expect(write).not.toHaveBeenCalled();
    gallery.reapplyThemeSelection(); // once read, a re-resolve works as before
    await vi.waitFor(() => expect(write).toHaveBeenCalledTimes(1));
  });
});
