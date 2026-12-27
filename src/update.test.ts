import { IDENTITY } from "../scripts/lib/app-identity.mjs";
import { readFileSync } from "node:fs";
import { afterEach, describe, expect, it, vi } from "vitest";
import { renderEnglish, type UiText } from "./i18n";

type Platform = "desktop" | "android" | "ios";
type ToastCall = [string, string, { sticky?: boolean; action?: { label: string; run: () => void } }?];

function toastCalls(mock: { mock: { calls: unknown[][] } }): ToastCall[] {
  return mock.mock.calls.map(([text, kind, options]) => [
    typeof text === "string" ? text : renderEnglish(text as UiText), kind, options,
  ]) as ToastCall[];
}

async function loadUpdate(opts: {
  autoUpdates?: boolean;
  settingsRead?: () => Promise<boolean>;
  settingsWriteFails?: boolean;
  tauri?: boolean;
  platform?: Platform;
  platformReject?: boolean;
  version?: string;
  architecture?: string;
  packaging?: string;
  /** The compile-time TINE_PACKAGED_BY name gpu_env() reports (tine#187). */
  packagedBy?: string;
  packagingReject?: boolean;
  /** Successive gpu_env() answers (an Error rejects); the last one repeats. */
  packagingProbes?: Array<object | Error>;
  updaterReject?: Error;
  updaterUpdate?: object;
  channel?: "stable" | "beta";
}) {
  vi.resetModules();
  const isTauriMock = vi.fn(() => opts.tauri ?? true);
  const platformKindMock = vi.fn(async (): Promise<Platform> => {
    if (opts.platformReject) throw new Error("platform unavailable");
    return opts.platform ?? "desktop";
  });
  const openExternalMock = vi.fn(async () => {});
  let nextToastId = 40;
  const pushToastMock = vi.fn<(...args: unknown[]) => number>(() => ++nextToastId);
  const dismissToastMock = vi.fn();
  const openSettingsMock = vi.fn();
  const diagnosticFrontendEventMock = vi.fn(async () => {});
  const appArchitectureMock = vi.fn(async () => opts.architecture ?? "x86_64");
  let probe = 0;
  const gpuEnvMock = vi.fn(async () => {
    if (opts.packagingReject) throw new Error("package probe unavailable");
    if (opts.packagingProbes) {
      const answer = opts.packagingProbes[Math.min(probe++, opts.packagingProbes.length - 1)];
      if (answer instanceof Error) throw answer;
      return answer;
    }
    return {
      software_forced: false, appimage: false, flatpak: opts.packaging === "flatpak", packaged: opts.packaging === "msix",
      portable: opts.packaging === "portable",
      packaged_by: opts.packagedBy ?? null,
    };
  });
  const getVersionMock = vi.fn(async () => opts.version ?? "0.5.3");
  const updaterCheckMock = opts.updaterReject
    ? vi.fn<() => Promise<unknown>>(async () => { throw opts.updaterReject; })
    : vi.fn<() => Promise<unknown>>(async () => opts.updaterUpdate ?? offerFromChannel(opts.version ?? "0.5.3"));
  const relaunchMock = vi.fn(async () => {});

  const getAppBoolMock = vi.fn(opts.settingsRead ?? (async () => opts.autoUpdates ?? true));
  const setAppBoolMock = vi.fn(async () => { if (opts.settingsWriteFails) throw new Error("settings write failed"); });
  vi.doMock("./interface/backend", () => ({
    isTauri: isTauriMock,
    backend: () => ({
      getAppBool: getAppBoolMock,
      setAppBool: setAppBoolMock,
      openExternal: openExternalMock,
      appArchitecture: appArchitectureMock,
      gpuEnv: gpuEnvMock,
      diagnosticFrontendEvent: diagnosticFrontendEventMock,
    }),
  }));
  vi.doMock("./platform", () => ({ platformKind: platformKindMock }));
  vi.doMock("./toasts", () => ({
    pushToast: (...args: [string | UiText, ...unknown[]]) => pushToastMock(typeof args[0] === "string" ? args[0] : renderEnglish(args[0]), ...args.slice(1).map((value) => {
      if (!value || typeof value !== "object" || !("action" in value)) return value;
      const options = value as { action?: { label: string | UiText; run: () => void } };
      return options.action ? { ...options, action: { ...options.action, label: typeof options.action.label === "string" ? options.action.label : renderEnglish(options.action.label) } } : options;
    })),
    pushToastUnique: (...args: [string | UiText, ...unknown[]]) => pushToastMock(typeof args[0] === "string" ? args[0] : renderEnglish(args[0]), ...args.slice(1)),
    dismissToast: dismissToastMock,
  }));
  vi.doMock("./ui", () => ({ openSettings: openSettingsMock }));
  vi.doMock("@tauri-apps/api/app", () => ({ getVersion: getVersionMock }));
  vi.doMock("@tauri-apps/plugin-updater", () => ({ check: updaterCheckMock }));
  vi.doMock("@tauri-apps/plugin-process", () => ({ relaunch: relaunchMock }));
  // The channel is the identity switch's; these cases pin each channel explicitly.
  vi.doMock("./appIdentity", () => ({ APP_PRODUCT_NAME: IDENTITY.productName, APP_UPDATE_CHANNEL: opts.channel ?? "beta" }));

  const update = await import("./update");
  return {
    update,
    getAppBoolMock,
    setAppBoolMock,
    platformKindMock,
    getVersionMock,
    updaterCheckMock,
    relaunchMock,
    openExternalMock,
    pushToastMock,
    dismissToastMock,
    openSettingsMock,
    diagnosticFrontendEventMock,
  };
}

// The updater plugin's `check()` is the ONE answerer of what beta offers: it
// returns an Update only when the channel's version is newer than the running app,
// else null. `mockLatest` sets what the channel's manifest says; the mocked plugin
// applies the same newer-than rule.
let channelVersion: string | null = null;

