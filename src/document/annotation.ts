// PDF highlight (annotation) blocks — `ls-type:: annotation` blocks Logseq writes
// for a PDF highlight. Their raw is generated metadata, so the editor shows only
// the highlight text and clicking the swatch jumps to the PDF. Detection + the
// bits the renderer needs, kept out of Block.tsx.

import { pageHeaderProperties } from "./edits/properties";
import { loadedPage } from "./model";
import { backend } from "../interface";
import { graphOwner, readOwned } from "../owned";
import { authored, sameBlockId } from "../names";
import type { BlockDto, Format, PageDto, PageKind } from "../types";
import { facetsOf, isAnnotationProperties, readPropertyValue } from "../text";
import { pdf_asset_file } from "../interface/wasm/lsdoc_wasm.js";

/** True for a PDF highlight (annotation) block. */
export function isAnnotationBlock(raw: string, format: Format): boolean {
  return isAnnotationProperties(facetsOf(raw, format).properties);
}

/** Highlight colour + 1-based PDF page from a block's parsed properties; null if
 *  the block isn't an annotation. `areaImage`: the file name of an area's picture, with the id as the block spells it, since
 *  a disk can tell upper and lower case apart. */
export function annotationInfo(
  properties: [string, string][]
): { color: string; hlPage: number; areaImage?: string } | null {
  if (!isAnnotationProperties(properties)) return null;
  const color = properties.find(([k]) => k === "hl-color")?.[1] ?? "yellow";
  const parsedPage = Number(properties.find(([k]) => k === "hl-page")?.[1] ?? "1");
  const hlPage = Number.isFinite(parsedPage) && parsedPage >= 1 ? Math.floor(parsedPage) : 1;
  const stamp = properties.find(([k]) => k === "hl-type")?.[1] === "area"
    ? properties.find(([k]) => k === "hl-stamp")?.[1] : undefined;
  if (!stamp) return { color, hlPage };
  const { primary } = authored({ id: "", properties }), id = properties.find(([, value]) => sameBlockId(value, primary))?.[1].trim();
  return { color, hlPage, ...(id && { areaImage: `${hlPage}_${id}_${stamp}.png` }) };
}

/** Parsed DTO properties, including an empty result, are authoritative. Missing
 * facets use the same cached parser as live blocks (O(properties) warm). */
export function annotationInfoForBlock(block: Pick<BlockDto, "raw" | "properties">, format: Format = "md"): ReturnType<typeof annotationInfo> {
  return annotationInfo(block.properties ?? facetsOf(block.raw, format).properties);
}

/** Resolve one file-path property from a live header or a read preamble. */
export function pdfFileForPage(source: string | Pick<PageDto, "pre_block" | "format">): string | null {
  const page = typeof source === "string" ? loadedPage(source) : source;
  const path = page && readPropertyValue(pageHeaderProperties(page), "file-path");
  return path ? pdfAssetFile(path) || null : null;
}

/** Supply the current annotation target once, synchronously for a live path.
 * One owned read on a miss. A retired read has no consumer. */
export async function resolveAnnotationPdf(name: string, kind: PageKind, use: (file: string | null) => void) {
  let file = pdfFileForPage(name);
  if (!file) {
    const read = await readOwned(graphOwner(), backend().getPage(name, kind));
    if (read.kind === "stale") return;
    file = read.value && pdfFileForPage(read.value);
  }
  use(file);
}

/** The PDF's name for the reader and the sidecar keys: its path under
 * `assets/` (`nested/report.pdf`), because the highlight, sidecar and hls page
 * identities are derived from it. A path with no `assets/` directory (an
 * absolute path elsewhere) keeps only its basename. O(path bytes). */
export function pdfAssetFile(path: string): string {
  return pdf_asset_file(path);
}
