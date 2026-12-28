// The browser development backend (ADR 0081): used only outside Tauri and
// outside a published export, in the dev server, the screenshot harness and the
// unit tests. It answers no graph question itself: the browser core does, over
// the fixture files in `src/mock/` (`mockGraph.ts`), through the forward table
// the published export uses too. What it keeps is host state (assets, PDF
// highlight records, plugins, session, settings, the conflict demo); the
// store's write paths beyond one page's text are refused.
import { filePref } from "../prefs";
import { base64ToBytes, type Backend, type DiagnosticFrontendKind, type InstalledPluginRecord, type PluginRegistryCacheEnvelope } from "../interface";
import type { Commands, Highlight, KeptText } from "../interface/ipc.gen";
import { ASSET_INGRESS_MAX_BYTES } from "../interface/wasm/lsdoc_wasm_bytes";
import { graphIdentity, graphReads, graphStoreReads } from "./graphForwards";
import { mockConflictApi } from "./mockConflicts";
import { mockGraphFiles, openMockGraph } from "./mockGraph";
import { mockQuickShareCommands } from "./mockQuickShare";
import { mockGitCommands } from "./mockGit";
import { mockPageHost } from "./mockPageHost";
import { createMockCaptureReceipts } from "./mockCaptureReceipts";
import { SAMPLE_PDF_B64 } from "../pdf/sample-pdf";
import { mockJournalFiles } from "./mockJournalFiles";
import { isMockAbsentMethod } from "./browserMock";
import { t } from "../i18n";

/** What the browser preview says for a question only the desktop app answers
 * (ADR 0081 Decision 4), in the active locale. */
export function mockRefusalMessage(): string {
  return t("backend-browser-preview-refused");
}


const mockPlugins: InstalledPluginRecord[] = [];
const mockDiagnostics: DiagnosticFrontendKind[] = [];
const mockPluginEntries = new Map<string, Uint8Array>();
let mockPluginRegistryCache: PluginRegistryCacheEnvelope | null = null;
const mockHighlights: Record<string, { label: string; highlights: Highlight[]; page?: number; scale?: number }> = {};
// In-memory UI session for the browser mock (no backend file).
let mockSession: string | null = null;
let mockWorkspaces: string | null = null;
let mockGuideAnnounced = false;
const mockAssets: Record<string, Uint8Array> = {};
const mockAppBools: Record<string, boolean> = {};
/** The texts that wait, by graph. */
const keptTexts = new Map<string | null, Map<string, KeptText>>();
const mockAppStrings: Record<string, string> = {};

// A tiny valid silent WAV (0.2s, 8kHz/8-bit mono) so the mock audio asset actually
// renders the <audio> player — WAV is natively decodable in headless Chromium,
// unlike mp4/mp3 — letting the screenshot harness verify the audio controls + the
// widen toggle. (Real graphs hold mp3/mp4; those play in WebKitGTK, codec permitting.)
const SILENT_WAV_B64 =
  "UklGRmQGAABXQVZFZm10IBAAAAABAAEAQB8AAEAfAAABAAgAZGF0YUAGAACAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgIA==";

export interface MockOptions {
  /** The URL search string whose flags select fixture files (default: the page's). */
  search?: string;
  /** Graph files to add or replace (null removes one) before the core opens the graph. */
  files?: Record<string, string | null>;
}

