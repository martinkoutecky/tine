import { t } from "../i18n";
import { configUnreadableText, errorFamily } from "../errorFamily";
// Backend abstraction. In the Tauri app we call Rust via `invoke`. In a plain
// browser (Vite dev / Playwright screenshots) we fall back to an in-memory mock
// seeded from a fixture graph, so the whole UI is exercisable without the shell.

import { markCommandSlow } from "./slowBackend";
import { renderStallSnapshot, clearRenderStalls } from "../renderStalls";
import { orderedLane } from "./orderedWrites";
import { trackRefreshRead } from "./refreshReads";
import { timingNamesForCommand } from "../focusTiming";
import type {
  Commands, DiagnosticFrontendKind, Events, GraphAccessInspection, GraphFolderPickResult,
  Highlight, IpcCallArgs, IpcPayload, JsonCommand, LoadGraphResult as NativeLoadGraphResult,
  MediaCaptureResult, OpenPage, OpenReply, PageEntry as NativePageEntry, PrintDialect as QueryPrintDialect,
  Query, QueryPageScope, QuerySubscription, QueryTextDialect, RestoreReply, SheetExport, SheetScope,
  ViewSettings, FriendlyPageMatchScope,
} from "./ipc.gen";
import { COMMAND_POLICY, NativePassThrough } from "./ipc.gen";
import type { GraphMeta, MergeDecision, PageDto, PageEntry, PageKind, WindowRead } from "../types";
import { dbg } from "../debug";
import type { EditKinds } from "../editKind";

import { nativeTineLinks, type NativeTineLinks } from "../nativeTineLinks";
import { CLIPBOARD_BYTE_LIMIT_ERROR } from "./clipboardImage";
import { ASSET_INGRESS_MAX_BYTES, ASSET_INGRESS_MAX_MIB } from "./wasm/lsdoc_wasm_bytes";
import type { PdfAssetSource } from ".";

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

export type { BackupInfo, DebugInfo, DiagnosticFrontendKind, DiagnosticReport, DiscardReason, GpuEnv, InstalledPluginRecord, IpcCallArgs, IpcPayload, PluginRegistryCacheEnvelope, PluginRegistryCacheLoad, TypedCall } from "./ipc.gen";
export type DiagnosticFrontendFields = Omit<Commands["diagnostic_frontend_event"]["args"], "kind">;

/** What a native confirmation shows: the action it offers and the way back. */
export interface ConfirmOptions {
  title?: string;
  /** Names the action ("Move to trash"), never "Yes"/"OK". */
  okLabel: string;
  /** The way back ("Cancel", "Go back", "Keep editing"). */
  cancelLabel: string;
}

/** A property-completion facet request (see `queryFacets`). */
export type FacetScope = { keys: true } | { key: string };

/** A window target before the facade resolves its path and batches the open. */
export type OpenTarget = Pick<OpenPage, "name"> & {
  kind: PageKind;
  path: OpenPage["path"] | null;
  proposalDay?: NonNullable<OpenPage["proposal_day"]>;
};

/** An alias refused by the window before it issues an open. */
export type AliasOpenRefusal = { reason: "alias"; owners: string[] };

type MergePreChoice = "mine" | "theirs" | "union";
type MockPickerCancellation = { status: "cancelled"; path?: undefined; ext?: undefined };
type WithUnavailable<T> = T | ({ available: false } & Partial<Record<Exclude<keyof T, "available">, never>>);
type Loaded = Extract<NativeLoadGraphResult, { kind: "loaded" }>;
type BrowserLoadGraph = Omit<Loaded, "meta" | "draft_status" | "published_rev" | "config_problem">
  & { meta: GraphMeta } & Partial<Pick<Loaded, "draft_status" | "published_rev" | "config_problem">>;
type BrowserGraphAccess = Pick<GraphAccessInspection, "graph_root" | "external_assets_path" | "approved" | "same_graph">
  & Partial<GraphAccessInspection>;
export type LoadGraphResult = NativeLoadGraphResult | BrowserLoadGraph;
export type GitAutocommitStatus = WithUnavailable<Commands["git_autocommit_status"]["result"]>;
type WatchStatus = Events["graph-watch-refused"];
type WindowWatchStatus = Omit<WatchStatus, "binding_generation">
  & Partial<Pick<WatchStatus, "binding_generation">> & { refused: boolean };

