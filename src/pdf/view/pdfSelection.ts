import type { Rect } from "../../interface/ipc.gen";
import type { PdfPageDimensions } from "../pdf";
import { pdfPageSpace } from "./pdfPageSpace";
import { elementFromPointIn, isElementNode, selectionOf } from "../../windowRealm";

export interface PdfTextSelection {
  page: number;
  rects: Rect[];
  bounding: Rect;
  text: string;
  menu: { x: number; y: number };
}

/** Convert a browser text selection to PDF page-space coordinates. Returns
 * null for empty, off-page, or dimensionless selections. Cost O(text bytes + selected rects). */
export function pdfTextSelection(
  target: EventTarget | null,
  anchor: { x: number; y: number } | undefined,
  dims: readonly PdfPageDimensions[],
  scale: number,
): PdfTextSelection | null {
  const selection = selectionOf(target);
  if (!selection || selection.isCollapsed) return null;
  const text = selection.toString();
  if (!text.trim()) return null;
  const range = selection.getRangeAt(0);
  const clientRects = Array.from(range.getClientRects()).filter((r) => r.width > 0 && r.height > 0);
  if (!clientRects.length) return null;
  const first = clientRects[0];
  const common = range.commonAncestorContainer;
  const commonElement = isElementNode(common) ? common : common?.parentElement;
  const targetElement = isElementNode(target) ? target : null;
  const wrap = (commonElement?.closest(".pdf-page") ?? targetElement?.closest(".pdf-page")
    ?? elementFromPointIn(common, first.left, first.top)?.closest(".pdf-page")) as HTMLElement | null;
  if (!wrap) return null;
  const page = Number(wrap.dataset.page);
  if (!Number.isSafeInteger(page) || !dims[page]) return null;
  const space = pdfPageSpace(wrap);
  const rects: Rect[] = clientRects.map((client) => {
    const r = space.rect(client);
    return { left: r.left / scale, top: r.top / scale, width: r.width / scale, height: r.height / scale,
      source_width: dims[page].w, source_height: dims[page].h };
  });
  const left = Math.min(...rects.map((r) => r.left));
  const top = Math.min(...rects.map((r) => r.top));
  const right = Math.max(...rects.map((r) => r.left + r.width));
  const bottom = Math.max(...rects.map((r) => r.top + r.height));
  const last = clientRects[clientRects.length - 1];
  // Logseq 0.10.9 pdf.utils/fix-selection-text-breakline, also used by its copy action.
  const normalizedText = text.replace(/[\r\n]+/g, "|#|").replaceAll("-|#|", "")
    .replace(/\|#\|([a-zA-Z_])/g, " $1").replaceAll("|#|", "");
  return { page, rects, bounding: {
    left, top, width: right - left, height: bottom - top,
    source_width: dims[page].w, source_height: dims[page].h,
  }, text: normalizedText, menu: { x: anchor?.x ?? last.right, y: anchor?.y ?? last.bottom } };
}
