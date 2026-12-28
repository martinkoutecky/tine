/** Shared read-only backend for folder exports and generation-2 quick shares.
 * Graph reads use the native wire adapters over one memory graph. The browser
 * owns publication identity, session state, assets and handoff policy.
 */
import { filePref } from "../prefs";
import { browserMember, QueryPrintRefusedError, isQuickShareViewer, publishedSnapshotUrl, type Backend, type GraphRead } from "../interface";
import { graphIdentity, graphReads } from "./graphForwards";
import { openPublishedGraphWorker } from "./publishedGraphWorker";
import { setQuickSharePrefix } from "../publishedPermalink";
import { readBounded } from "../publishedSnapshot";
import { loadQuickShare } from "../quickShare/quickShare";
import { defaultWorkspaceSession } from "../workspaceDefault";

export const PUBLISHED_READ_ONLY_MESSAGE = "This is a read-only published export.";

let publication: ReturnType<typeof openPublishedGraph> | undefined;

/** Largest snapshot document a viewer will read (I-22). Far above any real export;
 *  a larger body is a wrong or hostile file and refuses visibly. */
const PUBLISHED_SNAPSHOT_MAX_BYTES = 512 * 1024 * 1024;

async function openPublishedGraph(url: string) {
  if (isQuickShareViewer()) {
    const share = await loadQuickShare(globalThis.location.pathname, globalThis.location.hash);
    setQuickSharePrefix(share.link.prefix);
    return openPublishedGraphWorker(share.bytes, true);
  }
  const response = await fetch(url, { cache: "no-store" });
  if (!response.ok) throw new Error(`snapshot ${url}: HTTP ${response.status}`);
  const bytes = await readBounded(response, PUBLISHED_SNAPSHOT_MAX_BYTES, `snapshot ${url}`);
  return openPublishedGraphWorker(bytes, false);
}

/** Open one memory graph per publication. Startup and backend readers share it.
 * The source JSON and transfer buffers are released once the graph opens.
 */
export function loadPublishedGraph(url = publishedSnapshotUrl() ?? "snapshot.json") {
  return (publication ??= openPublishedGraph(url));
}

// ---- the backend --------------------------------------------------------------

