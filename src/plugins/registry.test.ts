import { describe, expect, it, vi } from "vitest";
import { installCommunityTheme, parseRegistryIndex, parseSafetyReport, refreshCommunityRegistry } from "./registry";
import { uninstallThemePackage } from "../prefs/themes/manager";

const version = {
  version: "0.1.0",
  apiVersion: "0.2",
  platforms: ["desktop"],
  capabilities: [],
  sha256: "a".repeat(64),
  manifestSha256: "b".repeat(64),
  manifestUrl: "https://example.invalid/manifest.json",
  wasmUrl: "https://example.invalid/plugin.wasm",
  audit: {
    status: "passed",
    url: "https://example.invalid/audit.json",
    sha256: "c".repeat(64),
    risk: "review",
    automatedDisposition: "quarantine",
    manualApproval: true,
    checkedAt: "2026-07-11T00:00:00Z",
  },
  publishedAt: "2026-07-11T00:00:00Z",
};
const plugin = {
  id: "dev.tine.example",
  name: "Example",
  description: "Example plugin",
  source: "https://example.invalid/source",
  license: "MIT",
  aiDevelopment: "primary",
  versions: [version],
};
const theme = {
  id: "page.tine.theme.example",
  name: "Example theme",
  description: "An inert token theme",
  source: "https://example.invalid/theme",
  license: "MIT",
  aiDevelopment: "primary",
  versions: [{
    version: "1.0.0",
    apiVersion: "0.1",
    modes: ["light", "dark"],
    manifestSha256: "e".repeat(64),
    manifestUrl: "https://example.invalid/theme.json",
    audit: { ...version.audit, risk: "low", automatedDisposition: "publish", manualApproval: false },
    publishedAt: "2026-07-12T00:00:00Z",
  }],
};

describe("signed plugin registry parsing", () => {
  it("accepts a bounded HTTPS catalogue after the native signature boundary", () => {
    const parsed = parseRegistryIndex({
      schemaVersion: 1,
      generatedAt: "2026-07-11T00:00:00Z",
      plugins: [plugin],
      themes: [theme],
      revocations: [],
    });
    expect(parsed.plugins[0].versions[0].sha256).toBe("a".repeat(64));
    expect(parsed.themes[0].versions[0].modes).toEqual(["light", "dark"]);
  });

  it("validates but hides historical API versions without invalidating current versions", () => {
    const historical = {
      ...version,
      version: "0.0.9",
      apiVersion: "0.1",
      capabilities: ["block-decorations.register"],
    };
    const parsed = parseRegistryIndex({
      schemaVersion: 1,
      generatedAt: "2026-07-12T00:00:00Z",
      plugins: [{ ...plugin, versions: [historical, version] }],
      themes: [],
      revocations: [],
    });

    expect(parsed.plugins[0].versions.map((item) => item.version)).toEqual(["0.1.0"]);
  });

  it("offers every package version whose API this host runs, and hides a newer API", () => {
    const parsed = parseRegistryIndex({
      schemaVersion: 1,
      generatedAt: "2026-10-14T00:00:00Z",
      plugins: [{ ...plugin, versions: [version, { ...version, version: "0.3.0", apiVersion: "0.3" }, { ...version, version: "0.4.0", apiVersion: "0.4" }] }],
      themes: [],
      revocations: [],
    });
    expect(parsed.plugins[0].versions.map((item) => [item.version, item.apiVersion])).toEqual([["0.1.0", "0.2"], ["0.3.0", "0.3"]]);
  });

  it("rejects duplicate identities, invalid digests, and non-HTTPS artifacts", () => {
    const root = { schemaVersion: 1, generatedAt: "now", plugins: [plugin, plugin], themes: [], revocations: [] };
    expect(() => parseRegistryIndex(root)).toThrow(/duplicate/);
    expect(() =>
      parseRegistryIndex({ ...root, plugins: [{ ...plugin, versions: [{ ...version, sha256: "bad" }] }] })
    ).toThrow(/digest/);
    expect(() =>
      parseRegistryIndex({ ...root, plugins: [{ ...plugin, versions: [{ ...version, wasmUrl: "http://unsafe/plugin.wasm" }] }] })
    ).toThrow(/https/);
  });

  it("parses a digest-bound manual safety review and rejects summary drift", () => {
    const parsed = parseRegistryIndex({
      schemaVersion: 1,
      generatedAt: "2026-07-11T00:00:00Z",
      plugins: [plugin],
      themes: [],
      revocations: [],
    });
    const registeredPlugin = parsed.plugins[0];
    const registeredVersion = registeredPlugin.versions[0];
    const report = {
      format: "tine-plugin-audit-result/v1",
      submission: { pluginId: plugin.id, version: version.version, commit: "d".repeat(40) },
      commitVerified: "d".repeat(40),
      disposition: "quarantine",
      checker: { status: "passed", risk: "review", checkedAt: "2026-07-11T00:00:00Z" },
      aiReview: {
        disposition: "pass",
        uncertain: false,
        summary: "A focused write was reviewed.",
        findings: [{ severity: "low", title: "Focused write", impact: "Only the focused block can change." }],
        areasReviewed: ["graph effects"],
      },
      manualApproval: { by: "Sol", note: "Reviewed after a scope fix.", approvedAt: "2026-07-11T00:10:00Z" },
    };
    expect(parseSafetyReport(report, registeredPlugin, registeredVersion).manualApproval?.note).toMatch(/scope fix/);
    expect(parseSafetyReport({
      ...report,
      submission: {
        schemaVersion: 2,
        kind: "plugin",
        packageId: plugin.id,
        version: version.version,
        commit: "d".repeat(40),
      },
    }, registeredPlugin, registeredVersion).sourceCommit).toBe("d".repeat(40));
    expect(() =>
      parseSafetyReport({ ...report, checker: { ...report.checker, risk: "low" } }, registeredPlugin, registeredVersion)
    ).toThrow(/signed summary/);
  });

  it("installs a digest-bound theme when registry and manifest mode order differs", async () => {
    const manifest = {
      schemaVersion: 1,
      id: theme.id,
      name: theme.name,
      version: "1.0.0",
      apiVersion: "0.1",
      description: theme.description,
      author: "Tine",
      license: theme.license,
      source: theme.source,
      modes: {
        dark: { "--ls-primary-background-color": "#010203" },
        light: { "--ls-primary-background-color": "#fefefe" },
      },
      screenshots: [],
    };
    const bytes = new TextEncoder().encode(JSON.stringify(manifest));
    const manifestSha256 = [...new Uint8Array(await crypto.subtle.digest("SHA-256", bytes))]
      .map((byte) => byte.toString(16).padStart(2, "0"))
      .join("");
    const registeredTheme = parseRegistryIndex({
      schemaVersion: 1,
      generatedAt: "2026-07-13T00:00:00Z",
      plugins: [],
      themes: [{
        ...theme,
        versions: [{ ...theme.versions[0], modes: ["dark", "light"], manifestSha256 }],
      }],
      revocations: [],
    }).themes[0];
    const registryVersion = registeredTheme.versions[0];
    vi.stubGlobal("fetch", vi.fn(async () => new Response(bytes)));

    try {
      const installed = await installCommunityTheme(registeredTheme, registryVersion);
      expect(installed.key).toBe(`${theme.id}@1.0.0`);
      await uninstallThemePackage(installed.key);
    } finally {
      vi.unstubAllGlobals();
    }
  });
});


