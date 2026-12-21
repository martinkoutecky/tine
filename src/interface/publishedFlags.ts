/** `<meta name="tine-published" content="snapshot.json">` in the exported shell. */
export const PUBLISHED_META_NAME = "tine-published";
export const QUICK_SHARE_SNAPSHOT = "quick-share:2";

/** The snapshot's relative URL when this document is a published export, else null. */
export function publishedSnapshotUrl(doc: Document | undefined = globalThis.document): string | null {
  const meta = doc?.querySelector(`meta[name="${PUBLISHED_META_NAME}"]`);
  const content = meta?.getAttribute("content")?.trim();
  return content ? content : null;
}
/** Whether this document is a published export (the one presentation flag). */
export function isPublishedExport(): boolean { return publishedSnapshotUrl() !== null; }
/** Share mode has a stricter media policy than an author's own published site. */
export function isQuickShareViewer(): boolean { return publishedSnapshotUrl() === QUICK_SHARE_SNAPSHOT; }