export function isTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export { QueryPrintRefusedError, queryPrintRefusal } from "./queryPrintRefusal";
import { queryPrintRefusal } from "./queryPrintRefusal";
import { dropDisplayedFor } from "../seen/displayed";
import { fileConsentAsk, type FileLinkCall, type FilePurpose } from "../fileConsentWire";

/** A command still running after this long is recorded as `slow`. */
const SLOW_IPC_MS = 500;

function graphOpenFailure(error: unknown): never {
  if (errorFamily(error) === "graph-app-owner") throw new Error(t("graph-open-other-app"));
  throw error;
}

type CoreModule = typeof import("@tauri-apps/api/core");
let corePromise: Promise<CoreModule> | undefined;
let cachedInvoke: CoreModule["invoke"] | undefined;

function loadCore(): Promise<CoreModule> {
  return (corePromise ??= import("@tauri-apps/api/core").then((mod) => {
    cachedInvoke = mod.invoke;
    return mod;
  }));
}

/** Typed native IPC for shell/lifecycle commands outside `Backend`. */
export async function invokeNative<K extends JsonCommand>(cmd: K, ...args: IpcCallArgs<K>): Promise<Commands[K]["result"]> {
  const { invoke } = await loadCore();
  const [payload, bindingGeneration] = args;
  const sent = bindingGeneration ? { ...(payload ?? {}), bindingGeneration } : payload;
  return sent === undefined ? invoke<Commands[K]["result"]>(cmd) : invoke<Commands[K]["result"]>(cmd, sent as Record<string, unknown>);
}

/** Synchronous dispatch once `@tauri-apps/api/core` is cached (workspace open milestones before `window.open`). */
export function invokeNativeIfReady<K extends JsonCommand>(cmd: K, payload: IpcPayload<K>): Promise<Commands[K]["result"]> | undefined {
  return cachedInvoke?.<Commands[K]["result"]>(cmd, payload as Record<string, unknown>);
}

/** Subscribe to Android's native `safe-back` plugin event through the shared core door. */
export async function subscribeAndroidSafeBack(handler: (payload: { canGoBack: boolean }) => void) {
  const { addPluginListener } = await loadCore();
  return addPluginListener<{ canGoBack: boolean }>("safe-back", "android-safe-back", handler);
}

const ingressLimitError = (subject: string) => new Error(`${subject} exceeds ${ASSET_INGRESS_MAX_MIB} MiB ingress limit`);