describe("MSIX update policy", () => {
  it("resolves packaged, unpackaged, and failed detection independently for installation", async () => {
    const { update } = await loadUpdate({});
    expect(update.resolvePackagedUpdateMode(true, false)).toBe("unavailable");
    expect(update.resolvePackagedUpdateMode(true, true)).toBe("unavailable");
    expect(update.resolvePackagedUpdateMode(false, false)).toBe("self");
    expect(update.resolvePackagedUpdateMode(false, true)).toBe("self");
    expect(update.resolvePackagedUpdateMode("unknown", false)).toBe("self");
    expect(update.resolvePackagedUpdateMode("unknown", true)).toBe("unavailable");
  });
  it("never checks or offers an update from an MSIX", async () => {
    const { update, updaterCheckMock, pushToastMock } = await loadUpdate({ packaging: "msix" });
    await update.checkForUpdate();
    await update.installUpdateForTest();
    expect(await update.checkForUpdateNow()).toEqual({ kind: "unavailable" });
    expect(updaterCheckMock).not.toHaveBeenCalled();
    expect(pushToastMock).not.toHaveBeenCalled();
  });
  it("a failed package probe retains notification but blocks the install action", async () => {
    const download = vi.fn();
    const { update, updaterCheckMock, pushToastMock, openExternalMock } = await loadUpdate({
      packagingReject: true, version: "0.5.3", updaterUpdate: { version: "0.6.0-beta.1", close: vi.fn(), download },
    });
    expect((await update.checkForUpdateNow()).kind).toBe("available");
    const checks = updaterCheckMock.mock.calls.length;
    toastCalls(pushToastMock)[0][2]!.action!.run();
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(updaterCheckMock).toHaveBeenCalledTimes(checks);
    expect(download).not.toHaveBeenCalled();
    expect(openExternalMock).not.toHaveBeenCalled();
  });
  it("installs only on an affirmative in-place answer from one packaging probe (GH #719 r1)", async () => {
    const env = (fields: object) => ({ software_forced: false, appimage: false, ...fields });
    const portable = env({ packaged: false, flatpak: false, portable: true });
    const installed = env({ packaged: false, flatpak: false, portable: false });
    const cases: Array<[string, Array<object | Error>, boolean]> = [
      // The reviewer's case: the first read says portable, a second read rejects.
      ["portable, then the second probe rejects", [portable, new Error("probe unavailable")], false],
      ["the probe rejects", [new Error("probe unavailable")], false],
      ["portable is not answered", [env({ packaged: false, flatpak: false })], false],
      ["package identity is not answered", [env({ packaged: null, flatpak: false, portable: false })], false],
      ["affirmatively installed in place", [installed], true],
    ];
    for (const [name, probes, installs] of cases) {
      const download = vi.fn(async () => {});
      const install = vi.fn(async () => {});
      const { update, relaunchMock } = await loadUpdate({
        packagingProbes: probes, version: "0.5.3",
        updaterUpdate: { version: "0.6.0-beta.1", close: vi.fn(async () => {}), download, install },
      });
      update.setUpdateExitGuard({ prepare: async () => "accepted", reset: () => {} });
      await update.installUpdateForTest("0.6.0-beta.1");
      expect(install, name).toHaveBeenCalledTimes(installs ? 1 : 0);
      expect(download, name).toHaveBeenCalledTimes(installs ? 1 : 0);
      if (!installs) expect(relaunchMock, name).not.toHaveBeenCalled();
      update.setUpdateExitGuard(null);
    }
  });
  it("resolves packaging from one answer, in-place only when every probe says false", async () => {
    const { update } = await loadUpdate({});
    expect(update.resolveUpdatePackaging({ packaged: false, flatpak: false, portable: false })).toBe("in-place");
    expect(update.resolveUpdatePackaging({ packaged: true, flatpak: false, portable: false })).toBe("msix");
    expect(update.resolveUpdatePackaging({ packaged: false, flatpak: true, portable: false })).toBe("flatpak");
    expect(update.resolveUpdatePackaging({ packaged: false, flatpak: false, portable: true })).toBe("portable");
    expect(update.resolveUpdatePackaging({ packaged: null, flatpak: false, portable: false })).toBe("unknown");
    expect(update.resolveUpdatePackaging({ packaged: false, flatpak: false })).toBe("unknown");
  });
});
const triple = (v: string) => (/(\d+)\.(\d+)\.(\d+)/.exec(v) ?? []).slice(1).map(Number);
function offerFromChannel(running: string) {
  if (!channelVersion) return null;
  const a = triple(channelVersion), b = triple(running);
  const newer = a[0] !== b[0] ? a[0] > b[0] : a[1] !== b[1] ? a[1] > b[1] : a[2] > b[2];
  return newer ? { version: channelVersion, close: vi.fn(async () => {}) } : null;
}
function mockLatest(version: string): void {
  channelVersion = version.replace(/^v/, "");
}