/** The browser preview backend over a fresh memory graph of the fixture files. */
export function mockBackend(options: MockOptions = {}): Backend {
  const files = mockGraphFiles(options.search ?? globalThis.location?.search ?? "");
  for (const [path, text] of Object.entries(options.files ?? {})) {
    if (text === null) files.delete(path);
    else files.set(path, text);
  }
  const graph = openMockGraph(files);
  const reads = graphReads(graph.read);
  const pageHost = mockPageHost(graph, mockRefusalMessage);

  const explicit: Partial<Backend> = {
    ...reads,
    ...graphStoreReads(graph.read),
    ...pageHost,
    async loadGraph() {
      const { meta, config_problem } = await graphIdentity(graph.read);
      return { kind: "loaded" as const, binding_generation: 1, config_problem,
        meta: { ...meta, root: "/mock/graph", key: "/mock/graph" as typeof meta.key, session_id: "mock-graph", guide_announced: mockGuideAnnounced } };
    },
    async listKnownGraphs() {
      return [{ path: "/mock/graph", name: "graph", display_path: "/mock/graph" }];
    },
    async inspectGraphAccess(path, previous) {
      const graph_root = path || "/mock/graph";
      return { graph_root, external_assets_path: null, approved: true, same_graph: previous === graph_root };
    },
    async approveExternalAssets() {},
    async openGraphWindow() {
      return { kind: "focused_existing" as const, window_label: "main" };
    },
    async startupGraphPath() {
      return "/mock/graph";
    },
    async captureAnswers() {
      return false;
    },
    async captureTarget() {
      return "main";
    },
    captureReceipt: createMockCaptureReceipts(),
    async bindCaptureGraph() {
      const result = await explicit.loadGraph!("");
      if (result.kind === "focused_existing") throw new Error("mock graph unavailable");
      return result.meta;
    },
    async forgetKnownGraph() {},
    async revealKnownGraph() {},
    async appPlatform() {
      const requested = new URLSearchParams(globalThis.location?.search ?? "").get("platform");
      if (requested === "android" || requested === "ios") return requested;
      return "desktop";
    },
    async listInstalledPlugins() {
      return mockPlugins.map((plugin) => ({ ...plugin }));
    },
    async installPlugin(manifestJson, wasm) {
      const manifest = JSON.parse(manifestJson) as { id: string; version: string };
      const key = `${manifest.id}@${manifest.version}`;
      mockPluginEntries.set(key, wasm.slice());
      const record: InstalledPluginRecord = {
        id: manifest.id,
        version: manifest.version,
        manifest_json: manifestJson,
        sha256: "mock",
        selected: false,
        enabled: false,
      };
      mockPlugins.push(record);
      return { ...record };
    },
    async uninstallPlugin(id, version) {
      const index = mockPlugins.findIndex((record) => {
        const manifest = JSON.parse(record.manifest_json) as { id: string; version: string };
        return manifest.id === id && manifest.version === version;
      });
      if (index === -1) throw new Error("plugin version is not installed");
      mockPlugins.splice(index, 1);
      mockPluginEntries.delete(`${id}@${version}`);
      if (!mockPlugins.some((record) => (JSON.parse(record.manifest_json) as { id: string }).id === id)) {
        delete mockAppStrings[filePref("pluginSettings", id).key];
      }
    },
    async readPluginEntry(id, version) {
      const entry = mockPluginEntries.get(`${id}@${version}`);
      if (!entry) throw new Error("plugin version is not installed");
      return entry.slice();
    },
    async setPluginEnabled(id, version, enabled) {
      for (const record of mockPlugins) {
        const manifest = JSON.parse(record.manifest_json) as { id: string; version: string };
        if (manifest.id === id) {
          record.selected = manifest.version === version;
          record.enabled = record.selected && enabled;
        }
      }
    },
    async verifyPluginRegistry() {
      // Browser mock has no embedded native key. Registry tests mock this boundary.
    },
    async loadPluginRegistryCache() {
      if (mockPluginRegistryCache) {
        return { kind: "envelope" as const, envelope: { ...mockPluginRegistryCache } };
      }
      return { kind: "absent" as const };
    },
    async storePluginRegistryCache(indexJson, signature) {
      mockPluginRegistryCache = { schemaVersion: 1, indexJson, signature: signature.trim() };
    },
    async setSystemBarAppearance() {},
    async closeGraphWindow() {},
    async trayApply() {
      return { supported: false, active: false, problem: null };
    },
    async openDevtools() {},
    async requestGraphParent() {
      return { path: "/mock", in_app_storage: false };
    },
    async graphHome() { return { in_app_storage: false, removed_with_app: false, old_copy: null }; },
    moveDestination: () => Promise.reject(new Error("The browser mock has no graph folder to move.")),
    moveGraph: () => Promise.reject(new Error("The browser mock has no graph folder to move.")),
    async deleteOldGraphCopy() { return false; },
    graphBindingGeneration: () => 1,
    // The bundled Guide is native content (crates/tine-ops/src/guide); the preview has none, as a published export.
    async guidePages() {
      return [];
    },
    async setGuideAnnounced(announced) {
      mockGuideAnnounced = announced;
    },
    async suggestGraphName(_dir) { return "notes"; },
    async createGraph(dir, name) {
      return `${dir.replace(/[\\/]$/, "")}/${name.trim()}`; // no real scaffolding in the browser mock
    },
    async readCustomCss() {
      return (globalThis as unknown as { __tineMockCustomCss?: string }).__tineMockCustomCss ?? "";
    },
    // Settings with no browser config edit stay no-ops: a change does not show in loadGraph.
    async changeFavorites() { return (await import("../favorites")).favorites().map((favorite) => favorite.name); },
    async setDefaultHome() {},
    async setPreferredWorkflow() {},
    async setTimetrackingEnabled() {},
    async setShowBrackets() {},
    async setEnableTooltip() {},
    async setDocModeEnterForNewBlock() {},
    async setLogicalOutdenting() {},
    async setPreferredFormat() {},
    async setJournalTitleFormat(format) {
      return { journal_page_title_format: format, journal_title_format_refusal: null, journal_config_diagnostics: [] };
    },
    async setDefaultJournalTemplate() {},
    async setStartOfWeek() {},
    async openExternal(url, confirmedScheme) {
      const [{ initParser }, { verifyBrowserHandoff }] = await Promise.all([
        import("../text/parse"),
        import("../names"),
      ]);
      await initParser();
      verifyBrowserHandoff(url, confirmedScheme, window.document?.baseURI ?? window.location.href);
      try {
        window.open(url, "_blank", "noreferrer");
      } catch { /* ignore */ }
    },
    // The query registry and the OG printer are native; the preview answers as a published export does.
    async queryRegistry() {
      return { rev: "0", answer: { rows: [], generation: 0 } };
    },
    async queryOgExpressible() {
      return false;
    },
    async printQuery(): ReturnType<Backend["printQuery"]> {
      const { QueryPrintRefusedError } = await import("../interface");
      throw new QueryPrintRefusedError("not_applicable", null);
    },
    async printTypedQuery(): ReturnType<Backend["printTypedQuery"]> {
      const { QueryPrintRefusedError } = await import("../interface");
      throw new QueryPrintRefusedError("not_applicable", null);
    },
    async readAsset(name, maxBytes) {
      const bytes = mockAssets[name] ?? (name === "sample.pdf" ? base64ToBytes(SAMPLE_PDF_B64)
        : name === "voice_memo.wav" ? base64ToBytes(SILENT_WAV_B64) : new Uint8Array());
      if (bytes.byteLength > maxBytes) throw "asset-too-large";
      return bytes;
    },
    async streamAsset(name) {
      // Mock streams buffer bytes; use the existing asset-ingress ceiling.
      const bytes = await explicit.readAsset!(name, ASSET_INGRESS_MAX_BYTES);
      if (!bytes.length) return "";
      const type = name.toLowerCase().endsWith(".wav") ? "audio/wav" : "application/octet-stream";
      return URL.createObjectURL(new Blob([bytes as unknown as BlobPart], { type }));
    },
    async readLocalImage(_path) {
      // The mock has no filesystem; local-file images never resolve here.
      return new Uint8Array();
    },
    async saveAsset(name, bytes) {
      mockAssets[name] = bytes;
      return name;
    },
    async readClipboardImage() {
      return null; // no OS clipboard in the browser mock
    },
    async importAsset(path, name) {
      return name ?? path.split("/").pop() ?? path;
    },
    async captureImportAsset(path, name) {
      return name ?? path.split("/").pop() ?? path;
    },
    async captureSaveAsset(name, bytes) {
      mockAssets[name] = bytes;
      return name;
    },
    async importNativeCapture(path, name) {
      return name || path.split("/").pop() || path;
    },
    async clipboardFiles() {
      return { files: [], skipped: 0, truncated: false };
    },
    async readTextFile(_path) {
      throw new Error("local text files are unavailable in the browser mock");
    },
    async openAsset() {},
    async openPageFile() {},
    async openGraphFile() {},
    async editAssetExternal() {},
    async detectMediaEditor() {
      return ""; // nothing to probe in the browser mock
    },
    async listOrphanAssets() {
      return [
        { name: "old_screenshot_20260601_091500.png", size: 184_320, modified: 1_748_762_100 },
        { name: "unused_clip_20260512_140233.mp4", size: 5_242_880, modified: 1_747_051_353 },
      ];
    },
    async trashAsset() {
      return "trashed"; // no-op in the browser mock
    },
    async assetTrashStats() {
      return { count: 3, bytes: 1_572_864, pages: 1, journals: 0, conflicts: 0, other: 0 };
    },
    async emptyAssetTrash() {
      return 3;
    },
    ...mockJournalFiles(),
    async readJournalFile(name) {
      return JSON.parse(await graph.read(["read_journal_file_json", name])) as Commands["read_journal_file"]["result"];
    },
    ...mockConflictApi,
    ...mockQuickShareCommands,
    ...mockGitCommands,
    async onConflictsChanged() {
      return () => {};
    },
    async confirm(message, _options) {
      // The browser/test env has a working global confirm (unlike the WebKitGTK
      // app), so defer to it. Read it off globalThis so test stubs (vi.stubGlobal)
      // are honoured.
      const c = (globalThis as { confirm?: (m?: string) => boolean }).confirm;
      return typeof c === "function" ? c(message) : true;
    },
    async revealExport(_path) {},
    async readCssFile(_global) { return { text: "", revision: null }; },
    async saveCssFile(_global, text, _revision) { return text; },
    async pickFolder(_title?, _defaultPath?) {
      return null; // no native dialog in the browser mock
    },
    async pickGraphFolder() {
      return { status: "cancelled" as const };
    },
    async prepareGraphFolder(_path) {
      return { status: "ready" as const, location: "local" as const };
    },
    async pickFile() {
      return null;
    },
    async fileName(path) {
      return path.slice(path.lastIndexOf("/") + 1);
    },
    async capturePhoto() {
      return { status: "cancelled" as const };
    },
    async startRecording() {
      return { status: "cancelled" as const };
    },
    async stopRecording() {
      return { status: "cancelled" as const };
    },
    async cancelRecording() {
      return { status: "cancelled" as const };
    },
    async writeText(text) {
      try {
        await navigator.clipboard.writeText(text);
      } catch {
        // ignore
      }
    },
    async writeRich(text, _html) {
      try {
        await navigator.clipboard.writeText(text);
      } catch {
        // ignore
      }
    },
    async copyAssetFileToClipboard() { return false; },
    async copyImageToClipboard() {},
    async onGraphChanged() {
      return () => {}; // no external watcher in the browser mock
    },
    async onAssetChanged() { return () => {}; },
    async onGraphConfigChanged() { return () => {}; },
    async onCustomCssChanged() { return () => {}; },
    async editGlobalCss() {},
    async editCustomCss() {},
    async getBackupKeep() {
      return filePref("backup_keep").defaultValue;
    },
    async setBackupKeep() {},
    async getCaptureEnterFiles() {
      return filePref("capture_enter_files").defaultValue;
    },
    async setCaptureEnterFiles() {},
    async getLinkFirstMatch() {
      return filePref("link_first_match").defaultValue;
    },
    async getWatchMode() {
      return filePref("watch_mode").defaultValue;
    },
    async setWatchMode() {},
    async listBackups() {
      return [];
    },
    async restoreBackup() {
      return { error: null, reloaded: null }; // no-op in the browser mock
    },
    async loadSession() {
      return mockSession;
    },
    async saveSession(data) {
      mockSession = data;
    },
    async legacyDraftsFile() {
      return null;
    },
    async loadWorkspaces() {
      if (!mockWorkspaces) {
        const blob = mockSession ? JSON.parse(mockSession) : {
          tabs: [{ history: [{ kind: "journals" }], pos: 0, pinned: false }],
          activeIndex: 0,
        };
        mockWorkspaces = JSON.stringify({
          version: 1,
          activeId: "default",
          workspaces: [{ id: "default", name: "", blob }],
        });
      }
      return mockWorkspaces;
    },
    async saveWorkspaces(data) {
      mockWorkspaces = data; return "durable";
    },
    async gpuEnv() {
      return { software_forced: false, appimage: false, flatpak: false, packaged: false, portable: false, packaged_by: null };
    },
    async takeIdentifierMigrationNotice() {
      return false;
    },
    async takeDataHomeFallbackNotice() {
      return null;
    },
    async getSmoothScroll() {
      return filePref("smooth_scroll").defaultValue;
    },
    async setSmoothScroll(_value) {},
    async getAppBool(key, fallback) {
      const v = mockAppBools[key];
      return v === undefined ? fallback : v;
    },
    async setAppBool(key, value) {
      mockAppBools[key] = value;
    },
    async defenderHint() {
      return { show: false };
    },
    async dismissDefenderHint() {},
    async addDefenderExclusion() {
      return { outcome: "declined" as const };
    },
    async getAppString(key, fallback) {
      const v = mockAppStrings[key];
      return v === undefined ? fallback : v;
    },
    async setAppString(key, value) {
      if (value === null) delete mockAppStrings[key]; else mockAppStrings[key] = value;
    },
    async keptTexts(graph) { return { texts: [...keptTexts.get(graph ?? null)?.values() ?? []], unreadable: [] }; },
    async keepText(graph = null, kept, was) {
      const texts = keptTexts.get(graph) ?? new Map<string, typeof kept>();
      const there = texts.get(kept.id)?.rev;
      if (there !== undefined && there !== kept.rev && !was.includes(there)) return false;
      keptTexts.set(graph, texts.set(kept.id, structuredClone(kept)));
      return true;
    },
    async dropKeptText(graph = null, id, seen) {
      const texts = keptTexts.get(graph), there = texts?.get(id)?.rev;
      if (there !== undefined && !seen.includes(there)) return false;
      texts?.delete(id);
      return true;
    },
    async setUiLocale() { /* no native shell in the mock */ },
    async applySpellcheck() { /* no native webview in the mock */ },
    async getSpellcheckLanguages() { return []; },
    // A representative set so the picker renders in the browser mock / harness.
    async listSpellcheckDictionaries() { return ["cs_CZ", "de_DE", "en_GB", "en_US", "fr_FR", "sk_SK"]; },
    async debugInfo() { return { enabled: false, path: "", recorderActive: false, previousExitUnclean: false }; },
    async debugLog(_line) { /* no-op in the browser mock */ },
    async diagnosticReport() { return { text: JSON.stringify({ schemaVersion: 1, sessions: { current: mockDiagnostics.map((kind) => ({ event: "frontend", kind })) } }, null, 2), suggestedFileName: "tine-diagnostics.json" }; },
    async saveDiagnosticReport() { return false; },
    async clearDiagnostics() { mockDiagnostics.length = 0; },
    async createGraphVerification() {
      const aggregateDigest = "0".repeat(64);
      const text = JSON.stringify({ schemaVersion: 1, tool: "tine-graph-bytes", algorithm: "sha256", complete: true, generatedAtUnixMs: Date.now(), files: [], aggregateDigest, errors: [] }, null, 2);
      return { text, suggestedFileName: "tine-graph-verification-mock.json", totalFiles: 0, totalBytes: 0, aggregateDigest, complete: true };
    },
    async cancelGraphVerification() {},
    async saveGraphVerificationReport() { return false; },
    async onGraphVerificationProgress() { return () => {}; },
    async diagnosticSessionActive() { /* no session marker in the mock */ },
    async diagnosticFrontendEvent(kind) { mockDiagnostics.push(kind); },
    async localClock() {
      const now = Date.now();
      return { offset_minutes: -new Date(now).getTimezoneOffset(), unix_ms: now };
    },
    async appArchitecture() { return "x86_64"; },
    async watcherLatencyRecent() { return []; },
    // PDF highlight records are host state; the `hls__` page is graph text the desktop writes.
    async readHighlights(pdf) {
      return mockHighlights[pdf]?.highlights ?? [];
    },
    async openPdf(pdf, label) {
      const current = mockHighlights[pdf] ?? { label, highlights: [] };
      return {
        highlights: current.highlights,
        page: current.page ?? null,
        scale: current.scale ?? null,
      };
    },
    async writeHighlights(pdf, label, highlights, _baseHighlights) {
      return (mockHighlights[pdf] = { ...mockHighlights[pdf], label, highlights }).highlights;
    },
    async savePdfAreaImage(pdf, page, id, stamp, _bytes) {
      return `${pdf.replace(/\.pdf$/i, "")}/${page}_${id}_${stamp}.png`;
    },
    async rollbackPdfAreaImage() {},
  };

  // Anything else is a store write path or a native answer (rename, merge,
  // conflict resolution, print, publication, the Guide
  // copy): refused, as the published export refuses what it does not answer.
  return new Proxy(explicit as Record<string, unknown>, {
    get(target, property) {
      if (typeof property !== "string") return undefined;
      if (property in target) return target[property];
      if (property === "then" || isMockAbsentMethod(property)) return undefined;
      return async () => {
        throw new Error(mockRefusalMessage());
      };
    },
    has(target, property) {
      return typeof property === "string" && !isMockAbsentMethod(property) ? true : property in target;
    },
  }) as unknown as Backend;
}
