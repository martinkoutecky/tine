/** Backend API shared by native, mock and published implementations.
 * Re-exported by backend.ts as the public entry point. */
import type { GraphVerificationProgress } from "./graphVerification";
import type { ExecutionContext, FriendlyPageMatchScope, JournalFilenameMigration, NativePassThrough, PrintDialect as QueryPrintDialect, Query, QueryPageScope, QuerySubscription, QueryTextDialect, ViewSettings } from "./ipc.gen";
import type {
  BacklinkFilterTarget,
  GraphMeta,
  PageDto,
  PageKind,
  PageEntry,
  MergeDecision,
  PrintOpts,
  QueryExportSpec,
  QueryPublicationRequest,
  WindowRead,
} from "./types";
import type { PreparedGraphFolder } from "./backendTypes";
import type { Commands, DiagnosticReport, GitStatus, GpuEnv, GraphAccessInspection, GraphFolderPickResult, Highlight, InstalledPluginRecord, LoadGraphResult as NativeLoadGraphResult, MediaCaptureResult, RestoreReply } from "./ipc.gen";
import type { EditKinds } from "./editKind";
import type { SheetExport, SheetScope } from "./sheet";
import type { NativeTineLinks } from "./nativeTineLinks";
import type { DiagnosticFrontendKind, DiagnosticFrontendFields, GraphChange, AssetChangedBatch, GraphConfigChange, CustomCssChange, GraphAnswersChange } from "./backendTypes";
import type { PageMail } from "./document";
import type { DiskToken, OpenPage, OpenReply, PublishedNeed } from "./ipc.gen";
import type { FileLinkCall, FilePurpose } from "./fileConsentWire";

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

type CommandResult<K extends keyof Commands> = Promise<Commands[K]["result"]>;
type GraphReadResult<K extends keyof Commands> = Promise<WindowRead<Commands[K]["result"]>>;

/** A window target before the facade resolves its path and batches the open. */
export type OpenTarget = Pick<OpenPage, "name"> & {
  kind: PageKind;
  path: OpenPage["path"] | null;
  proposalDay?: NonNullable<OpenPage["proposal_day"]>;
};

/** An alias refused by the window before it issues an open. */
export type AliasOpenRefusal = { reason: "alias"; owners: string[] };

/** The browser mock reports cancellation without a native file response. */
type MockPickerCancellation = { status: "cancelled"; path?: undefined; ext?: undefined };

/** Git status in native windows or the unavailable result from a browser backend. */
export type GitAutocommitStatus = GitStatus | ({ available: false } & Partial<Record<Exclude<keyof GitStatus, "available">, never>>);

type Loaded = Extract<NativeLoadGraphResult, { kind: "loaded" }>;
type BrowserLoadGraph = Omit<Loaded, "meta" | "draft_status" | "published_rev" | "config_problem">
  & { meta: GraphMeta } & Partial<Pick<Loaded, "draft_status" | "published_rev" | "config_problem">>;
type BrowserGraphAccess = Pick<GraphAccessInspection, "graph_root" | "external_assets_path" | "approved">
  & Partial<GraphAccessInspection>;
export type LoadGraphResult = NativeLoadGraphResult | BrowserLoadGraph;

/** Native forwards and the window-specific contract shared with browser backends. */
export interface Backend extends WindowMethods, Omit<NativePassThrough, keyof WindowMethods> {}

