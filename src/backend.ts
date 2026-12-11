import { t } from "./i18n";
import { configUnreadableText, errorFamily } from "./errorFamily";
// Backend abstraction. In the Tauri app we call Rust via `invoke`. In a plain
// browser (Vite dev / Playwright screenshots) we fall back to an in-memory mock
// seeded from a fixture graph, so the whole UI is exercisable without the shell.

import { markCommandSlow } from "./slowBackend";
import { renderStallSnapshot, clearRenderStalls } from "./renderStalls";
import { orderedLane } from "./orderedWrites";
import { REFRESH_READ_COMMANDS, trackRefreshRead } from "./refreshReads";
import { timingNamesForCommand } from "./focusTiming";
import type { GraphVerificationProgress } from "./graphVerification";
import type { PrintDialect as QueryPrintDialect, Query, QueryPageScope, QuerySubscription, QueryTextDialect, ViewSettings, FriendlyPageMatchScope } from "./ipc.gen";
import type { PageKind, MergeDecision } from "./types";
import type { PreparedGraphFolder } from "./backendTypes";
import { NativePassThrough } from "./ipc.gen";
import type { ByHandCommand, Commands, Highlight, OpenPage, OpenReply } from "./ipc.gen";
export type { GraphFolderPickResult, ClipboardAssetFile, ClipboardFileList, MediaCaptureResult } from "./ipc.gen";
import { dbg } from "./debug";
import type { EditKinds } from "./editKind";
import { browserMockBackend } from "./browserMock";
import type { SheetExport, SheetScope } from "./sheet";
import { isPublishedExport, publishedBackend } from "./publishedBackend";

import { nativeTineLinks } from "./nativeTineLinks";
import { clipboardImageToPng } from "./clipboardImage";
import { ASSET_INGRESS_MAX_BYTES } from "./render/wasm/lsdoc_wasm_bytes";

// Encode asset bytes as one base64 string for save_* and Android image-copy
// IPC (Android cannot receive raw InvokeBody). The old
// `Array.from(bytes)` produced a JSON number[] — ~4-5x the payload + a multi-MB
// per-element parse and a giant throwaway array on the webview thread for every
// image paste / PDF crop. base64 is ~1.33x the byte size, a single string the
// backend decodes in one pass. Chunked so `String.fromCharCode(...)` never blows
// the argument-count limit on a multi-MB buffer.
function bytesToBase64(bytes: Uint8Array): string {
  let binary = "";
  const CHUNK = 0x8000; // 32K args/call — safely under the spread/apply limit
  for (let i = 0; i < bytes.length; i += CHUNK) {
    binary += String.fromCharCode(...bytes.subarray(i, i + CHUNK));
  }
  return btoa(binary);
}

export type { Backend, GitAutocommitStatus } from "./backendInterface";
import type { AliasOpenRefusal, Backend, ConfirmOptions } from "./backendInterface";


export type { BackupInfo, DebugInfo, DiagnosticReport, GpuEnv, InstalledPluginRecord, PluginRegistryCacheEnvelope, PluginRegistryCacheLoad } from "./ipc.gen";
export type { DiagnosticFrontendKind, DiscardReason, DiagnosticFrontendFields, GraphChange, AssetChangedBatch, GraphConfigChange, CustomCssChange, GraphAnswersChange, PreparedGraphFolder } from "./backendTypes";
import type { DiagnosticFrontendKind, DiagnosticFrontendFields, GraphChange, AssetChangedBatch, GraphConfigChange, CustomCssChange, GraphAnswersChange } from "./backendTypes";
import type { PageMail } from "./document";

export function isTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export { QueryPrintRefusedError, queryPrintRefusal } from "./queryPrintRefusal";
import { queryPrintRefusal } from "./queryPrintRefusal";
import { dropDisplayedFor } from "./seen/displayed";
import { fileConsentAsk, type FileLinkCall, type FilePurpose } from "./fileConsentWire";

