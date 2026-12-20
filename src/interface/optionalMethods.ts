/** Native-only optional `Backend` members omitted by browser backends (`publishedBackend.ts` and `browserMock.ts` share this set). */
export const OPTIONAL_METHODS = new Set([
  "pdfAssetSource", "readExternalPdf", "ownerProtectionStatus", "retryOwnerProtection", "orphanDrafts",
  "recoverOrphanDrafts", "deleteOldBackups", "listJournalFilenameMigrations", "applyJournalFilenameMigrations",
  "tineLinks", "onOwnerFlushRequest", "onOwnerPageRenamed", "ownerFlushAnswer", "registerUnlinkedReference", "registerQuerySubscription",
]);