describe("package-manager builds (TINE_PACKAGED_BY, tine#187)", () => {
  it("resolves a packager name above every other packaging answer", async () => {
    const { update } = await loadUpdate({});
    const none = { packaged: false, flatpak: false, portable: false };
    expect(update.resolveUpdatePackaging({ ...none, packaged_by: "Nixpkgs" })).toBe("package-manager");
    expect(update.resolveUpdatePackaging({ packaged: true, flatpak: true, portable: true, packaged_by: "Nixpkgs" })).toBe("package-manager");
    expect(update.resolveUpdatePackaging({ packaged: null, packaged_by: "Nixpkgs" })).toBe("package-manager");
    // Unset, null, empty and non-string leave today's answer.
    for (const packaged_by of [undefined, null, "", "  ", 7]) {
      expect(update.resolveUpdatePackaging({ ...none, packaged_by })).toBe("in-place");
    }
  });

  it("never reads the release feed, toasts or installs, and the manual check says unavailable", async () => {
    mockLatest("v0.6.0-beta.1");
    const download = vi.fn(async () => {});
    const { update, updaterCheckMock, pushToastMock, openExternalMock, getVersionMock, relaunchMock } = await loadUpdate({
      packagedBy: "Nixpkgs", version: "0.5.3",
      updaterUpdate: { version: "0.6.0-beta.1", close: vi.fn(async () => {}), download },
    });
    await update.checkForUpdate();
    expect(await update.checkForUpdateNow()).toEqual({ kind: "unavailable" });
    await update.installUpdateForTest("0.6.0-beta.1");
    expect(await update.offerUpdate("0.6.0-beta.1", "0.5.3")).toEqual({ manual: false });
    expect(updaterCheckMock).not.toHaveBeenCalled();
    expect(getVersionMock).not.toHaveBeenCalled();
    expect(download).not.toHaveBeenCalled();
    expect(relaunchMock).not.toHaveBeenCalled();
    expect(openExternalMock).not.toHaveBeenCalled();
    expect(pushToastMock).not.toHaveBeenCalled();
  });

  it("schedules no automatic check and does not even load the update preference", async () => {
    const { update, getAppBoolMock } = await loadUpdate({ packagedBy: "Nixpkgs", autoUpdates: true });
    const timer = vi.spyOn(globalThis, "setTimeout");
    const cancel = update.scheduleAutomaticUpdateCheck();
    try {
      for (let i = 0; i < 12; i++) await Promise.resolve();
      expect(getAppBoolMock).not.toHaveBeenCalled();
      expect(timer.mock.calls.filter(([, delay]) => delay === 3000)).toHaveLength(0);
    } finally { cancel(); }
  });

  it("outranks Flatpak, portable and MSIX, and the About probe reports the name", async () => {
    mockLatest("v0.6.0-beta.1");
    for (const packaging of ["flatpak", "portable", "msix"]) {
      const { update, updaterCheckMock, pushToastMock } = await loadUpdate({ packagedBy: "Nixpkgs", packaging });
      await update.checkForUpdate();
      expect(await update.checkForUpdateNow()).toEqual({ kind: "unavailable" });
      expect(updaterCheckMock, packaging).not.toHaveBeenCalled();
      expect(pushToastMock, packaging).not.toHaveBeenCalled();
    }
    expect(await (await loadUpdate({ packagedBy: "Nixpkgs" })).update.updatesComeFrom()).toEqual({ name: "Nixpkgs" });
    expect(await (await loadUpdate({ packagedBy: "Nixpkgs", packaging: "msix" })).update.updatesComeFrom()).toEqual({ name: "Nixpkgs" });
    expect(await (await loadUpdate({ packaging: "msix" })).update.updatesComeFrom()).toBe("store");
    expect(await (await loadUpdate({})).update.updatesComeFrom()).toBe("none");
    // An unanswerable probe names nobody: the controls stay as they were.
    expect(await (await loadUpdate({ packagingReject: true })).update.updatesComeFrom()).toBe("unknown");
  });

  it("an unset packager changes nothing: the normal offer is still made", async () => {
    mockLatest("v0.6.0-beta.1");
    const { update, pushToastMock } = await loadUpdate({ version: "0.5.3" });
    await update.checkForUpdate();
    expect(toastCalls(pushToastMock).some(([, , options]) => options?.action?.label === "Install update")).toBe(true);
  });
});