interface WindowMethods {
  graphBindingGeneration(): number;
  inspectGraphAccess(path: string): Promise<BrowserGraphAccess>;
  loadGraph(path: string, options?: { relocatedFrom: string }): Promise<LoadGraphResult>;
  /** Native-only, background app-data census after open; never scans the graph. */
  orphanDrafts?: NativePassThrough["orphanDrafts"];
  /** Explicit recovery, with both desktop owner locks and a stopped clean host. */
  recoverOrphanDrafts?: NativePassThrough["recoverOrphanDrafts"];
  openGraphWindow(path: string): CommandResult<"open_graph_window">;
  tineLinks?: NativeTineLinks;
  captureReceipt(id: string, action: "claim" | "saved" | "release" | "forget" | "status", receiptGeneration: number): CommandResult<"capture_receipt">;
  /** Lease the graph selected for this Quick Capture show before issuing
   * graph-scoped reads from its independent WebView, returning its config. */
  bindCaptureGraph(): Promise<GraphMeta>;
  installPlugin(manifestJson: string, wasm: Uint8Array): Promise<InstalledPluginRecord>;
  readPluginEntry(id: string, version: string): Promise<Uint8Array>;
  setSystemBarAppearance(dark: boolean, background?: string): CommandResult<"set_system_bar_appearance">;
  /** Scaffold a brand-new demo graph (onboarding "create new graph"); returns
   *  the created graph's root path to then `loadGraph`. Creates the graph in
   *  the named child of `dir`, reusing only an empty directory. */
  createGraph(dir: string, name: string): Promise<string | Commands["create_graph"]["result"]>;
  gitInitGraph(remoteUrl?: string): Promise<GitStatus>;
  nameSnapshot?: NativePassThrough["nameSnapshot"];
  journalFeedPage(limit: number, beforeDay: number | null, waitForReferences?: boolean, throughDay?: number | null): GraphReadResult<"journal_feed_page">;
  /** Without `kind`, `name` is written text: the owner reads it with no kind (a copied address). */
  getPage(name: string, kind?: NonNullable<Commands["get_page"]["args"]["kind"]>): GraphReadResult<"get_page">;
  /** One ordinal lookup and body read, with bounded path observation on a miss. */
  journalDay(day: number): GraphReadResult<"journal_day">;
  /** A null `path` (no file yet) is resolved with `resolve_page` inside the
   * ordered lane, so the open keeps its place among the window's requests; an
   * alias name is refused client side (`alias`) without a command. */
  pageOpen(session: number, id: number, page: OpenTarget): Promise<OpenReply | AliasOpenRefusal>;
  pageSubmit(session: number, id: number, key: string, dto: PageDto, version: number, resolve: DiskToken | null,
    kinds: EditKinds): CommandResult<"page_submit">;
  pageMove(session: number, id: number, source: Commands["page_move"]["args"]["source"], receiver: Commands["page_move"]["args"]["receiver"],
    kinds: EditKinds): CommandResult<"page_move">;
  /** Delete page `name` through the host. The backend checks the held path
   * (null when the view held no file), refuses twins, and binds the deletion to
   * the bytes it read (GH #620, Q-P2b-5). */
  pageDelete(session: number, name: string, kind: PageKind, expectedPath: string | null): CommandResult<"page_delete">;
  /** Delete exactly the page file `path`, loaded at `baseRev` (GH #978): one of
   * several files claiming one name, which `pageDelete` refuses as ambiguous. A
   * changed revision or a path that is not a page file rejects; the other files
   * are not written. */
  pageDeleteFile(session: number, path: string, baseRev: string): CommandResult<"page_delete_file">;
  /** One bounded wait (≤ 5 s) for these needs to publish; null at the bound. */
  pageWait(session: number, needs: readonly PublishedNeed[], boundMs: number, departure: boolean): CommandResult<"page_wait">;
  pageSaveNow(session: number, keys: readonly string[]): CommandResult<"page_save_now">;
  pageOwed(session: number, paths: readonly string[] | null): CommandResult<"page_owed">;
  /** Desktop semantic lease recovery; absent in browser/mobile backends. */
  ownerProtectionStatus?: NativePassThrough["ownerProtectionStatus"];
  retryOwnerProtection?: NativePassThrough["retryOwnerProtection"];
  onPageMail(cb: (mail: PageMail) => void): Promise<() => void>;
  /** The graph being opened overlaps one that is still saving its pages (F6). */
  onGraphOpenWaiting(cb: (saving: string) => void): Promise<() => void>;
  /** The graph being opened waits for the command line's owner (`tine serve`)
   * to finish and hand it over; each call carries serve's changed progress. */
  onGraphOpenOwnerWaiting(cb: (progress: string) => void): Promise<() => void>;
  /** Copy the bundled Guide into the real graph under `tine-guide/`. */
  copyGuideIntoGraph(title: string, kind: "replace-page"): CommandResult<"copy_guide_into_graph">;
  getBacklinkFilterContext(name: string, targets: BacklinkFilterTarget[]): CommandResult<"get_backlink_filter_context">;
  getBacklinks(name: string): GraphReadResult<"get_backlinks">;
  getUnlinkedRefs(name: string): GraphReadResult<"get_unlinked_refs">;
  registerUnlinkedReference?(subscription: string, target: string | null, bindingGeneration: number): CommandResult<"register_unlinked_reference">;
  registerQuerySubscription?(subscription: string, request: QuerySubscription | null,
    bindingGeneration: number): CommandResult<"register_query_subscription">;
  /** Blocks that reference block `uuid`, grouped by page (the referrers panel). */
  getBlockReferrers(uuid: string): GraphReadResult<"block_referrers">;
  /** Rename a page and update all [[refs]]/#tags across the graph. `mergeInto`
   *  is the confirmed path of the one file that holds `next`; the backend
   *  merges into it in one transaction and refuses if that changed, or if
   *  nothing was asked (model r6 O3). Without it, a `next` another page already has is refused.
   *  `unsavedPaths`: page files whose edits could not be saved; the rename
   *  refuses, writing nothing, if it would move or rewrite one (GH #535). */
  renamePage(old: string, next: string, kind: "rename-page", expectedPath?: string, mergeInto?: string, unsavedPaths?: string[], saveFirst?: string): CommandResult<"rename_page">;
  renameOffer(old: string, next: string, expectedPath?: string): CommandResult<"rename_offer">;
  renameWouldChange(old: string, next: string, texts: Commands["rename_would_change"]["args"]["texts"]): CommandResult<"rename_would_change">;
  publishQuery(request: QueryPublicationRequest, fingerprint: string, sheets: SheetExport[]): CommandResult<"publish_query">;
  /** Publish a whole-graph read-only app plus static fallback under a picked
   * folder. `allPages` explicitly includes private pages; default public only. */
  publishLive(destination: string, name: string, allPages: boolean, sheets: SheetExport[], includeComments?: boolean): CommandResult<"publish_live">;
  quickSharePrepare(request: QueryPublicationRequest, shareId?: string): CommandResult<"quick_share_prepare">;
  /** Delete a share's gist (by record, or a found gist by id); connected account only. */
  quickShareDelete(target: { shareId: string } | { gistId: string }): CommandResult<"quick_share_delete">;
  /** The `tine.view` sheet blocks of the named pages (every page when omitted)
   * with the data the sheet evaluator needs to compute each for a static export.
   * The `sheets` argument of publishLive/publishQuery/pagePrintHtml answers it
   * (see sheet/exportSheets.ts); without it a sheet exports as its plain outline. */
  sheetExportInputs(pages?: string[], scope?: SheetScope): CommandResult<"sheet_export_inputs">;
  pagePrintHtml(name: string, opts: PrintOpts, sheets: SheetExport[]): CommandResult<"page_print_html">;
  exportQuerySubtrees(specs: QueryExportSpec[]): CommandResult<"export_query_subtrees">;
  /** Parse text and host `tine.*` properties through the Rust query engine.
   *  Syntax errors resolve as raw nodes with diagnostics. Cost: waits for graph
   *  load; first registry use is O(pages + blocks), then O(text). Rejects an
   *  over-64-KiB UTF-8 source, excessive nesting, or a missing/stale/failed graph. */
  parseQuery(text: string, dialect: QueryTextDialect, blockProperties?: [string, string][], location?: string): CommandResult<"query_parse">;
  /** Print a macro argument (`og`, `tql_macro`, `advanced_macro`) or TQL pane text.
   *  Pure. `preserveForm` keeps authored text/options, but refuses builder or
   *  wrong-dialect sources. OG prints one sort and sample; other view fields
   *  need `tine.*` properties. TQL ignores view. Rejects with
   *  {@link QueryPrintRefusedError} for inexpressible or macro-unsafe text. */
  printQuery(query: Query, view: ViewSettings, dialect: QueryPrintDialect, preserveForm?: boolean): CommandResult<"query_print">;
  queryRun(query: Query, view: ViewSettings, context?: ExecutionContext): CommandResult<"query_run">;
  queryExplainEmpty(query: Query, view: ViewSettings, context?: ExecutionContext): CommandResult<"query_explain_empty">;
  /** Property keys (each with their distinct values) for query-builder
   *  autocomplete. With `autocomplete` and a `scope`, the editor's property
   *  completion asks for less: `{ keys: true }` every key (values may be
   *  empty), `{ key }` that key's values only. A backend may ignore `scope`
   *  and answer every key with its values; callers read only what they asked. */
  queryFacets(scope: FacetScope): CommandResult<"query_facets">;
  pageIcons(names: string[]): CommandResult<"page_icons">;
  /** Persist favorited page names to config.edn `:favorites` and, when given,
   *  the arrangement page to `:tine/favorites-page`, in one config write. */
  setFavorites(names: string[], page?: string | null): CommandResult<"set_favorites">;
  /** Persist (or clear) `:default-home {:page "…"}` through the graph config writer. */
  setDefaultHome(name: string | null): CommandResult<"set_default_home">;
  /** Persist the task workflow to config.edn `:preferred-workflow`. */
  setPreferredWorkflow(workflow: GraphMeta["preferred_workflow"]): CommandResult<"set_preferred_workflow">;
  /** Persist the format new pages/journals are created in to config.edn
   *  `:preferred-format` ("md" | "org"). */
  setPreferredFormat(format: GraphMeta["preferred_format"]): CommandResult<"set_preferred_format">;
  /** Persist the journal display-title format to config.edn
   *  `:journal/page-title-format` (e.g. "MMM do, yyyy"). Display-only — does not
   *  rename journal files (`:journal/file-name-format` is separate). */
  setJournalTitleFormat(format: string, kinds: EditKinds): CommandResult<"set_journal_title_format">;
  /** Set (or clear, with null) the new-journal default template in config.edn
   *  `:default-templates {:journals "Name"}`. */
  setDefaultJournalTemplate(name: string | null): CommandResult<"set_default_journal_template">;
  /** Open a web or mail URL, with native routes for file and Tine links.
   * Custom schemes need `confirmedScheme` from `openOutboundLink` (GH #503).
   * Refused URLs reject before browser or OS handoff (GH #984). A `file:`
   * target outside the graph opens only with `file` from a note link's consent
   * (`withFileConsent`, tine#985); without it (Settings buttons) it rejects
   * with `outside-file`. A `file` call's first answer may be `FileConsentAsk`. */
  openExternal(url: string, confirmedScheme?: string, file?: FileLinkCall): CommandResult<"open_external">;
  // Graph binding: every asset/PDF method that takes `bindingGeneration` needs
  // a positive safe-integer generation for this window's current graph. The frontend
  // rejects missing/invalid generations with missing-graph-binding; after IPC, a
  // missing graph rejects with `no graph loaded for window …`, and a stale generation
  // against a bound graph rejects with stale-graph-binding. Pre-IPC null and size-limit
  // paths may return or reject first.
  /** Open an existing regular assets-relative file in the desktop OS default app.
   * In-area symlinks may resolve; invalid/escaped paths, missing files, I/O, and
   * unsupported mobile handoff reject. Cost O(path components). */
  openAsset(name: string, bindingGeneration: number): CommandResult<"open_asset">;
  /** Open an existing graph-relative file or folder (a resolved relative link,
   * GH #457) in the desktop OS default app. A lexical escape, a final target
   * outside the graph folder, a missing target, and mobile reject; a path not
   * provable inside without probing outside answers `FileConsentAsk` to a
   * `link` call (tine#985). Read-only OS handoff. Cost O(path components). */
  openGraphFile(path: string, bindingGeneration: number, purpose: FilePurpose): CommandResult<"open_graph_file">;
  openPageFile(name: string, kind: Commands["open_page_file"]["args"]["kind"], path: string | undefined, reveal: boolean): CommandResult<"open_page_file">;
  /** Launch a desktop editor for an existing assets-relative file. Blank command
   * uses the OS opener; otherwise argv is parsed without a shell, replacing `{}`
   * with the path or appending it. Resolves on spawn, before editing completes.
   * Invalid/missing assets, command, spawn, or platform errors reject.
   * Cost O(path components + command bytes). */
  editAssetExternal(name: string, command: string, bindingGeneration: number): CommandResult<"edit_asset_external">;
  /** Move one top-level asset to the recoverable trash unless the published
   * graph still references it: that resolves `"referenced"` with the file kept
   * (GH #623; the caller reports it, never matching error text). Reads the whole
   * file per attempt and retries revision conflicts up to four times. Missing
   * assets and exhausted conflicts reject. Cost O(file bytes + graph references)
   * per attempt. */
  trashAsset(name: string, bindingGeneration: number): CommandResult<"trash_asset">;
  /** Permanently purge asset trash and return completed entry count. A failure
   * can follow partial deletion; its error reports entries and bytes removed.
   * Cost O(asset trash entries + bytes removed). */
  emptyAssetTrash(bindingGeneration: number): CommandResult<"empty_asset_trash">;
  /** Move one journal file (by exact filename) to the recoverable trash. */
  trashJournalFile(name: string, kind: "delete-page"): CommandResult<"trash_journal_file">;
  /** Title-named journal files and the date names they would get. Opening a
   *  graph only proposes these renames (master e6f9b6e1ceae). Absent with
   *  its apply where no file is renamed (the browser preview, a publication):
   *  Settings then shows no migration panel. */
  listJournalFilenameMigrations?: NativePassThrough["listJournalFilenameMigrations"];
  /** Apply the proposed renames after a snapshot of the graph. */
  /** Renames only these confirmed proposals; stale ones come back as skipped. */
  applyJournalFilenameMigrations?(migrations: JournalFilenameMigration[]): CommandResult<"apply_journal_filename_migrations">;
  /** Load a page from a SPECIFIC file by its graph-root-relative path — reaches a
   *  duplicate-day stray that shares a (kind,name) with the canonical file (#21).
   *  The optional receiver gets the original read's provenance even for absence;
   *  null means target validation rejected the path before selecting a source.
   *  Uses the same single page-read IPC. */
  getPageByPath(path: string, source?: (value: Commands["get_page_by_path"]["result"]["source"]) => void): Promise<WindowRead<Commands["get_page_by_path"]["result"]["page"]>>;
  /** Append the blocks of `src` (graph-root-relative path) onto `dst`, then trash
   *  `src`: the file merge of two claimants of one name. */
  mergePages(src: string, dst: string, kinds: EditKinds, saveFirst?: string): CommandResult<"merge_pages">;
  /** The file merge of a duplicate journal day's `stray` into its `canonical`
   *  file (#21); refused, nothing written, when `canonical` no longer keeps the
   *  day on disk. */
  mergeDuplicateJournalDay(canonical: string, stray: string, kinds: EditKinds, saveFirst?: string): CommandResult<"merge_duplicate_journal_day">;
  /** Move a stray file (graph-root-relative path) to a uniquely-named page so it
   *  stops colliding and becomes normally navigable (#21). */
  renameFileToPage(path: string, newName: string, kind: "rename-page"): CommandResult<"rename_file_to_page">;
  /** Merge a conflict copy into its winner per the user's per-row decisions
   *  (row id → mine/theirs/both), via the normal save path, then trash the copy.
   *  `baseRev` guards against the winner changing under the merge (throws
   *  "conflict" if it did). `preChoice`: "mine" | "theirs" | "union". */
  resolveSyncConflict(
    winner: string,
    conflict: string,
    decisions: Record<string, MergeDecision>,
    baseRev: string,
    conflictRev: string,
    kinds: EditKinds,
    preChoice?: "mine" | "theirs" | "union",
    mergeBaseRev?: string
  ): CommandResult<"resolve_sync_conflict">;
  /** Discard a conflict copy without merging (move it to the recoverable trash). */
  trashSyncConflict(conflict: string, kind: "delete-page"): CommandResult<"trash_sync_conflict">;
  /** Fold one stray of a duplicate journal day into the day's canonical file
   *  per the reviewed decisions and trash the stray (recoverable). Throws
   *  "conflict" when either file changed since the review. */
  resolveDuplicateJournalDay(
    canonical: string,
    stray: string,
    decisions: Record<string, MergeDecision>,
    baseRev: string,
    strayRev: string,
    kinds: EditKinds,
    preChoice?: "mine" | "theirs" | "union"
  ): CommandResult<"resolve_duplicate_journal_day">;
  /** Rewrite a marker-bearing page per the user's decisions, guarded by the
   *  file's `baseRev` ("conflict" if it changed); the pre-resolution bytes are
   *  first staged in the recoverable trash. */
  resolveVcsMarkerConflict(
    path: string,
    decisions: Record<string, MergeDecision>,
    baseRev: string,
    kinds: EditKinds,
    preChoice?: "mine" | "theirs" | "union"
  ): CommandResult<"resolve_vcs_marker_conflict">;
  /** Review an editor draft whose save was refused against the file as it is
   *  now (og 8e); 3-way when the Concord ledger retains the draft's `baseRev`.
   *  Read-only; `conflict_rev` is the disk revision shown, or "absent". */
  liveConflictDiff(path: string, page: PageDto, baseRev: string | null): CommandResult<"live_conflict_diff">;
  /** Merge a reviewed live conflict without writing (read-only): the page the
   *  window then submits with `resolve` = the reviewed disk token (S7).
   *  "conflict" when the disk or the reviewed ledger base moved. */
  mergeLiveConflict(path: string, page: PageDto, conflictRev: string, mergeBaseRev: string | undefined,
    decisions: Record<string, MergeDecision>, preChoice: "mine" | "theirs" | "union"): CommandResult<"merge_live_conflict">;
  /** Subscribe to the backend's `conflicts-changed` event (the derived
   *  conflict queue changed). Returns an unlisten fn. */
  onConflictsChanged(cb: () => void): Promise<() => void>;
  search(query: string, limit: number, lane?: string): GraphReadResult<"search">;
  /** One Rust-authoritative graph scan for bounded page and block hits. Page
   * membership defaults to names/aliases; content and both scan block text.
   * Each Display view sorts before its section limit, then sample caps that
   * limit; omitted views keep relevance order. Cost O(graph text) off the UI
   * thread, plus O(matches log matches) for authored sorts. Native errors reject. */
  runGraphSearch(
    source: string,
    pageLimit: number,
    blockLimit: number,
    lane?: string,
    explain?: boolean,
    scope?: QueryPageScope,
    pageMatchScope?: FriendlyPageMatchScope,
    views?: { page: ViewSettings; block: ViewSettings },
    transliteration?: boolean
  ): CommandResult<"run_graph_search">;
  quickSwitch(query: string, limit: number, editor?: { pageName: string; blockId: string; originalRaw: string; session?: string }, transliteration?: boolean): CommandResult<"quick_switch">;
  /** Capture-only page/tag completion capability. It is intentionally not the
   * general graph command route used by the main WebView. */
  captureQuickSwitch(query: string, limit: number, transliteration?: boolean): Promise<PageEntry[]>;
  /** Every template; with `name`, at most the one graph-wide discovery picks
   * for that exact name, answered early when the graph's files settle it. */
  listTemplates(name?: string): GraphReadResult<"list_templates">;
  resolveBlock(uuid: string): GraphReadResult<"resolve_block">;
  resolveBlocks(uuids: string[]): GraphReadResult<"resolve_blocks">;
  /** Explicit bounded subtree; ordinary resolution is intentionally shallow. */
  previewBlock(uuid: string, maxNodes: number): GraphReadResult<"preview_block">;
  readAsset(name: string, maxBytes: number): Promise<Uint8Array>;
  /** Native PDF range reads; browser/published backends retain their byte loader. */
  pdfAssetSource?(name: string, maxBytes: number, bindingGeneration: number): Promise<import("./pdf").PdfAssetSource>;
  /** Desktop-only bounded read, called only after opening a host-rendered PDF link.
   *  An outside PDF answers `FileConsentAsk` to a `link` call (tine#985). */
  readExternalPdf?(url: string, bindingGeneration: number, purpose: FilePurpose): Promise<Uint8Array>;
  /** Native range-aware URL for audio/video. Unlike `readAsset`, this never
   *  copies the whole media file through IPC. */
  streamAsset(name: string): Promise<string>;
  /** Read an image from an absolute path OUTSIDE the graph (raw-HTML `<img>` the
   *  user opted into via Settings). Rejects when the opt-in is off or the path
   *  isn't a permitted image. */
  readLocalImage(path: string): Promise<Uint8Array>;
  /** Save up to 64 MiB under a unique top-level asset name, without overwriting.
   * Return the chosen assets-relative name. Invalid names and writes reject.
   * Cost O(bytes + collision candidates). */
  saveAsset(name: string, bytes: Uint8Array, bindingGeneration: number): CommandResult<"save_asset">;
  /** Read the OS clipboard image, convert to PNG, and save under a unique name.
   * Return null if clipboard access/conversion yields no image; save failures
   * reject. A saved image returns its assets-relative name. Cost O(image bytes +
   * collision candidates). */
  /** Decode an image off the OS clipboard to PNG bytes WITHOUT saving (the
   *  caller seeds the render cache + writes to disk in the background, so the
   *  pasted image appears instantly). Null if the clipboard has no image. */
  readClipboardImage(): Promise<Uint8Array | null>;
  /** Stream a device file into assets under a nonempty explicit top-level name,
   * or its source basename. Collisions choose a unique name; return that name.
   * No source-byte cap. Bad source/name or write failures reject.
   * Cost O(source bytes + collision candidates). */
  importAsset(path: string, name: string | undefined, bindingGeneration: number): CommandResult<"import_asset">;
  /** Quick Capture only (GH #835): the capture window has no graph of its own, so
   * its pasted files are imported into the graph its show was bound to, by these
   * two narrow commands instead of `importAsset` / `saveAsset`. Same contracts as
   * those (return the chosen assets-relative name; reject on a bad name, a stale
   * binding or a failed write); the graph window never calls them. */
  captureImportAsset(path: string, name: string | undefined, bindingGeneration: number): CommandResult<"capture_import_asset">;
  captureSaveAsset(name: string, bytes: Uint8Array, bindingGeneration: number): CommandResult<"capture_save_asset">;
  /** Import an app-cache tine_photo_*.jpg (64 MiB max) or tine_memo_*.m4a
   * (32 MiB max) capability into a unique asset. Reject empty/invalid sources,
   * bad names, size limits, and writes. After commit, attempt temp removal;
   * cleanup failure does not reject. Cost O(source bytes + collision candidates).
   * `graphRoot` names the graph the capture was started in (og H1b); Rust refuses one that is not a known graph. */
  importNativeCapture(path: string, name: string, bindingGeneration: number, graphRoot?: string): CommandResult<"import_native_capture">;
  /** Native confirmation dialog. Returns true if the user takes the action.
   *  Uses the GTK dialog plugin, NOT window.confirm — the latter silently
   *  returns true without showing anything in this WebKitGTK build, which would
   *  bypass destructive-action and close-tab prompts. The labels are required
   *  (D-20261018-UI2c): every prompt names its action, none says Yes/No. */
  confirm(message: string, options: ConfirmOptions): Promise<boolean>;
  /** Native folder picker (graph open). Null if cancelled / unsupported.
   *  `title` overrides the dialog title (e.g. for "create new graph"). */
  pickFolder(title?: string, defaultPath?: string): Promise<string | null>;
  saveCssFile(global: boolean, text: string, revision: string | null): CommandResult<"save_css_file">;
  /** Android native graph-folder picker. Returns a real filesystem path when
   *  picked; never a content URI. */
  pickGraphFolder(): Promise<GraphFolderPickResult | MockPickerCancellation>;
  /** iOS only: make an app-container (local/iCloud) graph readable before Rust enumerates it. */
  prepareGraphFolder(path: string): Promise<PreparedGraphFolder>;
  /** Native file picker (asset upload). Null if cancelled / unsupported. */
  pickFile(): Promise<string | null>;
  /** Android: take a photo with the camera (or pick an existing image) → base64
   *  bytes + ext. `status: "cancelled"` if dismissed. */
  capturePhoto(): Promise<MediaCaptureResult | MockPickerCancellation>;
  /** Android: start a voice-memo recording (prompts for mic permission on first
   *  use). `status: "recording"` on success. */
  startRecording(): Promise<MediaCaptureResult | MockPickerCancellation>;
  /** Android: stop the active recording → native cache-file path + ext. */
  stopRecording(): Promise<MediaCaptureResult | MockPickerCancellation>;
  /** Android: discard an in-progress recording without inserting anything. */
  cancelRecording(): Promise<MediaCaptureResult | MockPickerCancellation>;
  writeText(text: string): Promise<void>;
  /** Copy with text/plain (markdown) + text/html flavors; degrades to text/plain. */
  writeRich(text: string, html: string): Promise<void>;
  /** Write a PNG image (bytes) to the OS clipboard. Goes through the Rust
   *  clipboard plugin, not WebKitGTK's native "Copy Image" (which doesn't
   *  actually populate the clipboard, so paste yielded nothing). */
  copyImageToClipboard(bytes: Uint8Array): Promise<void>;
  copyAssetFileToClipboard(name: string): Promise<boolean>;
  /** Read PDF highlights and view state without creating, rewriting or moving
   * graph files. Prefer the OG-key sidecar; only when absent, consult legacy
   * unless another PDF owns its key. An unavailable asset listing permits legacy
   * lookup. Missing files return empty state; malformed nonblank EDN and sidecar
   * read failures reject. A stale graph binding rejects; label does not affect
   * this read.
   * Annotation pages are created by writeHighlights on annotation actions.
   * Cost O(asset entries + sidecar bytes), with no graph refresh. */
  openPdf(pdf: string, label: string, bindingGeneration: number): CommandResult<"open_pdf">;
  /** Native backend: merge caller changes by highlight ID against the current
   * sidecar. Changed color, text and image values win locally; unchanged values
   * follow disk. Page and position form one geometry value: changing either
   * locally selects both local values. Unchanged highlights follow disk,
   * including deletion, and disk-only additions survive. An edit versus an
   * external deletion, or a deletion versus an external edit, rejects before
   * either artifact is written.
   * Return the committed set for the next baseline only on success.
   * A blank sidecar or valid top-level EDN map is accepted; malformed nonblank
   * EDN rejects. Malformed highlight entries within a valid map are skipped,
   * and duplicate IDs are not rejected. Sidecar and annotation
   * page use one guarded transaction. A failure with incomplete undo or
   * publication can leave disk uncertain: retain edits and inspect disk.
   * Crop/legacy trash moves after commit are best effort and do not reject.
   * Invalid or stale bindings reject. Cost O(asset entries + sidecar + page +
   * deleted crop bytes + deleted crops × sidecar bytes) per retry, plus up to
   * O(P) refresh if the page is absent.
   * The mock stores caller values directly without merge, files, or these failures. */
  writeHighlights(pdf: string, label: string, highlights: Highlight[], baseHighlights: Highlight[], kind: "replace-page", bindingGeneration: number): CommandResult<"write_highlights">;
  /** Save a cropped area-highlight PNG to OG's layout `assets/<key>/<page>_<id>_<stamp>.png`
   *  (non-dedup — the filename links the `.edn` `:image <stamp>` to the file).
   *  Returns the assets-relative path; a repeated save replaces that crop.
   *  Rejects payloads over 64 MiB before IPC and Store failures. Each of up to
   *  four attempts reads the existing crop; cost O(existing + input bytes). */
  savePdfAreaImage(pdf: string, page: number, id: string, stamp: number, bytes: Uint8Array, bindingGeneration: number): CommandResult<"save_pdf_area_image">;
  /** Trash a crop only when the current primary sidecar does not reference its
   * ID/stamp. A whitespace-only sidecar rewrite and crop trash share one
   * revision-guarded transaction.
   * Cost O(sidecar + crop bytes) per attempt, up to four attempts. Missing or
   * malformed sidecar, referenced/missing crop, I/O, and conflicts reject. */
  rollbackPdfAreaImage(pdf: string, page: number, id: string, stamp: number, bindingGeneration: number): CommandResult<"rollback_pdf_area_image">;
  /** Subscribe to external file changes (file watcher). Returns an unsubscribe. */
  onGraphChanged(cb: (c: GraphChange) => void): Promise<() => void>;
  /** Native only: the graph owner asks the window to save the text typed on
   *  `page` before a command-line write (`src/document/host/ownerFlush.ts`). */
  onOwnerFlushRequest?(cb: (request: { id: number; page: string; all?: boolean; binding_generation: number }) => void): Promise<() => void>;
  onOwnerPageRenamed?(cb: (rename: import("./types").OwnerPageRename) => void): Promise<() => void>;
  /** The answer to `onOwnerFlushRequest`: whether that text is saved. */
  ownerFlushAnswer?: NativePassThrough["ownerFlushAnswer"];
  /** Watcher freshness (family 10), native only: a checkout-sized batch as one
   *  event, a refused/restored OS watch, and a focus rescan (one full stat
   *  diff) whose returned sequence completes after its page events. */
  onGraphChangedBulk?(cb: (bulk: { changes: GraphChange[]; binding_generation?: number; answers?: GraphAnswersChange | null }) => void): Promise<() => void>;
  onGraphWatchStatus?(cb: (status: { refused: boolean; message: string; binding_generation?: number }) => void): Promise<() => void>;
  onGraphRescanComplete?(cb: (sequence: number) => void): Promise<() => void>;
  /** `rebuild` (Settings only) ignores every stamp and re-parses every file. */
  rescanGraphNow?(rebuild?: boolean): CommandResult<"rescan_graph_now">;
  /** Subscribe to graph assets changed by an outside actor (editor, Syncthing,
   *  another window): cache observation only, never page or config state. */
  onAssetChanged(cb: (batch: AssetChangedBatch) => void): Promise<() => void>;
  /** Subscribe to effective config.edn changes for this window. The event
   * carries a fresh graph meta snapshot after the store reloaded the file. */
  onGraphConfigChanged(cb: (change: GraphConfigChange) => void): Promise<() => void>;
  /** An outside edit of `logseq/custom.css` (editor, Syncthing, another
   *  window): re-read and re-apply it without reopening the graph. Own writes
   *  never announce. */
  onCustomCssChanged(cb: (change: CustomCssChange) => void): Promise<() => void>;
  /** Settings → Graph → Git (ADR 0078): the bound graph's autocommit status. */
  gitAutocommitStatus(): Promise<GitAutocommitStatus>;
  /** Native only: delete snapshots at a revalidated old location under its lock. */
  deleteOldBackups?: NativePassThrough["deleteOldBackups"];
  /** Restore a snapshot (graph text at original paths, config, and sidecars; snapshots current
   *  state first). Destructive — confirm before calling. `consumedLastId`: the
   *  last page-host answer the window consumed. `reloaded` is the session of the
   *  host relaunched after the restore, on success and on a partial failure
   *  alike (the window rebinds either way, S8); null when the stop refused (the
   *  host keeps running) or without a host. `error` says why it failed. */
  restoreBackup(id: string, kind: "replace-page", consumedLastId: number): Promise<RestoreReply>;
  /** What the backend knows about the rendering path, for the CPU-rendering
   *  warning (see `gpu.ts`). A silent driver fallback is detected in the webview
   *  (WebGL renderer); this just supplies why/where context for the message. */
  gpuEnv(): Promise<Omit<GpuEnv, "packaged_by"> & Partial<Pick<GpuEnv, "packaged_by">>>;
  /** Null removes the device preference through the same guarded update. */
  setAppString(key: string, value: string | null): CommandResult<"set_app_string">;
  applySpellcheck(enabled: boolean, languages: string[]): CommandResult<"apply_spellcheck">;
  /** The privacy-safe diagnostic report of this run (GH #343): fixed-shape
   *  events only. Build commit/time that are not a hex commit and an ISO
   *  timestamp are dropped by the backend. Never contains graph content. */
  diagnosticReport(buildCommit: string, buildTime: string): Promise<DiagnosticReport>;
  /** Build the report and save it where the user picks (desktop save
   *  dialog); `false` when cancelled. Mobile rejects: use Copy report. */
  saveDiagnosticReport(buildCommit: string, buildTime: string): Promise<boolean>;
  /** Drop every recorded diagnostic event of this run and the previous one. */
  clearDiagnostics(): Promise<void>;
  onGraphVerificationProgress(cb: (progress: GraphVerificationProgress) => void): Promise<() => void>;
  /** Record one fixed-kind frontend event. The backend drops the event when a
   *  token is outside its closed vocabulary; fields carry no free text. */
  diagnosticFrontendEvent(kind: DiagnosticFrontendKind, fields?: DiagnosticFrontendFields): Promise<void>;
  /** Count one duration under a registered timing name (focus phases, page-load
   *  commands; see focusTiming.ts). Numbers only; native builds only. */
  diagnosticTimingEvent?(name: string, elapsedMs: number): Promise<void>;
}