/** Commands whose timing would only describe the diagnostics channel. */
const DIAGNOSTIC_COMMANDS = new Set([
  "debug_info", "debug_log", "diagnostic_ipc_event", "diagnostic_frontend_event", "diagnostic_report", "clear_diagnostics",
  "save_diagnostic_report", "diagnostic_session_active", "diagnostic_timing_event",
]);
/** GH #623: the page-load commands whose every call is timed (and, apart, the calls
 *  made soon after a focus return). A closed list, so no argument or free text can
 *  become a timing name (I-5); the Rust side registers the same names. */
const TIMED_COMMANDS: ReadonlySet<string> = new Set([
  "get_page", "get_page_by_path", "get_backlinks", "journal_feed_page", "page_inventory", "search",
]);
/** A command still running after this long is recorded as `slow`. */
const SLOW_IPC_MS = 500;

function graphOpenFailure(error: unknown): never {
  if (errorFamily(error) === "graph-app-owner") throw new Error(t("graph-open-other-app"));
  throw error;
}

type CommandName = ByHandCommand | keyof Commands;
type OneName<K, All = K> = K extends unknown ? ([All] extends [K] ? true : false) : never;
type WireArg<T> = T extends unknown[] ? Readonly<T> : T;
type WireArgs<T> = { [P in keyof T]: WireArg<T[P]> };
/** Wire values accepted by the window transport. It reads arrays without mutating them. */
export type IpcPayload<K extends keyof Commands> = WireArgs<Commands[K]["args"]>;
/** Arguments for one typed IPC command, with the optional graph-binding lease. */
export type IpcCallArgs<K extends keyof Commands> = OneName<K> extends true
  ? ({} extends IpcPayload<K> ? [args?: IpcPayload<K>, bindingGeneration?: number] : [args: IpcPayload<K>, bindingGeneration?: number])
  : [never];

/** A generated native call passed to a module that owns its request flow. */
export type TypedCall = <K extends keyof Commands>(cmd: K, ...args: IpcCallArgs<K>) => Promise<Commands[K]["result"]>;

class TauriBackend extends NativePassThrough implements Backend {
  private invoke!: {
    <K extends keyof Commands>(cmd: K, args: IpcPayload<K>): Promise<Commands[K]["result"]>;
    <T, K extends CommandName = ByHandCommand>(cmd: K, args?: Record<string, unknown>): Promise<T>;
  };
  private convertFileSrc!: (path: string, protocol?: string) => string;
  private ready: Promise<void>;
  private bindingGeneration = 0;
  private ipcDiagnosticsUnavailable = false;
  private readonly ordered = orderedLane();
  /** Issue order of lane searches. The native handlers reach their lane in
   *  scheduler order, so a keystroke's older search can land after the newer
   *  and cancel it; the lane keeps the highest order and refuses an older one.
   *  Seeded from the clock so a reloaded WebView never restarts below a
   *  request the native side still holds. */
  private laneSeq = Date.now() * 1000;

  constructor() {
    super();
    this.ready = import("@tauri-apps/api/core").then((m) => {
      this.invoke = m.invoke;
      this.convertFileSrc = m.convertFileSrc;
    });
  }

  graphBindingGeneration() { return this.bindingGeneration; }

  protected call<K extends keyof Commands>(cmd: K, ...args: IpcCallArgs<K>): Promise<Commands[K]["result"]>;
  protected call<T>(cmd: ByHandCommand, args?: Record<string, unknown>, bindingGeneration?: number): Promise<T>;
  protected call<T>(cmd: CommandName, args?: Record<string, unknown>, bindingGeneration?: number): Promise<T> {
    return this.dispatch<T>(cmd, args, bindingGeneration);
  }

  /** R3: write commands keep their call order (src/orderedWrites.ts). A
   *  refresh read is counted until it settles (src/refreshReads.ts). */
  private dispatch<T>(cmd: CommandName, args?: Record<string, unknown>, bindingGeneration = this.bindingGeneration): Promise<T> {
    const issued = this.ordered(cmd, () => this.issue<T>(cmd, args, bindingGeneration));
    return REFRESH_READ_COMMANDS.has(cmd) ? trackRefreshRead(issued) : issued;
  }