/** Build the browser publication backend. Its graph is opened once for all reads. */
export function publishedBackend(load: () => Promise<{ name: string; read: GraphRead }> = loadPublishedGraph): Backend {
  const appBools = new Map<string, boolean>();
  const appStrings = new Map<string, string>();
  let session: string | null = null;
  let workspaces = JSON.stringify({ version: 1, activeId: "published", workspaces: [{
    id: "published", name: "Published", blob: defaultWorkspaceSession(),
  }] });
  let notices = '{"dismissed":[]}';
  let smoothScroll = filePref("smooth_scroll").defaultValue;
  let activationSeq = 0;
  const unsubscribed = async () => () => {};

  const graphRead: GraphRead = async (call, queryLocation) => (await load()).read(call, queryLocation);

  const loadNames = async () => {
    const [{ initParser }, namesMod] = await Promise.all([import("../text/parse"), import("../names")]);
    await initParser();
    return namesMod;
  };

  const writeClipboardText = async (text: string) => {
    const { writeClipboardTextStrict } = await import("../actions");
    await writeClipboardTextStrict(text);
  };

  const answered = {
    // ---- graph identity ----
    async loadGraph(): ReturnType<Backend["loadGraph"]> {
      const { name } = await load();
      const { meta, config_problem } = await graphIdentity(graphRead);
      return {
        kind: "loaded",
        binding_generation: 1,
        meta: { ...meta, root: name, key: name as typeof meta.key, display_root: name, session_id: name || "published" },
        config_problem,
      };
    },
    async inspectGraphAccess(path, previous) {
      const graph_root = path || (await load()).name;
      return { graph_root, external_assets_path: null, approved: true, same_graph: previous === graph_root };
    },
    async startupGraphPath() {
      return (await load()).name;
    },
    ...graphReads(graphRead),
    // ---- assets and the browser ----
    // A refused or missing asset rejects (I-9): an empty byte array reads as a valid empty
    // file and blanks a PDF or image with no cause. The live backend rejects the same way.
    async readAsset(name, maxBytes) {
      await load();
      const url = (await loadNames()).publishedAssetUrl(name);
      if (!url) throw new Error(`asset ${name}: not a file inside the published assets`);
      const response = await fetch(url);
      if (!response.ok) throw new Error(`asset ${name}: HTTP ${response.status}`);
      return readBounded(response, maxBytes, `asset ${name}`);
    },
    async streamAsset(name) {
      await load();
      const url = (await loadNames()).publishedAssetUrl(name);
      if (!url) throw new Error(`asset ${name}: not a file inside the published assets`);
      return url;
    },
    async openExternal(url, confirmedScheme?) {
      (await loadNames()).verifyBrowserHandoff(url, confirmedScheme, window.document?.baseURI ?? window.location.href);
      window.open(url, "_blank", "noopener");
    },
    async openAsset(name) {
      const url = (await loadNames()).publishedAssetUrl(name);
      if (url) await answered.openExternal(url);
    },
    writeText: writeClipboardText,
    writeRich: writeClipboardText,
    async confirm(message, _options) {
      return window.confirm(message);
    },
  } satisfies Partial<Backend>;

  const constant = {
    graphBindingGeneration: () => 1,
    // A published graph's root is its name, not a path.
    fileName: async (path: string) => path,
    async appPlatform() {
      return "desktop";
    },
    async listKnownGraphs() {
      return [];
    },
    async gpuEnv() {
      return { software_forced: false, appimage: false, flatpak: false, packaged: false, portable: false, packaged_by: null };
    },
    // A published export has no backend clock; the browser's is the authority.
    async localClock() {
      const now = Date.now();
      return { offset_minutes: -new Date(now).getTimezoneOffset(), unix_ms: now };
    },
    async appArchitecture() {
      return "unknown";
    },
    async watcherLatencyRecent() {
      return [];
    },
    async debugInfo() {
      return { enabled: false, path: "", recorderActive: false, previousExitUnclean: false };
    },
    async debugLog() {},
    async diagnosticFrontendEvent() {},
    async diagnosticTimingEvent() {},
    async diagnosticSessionActive() {},
    async getAppBool(key, fallback) {
      return appBools.get(key) ?? fallback;
    },
    async setAppBool(key, value) {
      appBools.set(key, value);
    },
    async getAppString(key, fallback) {
      return appStrings.get(key) ?? fallback;
    },
    async setAppString(key, value) {
      if (value === null) appStrings.delete(key);
      else appStrings.set(key, value);
    },
    // Nothing typed on a published site is ever saved.
    async keptTexts() { return { texts: [], unreadable: [] }; },
    async keepText() { return true; },
    async dropKeptText() { return true; },
    async setUiLocale() {},
    async loadSession() {
      return session;
    },
    async saveSession(data) {
      session = data;
    },
    async loadWorkspaces() {
      return workspaces;
    },
    async saveWorkspaces(data) {
      workspaces = data;
      return "durable" as const;
    },
    async loadNotices() {
      return notices;
    },
    async saveNotices(data: string) {
      notices = data;
    },
    async readCustomCss() {
      return "";
    },
    async getSmoothScroll() {
      return smoothScroll;
    },
    async setSmoothScroll(value) {
      smoothScroll = value;
    },
    async indexingProgress() {
      return null;
    },
    async listInstalledPlugins() {
      return [];
    },
    async loadPluginRegistryCache() {
      return { kind: "absent" as const };
    },
    async readLocalImage() {
      return new Uint8Array();
    },
    async listTemplates(_name?) {
      return [];
    },
    async listTemplateNames() { return []; },
    async guidePages() {
      return [];
    },
    async activateEditor(path: string) {
      return { activation: ++activationSeq, target: path, prospective: false };
    },
    async activateAbsentEditor() {
      return { activation: ++activationSeq, target: "", prospective: true };
    },
    async retireEditorActivation() {
      return true;
    },
    async presentConflictOverride(): Promise<"authorised" | "superseded" | "withdrawn"> {
      return "withdrawn";
    },
    async openPdf() {
      return { highlights: [], page: null, scale: null };
    },
    async readHighlights() {
      return [];
    },
    async queryRegistry() {
      return { rev: "0", answer: { rows: [], generation: 0 } };
    },
    async queryOgExpressible() {
      return false;
    },
    async printQuery(): ReturnType<Backend["printQuery"]> {
      throw new QueryPrintRefusedError("not_applicable", null);
    },
    async printTypedQuery(): ReturnType<Backend["printTypedQuery"]> {
      throw new QueryPrintRefusedError("not_applicable", null);
    },
    async takeIdentifierMigrationNotice() {
      return false;
    },
    async takeDataHomeFallbackNotice() {
      return null;
    },
    async gitAutocommitStatus() {
      return { available: false };
    },
    async gitSyncNotice() {
      return null;
    },
    async gitAppLifecycle() {},
    async getPageChanges() {
      return { available: false, reason: "Git is not available in a published graph.", head_commit: null,
        baseline_commit: null, current_text_sha256: "", identity_known: false, unattributed: false, blocks: [], removed: [] };
    },
    async getPageLastChanged() { return []; },
    async getBackupKeep() {
      return 0;
    },
    async listBackups() {
      return [];
    },
    async getCaptureEnterFiles() {
      return true;
    },
    async getLinkFirstMatch() {
      return filePref("link_first_match").defaultValue;
    },
    async getWatchMode() {
      return filePref("watch_mode").defaultValue;
    },
    async listSpellcheckDictionaries() {
      return [];
    },
    async getSpellcheckLanguages() { return []; },
    async applySpellcheck() {},
    async setSystemBarAppearance() {},
    async closeGraphWindow() {},
    async trayApply() {
      return { supported: false, active: false, problem: null };
    },
    async openDevtools() {},
    async captureAnswers() {
      return false;
    },
    async captureTarget() {
      return "main";
    },
    async bindCaptureGraph() {
      const result = await answered.loadGraph();
      if (result.kind === "focused_existing") throw new Error("published graph unavailable");
      return result.meta;
    },
    async captureReceipt() { return "pending" as const; },
    async requestGraphParent() {
      return { path: "", in_app_storage: false };
    },
    async conflictInventory() {
      return { sync_conflicts: [], vcs_markers: [], queue: [] };
    },
    async listJournalConflicts() {
      return [];
    },
    async listOrphanAssets() {
      return [];
    },
    async assetTrashStats() {
      return { count: 0, bytes: 0, pages: 0, journals: 0, conflicts: 0, other: 0 };
    },
    async clipboardFiles() {
      return { files: [], skipped: 0, truncated: false };
    },
    async detectMediaEditor() {
      return "";
    },
    async readClipboardImage() {
      return null;
    },
    async diagnosticReport() {
      return { text: "{}", suggestedFileName: "tine-diagnostics-export.json" };
    },
    async saveDiagnosticReport() {
      return false;
    },
    async clearDiagnostics() {},
    // Windows Defender is the native app's concern; a published export never shows the hint.
    async defenderHint() {
      return { show: false };
    },
    async dismissDefenderHint() {},
    onStorageTransition: unsubscribed,
    onGraphRescanComplete: unsubscribed,
    onConflictsChanged: unsubscribed,
    onGraphChanged: unsubscribed,
    onGraphChangedBulk: unsubscribed,
    onAssetChanged: unsubscribed,
    onGraphConfigChanged: unsubscribed,
    onCustomCssChanged: unsubscribed,
    onGraphReopened: unsubscribed,
    onQueryProjectionChanged: unsubscribed,
    onGraphWatchStatus: unsubscribed,
    onGraphUnreadablePages: unsubscribed,
    onGraphVerificationProgress: unsubscribed,
    // A read-only export binds a page host that never holds a page: every page
    // command is refused, so there is no mail, no debt and no draft file.
    async pageWindowReloaded() {
      return { session: 1, nextId: 1 };
    },
    async pageOwed() {
      return [];
    },
    async pageUnsaved() {
      return [];
    },
    onPageMail: unsubscribed,
    onGraphOpenWaiting: unsubscribed,
    onGraphOpenOwnerWaiting: unsubscribed,
    async legacyDraftsFile() {
      return null;
    },
    // Quick share is a native feature (DESIGN §3.9): a published export refuses the listing, so links are not offered.
    async quickShareList(): Promise<never> {
      throw { kind: "disabled" };
    },
  } satisfies Partial<Backend> & Record<string, unknown>;

  const explicit: Record<string, unknown> = { ...answered, ...constant };
  return new Proxy(explicit, {
    get(target, property) {
      if (typeof property !== "string") return undefined;
      if (property in target) return target[property];
      if (!browserMember(property, "published")) return undefined;
      if (property === "then") return undefined;
      return async () => {
        throw new Error(PUBLISHED_READ_ONLY_MESSAGE);
      };
    },
    has(target, property) {
      return typeof property === "string" && browserMember(property, "published") || property in target;
    },
  }) as unknown as Backend;
}
