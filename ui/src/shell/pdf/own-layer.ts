// Custom text layer and nearest-glyph pointer selection for WebKitGTK (subagent-tasks/notes/pdf-trial.md).
// Written as one HTML piece per page at 100 px scaled down so WebKit glyph rounding does not drift,
// matching Logseq's highlight rectangles for row 71.
import type { PageViewport } from "pdfjs-dist";
import { AbortException } from "pdfjs-dist";

const BASE_FONT_PX = 100;
const measureCtx = document.createElement("canvas").getContext("2d");
const ascents = new Map<string, number>();

interface TextChunkItem {
  readonly str?: string;
  readonly dir?: string;
  readonly width?: number;
  readonly height?: number;
  readonly transform?: readonly number[];
  readonly fontName?: string;
  readonly hasEOL?: boolean;
}

interface TextChunkStyle {
  readonly fontFamily: string;
  readonly vertical?: boolean;
}

interface TextChunk {
  readonly items: readonly TextChunkItem[];
  readonly styles: Readonly<Record<string, TextChunkStyle>>;
}

interface RawDims {
  readonly pageWidth: number;
  readonly pageHeight: number;
  readonly pageX: number;
  readonly pageY: number;
}

export interface TextLayerInit {
  readonly textContentSource: ReadableStream<TextChunk> | TextChunk;
  readonly container: HTMLElement;
  readonly viewport: PageViewport & { readonly rawDims: RawDims };
}