  private async issue<T>(cmd: CommandName, args: Record<string, unknown> | undefined, bindingGeneration: number): Promise<T> {
    await this.ready;
    const leasedArgs = bindingGeneration
      ? { ...(args ?? {}), bindingGeneration }
      : args;
    if (DIAGNOSTIC_COMMANDS.has(cmd)) return this.invoke<T, CommandName>(cmd, leasedArgs);
    const started = performance.now();
    let slow = false;
    let settleSlow: (() => void) | undefined;
    const slowTimer = setTimeout(() => {
      slow = true;
      settleSlow = markCommandSlow(started);
      this.reportIpcPhase(cmd, "slow", started);
    }, SLOW_IPC_MS);
    try {
      const result = await this.invoke<T, CommandName>(cmd, leasedArgs);
      if (slow) this.reportIpcPhase(cmd, "completed", started);
      this.reportCommandTiming(cmd, started);
      return result;
    } catch (error) {
      // tine#985: an outside-file Ask is an answer, not a failure: a slow one
      // completes like any slow command; no failure report, no path logged.
      const ask = fileConsentAsk(error);
      if (ask) {
        if (slow) this.reportIpcPhase(cmd, "completed", started);
        throw ask;
      }
      this.reportIpcPhase(cmd, "failed", started);
      dbg(`command ${cmd} failed: ${String(error)}`); // opt-in --debug log only (GH #594)
      // A write refused because config.edn could not be read arrives as a wire
      // family plus the read error. Every caller prints the rejection as it
      // prints any other (a string, as Tauri rejects), so it carries the sentence
      // the open-time notice gives, not the raw read error.
      const family = errorFamily(error);
      if (family === "title-identity") throw t("page-rename-title-identity");
      if (family === "missing-native-name-range") throw t("page-merge-missing-name-range");
      if (family === "alias-owner") throw t("page-merge-alias-owner");
      throw family === "config-unreadable" ? configUnreadableText(error) : error;
    } finally {
      clearTimeout(slowTimer);
      settleSlow?.();
    }
  }

  /** GH #343: tell the flight recorder a command was slow, completed after
   *  being slow, or failed — its registered name and duration only. A failed
   *  report stops further reports for this run (the recorder is unavailable). */
  private reportIpcPhase(command: string, phase: "slow" | "completed" | "failed", started: number) {
    if (this.ipcDiagnosticsUnavailable) return;
    const elapsedMs = Math.max(0, Math.round(performance.now() - started));
    void this.invoke("diagnostic_ipc_event", { command, phase, elapsedMs }).catch(() => {
      this.ipcDiagnosticsUnavailable = true;
    });
  }

  /** GH #623: count every call of a page-load command (not only slow ones),
   *  and apart those made soon after a focus return. Numbers only. */
  private reportCommandTiming(cmd: string, started: number) {
    if (!TIMED_COMMANDS.has(cmd)) return;
    const names = timingNamesForCommand(cmd);
    for (const name of names) this.diagnosticTimingEvent(name, performance.now() - started);
  }

  diagnosticTimingEvent(name: string, elapsedMs: number): Promise<void> {
    if (this.ipcDiagnosticsUnavailable) return Promise.resolve();
    return this.invoke("diagnostic_timing_event", { name, elapsedMs: Math.max(0, Math.round(elapsedMs)) }).catch(() => {
      this.ipcDiagnosticsUnavailable = true;
    });
  }

  private assetCall<K extends keyof Commands>(cmd: K, args: IpcCallArgs<K>[0], bindingGeneration: number): Promise<Commands[K]["result"]>;
  private assetCall<T>(cmd: ByHandCommand, args: Record<string, unknown> | undefined, bindingGeneration: number): Promise<T>;
  private assetCall<T>(cmd: CommandName, args: Record<string, unknown> | undefined, bindingGeneration: number): Promise<T> {
    if (!Number.isSafeInteger(bindingGeneration) || bindingGeneration <= 0)
      return Promise.reject(new Error("missing-graph-binding"));
    return this.dispatch<T>(cmd, args, bindingGeneration);
  }

