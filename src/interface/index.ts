/** Window-side IPC client, browser adapters and read helpers. SURFACE.txt lists this entry's exports. */
export { browserPlatform } from "./browserPlatform";
export { BrowserCoreLoadError } from "./browserCoreError";
export { base64ToBytes } from "./wasmBytes";
export { coalescedRead } from "./coalescedRead";
export { PublishedQueryLimitError, type GraphRead, type GraphReply, type GraphRequest } from "./publishedGraphRpc";
export { QueryPrintRefusedError } from "./queryPrintRefusal";
export { refreshReadsIdle, resetRefreshReads } from "./refreshReads";
export { readLatestOr, readOr } from "./resourceRead";
export { slowBackendState } from "./slowBackend";
export { OPTIONAL_METHODS } from "./optionalMethods";
export { PUBLISHED_META_NAME, QUICK_SHARE_SNAPSHOT, isPublishedExport, isQuickShareViewer, publishedSnapshotUrl } from "./publishedFlags";
export {
  type AliasOpenRefusal, type Backend, type BackupInfo, type ConfirmOptions, type DiagnosticFrontendFields,
  type DiagnosticFrontendKind, type DiagnosticReport, type DiscardReason, type GitAutocommitStatus,
  type InstalledPluginRecord, type IpcCallArgs, type IpcPayload, type LoadGraphResult,
  type PluginRegistryCacheEnvelope, type PluginRegistryCacheLoad, type TypedCall, backend, installBackend,
  invokeNative, invokeNativeIfReady, isTauri, subscribeAndroidSafeBack,
} from "./backend";
export { CLIPBOARD_BYTE_LIMIT_ERROR, CLIPBOARD_IMAGE_MAX_PIXELS, clipboardSizeAllowed } from "./clipboardImage";
export { type PdfAssetSource } from "./pdfAssetSource";
export type { ManagedPlugin, RegistryTheme } from "./pluginTypes";