function escapeHtml(text: string): string {
  return text.replace(/[&<>"\0]/g, (c) =>
    c === "&" ? "&amp;" : c === "<" ? "&lt;" : c === ">" ? "&gt;" : c === '"' ? "&quot;" : "",
  );
}

function ascentOf(family: string): number {
  const cached = ascents.get(family);
  if (cached !== undefined) return cached;
  let ratio = 0.8;
  if (measureCtx) {
    measureCtx.font = `${BASE_FONT_PX}px ${family}`;
    const m = measureCtx.measureText("");
    const total = m.fontBoundingBoxAscent + m.fontBoundingBoxDescent;
    if (total > 0) ratio = m.fontBoundingBoxAscent / total;
  }
  ascents.set(family, ratio);
  return ratio;
}

/** Drop-in `TextLayer` passed to `pdf_viewer.mjs` via `globalThis.pdfjsLib`. */
export class OwnTextLayer {
  readonly textDivs: HTMLElement[] = [];
  readonly textContentItemsStr: string[] = [];
  private readonly init: TextLayerInit;
  private stopped = false;

  constructor(init: TextLayerInit) {
    this.init = init;
    const { pageWidth, pageHeight } = init.viewport.rawDims;
    const style = init.container.style;
    style.width = `round(down, var(--total-scale-factor) * ${pageWidth}px, var(--scale-round-x))`;
    style.height = `round(down, var(--total-scale-factor) * ${pageHeight}px, var(--scale-round-y))`;
    init.container.setAttribute("data-main-rotation", String(init.viewport.rotation));
  }

  async render(): Promise<void> {
    const { textContentSource: src, container, viewport } = this.init;
    const { pageWidth: W, pageHeight: H, pageX: X, pageY: Y } = viewport.rawDims;
    const items: TextChunkItem[] = [];
    const styles: Record<string, TextChunkStyle> = {};
    if (src instanceof ReadableStream) {
      const reader = src.getReader();
      for (;;) {
        const { value, done } = await reader.read();
        if (done || this.stopped) break;
        if (value) {
          Object.assign(styles, value.styles);
          items.push(...value.items);
        }
      }
    } else {
      Object.assign(styles, src.styles);
      items.push(...src.items);
    }
    if (this.stopped) throw new AbortException("stopped");
    let html = "";
    let currentFont = "";
    for (const item of items) {
      if (item.str === undefined || !item.transform || !item.fontName) continue;
      const st = styles[item.fontName];
      if (!st) continue;
      this.textContentItemsStr.push(item.str);
      const a = item.transform[0] ?? 1;
      const b = item.transform[1] ?? 0;
      const c = item.transform[2] ?? 0;
      const d = item.transform[3] ?? 1;
      const e = item.transform[4] ?? 0;
      const f = item.transform[5] ?? 0;
      const family = st.fontFamily;
      const h = Math.hypot(c, d);
      const up = h * ascentOf(family);
      const turn = Math.atan2(-b, a) + (st.vertical ? Math.PI / 2 : 0);
      if (measureCtx && family !== currentFont) {
        measureCtx.font = `${BASE_FONT_PX}px ${(currentFont = family)}`;
      }
      const measured = item.str && measureCtx ? measureCtx.measureText(item.str).width : 0;
      const want = st.vertical ? (item.height ?? 0) : (item.width ?? 0);
      const sx = measured > 0 ? want / measured : h / BASE_FONT_PX;
      const sy = h / BASE_FONT_PX;
      const left = W > 0 ? (100 * (e - X + up * Math.sin(turn))) / W : 0;
      const top = H > 0 ? (100 * (Y + H - f - up * Math.cos(turn))) / H : 0;
      const dir = item.dir === "rtl" ? "rtl" : "ltr";
      const rot = turn ? `;--r:${((turn * 180) / Math.PI).toFixed(3)}deg` : "";
      html += `<span role="presentation" dir="${dir}" style="left:${left.toFixed(3)}%;top:${top.toFixed(3)}%;font-family:${escapeHtml(family)};--a:${sx.toFixed(5)};--b:${sy.toFixed(5)}${rot}">${escapeHtml(item.str)}</span>`;
      if (item.hasEOL) html += '<br role="presentation">';
    }
    container.classList.add("own");
    container.insertAdjacentHTML("beforeend", html);
    for (const span of container.querySelectorAll<HTMLElement>(":scope > span")) {
      this.textDivs.push(span);
    }
  }

  update({ viewport }: { readonly viewport: PageViewport }): void {
    this.init.container.setAttribute("data-main-rotation", String(viewport.rotation));
  }

  cancel(): void {
    this.stopped = true;
  }

  static cleanup(): void {
    ascents.clear();
  }
}

/**
 * Nearest-glyph pointer drag selection inside `.textLayer` so upward drags and column gutters never snap
 * to the whole page in WebKitGTK (pdf-trial addition 4). Double/triple clicks and links stay untouched.
 */
export function attachSelection(root: HTMLElement): () => void {
  let origin: readonly [Text, number] | null = null;
  let spans: readonly (readonly [HTMLElement, DOMRect])[] = [];

  const nearest = (x: number, y: number): readonly [Text, number] | null => {
    let best: HTMLElement | null = null;
    let bestDist = Infinity;
    for (const [span, rect] of spans) {
      const dx = Math.max(rect.left - x, x - rect.right, 0);
      const dy = Math.max(rect.top - y, y - rect.bottom, 0);
      const dist = dx + 4 * dy;
      if (dist < bestDist) {
        bestDist = dist;
        best = span;
      }
    }
    const text = best?.firstChild;
    if (!(text instanceof Text) || !text.length) return null;
    const range = document.createRange();
    let lo = 0;
    let hi = text.length;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      range.setStart(text, mid);
      range.setEnd(text, mid + 1);
      const rect = range.getBoundingClientRect();
      if ((rect.left + rect.right) / 2 < x) lo = mid + 1;
      else hi = mid;
    }
    return [text, lo];
  };

  const onDown = (e: MouseEvent): void => {
    if (e.button !== 0 || e.detail > 1) return;
    if (!(e.target instanceof Element)) return;
    if (e.target.closest("a, button, input, .annotationLayer")) return;
    const layer = e.target.closest(".page")?.querySelector<HTMLElement>(".textLayer");
    if (!layer) return;
    const list: [HTMLElement, DOMRect][] = [];
    for (const span of layer.querySelectorAll<HTMLElement>("span:not(.markedContent)")) {
      if (span.firstChild instanceof Text && span.firstChild.data.trim()) {
        list.push([span, span.getBoundingClientRect()]);
      }
    }
    if (!list.length) return;
    spans = list;
    origin = nearest(e.clientX, e.clientY);
    if (!origin) return;
    e.preventDefault();
    getSelection()?.removeAllRanges();
  };

  const onMove = (e: MouseEvent): void => {
    if (!origin) return;
    const to = nearest(e.clientX, e.clientY);
    if (to) getSelection()?.setBaseAndExtent(origin[0], origin[1], to[0], to[1]);
  };

  const onUp = (): void => {
    origin = null;
    spans = [];
  };

  root.addEventListener("mousedown", onDown);
  window.addEventListener("mousemove", onMove);
  window.addEventListener("mouseup", onUp);
  return () => {
    root.removeEventListener("mousedown", onDown);
    window.removeEventListener("mousemove", onMove);
    window.removeEventListener("mouseup", onUp);
  };
}
