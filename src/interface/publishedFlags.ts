import { PUBLISHED_META_NAME, QUICK_SHARE_SNAPSHOT } from "./wasm/lsdoc_wasm_bytes";

/** `<meta name="tine-published" content="snapshot.json">` in the exported shell. `vite.config.ts`
 * writes the same meta into `quick-share.html`, with the share viewer's content. */
export { PUBLISHED_META_NAME, QUICK_SHARE_SNAPSHOT };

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