describe("update checks", () => {
  it("GH #618: OFF prevents automatic network checks but permits manual checks", async () => {
    mockLatest("v0.6.0-beta.1");
    const { update, updaterCheckMock, pushToastMock } = await loadUpdate({ autoUpdates: false });
    await update.checkForUpdate();
    expect(updaterCheckMock).not.toHaveBeenCalled();
    expect(pushToastMock).not.toHaveBeenCalled();
    await expect(update.checkForUpdateNow()).resolves.toMatchObject({ kind: "available" });
    expect(updaterCheckMock).toHaveBeenCalledOnce();
  });

  it.each([false, true])("GH #618: automatic scheduling respects saved %s", async (on) => {
    const { update, getAppBoolMock } = await loadUpdate({ autoUpdates: on });
    const timer = vi.spyOn(globalThis, "setTimeout");
    const cancel = update.scheduleAutomaticUpdateCheck();
    try {
      // Flush native mode detection and the cached preference read.
      for (let i = 0; i < 12; i++) await Promise.resolve();
      expect(getAppBoolMock).toHaveBeenCalledWith("check_for_updates_automatically", true);
      expect(timer.mock.calls.filter(([, delay]) => delay === 3000)).toHaveLength(on ? 1 : 0);
    } finally { cancel(); }
  });

  it("a WebDriver-driven window schedules no automatic check", async () => {
    const { update, getAppBoolMock } = await loadUpdate({ autoUpdates: true });
    const timer = vi.spyOn(globalThis, "setTimeout");
    vi.stubGlobal("navigator", { webdriver: true });
    try {
      const cancel = update.scheduleAutomaticUpdateCheck();
      for (let i = 0; i < 12; i++) await Promise.resolve();
      expect(getAppBoolMock).not.toHaveBeenCalled();
      expect(timer.mock.calls.filter(([, delay]) => delay === 3000)).toHaveLength(0);
      cancel();
    } finally { vi.unstubAllGlobals(); }
  });

  it("GH #618: cleanup while settings load prevents scheduling", async () => {
    let resolve!: (on: boolean) => void;
    const { update } = await loadUpdate({ settingsRead: () => new Promise((r) => { resolve = r; }) });
    const timer = vi.spyOn(globalThis, "setTimeout");
    const cancel = update.scheduleAutomaticUpdateCheck();
    for (let i = 0; i < 12; i++) await Promise.resolve();
    cancel();
    resolve(true);
    for (let i = 0; i < 12; i++) await Promise.resolve();
    expect(timer.mock.calls.filter(([, delay]) => delay === 3000)).toHaveLength(0);
  });

  it("GH #618: unreadable preferences report failure and skip automatic checks", async () => {
    const { update, updaterCheckMock, pushToastMock } = await loadUpdate({ settingsRead: async () => { throw new Error("read failed"); } });
    await update.checkForUpdate();
    expect(updaterCheckMock).not.toHaveBeenCalled();
    expect(pushToastMock).toHaveBeenCalledWith("Could not load automatic update preference.", "error");
    await expect(update.checkForUpdateNow()).resolves.toMatchObject({ kind: "current" });
    expect(updaterCheckMock).toHaveBeenCalledOnce();
  });

  it("GH #618: failed writes restore the committed setting and report failure", async () => {
    const { setAppBoolMock, pushToastMock } = await loadUpdate({ settingsWriteFails: true });
    const settings = await import("./prefs/updateSettings");
    await settings.initUpdateSettings();
    settings.setCheckForUpdatesAutomatically(false);
    expect(settings.checkForUpdatesAutomatically()).toBe(false);
    await vi.waitFor(() => expect(settings.checkForUpdatesAutomatically()).toBe(true));
    expect(setAppBoolMock).toHaveBeenCalledWith("check_for_updates_automatically", false);
    expect(toastCalls(pushToastMock)).toContainEqual(["Could not save automatic update preference.", "error", undefined]);
  });

  it("GH #618: a late startup read cannot overwrite a newer toggle", async () => {
    let resolve!: (on: boolean) => void;
    await loadUpdate({ settingsRead: () => new Promise((r) => { resolve = r; }) });
    const settings = await import("./prefs/updateSettings");
    const loading = settings.initUpdateSettings();
    settings.setCheckForUpdatesAutomatically(false);
    resolve(true);
    await loading;
    expect(settings.checkForUpdatesAutomatically()).toBe(false);
  });

  it.each(["network", "architecture"] as const)("GH #618: turning OFF during %s prevents a late automatic offer", async (stage) => {
    let resolve!: (value: unknown) => void;
    const { update, updaterCheckMock, pushToastMock } = await loadUpdate({
      updaterUpdate: { version: "0.6.0-beta.1", close: async () => {} },
    });
    const settings = await import("./prefs/updateSettings");
    if (stage === "network") updaterCheckMock.mockImplementationOnce(() => new Promise((r) => { resolve = r; }));
    else {
      const { backend } = await import("./interface/backend");
      vi.mocked(backend().appArchitecture).mockImplementationOnce(() => new Promise<string>((r) => { resolve = r as (value: unknown) => void; }));
    }
    const pending = update.checkForUpdate();
    await vi.waitFor(() => expect(resolve).toBeDefined());
    settings.setCheckForUpdatesAutomatically(false);
    resolve(stage === "network" ? { version: "0.6.0-beta.1", close: async () => {} } : "x86_64");
    await pending;
    expect(pushToastMock).not.toHaveBeenCalled();
  });

  it("refuses a stable payload on the install action's fresh check", async () => {
    const stable = { version: "0.8.0", close: vi.fn(async () => {}), download: vi.fn(async () => {}), install: vi.fn(async () => {}) };
    const loaded = await loadUpdate({ version: "0.7.0-beta.1" });
    loaded.updaterCheckMock.mockResolvedValueOnce({ version: "0.7.0-beta.2", close: async () => {} }).mockResolvedValueOnce(stable);
    const prepare = vi.fn(async () => "accepted" as const);
    loaded.update.setUpdateExitGuard({ prepare, reset: vi.fn() });
    await loaded.update.checkForUpdateNow();
    toastCalls(loaded.pushToastMock).find(([, , options]) => options?.action?.label === "Install update")?.[2]?.action?.run();
    await vi.waitFor(() => expect(stable.close).toHaveBeenCalledOnce());
    expect(stable.download).not.toHaveBeenCalled();
    expect(stable.install).not.toHaveBeenCalled();
    expect(prepare).not.toHaveBeenCalled();
    expect(loaded.relaunchMock).not.toHaveBeenCalled();
  });

  it("preserves the full Beta sequence in the update offer", async () => {
    const { update } = await loadUpdate({ version: "0.7.0-beta.1", updaterUpdate: { version: "0.7.0-beta.2", close: async () => {} } });
    await expect(update.checkForUpdateNow()).resolves.toEqual({ kind: "available", version: "0.7.0-beta.2", current: "0.7.0-beta.1" });
  });

  it("does not offer a stable payload even if the Beta endpoint returns one", async () => {
    const close = vi.fn(async () => {});
    const { update, pushToastMock } = await loadUpdate({ version: "0.7.0-beta.1", updaterUpdate: { version: "0.8.0", close } });
    await update.checkForUpdate();
    await expect(update.checkForUpdateNow()).resolves.toEqual({ kind: "current", version: "0.7.0-beta.1" });
    expect(pushToastMock).not.toHaveBeenCalled();
    expect(close).toHaveBeenCalledTimes(2);
  });

  it("stable offers only stable versions and opens the latest release page", async () => {
    const beta = vi.fn(async () => {});
    const offered = await loadUpdate({ channel: "stable", version: "0.7.0", updaterUpdate: { version: "0.7.1", close: async () => {} } });
    await expect(offered.update.checkForUpdateNow()).resolves.toEqual({ kind: "available", version: "0.7.1", current: "0.7.0" });
    const refused = await loadUpdate({ channel: "stable", version: "0.7.0", updaterUpdate: { version: "0.8.0-beta.1", close: beta } });
    await expect(refused.update.checkForUpdateNow()).resolves.toEqual({ kind: "current", version: "0.7.0" });
    expect(beta).toHaveBeenCalledOnce();
    refused.update.openReleasesPage();
    expect(refused.openExternalMock).toHaveBeenCalledWith("https://github.com/martinkoutecky/tine/releases/latest");
  });

  afterEach(() => {
    channelVersion = null;
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  it("asks only the updater plugin (never fetch) and reports its offer", async () => {
    mockLatest("v0.6.0-beta.1");
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);
    const { update, updaterCheckMock } = await loadUpdate({ platform: "desktop", version: "0.5.3" });

    await update.checkForUpdate();
    await expect(update.checkForUpdateNow()).resolves.toMatchObject({ kind: "available", version: "0.6.0-beta.1" });

    expect(updaterCheckMock).toHaveBeenCalledTimes(2);
    expect(fetchMock, "a webview fetch of a github.com release asset has no CORS: never fetch the channel").not.toHaveBeenCalled();
  });

  it("releases the plugin's handle after learning the version", async () => {
    const close = vi.fn(async () => {});
    const { update } = await loadUpdate({
      platform: "desktop", version: "0.5.3", updaterUpdate: { version: "0.6.0-beta.1", close },
    });
    await update.checkForUpdate();
    expect(close).toHaveBeenCalledOnce();
  });

  it("is silent when nothing newer is offered (check() returns null)", async () => {
    const { update, pushToastMock } = await loadUpdate({ platform: "desktop", version: "0.5.3" });

    await update.checkForUpdate();
    await expect(update.checkForUpdateNow()).resolves.toEqual({ kind: "current", version: "0.5.3" });

    expect(pushToastMock).not.toHaveBeenCalled();
  });

  it.each([
    ["a missing manifest (404)", new Error("Could not fetch a valid release JSON from the remote")],
    ["an unreachable channel", new Error("error sending request for url")],
    ["an invalid manifest", new Error("failed to deserialize update response")],
  ])("stays silent, and About says unavailable, on %s", async (_label, failure) => {
    const { update, pushToastMock } = await loadUpdate({ platform: "desktop", version: "0.5.3", updaterReject: failure });

    await update.checkForUpdate();
    await expect(update.checkForUpdateNow()).resolves.toEqual({ kind: "unavailable" });

    expect(pushToastMock).not.toHaveBeenCalled();
  });

  it("stays silent when the offered version is not parsable", async () => {
    const { update, pushToastMock } = await loadUpdate({
      platform: "desktop", version: "0.5.3", updaterUpdate: { version: "nightly", close: async () => {} },
    });
    await update.checkForUpdate();
    await expect(update.checkForUpdateNow()).resolves.toEqual({ kind: "current", version: "0.5.3" });
    expect(pushToastMock).not.toHaveBeenCalled();
  });

  it("GH #405: macOS downloads, saves and installs, then offers a guarded restart", async () => {
    vi.stubGlobal("navigator", { userAgent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0)" });
    mockLatest("v0.6.0-beta.1");
    const download = vi.fn(async () => {});
    const install = vi.fn(async () => {});
    const { update, pushToastMock, updaterCheckMock, openExternalMock, relaunchMock } = await loadUpdate({ platform: "desktop", version: "0.5.3", updaterUpdate: { version: "0.6.0-beta.1", download, install, close: vi.fn(async () => {}) } });
    update.setUpdateExitGuard({ prepare: async () => "accepted", reset: vi.fn() });

    await update.checkForUpdate();
    const offer = toastCalls(pushToastMock).find(([message]) => message.includes("0.6.0-beta.1 is available"));
    offer?.[2]?.action?.run();
    await vi.waitFor(() => expect(install).toHaveBeenCalledOnce());
    expect(download).toHaveBeenCalledOnce();
    expect(openExternalMock).not.toHaveBeenCalled();
    expect(relaunchMock).not.toHaveBeenCalled();
    expect(updaterCheckMock).toHaveBeenCalledTimes(2);
    const restart = toastCalls(pushToastMock).find(([message]) => message.includes("Restart to use"));
    expect(restart?.[2]?.action?.label).toBe("Restart");
    restart?.[2]?.action?.run();
    await vi.waitFor(() => expect(relaunchMock).toHaveBeenCalledOnce());
  });

  it.each([
    `failed to install the update and to restore the previous app, which was left at /Applications/${IDENTITY.productName} (previous version).app`,
    `failed to install the update and to restore the previous app, which was left at /Users/test/${IDENTITY.productName} (previous version).app`,
    "failed to install the update and to restore the previous app, which was left at /tmp/updater-backup/Previous.app",
    "PreviousAppNotRestored",
    "Permission denied",
  ])("GH #405: macOS install failure explains bundle recovery and opens the manual fallback: %s", async (failure) => {
    vi.stubGlobal("navigator", { userAgent: "Macintosh; Intel Mac OS X" });
    const reset = vi.fn();
    const loaded = await loadUpdate({ updaterUpdate: {
      version: "0.6.0-beta.1", download: async () => {},
      install: async () => { throw new Error(failure); }, close: async () => {},
    } });
    loaded.update.setUpdateExitGuard({ prepare: async () => "accepted", reset });
    await loaded.update.installUpdateForTest();
    expect(reset).toHaveBeenCalledOnce();
    expect(loaded.relaunchMock).not.toHaveBeenCalled();
    expect(loaded.openExternalMock).toHaveBeenCalledOnce();
    const error = toastCalls(loaded.pushToastMock).find(([, severity]) => severity === "error");
    expect(error?.[0]).toContain(`${IDENTITY.productName} (previous version).app`);
    expect(error?.[0]).toContain("beside");
    expect(error?.[2]?.action?.label).toBe("Download manually");
    if (failure.includes("which was left at ")) expect(error?.[0]).toContain(failure.split("which was left at ")[1]);
  });

  it.each(["minisign signature verification failed", "The signature verification failed"])("GH #405: macOS minisign rejection opens the manual fallback before saving or installing: %s", async (failure) => {
    vi.stubGlobal("navigator", { userAgent: "Macintosh; Intel Mac OS X" });
    const install = vi.fn();
    const prepare = vi.fn(async () => "accepted" as const);
    const download = vi.fn(async () => { throw new Error(failure); });
    const loaded = await loadUpdate({ updaterUpdate: {
      version: "0.6.0-beta.1", download,
      install, close: async () => {},
    } });
    loaded.update.setUpdateExitGuard({ prepare, reset: vi.fn() });
    await loaded.update.installUpdateForTest();
    expect(download).toHaveBeenCalledOnce();
    expect(install).not.toHaveBeenCalled();
    expect(prepare).not.toHaveBeenCalled();
    expect(loaded.openExternalMock).toHaveBeenCalledExactlyOnceWith("https://github.com/martinkoutecky/tine/releases/tag/v0.6.0-beta.1");
  });

  it("without a known offered version, the manual fallback opens the releases list (each Beta has its own release)", async () => {
    const { update, openExternalMock } = await loadUpdate({ platform: "desktop", version: "0.5.3" });

    update.openReleasesPage();

    expect(openExternalMock).toHaveBeenCalledWith("https://github.com/martinkoutecky/tine/releases");
  });

  it.each(["android", "ios"] as const)("never checks or offers self-update on %s", async (platform) => {
    mockLatest("v0.6.0-beta.1");
    const { update, platformKindMock, getVersionMock, updaterCheckMock, openExternalMock, pushToastMock } =
      await loadUpdate({ platform });

    await update.checkForUpdate();
    await expect(update.checkForUpdateNow()).resolves.toEqual({ kind: "unavailable" });

    expect(platformKindMock).toHaveBeenCalled();
    expect(getVersionMock).not.toHaveBeenCalled();
    expect(updaterCheckMock).not.toHaveBeenCalled();
    expect(openExternalMock).not.toHaveBeenCalled();
    expect(pushToastMock).not.toHaveBeenCalled();
  });

  it("fails closed when native platform detection fails", async () => {
    mockLatest("v0.6.0-beta.1");
    const { update, getVersionMock, updaterCheckMock, pushToastMock } = await loadUpdate({
      platformReject: true,
    });

    await update.checkForUpdate();
    await expect(update.checkForUpdateNow()).resolves.toEqual({ kind: "unavailable" });

    expect(getVersionMock).not.toHaveBeenCalled();
    expect(updaterCheckMock).not.toHaveBeenCalled();
    expect(pushToastMock).not.toHaveBeenCalled();
  });

  it("keeps the startup update toast on desktop Tauri", async () => {
    mockLatest("v0.6.0-beta.1");
    const { update, pushToastMock } = await loadUpdate({ platform: "desktop", version: "0.5.3" });

    await update.checkForUpdate();

    expect(pushToastMock).toHaveBeenCalledWith(
      `${IDENTITY.productName} 0.6.0-beta.1 is available — you're on 0.5.3.`,
      "info",
      expect.objectContaining({
        sticky: true,
        action: expect.objectContaining({ label: "Install update" }),
      })
    );
  });

  it("keeps one visible offer when the startup and manual checks find the same update", async () => {
    mockLatest("v0.6.0-beta.1");
    const { update, pushToastMock, dismissToastMock } = await loadUpdate({ platform: "desktop", version: "0.5.3" });

    await update.checkForUpdate();
    await expect(update.checkForUpdateNow()).resolves.toEqual({
      kind: "available",
      version: "0.6.0-beta.1",
      current: "0.5.3",
    });

    expect(pushToastMock).toHaveBeenCalledTimes(2);
    expect(dismissToastMock).toHaveBeenCalledOnce();
    expect(dismissToastMock).toHaveBeenCalledWith(41);
  });

  it("lets only the newest of two concurrent offers publish the sticky toast", async () => {
    mockLatest("v0.6.0-beta.1");
    const { update, pushToastMock } = await loadUpdate({ platform: "desktop", version: "0.5.3" });

    await Promise.all([update.offerUpdate("0.6.0-beta.1", "0.5.3"), update.offerUpdate("0.6.0-beta.1", "0.5.3")]);

    expect(pushToastMock).toHaveBeenCalledTimes(1);
  });

  it("checks without installing: only the Install update action runs the updater (GH #241)", async () => {
    mockLatest("v0.6.0-beta.1");
    const { update, pushToastMock, updaterCheckMock } = await loadUpdate({ platform: "desktop", version: "0.5.3" });

    await expect(update.checkForUpdateNow()).resolves.toMatchObject({ kind: "available" });
    expect(updaterCheckMock, "learning the version is one check(); nothing is downloaded").toHaveBeenCalledOnce();
    const offer = toastCalls(pushToastMock).find(([message]) => message.includes("0.6.0-beta.1 is available"));
    expect(offer?.[2]).toMatchObject({ sticky: true, action: { label: "Install update" } });

    offer?.[2]?.action?.run();
    await vi.waitFor(() => expect(updaterCheckMock).toHaveBeenCalledTimes(2)); // the installer's own check()
  });

  it("keeps the manual current-version result on desktop Tauri", async () => {
    mockLatest("v0.5.3");
    const { update } = await loadUpdate({ platform: "desktop", version: "0.5.3" });

    await expect(update.checkForUpdateNow()).resolves.toEqual({ kind: "current", version: "0.5.3" });
  });

  it("offers a manual download, not a native install, to the x86 build and records the policy, not a failure (GH #594)", async () => {
    mockLatest("v0.6.0-beta.1");
    const { update, pushToastMock, updaterCheckMock, openExternalMock, diagnosticFrontendEventMock } =
      await loadUpdate({ platform: "desktop", architecture: "x86", version: "0.5.3" });

    await update.checkForUpdate();
    const offer = toastCalls(pushToastMock).find(([message]) => message.includes("32-bit Windows"));
    expect(offer?.[2]).toMatchObject({ sticky: true, action: { label: "Download manually" } });
    expect(toastCalls(pushToastMock).some(([, , options]) => options?.action?.label === "Install update")).toBe(false);
    expect(diagnosticFrontendEventMock).toHaveBeenCalledWith("updater_manual_only", undefined);
    expect(diagnosticFrontendEventMock).not.toHaveBeenCalledWith("updater_failure", expect.anything());

    await expect(update.checkForUpdateNow()).resolves.toMatchObject({ kind: "available" });
    await vi.waitFor(() => expect(pushToastMock).toHaveBeenCalledTimes(2));
    expect(updaterCheckMock, "two version checks (startup + About), never an install").toHaveBeenCalledTimes(2);
    expect(toastCalls(pushToastMock)[1][0]).toContain("32-bit Windows");

    offer?.[2]?.action?.run();
    expect(openExternalMock).toHaveBeenCalledOnce();
  });

  it("a Flatpak never attempts the in-place install: it offers a manual download and no error (Beta Flatpak review B1)", async () => {
    mockLatest("v0.6.0-beta.1");
    const { update, pushToastMock, updaterCheckMock, openExternalMock, diagnosticFrontendEventMock } =
      await loadUpdate({ platform: "desktop", packaging: "flatpak", version: "0.5.3" });

    await expect(update.checkForUpdateNow()).resolves.toMatchObject({ kind: "available", manual: true });
    const offer = toastCalls(pushToastMock).find(([message]) => message.includes("0.6.0-beta.1 is available"));
    expect(offer?.[0]).toContain("Flatpak");
    expect(offer?.[2]).toMatchObject({ sticky: true, action: { label: "Download manually" } });
    expect(toastCalls(pushToastMock).some(([, , options]) => options?.action?.label === "Install update")).toBe(false);

    offer?.[2]?.action?.run();
    // The offered Beta's own release, never a page listing the other channel's installers.
    expect(openExternalMock).toHaveBeenCalledExactlyOnceWith("https://github.com/martinkoutecky/tine/releases/tag/v0.6.0-beta.1");
    // Only the version check ran: nothing downloaded, installed or relaunched, nothing failed.
    expect(updaterCheckMock).toHaveBeenCalledOnce();
    expect(toastCalls(pushToastMock).some(([, kind]) => kind === "error")).toBe(false);
    expect(diagnosticFrontendEventMock).not.toHaveBeenCalledWith("updater_failure", expect.anything());
  });

  it("a portable Windows build never runs the installer: it offers the new ZIP, not Install update (GH #719)", async () => {
    mockLatest("v0.6.0-beta.1");
    const { update, pushToastMock, updaterCheckMock, openExternalMock, relaunchMock, diagnosticFrontendEventMock } =
      await loadUpdate({ platform: "desktop", packaging: "portable", version: "0.5.3" });

    await expect(update.checkForUpdateNow()).resolves.toMatchObject({ kind: "available", manual: true });
    const offer = toastCalls(pushToastMock).find(([message]) => message.includes("0.6.0-beta.1 is available"));
    expect(offer?.[0]).toContain("portable ZIP");
    expect(offer?.[2]).toMatchObject({ sticky: true, action: { label: "Download manually" } });
    expect(toastCalls(pushToastMock).some(([, , options]) => options?.action?.label === "Install update")).toBe(false);

    offer?.[2]?.action?.run();
    expect(openExternalMock).toHaveBeenCalledExactlyOnceWith("https://github.com/martinkoutecky/tine/releases/tag/v0.6.0-beta.1");
    // A stale Install update action refuses too: the installer would add an
    // installed copy under the host's per-user folders.
    await update.installUpdateForTest("0.6.0-beta.1");
    expect(updaterCheckMock, "only the version check ran").toHaveBeenCalledOnce();
    expect(relaunchMock).not.toHaveBeenCalled();
    expect(openExternalMock).toHaveBeenCalledTimes(2);
    expect(diagnosticFrontendEventMock).not.toHaveBeenCalledWith("updater_failure", expect.anything());
  });

  it("the Install update action keeps the offered Beta when its fresh check fails or finds nothing", async () => {
    for (const recheck of ["rejects", "null"] as const) {
      mockLatest("v0.6.0-beta.1");
      const { update, pushToastMock, updaterCheckMock, openExternalMock, relaunchMock } =
        await loadUpdate({ platform: "desktop", packaging: "native", version: "0.5.3" });
      await expect(update.checkForUpdateNow()).resolves.toMatchObject({ kind: "available", version: "0.6.0-beta.1" });
      const offer = toastCalls(pushToastMock).find(([, , options]) => options?.action?.label === "Install update");
      if (recheck === "rejects") updaterCheckMock.mockRejectedValueOnce(new Error("network unreachable"));
      else updaterCheckMock.mockResolvedValueOnce(null);
      offer?.[2]?.action?.run();
      await vi.waitFor(() => expect(openExternalMock, recheck).toHaveBeenCalledOnce());
      expect(openExternalMock).toHaveBeenCalledWith("https://github.com/martinkoutecky/tine/releases/tag/v0.6.0-beta.1");
      expect(relaunchMock).not.toHaveBeenCalled();
    }
  });

  it("the About tab's Releases link opens the version it shows as available", async () => {
    mockLatest("v0.6.0-beta.1");
    const { update, openExternalMock } = await loadUpdate({ platform: "desktop", packaging: "native", version: "0.5.3" });
    update.openReleasesPage("0.6.0-beta.1");
    update.openReleasesPage();
    expect(openExternalMock.mock.calls).toEqual([
      ["https://github.com/martinkoutecky/tine/releases/tag/v0.6.0-beta.1"],
      ["https://github.com/martinkoutecky/tine/releases"],
    ]);
  });

  it("a stale Install update action on a Flatpak opens the releases page instead of installing", async () => {
    mockLatest("v0.6.0-beta.1");
    const { update, updaterCheckMock, openExternalMock, relaunchMock } =
      await loadUpdate({ platform: "desktop", packaging: "flatpak", version: "0.5.3" });
    // The exported singleton offer path decides on the probe, so reaching the
    // installer requires bypassing it; the installer entry itself must also refuse.
    await update.installUpdateForTest();
    expect(updaterCheckMock).not.toHaveBeenCalled();
    expect(relaunchMock).not.toHaveBeenCalled();
    expect(openExternalMock).toHaveBeenCalledOnce();
  });

  it("a native build still offers Install update (the Flatpak branch is not the default)", async () => {
    mockLatest("v0.6.0-beta.1");
    const { update } = await loadUpdate({ platform: "desktop", packaging: "native", version: "0.5.3" });
    const status = await update.checkForUpdateNow();
    expect(status).toMatchObject({ kind: "available" });
    expect(status).not.toHaveProperty("manual");
  });

  it("records a fixed stage/cause for a failed install and points the user at Diagnostics (GH #343)", async () => {
    mockLatest("v0.6.0-beta.1");
    const failure = new Error(
      "error sending request for url https://reporter:hunter2@example.test/latest.json?token=secret",
      { cause: new Error("api_key=key123 at C:/Users/Reporter/secret.txt (/home/reporter/private/file)") },
    );
    const { update, pushToastMock, diagnosticFrontendEventMock, openExternalMock, openSettingsMock, updaterCheckMock } =
      await loadUpdate({ platform: "desktop", version: "0.5.3" });
    // The version check succeeds; the installer's own check() then fails.
    updaterCheckMock
      .mockResolvedValueOnce({ version: "0.6.0-beta.1", close: async () => {} })
      .mockRejectedValueOnce(failure);

    await update.checkForUpdateNow();
    toastCalls(pushToastMock).find(([message]) => message.includes("0.6.0-beta.1 is available"))?.[2]?.action?.run();
    await vi.waitFor(() => expect(diagnosticFrontendEventMock).toHaveBeenCalledWith(
      "updater_failure", { updaterStage: "manifest_fetch", updaterCause: "network" },
    ));
    expect(JSON.stringify(diagnosticFrontendEventMock.mock.calls)).not.toMatch(/example|hunter2|key123|Reporter|reporter/);
    const failureToast = toastCalls(pushToastMock).find(([message]) => message.includes("manifest fetch"));
    expect(failureToast?.[1]).toBe("error");
    failureToast?.[2]?.action?.run();
    expect(openSettingsMock).toHaveBeenCalledWith("diagnostics");
    expect(openExternalMock).toHaveBeenCalled(); // releases page still opens as the safe fallback

    const chain = update.safeUpdaterErrorChain(failure);
    expect(chain).toContain("<url>");
    expect(chain).not.toMatch(/hunter2|key123|token=secret|C:[\\/]Users|example\.test|\/home\/reporter/);
  });

  it.each([
    ["check", "error sending request for url https://example.test/latest.json", "manifest_fetch", "network"],
    ["check", "failed to deserialize update response", "manifest_parse", "invalid_manifest"],
    ["check", "missing field `version` at line 1 column 17", "manifest_parse", "invalid_manifest"],
    ["check", "None of the fallback platforms were found", "target_selection", "unsupported_target"],
    ["check", "connection failed because the target machine actively refused it", "manifest_fetch", "network"],
    ["apply", "download failed: connection reset", "download", "network"],
    ["apply", "minisign signature verification failed", "signature_verification", "invalid_signature"],
    ["apply", "Failed to install package", "download", "unknown"],
    ["install", "Failed to install package", "install", "install_failed"],
    ["relaunch", "process restart refused", "relaunch", "relaunch_failed"],
  ] as const)("classifies %s failures without retaining their free-form text", async (phase, message, stage, cause) => {
    const { update } = await loadUpdate({ platform: "desktop" });
    expect(update.classifyUpdaterFailure(phase, new Error(message))).toEqual({ stage, cause });
  });

  it("keeps browser/dev checks inert without probing the native platform", async () => {
    mockLatest("v0.6.0-beta.1");
    const { update, platformKindMock, updaterCheckMock } = await loadUpdate({ tauri: false });

    await update.checkForUpdate();
    await expect(update.checkForUpdateNow()).resolves.toEqual({ kind: "unavailable" });

    expect(platformKindMock).not.toHaveBeenCalled();
    expect(updaterCheckMock).not.toHaveBeenCalled();
  });

  describe("installing flushes saves first (the window-close gate)", () => {
    async function installFlow(opts: { prepare: "accepted" | "rejected" | "in_flight"; installFails?: boolean; downloadFails?: boolean }) {
      mockLatest("v0.6.0-beta.1");
      const order: string[] = [];
      const updateObject = {
        version: "0.6.0-beta.1",
        download: vi.fn(async () => { order.push("download"); if (opts.downloadFails) throw new Error("download failed"); }),
        close: vi.fn(async () => {}),
        install: vi.fn(async () => {
          order.push("install");
          if (opts.installFails) throw new Error("Failed to install package");
        }),
        downloadAndInstall: vi.fn(async () => { order.push("downloadAndInstall"); }),
      };
      const loaded = await loadUpdate({ platform: "desktop", version: "0.5.3", updaterUpdate: updateObject });
      const guard = {
        prepare: vi.fn(async () => { order.push("prepare"); return opts.prepare; }),
        reset: vi.fn(() => { order.push("reset"); }),
      };
      loaded.update.setUpdateExitGuard(guard);
      loaded.relaunchMock.mockImplementation(async () => { order.push("relaunch"); });
      await loaded.update.checkForUpdateNow();
      toastCalls(loaded.pushToastMock).find(([message]) => message.includes("0.6.0-beta.1 is available"))?.[2]?.action?.run();
      return { ...loaded, order, updateObject, guard };
    }

    it("downloads, flushes through the shared exit gate, and only then installs and relaunches", async () => {
      const { order, updateObject } = await installFlow({ prepare: "accepted" });
      await vi.waitFor(() => expect(order).toEqual(["download", "prepare", "install", "relaunch"]));
      expect(updateObject.downloadAndInstall).not.toHaveBeenCalled();
    });

    it.each(["rejected", "in_flight"] as const)("does not install when the flush gate answers %s, and says why", async (prepare) => {
      const { order, updateObject, pushToastMock, openExternalMock } = await installFlow({ prepare });
      await vi.waitFor(() => expect(order).toEqual(["download", "prepare"]));
      await vi.waitFor(() => expect(toastCalls(pushToastMock).some(([m]) => m.includes("not installed"))).toBe(true));
      expect(updateObject.install).not.toHaveBeenCalled();
      expect(openExternalMock).not.toHaveBeenCalled();
    });

    it.each(["accepted", "rejected", "in_flight", "download", "install"] as const)("L17:67: closes the update resource on %s exit", async (exit) => {
      const { updateObject } = await installFlow({ prepare: exit === "download" || exit === "install" ? "accepted" : exit,
        downloadFails: exit === "download", installFails: exit === "install" });
      await vi.waitFor(() => expect(updateObject.close).toHaveBeenCalledTimes(2));
      // The check closes its handle; the install action acquires and closes another.
    });

    it("App registers the window-close coordinator as the update's exit gate, and nothing installs without it", () => {
      expect(readFileSync("src/App.tsx", "utf8")).toContain("setUpdateExitGuard(safeClose);");
      const source = readFileSync("src/update.ts", "utf8");
      expect(source).not.toMatch(/update\.downloadAndInstall\(/);
      expect(source.match(/\.install\(\)/g)).toHaveLength(1);
    });

    it("releases the exit gate when the install itself fails, so later closes still save", async () => {
      const { order } = await installFlow({ prepare: "accepted", installFails: true });
      await vi.waitFor(() => expect(order).toEqual(["download", "prepare", "install", "reset"]));
    });
  });
});
