/** Optional native members grouped by the browser backends that carry them. */
const nativeOnly = [
  "pdfAssetSource", "readExternalPdf", "ownerProtectionStatus", "retryOwnerProtection", "orphanDrafts", "keptElsewhere", "readKeptElsewhere", "throwAwayKeptElsewhere",
  "recoverOrphanDrafts", "deleteOldBackups", "listJournalFilenameMigrations", "applyJournalFilenameMigrations",
  "tineLinks", "onOwnerFlushRequest", "onOwnerPageRenamed", "ownerFlushAnswer", "registerUnlinkedReference", "registerQuerySubscription",
] as const;
const publishedOnly = [
  "onGraphChangedBulk", "onGraphWatchStatus", "onGraphRescanComplete", "rescanGraphNow", "diagnosticTimingEvent",
] as const;
export type OptionalBackendMember = typeof nativeOnly[number] | typeof publishedOnly[number] | "nameSnapshot";
export const OPTIONAL_METHODS: readonly string[] = nativeOnly;
const absentMock: readonly string[] = [...nativeOnly, ...publishedOnly];
export const browserMember = (name: string, mode: "mock" | "published") =>
  !(mode === "mock" ? absentMock : OPTIONAL_METHODS).includes(name);