describe("registry network rejection releases the body (OG-B-FRONT)", () => {
  it.each(["declared", "streamed", "status"])("aborts %s oversized/error responses", async kind => {
    const signals: AbortSignal[] = [];
    const cancel = vi.fn();
    const fetchMock = vi.spyOn(globalThis, "fetch").mockImplementation(async (_url, init) => {
      signals.push(init!.signal as AbortSignal);
      const body = new ReadableStream<Uint8Array>({
        start(controller) { controller.enqueue(new Uint8Array(2 * 1024 * 1024 + 1)); },
        cancel,
      });
      return new Response(body, {status: kind === "status" ? 503 : 200,
        headers: kind === "declared" ? {"content-length": "100000000"} : {}});
    });
    try {
      await refreshCommunityRegistry({timeoutMs: 1000});
      expect(signals).toHaveLength(2);
      expect(signals.every(signal => signal.aborted)).toBe(true);
      if (kind === "streamed") expect(cancel).toHaveBeenCalledTimes(2);
    } finally { fetchMock.mockRestore(); }
  });
  it("allows a fully consumed response exactly at the declared limit", async () => {
    const signals: AbortSignal[] = [];
    const cancel = vi.fn();
    const fetchMock = vi.spyOn(globalThis, "fetch").mockImplementation(async (url, init) => {
      signals.push(init!.signal as AbortSignal);
      const count = String(url).endsWith(".sig") ? 1024 : 2 * 1024 * 1024;
      const body = new ReadableStream<Uint8Array>({start(controller) {
        controller.enqueue(new Uint8Array(count)); controller.close();
      }, cancel});
      return new Response(body, {headers: {"content-length": String(count)}});
    });
    try {
      await refreshCommunityRegistry({timeoutMs: 1000});
      expect(signals).toHaveLength(2);
      expect(signals.every(signal => !signal.aborted)).toBe(true);
      expect(cancel).not.toHaveBeenCalled();
    } finally { fetchMock.mockRestore(); }
  });
});