class TauriBackend extends NativePassThrough {
  private invoke!: <K extends keyof Commands>(cmd: K, args?: IpcPayload<K>) => Promise<Commands[K]["result"]>;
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
    this.ready = loadCore().then((m) => {
      this.invoke = m.invoke as TauriBackend["invoke"];
      this.convertFileSrc = m.convertFileSrc;
    });
  }

  graphBindingGeneration() { return this.bindingGeneration; }

  protected call<K extends JsonCommand>(cmd: K, ...args: IpcCallArgs<K>): Promise<Commands[K]["result"]> {
    return this.dispatch(cmd, args[0], args[1]);
  }

  /** R3: write commands keep their call order (src/orderedWrites.ts). A
   *  refresh read is counted until it settles (src/refreshReads.ts). */
  private dispatch<K extends JsonCommand>(cmd: K, args?: IpcPayload<K>, bindingGeneration = this.bindingGeneration): Promise<Commands[K]["result"]> {
    const issued = this.ordered(cmd, () => this.issue(cmd, args, bindingGeneration));
    if (cmd === "list_templates" && args !== undefined) return issued;
    return COMMAND_POLICY.refreshRead.has(cmd) ? trackRefreshRead(issued) : issued;
  }

  private async issue<K extends JsonCommand>(cmd: K, args: IpcPayload<K> | undefined, bindingGeneration: number): Promise<Commands[K]["result"]> {
    await this.ready;
    const leasedArgs = (bindingGeneration
      ? { ...(args ?? {}), bindingGeneration }
      : args) as IpcPayload<K> | undefined;
    if (COMMAND_POLICY.diagnostic.has(cmd)) return this.invoke(cmd, leasedArgs);
    const started = performance.now();
    let slow = false;
    let settleSlow: (() => void) | undefined;
    const slowTimer = setTimeout(() => {
      slow = true;
      settleSlow = markCommandSlow(started);
      this.reportIpcPhase(cmd, "slow", started);
    }, SLOW_IPC_MS);
    try {
      const result = await this.invoke(cmd, leasedArgs);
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
    if (!COMMAND_POLICY.timed.has(cmd)) return;
    const names = timingNamesForCommand(cmd);
    for (const name of names) this.diagnosticTimingEvent(name, performance.now() - started);
  }

  diagnosticTimingEvent(name: string, elapsedMs: number): Promise<void> {
    if (this.ipcDiagnosticsUnavailable) return Promise.resolve();
    return this.invoke("diagnostic_timing_event", { name, elapsedMs: Math.max(0, Math.round(elapsedMs)) }).catch(() => {
      this.ipcDiagnosticsUnavailable = true;
    });
  }

  private assetCall<K extends JsonCommand>(cmd: K, args: IpcCallArgs<K>[0], bindingGeneration: number): Promise<Commands[K]["result"]> {
    if (!Number.isSafeInteger(bindingGeneration) || bindingGeneration <= 0)
      return Promise.reject(new Error("missing-graph-binding"));
    return this.dispatch(cmd, args, bindingGeneration);
  }

  async loadGraph(path: string, options?: { relocatedFrom: string }) {
    const result = await this.call("load_graph", { path, relocatedFrom: options?.relocatedFrom }).catch(graphOpenFailure);
    if (result.kind !== "focused_existing") this.bindingGeneration = result.binding_generation;
    return result;
  }
  openGraphWindow(path: string) {
    return this.call("open_graph_window", { path }).catch(graphOpenFailure);
  }
  readonly tineLinks: NativeTineLinks = nativeTineLinks(this.call.bind(this), (cb) => this.onEvent("tine-link-pending", cb), (call, owner) => listIntake(call, owner));
  async bindCaptureGraph() {
    const result = await this.call("capture_graph_binding");
    this.bindingGeneration = result.binding_generation;
    return result.meta;
  }
  installPlugin(manifestJson: string, wasm: Uint8Array) { return this.call("install_plugin", { manifestJson, wasmB64: bytesToBase64(wasm) }); }
  gitInitGraph(remoteUrl?: string) { return this.call("git_init_graph", { remoteUrl: remoteUrl || null }); }
  journalFeedPage(limit: number, beforeDay: number | null, waitForReferences = false, throughDay: number | null = null) {
    return this.call("journal_feed_page", { limit, beforeDay, waitForReferences, throughDay });
  }
  pageOpen(session: number, id: number, page: OpenTarget) {
    const generation = this.bindingGeneration;
    // PERF-FIXES D3: opens issued back to back (a carry-over's sources) share
    // one `page_open` call, still in id order and in their lane place.
    return this.ordered.joined(`page_open:${session}:${generation}`, { id, page }, async (items): Promise<(OpenReply | AliasOpenRefusal)[]> => {
      const paths = await Promise.all(items.map(async ({ page }): Promise<string | AliasOpenRefusal> => {
        if (page.path !== null) return page.path;
        const resolved = await this.issue("resolve_page", { name: page.name, kind: page.kind }, generation);
        return resolved.kind === "alias" ? { reason: "alias", owners: resolved.owners } : resolved.id;
      }));
      const sent = items.flatMap<OpenPage>(({ id, page }, i) => {
        const path = paths[i];
        return typeof path === "string" ? [{ id, path, name: page.name, proposal_day: page.proposalDay }] : [];
      });
      const answers = sent.length ? await this.issue("page_open", { session, pages: sent }, generation) : [];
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
  copyGuideIntoGraph(title: string, _kind: "replace-page") {
    return this.call("copy_guide_into_graph", { title });
  }
  registerUnlinkedReference(subscription: string, target: string | null, bindingGeneration: number) {
    return this.call("register_unlinked_reference", { subscription, target }, bindingGeneration);
  }
  registerQuerySubscription(subscription: string, request: QuerySubscription | null, bindingGeneration: number) {
    return this.call("register_query_subscription", { subscription, request }, bindingGeneration);
  }
  renamePage(old: string, next: string, _kind: "rename-page", expectedPath?: string, mergeInto?: string, unsavedPaths?: string[], saveFirst?: string, unsavedKeys?: string[]) {
    dropDisplayedFor({ name: old });
    if (mergeInto) dropDisplayedFor({ name: mergeInto });
    return this.call("rename_page", { old, new: next, expectedPath, mergeInto, unsavedPaths, saveFirst, unsavedKeys });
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
  parseQuery(text: string, dialect: QueryTextDialect, blockProperties?: [string, string][], _location?: string) {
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
  setJournalTitleFormat(format: string, _kinds: EditKinds) {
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
  async pdfAssetSource(name: string, maxBytes: number, bindingGeneration: number): Promise<PdfAssetSource> {
    const info = await this.assetCall("stat_asset", { name, maxBytes }, bindingGeneration);
    return { length: info.length, read: async (begin: number, end: number) => new Uint8Array(
      await this.assetCall("read_asset_range", { name, maxBytes, begin, end, version: info.version }, bindingGeneration)) };
  }
  async readExternalPdf(url: string, bindingGeneration: number, purpose: FilePurpose): Promise<Uint8Array> {
    return new Uint8Array(await this.assetCall("read_external_pdf", { url, purpose }, bindingGeneration));
  }
  async streamAsset(name: string) {
    const path = await this.call("stream_asset_path", { name });
    return this.convertFileSrc(path, "tine-media");
  }
  saveAsset(name: string, bytes: Uint8Array, bindingGeneration: number) {
    if (bytes.byteLength > ASSET_INGRESS_MAX_BYTES) return Promise.reject(ingressLimitError("asset"));
    return this.assetCall("save_asset", { name, bytesB64: bytesToBase64(bytes) }, bindingGeneration);
  }
  async readClipboardImage(): Promise<Uint8Array | null> {
    try {
      const bytes = new Uint8Array(await this.call("read_clipboard_image"));
      return bytes.length ? bytes : null;
    } catch {
      return null; // no image in clipboard, or plugin unavailable
    }
  }
  emptyAssetTrash(bindingGeneration: number) {
    return this.assetCall("empty_asset_trash", undefined, bindingGeneration);
  }
  trashJournalFile(name: string, _kind: "delete-page") {
    return this.call("trash_journal_file", { name });
  }
  async getPageByPath(path: string, source?: (value: Commands["get_page_by_path"]["result"]["source"]) => void) {
    const answer = await this.call("get_page_by_path", { path });
    source?.(answer.source);
    return answer.page;
  }
  mergePages(src: string, dst: string, _kinds: EditKinds, saveFirst?: string) {
    dropDisplayedFor({ name: src });
    dropDisplayedFor({ name: dst });
    return this.call("merge_pages", { src, dst, saveFirst });
  }
  mergeDuplicateJournalDay(canonical: string, stray: string, _kinds: EditKinds, saveFirst?: string) {
    dropDisplayedFor({ name: stray });
    dropDisplayedFor({ name: canonical });
    return this.call("merge_duplicate_journal_day", { canonical, stray, saveFirst });
  }
  renameFileToPage(path: string, newName: string, _kind: "rename-page") {
    dropDisplayedFor({ path });
    return this.call("rename_file_to_page", { path, newName });
  }
  resolveSyncConflict(winner: string, conflict: string, decisions: Record<string, MergeDecision>, baseRev: string, conflictRev: string, _kinds: EditKinds, preChoice?: MergePreChoice, mergeBaseRev?: string) {
    return this.call("resolve_sync_conflict", { winner, conflict, decisions, baseRev, conflictRev, mergeBaseRev: mergeBaseRev ?? null, preChoice });
  }
  resolveDuplicateJournalDay(canonical: string, stray: string, decisions: Record<string, MergeDecision>, baseRev: string, strayRev: string, _kinds: EditKinds, preChoice?: MergePreChoice) {
    return this.call("resolve_duplicate_journal_day", { canonical, stray, decisions, baseRev, strayRev, preChoice });
  }
  trashSyncConflict(conflict: string, _kind: "delete-page") {
    return this.call("trash_sync_conflict", { conflict });
  }
  resolveVcsMarkerConflict(path: string, decisions: Record<string, MergeDecision>, baseRev: string, _kinds: EditKinds, preChoice?: MergePreChoice) {
    return this.call("resolve_vcs_marker_conflict", { path, decisions, baseRev, preChoice });
  }
  importAsset(path: string, name: string | undefined, bindingGeneration: number) {
    return this.assetCall("import_asset", { path, name }, bindingGeneration);
  }
  captureImportAsset(path: string, name: string | undefined, bindingGeneration: number) {
    return this.assetCall("capture_import_asset", { path, name }, bindingGeneration);
  }
  captureSaveAsset(name: string, bytes: Uint8Array, bindingGeneration: number) {
    if (bytes.byteLength > ASSET_INGRESS_MAX_BYTES) return Promise.reject(ingressLimitError("asset"));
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
  async copyAssetFileToClipboard(name: IpcPayload<"copy_asset_file_to_clipboard">["name"]) {
    const generation = this.bindingGeneration;
    const platform = await this.appPlatform();
    if (platform === "android" || platform === "ios") return false;
    await this.assetCall("copy_asset_file_to_clipboard", { name }, generation);
    return true;
  }
  async copyImageToClipboard(bytes: Uint8Array): Promise<void> {
    if (bytes.byteLength > ASSET_INGRESS_MAX_BYTES) throw new Error(CLIPBOARD_BYTE_LIMIT_ERROR);
    // Binary InvokeBody avoids base64, JSON and a large UI-thread string build.
    await this.ready;
    if (await this.appPlatform() === "android") {
      return this.invoke("copy_image_to_clipboard", { bytesB64: bytesToBase64(bytes) });
    }
    return this.invoke("copy_image_to_clipboard", bytes);
  }
  openPdf(pdf: string, label: string, bindingGeneration: number) {
    return this.assetCall("open_pdf", { pdf, label }, bindingGeneration);
  }
  writeHighlights(pdf: string, label: string, highlights: Highlight[], baseHighlights: Highlight[], _kind: "replace-page", bindingGeneration: number) {
    return this.assetCall("write_highlights", { pdf, label, highlights, baseHighlights }, bindingGeneration);
  }
  savePdfAreaImage(pdf: string, page: number, id: string, stamp: number, bytes: Uint8Array, bindingGeneration: number) {
    if (bytes.byteLength > ASSET_INGRESS_MAX_BYTES) return Promise.reject(ingressLimitError("PDF area image"));
    return this.assetCall("save_pdf_area_image", { pdf, page, id, stamp, bytesB64: bytesToBase64(bytes) }, bindingGeneration);
  }
  rollbackPdfAreaImage(pdf: string, page: number, id: string, stamp: number, bindingGeneration: number) {
    return this.assetCall("rollback_pdf_area_image", { pdf, page, id, stamp }, bindingGeneration);
  }
  async onGraphWatchStatus(cb: (status: WindowWatchStatus) => void) {
    const [a, b] = await Promise.all([
      this.onEvent("graph-watch-refused", (payload) => cb({ ...payload, refused: true })),
      this.onEvent("graph-watch-restored", (payload) => cb({ ...payload, refused: false })),
    ]);
    return () => { a(); b(); };
  }
  rescanGraphNow(rebuild?: boolean) { return this.call("rescan_graph_now", rebuild ? { rebuild: true } : undefined); }
  restoreBackup(id: string, _kind: "replace-page", consumedLastId: number): Promise<RestoreReply> {
    return this.call("restore_backup", { id, consumedLastId });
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
  diagnosticFrontendEvent(kind: DiagnosticFrontendKind, fields: DiagnosticFrontendFields = {}) {
    return this.call("diagnostic_frontend_event", { kind, ...fields });
  }
}

type OptionalBackendMember =
  | "applyJournalFilenameMigrations" | "deleteOldBackups" | "diagnosticTimingEvent"
  | "listJournalFilenameMigrations" | "nameSnapshot" | "onGraphChangedBulk"
  | "onGraphRescanComplete" | "onGraphWatchStatus" | "onOwnerFlushRequest"
  | "onOwnerPageRenamed" | "orphanDrafts" | "ownerFlushAnswer" | "ownerProtectionStatus"
  | "pdfAssetSource" | "readExternalPdf" | "recoverOrphanDrafts"
  | "registerQuerySubscription" | "registerUnlinkedReference" | "rescanGraphNow"
  | "retryOwnerProtection" | "tineLinks";

type WindowReadMethod =
  | "getBacklinks" | "getBlockReferrers" | "getPage" | "getPageByPath"
  | "getUnlinkedRefs" | "journalDay" | "journalFeedPage" | "listTemplates"
  | "previewBlock" | "resolveBlock" | "resolveBlocks" | "search";

type Submit = Commands["page_submit"]["args"];

/** Window/browser contract overrides where `Backend` intentionally widens returns,
 *  adds write-intent witnesses, or declares browser-only capabilities. */
interface BackendAdaptations {
  inspectGraphAccess(path: string, previous?: string): Promise<BrowserGraphAccess>;
  loadGraph(path: string, options?: { relocatedFrom: string }): Promise<LoadGraphResult>;
  bindCaptureGraph(): Promise<Commands["capture_graph_binding"]["result"]["meta"] | GraphMeta>;
  createGraph(dir: string, name: string): Promise<string | Commands["create_graph"]["result"]>;
  publishedPage?(title: string): Promise<NativePageEntry | null>;
  getPage(name: string, kind?: PageKind): Promise<WindowRead<Commands["get_page"]["result"]>>;
  pageSubmit(session: Submit["session"], id: Submit["id"], key: Submit["key"], dto: Submit["dto"],
    version: Submit["version"], resolve: Required<Submit>["resolve"], kinds: EditKinds): Promise<Commands["page_submit"]["result"]>;
  pageMove(session: number, id: number, source: Commands["page_move"]["args"]["source"],
    receiver: Commands["page_move"]["args"]["receiver"], kinds: EditKinds): Promise<Commands["page_move"]["result"]>;
  queryFacets(scope: FacetScope): Promise<Commands["query_facets"]["result"]>;
  setPreferredWorkflow(workflow: GraphMeta["preferred_workflow"]): Promise<void>;
  setPreferredFormat(format: GraphMeta["preferred_format"]): Promise<void>;
  liveConflictDiff(path: string, page: PageDto, baseRev: string | null): Promise<Commands["live_conflict_diff"]["result"]>;
  mergeLiveConflict(path: string, page: PageDto, conflictRev: string, mergeBaseRev: string | undefined,
    decisions: Record<string, MergeDecision>, preChoice: MergePreChoice): Promise<Commands["merge_live_conflict"]["result"]>;
  captureQuickSwitch(query: string, limit: number, transliteration?: boolean): Promise<Commands["capture_quick_switch"]["result"] | PageEntry[]>;
  pickGraphFolder(): Promise<GraphFolderPickResult | MockPickerCancellation>;
  capturePhoto(): Promise<MediaCaptureResult | MockPickerCancellation>;
  startRecording(): Promise<MediaCaptureResult | MockPickerCancellation>;
  stopRecording(): Promise<MediaCaptureResult | MockPickerCancellation>;
  cancelRecording(): Promise<MediaCaptureResult | MockPickerCancellation>;
  gitAutocommitStatus(): Promise<GitAutocommitStatus>;
  pageIcons(names: string[]): Promise<Commands["page_icons"]["result"]>;
  resolveBlocks(uuids: string[]): Promise<WindowRead<Commands["resolve_blocks"]["result"]>>;
  setAppString(key: string, value: string | null): Promise<void>;
}

type AdaptedNative = {
  -readonly [K in keyof TauriBackend]:
    K extends keyof BackendAdaptations ? BackendAdaptations[K]
    : K extends WindowReadMethod
      ? TauriBackend[K] extends (...args: infer A) => Promise<infer R> ? (...args: A) => Promise<WindowRead<R>> : never
    : TauriBackend[K];
};

/** Single backend contract derived directly from `TauriBackend` + `NativePassThrough`. */
export type Backend =
  Omit<AdaptedNative, OptionalBackendMember>
  & Partial<Pick<AdaptedNative, OptionalBackendMember>>
  & Pick<BackendAdaptations, "publishedPage">;

let _backend: Backend | null = null;
let _browserBackend: (() => Backend) | null = null;

let listIntake: Parameters<typeof nativeTineLinks>[2];
/** The shell installs the browser backend factory (published export or dev mock) once at startup. */
export function installBackend(factory: () => Backend, list: typeof listIntake): void {
  if (_browserBackend) return;
  listIntake = list;
  _browserBackend = factory;
  _backend = null;
}

export function backend(): Backend {
  if (!_backend) {
    const testFactory = (globalThis as Record<symbol, (() => Backend) | undefined>)[Symbol.for("tine.testBrowserBackend")];
    if (isTauri()) _backend = new TauriBackend();
    else if (_browserBackend) _backend = _browserBackend();
    else if (testFactory) _backend = testFactory();
    else throw new Error("No browser backend installed; call installBackend() at startup.");
  }
  return _backend;
}