  async loadGraph(path: string, options?: { relocatedFrom: string }) {
    const result = await this.call("load_graph", { path, relocatedFrom: options?.relocatedFrom }).catch(graphOpenFailure);
    if (result.kind !== "focused_existing") this.bindingGeneration = result.binding_generation;
    return result;
  }
  openGraphWindow(path: string) {
    return this.call("open_graph_window", { path }).catch(graphOpenFailure);
  }
  readonly tineLinks = nativeTineLinks(this.call.bind(this), (cb) => this.on<void>("tine-link-pending", cb));
  async bindCaptureGraph() {
    const result = await this.call("capture_graph_binding");
    this.bindingGeneration = result.binding_generation;
    return result.meta;
  }
  installPlugin(manifestJson: string, wasm: Uint8Array) {
    return this.call("install_plugin", {
      manifestJson,
      wasmB64: bytesToBase64(wasm),
    });
  }
  async readPluginEntry(id: string, version: string) {
    const buffer = await this.call<ArrayBuffer>("read_plugin_entry", { id, version });
    return new Uint8Array(buffer);
  }
  gitInitGraph(remoteUrl?: string) { return this.call("git_init_graph", { remoteUrl: remoteUrl || null }); }
  journalFeedPage(limit: number, beforeDay: number | null, waitForReferences = false, throughDay: number | null = null) {
    return this.call("journal_feed_page", { limit, beforeDay, waitForReferences, throughDay });
  }
  pageOpen(session: number, id: number, page: Parameters<Backend["pageOpen"]>[2]) {
    const generation = this.bindingGeneration;
    // PERF-FIXES D3: opens issued back to back (a carry-over's sources) share
    // one `page_open` call, still in id order and in their lane place.
    return this.ordered.joined(`page_open:${session}:${generation}`, { id, page }, async (items): Promise<(OpenReply | AliasOpenRefusal)[]> => {
      const paths = await Promise.all(items.map(async ({ page }): Promise<string | AliasOpenRefusal> => {
        if (page.path !== null) return page.path;
        const resolved = await this.issue<Commands["resolve_page"]["result"]>("resolve_page", { name: page.name, kind: page.kind } satisfies IpcPayload<"resolve_page">, generation);
        return resolved.kind === "alias" ? { reason: "alias", owners: resolved.owners } : resolved.id;
      }));
      const sent = items.flatMap<OpenPage>(({ id, page }, i) => {
        const path = paths[i];
        return typeof path === "string" ? [{ id, path, name: page.name, proposal_day: page.proposalDay }] : [];
      });
      const answers = sent.length ? await this.issue<Commands["page_open"]["result"]>("page_open", { session, pages: sent } satisfies IpcPayload<"page_open">, generation) : [];
      let next = 0;
      return paths.map((path) => typeof path === "string" ? answers[next++] : path);
    });
  }
  pageDelete(session: number, name: string, kind: PageKind, expectedPath: string | null) {
    dropDisplayedFor({ name }); // the backend drops the page's seen record; a mark on leave would recreate it
    return this.call("page_delete", { session, name, kind, expectedPath });
  }
  pageDeleteFile(session: number, path: string, baseRev: string) {
    dropDisplayedFor({ path }); // the name lives on in its other files
    return this.call("page_delete_file", { session, path, baseRev });
  }
  onPageMail(cb: (mail: PageMail) => void) { return this.on("page-mail", cb); }
  onGraphOpenWaiting(cb: (saving: string) => void) { return this.on("graph-open-waiting", cb); }
  onGraphOpenOwnerWaiting(cb: (progress: string) => void) { return this.on("graph-open-owner-waiting", cb); }
  copyGuideIntoGraph(title: string) {
    return this.call("copy_guide_into_graph", { title });
  }
  registerUnlinkedReference(subscription: string, target: string | null, bindingGeneration: number) {
    return this.call("register_unlinked_reference", { subscription, target }, bindingGeneration);
  }
  registerQuerySubscription(subscription: string, request: QuerySubscription | null, bindingGeneration: number) {
    return this.call("register_query_subscription", { subscription, request }, bindingGeneration);
  }
  renamePage(old: string, next: string, _kind: "rename-page", expectedPath?: string, mergeInto?: string, unsavedPaths?: string[], saveFirst?: string) {
    dropDisplayedFor({ name: old });
    if (mergeInto) dropDisplayedFor({ name: mergeInto });
    return this.call("rename_page", { old, new: next, expectedPath, mergeInto, unsavedPaths, saveFirst });
  }
  publishLive(destination: string, name: string, allPages: boolean, sheets: SheetExport[], includeComments = true) {
    return this.call("publish_live", { destination, name, allPages, sheets, includeComments });
  }
  quickShareDelete(target: { shareId: string } | { gistId: string }) {
    return this.call("quick_share_delete", {
      shareId: "shareId" in target ? target.shareId : null, gistId: "gistId" in target ? target.gistId : null });
  }
  sheetExportInputs(pages?: string[], scope?: SheetScope) {
    return this.call("sheet_export_inputs", { pages: pages ?? null, scope: scope ?? null });
  }
  parseQuery(text: string, dialect: QueryTextDialect, blockProperties?: [string, string][]) {
    return this.call("query_parse", { text, dialect, blockProperties });
  }
  printQuery(query: Query, view: ViewSettings, dialect: QueryPrintDialect, preserveForm = false) {
    return this.call("query_print", { query, view, dialect, preserveForm }).catch((error: unknown) => {
      throw queryPrintRefusal(error) ?? error;
    });
  }
  setFavorites(names: string[], page: string | null = null) {
    return this.call("set_favorites", { names, page });
  }
  setJournalTitleFormat(format: string) {
    return this.call("set_journal_title_format", { format });
  }
  openExternal(url: string, confirmedScheme?: string, file?: FileLinkCall) {
    const args = { url, confirmedScheme: confirmedScheme ?? null, purpose: file?.purpose ?? null, show: file?.show ?? null };
    return file ? this.call("open_external", args, file.bindingGeneration) : this.call("open_external", args);
  }
  openAsset(name: string, bindingGeneration: number) {
    return this.assetCall("open_asset", { name }, bindingGeneration);
  }
  openGraphFile(path: string, bindingGeneration: number, purpose: FilePurpose) {
    return this.assetCall("open_graph_file", { path, purpose }, bindingGeneration);
  }
  openPageFile(name: string, kind: IpcPayload<"open_page_file">["kind"], path: string | undefined, reveal: boolean) {
    return this.call("open_page_file", { name, kind, path: path || null, reveal });
  }
  editAssetExternal(name: string, command: string, bindingGeneration: number) {
    return this.assetCall("edit_asset_external", { name, command }, bindingGeneration);
  }
  trashAsset(name: string, bindingGeneration: number) {
    return this.assetCall("trash_asset", { name }, bindingGeneration);
  }
  search(query: string, limit: number, lane?: string) {
    return this.call("search", { query, limit, lane, laneSeq: ++this.laneSeq });
  }
  async runGraphSearch(source: string, pageLimit: number, blockLimit: number, lane = "graph-search", explain = false, scope?: QueryPageScope, pageMatchScope?: FriendlyPageMatchScope, views?: { page: ViewSettings; block: ViewSettings }, transliteration = false) {
    const { rev, answer } = await this.call("run_graph_search", { source, pageLimit, blockLimit, lane, laneSeq: ++this.laneSeq, explain, scope: scope ?? null, pageMatchScope: pageMatchScope ?? null, pageView: views?.page ?? null, blockView: views?.block ?? null, transliteration });
    return {
      rev, answer: { ...answer, has_more: answer.has_more ?? { pages: false, blocks: false } },
    };
  }
  quickSwitch(query: string, limit: number, editor?: { pageName: string; blockId: string; originalRaw: string; session?: string }, transliteration = false) {
    return this.call("quick_switch", { query, limit, editorPageName: editor?.pageName, editorBlockId: editor?.blockId, editorOriginalRaw: editor?.originalRaw, editorSession: editor?.session, transliteration });
  }
  captureQuickSwitch(query: string, limit: number, transliteration = false) {
    return this.call("capture_quick_switch", { query, limit, transliteration });
  }
  listTemplates(name?: string) {
    return this.call("list_templates", name === undefined ? undefined : { name });
  }
  async readAsset(name: string, maxBytes: number) {
    // read_asset now returns raw bytes (tauri::ipc::Response) → an ArrayBuffer,
    // not a JSON number[] — far cheaper for large PDFs/images.
    const buf = await this.call<ArrayBuffer>("read_asset", { name, maxBytes });
    return new Uint8Array(buf);
  }
  async pdfAssetSource(name: string, maxBytes: number, bindingGeneration: number) {
    const info = await this.assetCall("stat_asset", { name, maxBytes }, bindingGeneration);
    return { length: info.length, read: async (begin: number, end: number) => new Uint8Array(
      await this.assetCall<ArrayBuffer>("read_asset_range", { name, maxBytes, begin, end, version: info.version }, bindingGeneration)) };
  }
  async readExternalPdf(url: string, bindingGeneration: number, purpose: FilePurpose) {
    return new Uint8Array(await this.assetCall<ArrayBuffer>("read_external_pdf", { url, purpose }, bindingGeneration));
  }
  async streamAsset(name: string) {
    const path = await this.call("stream_asset_path", { name });
    return this.convertFileSrc(path, "tine-media");
  }
  async readLocalImage(path: string) {
    const buf = await this.call<ArrayBuffer>("read_local_image", { path });
    return new Uint8Array(buf);
  }
  saveAsset(name: string, bytes: Uint8Array, bindingGeneration: number) {
    if (bytes.byteLength > ASSET_INGRESS_MAX_BYTES) return Promise.reject(new Error("asset exceeds 64 MiB ingress limit"));
    return this.assetCall("save_asset", { name, bytesB64: bytesToBase64(bytes) }, bindingGeneration);
  }
  async readClipboardImage(): Promise<Uint8Array | null> {
    try {
      if (await this.appPlatform() === "android") {
        const buf = await this.call<ArrayBuffer>("read_android_clipboard_image");
        const bytes = new Uint8Array(buf);
        return bytes.length ? bytes : null;
      }
      const { readImage } = await import("@tauri-apps/plugin-clipboard-manager");
      const img = await readImage();
      return await clipboardImageToPng(img);
    } catch {
      return null; // no image in clipboard, or plugin unavailable
    }
  }
  emptyAssetTrash(bindingGeneration: number) {
    return this.assetCall("empty_asset_trash", undefined, bindingGeneration);
  }
  trashJournalFile(name: string) {
    return this.call("trash_journal_file", { name });
  }
  async getPageByPath(path: string, source?: (value: Commands["get_page_by_path"]["result"]["source"]) => void) {
    const answer = await this.call("get_page_by_path", { path });
    source?.(answer.source);
    return answer.page;
  }
  mergePages(src: string, dst: string, _kinds?: EditKinds, saveFirst?: string) {
    dropDisplayedFor({ name: src });
    dropDisplayedFor({ name: dst });
    return this.call("merge_pages", { src, dst, saveFirst });
  }
  mergeDuplicateJournalDay(canonical: string, stray: string, _kinds?: EditKinds, saveFirst?: string) {
    dropDisplayedFor({ name: stray });
    dropDisplayedFor({ name: canonical });
    return this.call("merge_duplicate_journal_day", { canonical, stray, saveFirst });
  }
  renameFileToPage(path: string, newName: string) {
    dropDisplayedFor({ path });
    return this.call("rename_file_to_page", { path, newName });
  }
  resolveSyncConflict(
    winner: string,
    conflict: string,
    decisions: Record<string, MergeDecision>,
    baseRev: string,
    conflictRev: string,
    _kinds: EditKinds,
    preChoice?: "mine" | "theirs" | "union",
    mergeBaseRev?: string
  ) {
    return this.call("resolve_sync_conflict", {
      winner,
      conflict,
      decisions,
      baseRev,
      conflictRev,
      mergeBaseRev: mergeBaseRev ?? null,
      preChoice: preChoice ?? "union",
    });
  }
  resolveDuplicateJournalDay(
    canonical: string,
    stray: string,
    decisions: Record<string, MergeDecision>,
    baseRev: string,
    strayRev: string,
    _kinds: EditKinds,
    preChoice?: "mine" | "theirs" | "union"
  ) {
    return this.call("resolve_duplicate_journal_day", {
      canonical, stray, decisions, baseRev, strayRev, preChoice: preChoice ?? "union",
    });
  }
  trashSyncConflict(conflict: string) {
    return this.call("trash_sync_conflict", { conflict });
  }
  resolveVcsMarkerConflict(
    path: string,
    decisions: Record<string, MergeDecision>,
    baseRev: string,
    _kinds: EditKinds,
    preChoice?: "mine" | "theirs" | "union"
  ) {
    return this.call("resolve_vcs_marker_conflict", { path, decisions, baseRev, preChoice: preChoice ?? "union" });
  }
  async onConflictsChanged(cb: () => void): Promise<() => void> {
    const { listen } = await import("@tauri-apps/api/event");
    return listen("conflicts-changed", () => cb());
  }
  importAsset(path: string, name: string | undefined, bindingGeneration: number) {
    return this.assetCall("import_asset", { path, name }, bindingGeneration);
  }
  captureImportAsset(path: string, name: string | undefined, bindingGeneration: number) {
    return this.assetCall("capture_import_asset", { path, name }, bindingGeneration);
  }
  captureSaveAsset(name: string, bytes: Uint8Array, bindingGeneration: number) {
    if (bytes.byteLength > ASSET_INGRESS_MAX_BYTES) return Promise.reject(new Error("asset exceeds 64 MiB ingress limit"));
    return this.assetCall("capture_save_asset", { name, bytesB64: bytesToBase64(bytes) }, bindingGeneration);
  }
  importNativeCapture(path: string, name: string, bindingGeneration: number, graphRoot?: string) {
    return this.assetCall("import_native_capture", { path, name, graphRoot }, bindingGeneration);
  }
  async confirm(message: string, options: ConfirmOptions): Promise<boolean> {
    const { ask } = await import("@tauri-apps/plugin-dialog");
    return ask(message, { title: options.title ?? t("backend-backend-tine"), kind: "warning", okLabel: options.okLabel, cancelLabel: options.cancelLabel });
  }
  async pickFolder(title?: string, defaultPath?: string): Promise<string | null> {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const res = await open({ directory: true, multiple: false, title: title ?? t("backend-backend-open-graph-folder"), defaultPath });
    return typeof res === "string" ? res : null;
  }
  prepareGraphFolder(path: string): Promise<PreparedGraphFolder> {
    return this.call<PreparedGraphFolder>("prepare_graph_folder", { path });
  }
  async pickFile(): Promise<string | null> {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const res = await open({ multiple: false, title: t("backend-backend-choose-a-file") });
    return typeof res === "string" ? res : null;
  }
  async writeText(text: string): Promise<void> {
    try {
      const { writeText } = await import("@tauri-apps/plugin-clipboard-manager");
      await writeText(text);
    } catch {
      await navigator.clipboard.writeText(text);
    }
  }
  async writeRich(text: string, html: string): Promise<void> {
    // Multi-flavor (text/plain + text/html) ONLY where the async Clipboard API +
    // ClipboardItem exist in a secure context — so a WebKitGTK build lacking them
    // safely uses the reliable text/plain path below (never a regression). Any
    // failure also falls through to text/plain.
    try {
      if (
        typeof window !== "undefined" &&
        window.isSecureContext &&
        typeof ClipboardItem !== "undefined" &&
        navigator.clipboard?.write
      ) {
        await navigator.clipboard.write([
          new ClipboardItem({
            "text/plain": new Blob([text], { type: "text/plain" }),
            "text/html": new Blob([html], { type: "text/html" }),
          }),
        ]);
        return;
      }
    } catch {
      // fall through to the reliable text/plain path
    }
    await this.writeText(text);
  }
  async copyAssetFileToClipboard(name: string) {
    const generation = this.bindingGeneration;
    const platform = await this.appPlatform();
    if (platform === "android" || platform === "ios") return false;
    await this.assetCall("copy_asset_file_to_clipboard", { name }, generation);
    return true;
  }
  async copyImageToClipboard(bytes: Uint8Array): Promise<void> {
    if (bytes.byteLength > ASSET_INGRESS_MAX_BYTES) throw new Error("image exceeds 64 MiB clipboard limit");
    // Binary InvokeBody avoids base64, JSON and a large UI-thread string build.
    await this.ready;
    const { invoke } = await import("@tauri-apps/api/core");
    if (await this.appPlatform() === "android") {
      return invoke<void>("copy_image_to_clipboard", { bytesB64: bytesToBase64(bytes) });
    }
    return invoke<void>("copy_image_to_clipboard", bytes);
  }
  openPdf(pdf: string, label: string, bindingGeneration: number) {
    return this.assetCall("open_pdf", { pdf, label }, bindingGeneration);
  }
  writeHighlights(pdf: string, label: string, highlights: Highlight[], baseHighlights: Highlight[], _kind: "replace-page", bindingGeneration: number) {
    return this.assetCall("write_highlights", { pdf, label, highlights, baseHighlights }, bindingGeneration);
  }
  savePdfAreaImage(pdf: string, page: number, id: string, stamp: number, bytes: Uint8Array, bindingGeneration: number) {
    if (bytes.byteLength > ASSET_INGRESS_MAX_BYTES) return Promise.reject(new Error("PDF area image exceeds 64 MiB ingress limit"));
    return this.assetCall("save_pdf_area_image", {
      pdf,
      page,
      id,
      stamp,
      bytesB64: bytesToBase64(bytes),
    }, bindingGeneration);
  }
  rollbackPdfAreaImage(pdf: string, page: number, id: string, stamp: number, bindingGeneration: number) {
    return this.assetCall("rollback_pdf_area_image", { pdf, page, id, stamp }, bindingGeneration);
  }
  private async on<T>(event: string, cb: (payload: T) => void): Promise<() => void> {
    return (await import("@tauri-apps/api/event")).listen<T>(event, (e) => cb(e.payload));
  }
  onGraphChanged(cb: (c: GraphChange) => void) { return this.on("graph-changed", cb); }
  onOwnerFlushRequest(cb: (request: { id: number; page: string; all?: boolean; binding_generation: number }) => void) { return this.on("owner-flush-request", cb); }
  onOwnerPageRenamed(cb: (rename: import("./types").OwnerPageRename) => void) { return this.on("owner-page-renamed", cb); }
  onGraphChangedBulk(cb: (bulk: { changes: GraphChange[]; binding_generation?: number; answers?: GraphAnswersChange | null }) => void) { return this.on("graph-changed-bulk", cb); }
  async onGraphWatchStatus(cb: (status: { refused: boolean; message: string; binding_generation?: number }) => void) {
    const [a, b] = await Promise.all([true, false].map((refused) => this.on<{ message: string }>(`graph-watch-${refused ? "refused" : "restored"}`, (p) => cb({ ...p, refused }))));
    return () => { a(); b(); };
  }
  onGraphRescanComplete(cb: (sequence: number) => void) { return this.on("graph-rescan-complete", cb); }
  rescanGraphNow(rebuild?: boolean) { return this.call("rescan_graph_now", rebuild ? { rebuild: true } : undefined); }
  onAssetChanged(cb: (batch: AssetChangedBatch) => void) { return this.on("asset-changed", cb); }
  onGraphConfigChanged(cb: (change: GraphConfigChange) => void) { return this.on("graph-config-changed", cb); }
  onCustomCssChanged(cb: (change: CustomCssChange) => void) { return this.on("graph-custom-css-changed", cb); }
  restoreBackup(id: string, _kind: "replace-page", consumedLastId: number) {
    return this.call(
      "restore_backup", { id, consumedLastId });
  }
  diagnosticReport(buildCommit: string, buildTime: string) {
    return this.call("diagnostic_report", { buildCommit, buildTime, renderer: renderStallSnapshot() });
  }
  saveDiagnosticReport(buildCommit: string, buildTime: string) {
    return this.call("save_diagnostic_report", { buildCommit, buildTime, renderer: renderStallSnapshot() });
  }
  clearDiagnostics() {
    clearRenderStalls();
    return this.call("clear_diagnostics");
  }
  onGraphVerificationProgress(cb: (progress: GraphVerificationProgress) => void) { return this.on("graph-verification-progress", cb); }
  diagnosticFrontendEvent(kind: DiagnosticFrontendKind, fields: DiagnosticFrontendFields = {}) {
    return this.call("diagnostic_frontend_event", { kind, ...fields });
  }
}

let _backend: Backend | null = null;

export function backend(): Backend {
  if (!_backend) {
    _backend = isTauri() ? new TauriBackend() : isPublishedExport() ? publishedBackend() : browserMockBackend();
  }
  return _backend;
}
