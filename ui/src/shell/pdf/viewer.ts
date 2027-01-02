// PDF viewer wrapper over pdf.js 6.5 (sparse worker, calm rendering, OwnTextLayer, safe links, hostile caps).
import * as pdfjs from "pdfjs-dist";
import type { EventBus, FindControlStateEvent, MatchesCountEvent, PageRenderedEvent, PdfDest, PDFFindController, PDFLinkService, PDFViewer } from "pdfjs-dist/web/pdf_viewer.mjs";
import {
  CHUNK_SIZE,
  FileChangedError,
  installImageDecoderShim,
  MAX_CANVAS_DIM,
  MAX_CANVAS_PIXELS,
  MAX_IMAGE_SIZE,
  MAX_EDGE,
  MAX_PAGES,
  MAX_ZOOM,
  MIN_ZOOM,
  type PdfReason,
  probeRange,
  RangeParts,
  reasonOfError,
} from "./limits";
import { type RawOutlineItem, renderOutline } from "./outline";
import { attachSelection, OwnTextLayer } from "./own-layer";

const CALM_MS = 120;
const PLACE_REST_MS = 250;
const ZOOM_STEPS = [0.25, 0.33, 0.5, 0.67, 0.75, 0.85, 1, 1.15, 1.25, 1.5, 1.75, 2, 2.5, 3, 4, 5] as const;

type PdfjsRuntime = Omit<typeof pdfjs, "TextLayer"> & { readonly TextLayer: typeof OwnTextLayer };
interface WithPdfjsLib {
  pdfjsLib?: PdfjsRuntime;
}

export interface ParsedPlace {
  readonly page: number;
  readonly top: number;
  readonly left: number;
  readonly scale: string;
  readonly rotation: number;
  readonly outline: boolean;
}

export function parsePlace(kept: string | null): ParsedPlace {
  const params = new URLSearchParams(kept ?? "");
  const pageNum = Number(params.get("page"));
  const topNum = Number(params.get("top"));
  const leftNum = Number(params.get("left"));
  const rotNum = Number(params.get("rot"));
  const scaleRaw = params.get("scale") ?? "page-width";
  return {
    page: Number.isInteger(pageNum) && pageNum >= 1 ? pageNum : 1,
    top: Number.isFinite(topNum) && topNum >= 0 && topNum <= 1 ? topNum : 0,
    left: Number.isFinite(leftNum) && leftNum >= 0 && leftNum <= 1 ? leftNum : 0,
    scale: scaleRaw || "page-width",
    rotation: rotNum === 90 || rotNum === 180 || rotNum === 270 ? rotNum : 0,
    outline: params.get("outline") === "1",
  };
}

export function formatPlace(place: ParsedPlace): string {
  const params = new URLSearchParams();
  params.set("page", String(place.page));
  params.set("top", place.top.toFixed(4));
  if (place.left > 0.0005) params.set("left", place.left.toFixed(4));
  params.set("scale", place.scale);
  if (place.rotation) params.set("rot", String(place.rotation));
  if (place.outline) params.set("outline", "1");
  return params.toString();
}

export interface FindStatus {
  readonly state: "idle" | "pending" | "found" | "none";
  readonly current: number;
  readonly total: number;
}

export interface ViewerCallbacks {
  readonly onLoaded: (pages: number, inAll: number) => void;
  readonly onPage: (page: number, total: number) => void;
  readonly onScale: (scale: number, preset: string) => void;
  readonly onFind: (status: FindStatus) => void;
  readonly onWays: (back: boolean, forward: boolean) => void;
  readonly onSharp: () => void;
  readonly onPlace: (kept: string, calm: boolean) => void;
  readonly onExternal: (url: string) => void;
  readonly onPassword: (reason: "locked" | "wrongPassword") => void;
  readonly onError: (reason: PdfReason) => void;
  readonly onChanged: () => void;
  /** This page can't be shown, or a picture on it; null: all is there. */
  readonly onMissing: (page: HTMLElement, what: "page" | "picture" | null) => void;
}

type ViewerModule = typeof import("pdfjs-dist/web/pdf_viewer.mjs");
let viewerModulePromise: Promise<ViewerModule> | null = null;

function loadViewerModule(): Promise<ViewerModule> {
  if (!viewerModulePromise) {
    installImageDecoderShim();
    pdfjs.GlobalWorkerOptions.workerSrc = new URL("pdf/pdf.worker.sparse.mjs", location.href).href;
    (globalThis as WithPdfjsLib).pdfjsLib = { ...pdfjs, TextLayer: OwnTextLayer };
    viewerModulePromise = import("pdfjs-dist/web/pdf_viewer.mjs");
  }
  return viewerModulePromise;
}

/** Ensures a `.tine-highlights` slot sits between canvas and textLayer for row 71. */
function ensureHighlightSlot(pageDiv: HTMLElement): void {
  if (pageDiv.querySelector(":scope > .tine-highlights")) return;
  const slot = document.createElement("div");
  slot.className = "tine-highlights";
  slot.setAttribute("aria-hidden", "true");
  const textLayer = pageDiv.querySelector(":scope > .textLayer");
  if (textLayer) pageDiv.insertBefore(slot, textLayer);
  else pageDiv.append(slot);
}

export class PdfDocumentView {
  private readonly container: HTMLDivElement;
  private readonly viewerEl: HTMLDivElement;
  private readonly outlineEl: HTMLElement;
  private readonly cb: ViewerCallbacks;
  private eventBus: EventBus | null = null;
  private linkService: PDFLinkService | null = null;
  private findController: PDFFindController | null = null;
  private viewer: PDFViewer | null = null;
  private findState: ViewerModule["FindState"] | null = null;
  private doc: pdfjs.PDFDocumentProxy | null = null;
  /** What is being read opens there. */
  private wantedPage: number | null = null;
  private loadingTask: pdfjs.PDFDocumentLoadingTask | null = null;
  private transport: RangeParts | null = null;
  private probeAbort: AbortController | null = null;
  private passwordSubmit: ((password: string) => void) | null = null;
  private detachSelection: (() => void) | null = null;

  private loadSeq = 0;
  private targetPage = 1;
  private sharpSent = false;
  private userMoved = false;
  /** Something that is to be seen, or comes next, is not drawn yet. */
  private isDrawing = true;
  /** The first place of this document that was told; null: none yet. A new reader made there would be the same as this one. */
  private began: string | null = null;
  private saidCalm = false;
  private outlineOpen = false;
  private maxScale = MAX_ZOOM;
  private scalePreset = "page-width";
  private lastScroll = 0;
  private calmTimer = 0;
  private placeTimer = 0;
  private currentQuery = "";
  /** The places left by a link, and those left by going back. */
  private ways: { readonly Back: string[]; readonly Forward: string[] } = { Back: [], Forward: [] };
  private pinchStartDist = 0;
  private pinchStartScale = 1;

  constructor(container: HTMLDivElement, viewerEl: HTMLDivElement, outlineEl: HTMLElement, cb: ViewerCallbacks) {
    this.container = container;
    this.viewerEl = viewerEl;
    this.outlineEl = outlineEl;
    this.cb = cb;
    this.bindContainerEvents();
  }

  private bindContainerEvents(): void {
    const markMoved = (): void => {
      this.userMoved = true;
    };
    this.container.addEventListener("wheel", (e) => {
      this.userMoved = true;
      if (e.ctrlKey || e.metaKey) {
        e.preventDefault();
        const factor = e.deltaY < 0 ? 1.12 : 1 / 1.12;
        this.zoomAround(this.currentScale() * factor, e.clientX, e.clientY);
      }
    }, { passive: false });
    this.container.addEventListener("pointerdown", markMoved, { passive: true });
    this.container.addEventListener("keydown", (e) => {
      if (e.key === "PageDown" || e.key === "PageUp" || e.key === "ArrowDown" || e.key === "ArrowUp" || e.key === "Home" || e.key === "End" || e.key === " ") {
        this.userMoved = true;
      }
    });
    this.container.addEventListener("touchstart", (e) => {
      this.userMoved = true;
      if (e.touches.length === 2) {
        const [a, b] = [e.touches[0]!, e.touches[1]!];
        this.pinchStartDist = Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY);
        this.pinchStartScale = this.currentScale();
      }
    }, { passive: true });
    this.container.addEventListener("touchmove", (e) => {
      if (e.touches.length === 2 && this.pinchStartDist > 0) {
        e.preventDefault();
        const [a, b] = [e.touches[0]!, e.touches[1]!];
        const dist = Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY);
        const midX = (a.clientX + b.clientX) / 2;
        const midY = (a.clientY + b.clientY) / 2;
        this.zoomAround(this.pinchStartScale * (dist / this.pinchStartDist), midX, midY);
      }
    }, { passive: false });
    this.container.addEventListener("touchend", () => {
      this.pinchStartDist = 0;
    }, { passive: true });
    this.container.addEventListener("scroll", () => {
      this.lastScroll = performance.now();
      this.leavesRest();
      this.schedulePlace();
    }, { passive: true });
    // Capture-phase guard: no link inside a PDF may ever navigate the webview directly.
    this.container.addEventListener("click", (e) => {
      if (!(e.target instanceof Element)) return;
      const anchor = e.target.closest("a");
      if (!anchor) return;
      const external = anchor.dataset.externalUrl;
      if (external) {
        e.preventDefault();
        e.stopPropagation();
        this.cb.onExternal(external);
        return;
      }
      const href = anchor.getAttribute("href");
      if (href && !href.startsWith("#")) {
        e.preventDefault();
        e.stopPropagation();
        this.cb.onExternal(href);
      }
    }, true);
    this.detachSelection = attachSelection(this.viewerEl);
  }

  private async ensureViewer(): Promise<void> {
    if (this.viewer) return;
    const mod = await loadViewerModule();
    this.findState = mod.FindState;
    const eventBus = new mod.EventBus();
    const onExternal = this.cb.onExternal;
    const follow = (goes: () => void): void => this.follow(goes);
    class SafeLinkService extends mod.PDFLinkService {
      override goToDestination(dest: PdfDest): Promise<void> {
        let gone = Promise.resolve();
        follow(() => void (gone = super.goToDestination(dest)));
        return gone;
      }
      override addLinkAttributes(link: HTMLAnchorElement, url: string): void {
        link.href = "#";
        link.title = url;
        link.rel = "noreferrer";
        link.removeAttribute("target");
        link.dataset.externalUrl = url;
        link.onclick = (e: MouseEvent) => {
          e.preventDefault();
          e.stopPropagation();
          onExternal(url);
          return false;
        };
      }
    }
    // PDFLinkService.#goToDestinationHelper attaches a one-shot `textlayerrendered`
    // listener that calls `textLayer.div.focus()` without `preventScroll`; if the user
    // moves to another page or rotates before the old target renders, WebKitGTK yanks
    // the viewport back to center the old page. Drop that listener on the link bus.
    const linkEventBus: EventBus = {
      on(name, listener, options) {
        if ((name as string) !== "textlayerrendered") eventBus.on(name, listener, options);
      },
      off: eventBus.off.bind(eventBus),
      dispatch: eventBus.dispatch.bind(eventBus),
    };
    const linkService = new SafeLinkService({ eventBus: linkEventBus, externalLinkRel: "noreferrer" });
    const findController = new mod.PDFFindController({
      eventBus,
      linkService,
      updateMatchesCountOnProgress: true,
    });
    const viewer = new mod.PDFViewer({
      container: this.container,
      viewer: this.viewerEl,
      eventBus,
      linkService,
      findController,
      removePageBorders: true,
      textLayerMode: 1,
      annotationMode: pdfjs.AnnotationMode.ENABLE,
      annotationEditorMode: 0,
      maxCanvasPixels: MAX_CANVAS_PIXELS,
      maxCanvasDim: MAX_CANVAS_DIM,
      capCanvasAreaFactor: 200,
      enableDetailCanvas: false,
      enableAutoLinking: true,
    });
    linkService.setViewer(viewer);

    // Calm rendering queue: skip drawing pages rushed past during fast scroll/scrub.
    const queue = viewer.renderingQueue;
    const origRender = queue.renderHighestPriority.bind(queue);
    queue.renderHighestPriority = (currentlyVisiblePages) => {
      const since = performance.now() - this.lastScroll;
      if (since < CALM_MS) {
        clearTimeout(this.calmTimer);
        this.calmTimer = window.setTimeout(() => queue.renderHighestPriority(), CALM_MS - since + 8);
        return;
      }
      origRender(currentlyVisiblePages);
    };

    const forces = viewer.forceRendering.bind(viewer);
    viewer.forceRendering = (visible) => {
      const isDrawing = forces(visible);
      if (isDrawing) this.leavesRest();
      else if (this.isDrawing) this.schedulePlace();
      this.isDrawing = isDrawing;
      return isDrawing;
    };

    eventBus.on("pagerendered", (e: PageRenderedEvent) => {
      ensureHighlightSlot(e.source.div);
      const lacks = [...(e.source.pdfPage?.objs ?? [])].some(([id]) => id.startsWith("missing_"));
      this.cb.onMissing(e.source.div, e.error ? "page" : lacks ? "picture" : null);
      if (!this.sharpSent && e.pageNumber === this.targetPage) {
        this.sharpSent = true;
        requestAnimationFrame(() => requestAnimationFrame(() => this.cb.onSharp()));
      }
    });
    eventBus.on("pagechanging", (e) => {
      if (this.doc) this.cb.onPage(e.pageNumber, this.doc.numPages);
      this.schedulePlace();
    });
    eventBus.on("scalechanging", (e) => {
      this.scalePreset = e.presetValue ?? e.scale.toFixed(3);
      this.cb.onScale(e.scale, this.scalePreset);
      this.schedulePlace();
    });
    eventBus.on("updatefindmatchescount", (e: MatchesCountEvent) => {
      if (!this.currentQuery) return;
      const { current, total } = e.matchesCount;
      this.cb.onFind({ state: total > 0 ? "found" : "none", current, total });
    });
    eventBus.on("updatefindcontrolstate", (e: FindControlStateEvent) => {
      if (!this.currentQuery || !this.findState) return;
      const { current, total } = e.matchesCount;
      if (e.state === this.findState.PENDING) this.cb.onFind({ state: "pending", current, total });
      else if (e.state === this.findState.NOT_FOUND) this.cb.onFind({ state: "none", current: 0, total: 0 });
      else this.cb.onFind({ state: total > 0 ? "found" : "none", current, total });
    });

    this.eventBus = eventBus;
    this.linkService = linkService;
    this.findController = findController;
    this.viewer = viewer;
  }

  async load(url: string, kept: string | null, jumpPage: number | null, search: string | null): Promise<void> {
    const seq = ++this.loadSeq;
    this.wantedPage = jumpPage;
    await this.unload();
    await this.ensureViewer();
    if (seq !== this.loadSeq) return;

    const place = parsePlace(kept);
    this.outlineOpen = place.outline;
    this.userMoved = false;
    this.isDrawing = true;
    this.began = null;
    this.saidCalm = false;
    this.sharpSent = false;
    this.passwordSubmit = null;
    this.ways = { Back: [], Forward: [] };
    this.cb.onWays(false, false);

    const abort = new AbortController();
    this.probeAbort = abort;
    const probed = await probeRange(url, abort.signal);
    if (seq !== this.loadSeq) return;
    if ("reason" in probed) {
      this.cb.onError(probed.reason);
      return;
    }

    const transport = new RangeParts(probed.ok.length, probed.ok.bytes, url, () => {
      if (seq === this.loadSeq) this.cb.onChanged();
    });
    this.transport = transport;

    const loadingTask = pdfjs.getDocument({
      range: transport,
      rangeChunkSize: CHUNK_SIZE,
      disableAutoFetch: true,
      disableStream: true,
      enableXfa: false,
      useSystemFonts: false,
      canvasMaxAreaInBytes: 4 * MAX_IMAGE_SIZE,
      maxImageSize: typeof OffscreenCanvas === "function" ? -1 : MAX_IMAGE_SIZE,
      cMapUrl: new URL("pdf/cmaps/", location.href).href,
      cMapPacked: true,
      standardFontDataUrl: new URL("pdf/standard_fonts/", location.href).href,
      wasmUrl: new URL("pdf/wasm/", location.href).href,
      iccUrl: new URL("pdf/iccs/", location.href).href,
    });
    this.loadingTask = loadingTask;

    loadingTask.onPassword = (updatePassword: (pw: string) => void, reason: number) => {
      if (seq !== this.loadSeq) return;
      this.passwordSubmit = updatePassword;
      this.cb.onPassword(reason === pdfjs.PasswordResponses.INCORRECT_PASSWORD ? "wrongPassword" : "locked");
    };

    let doc: pdfjs.PDFDocumentProxy;
    try {
      doc = await loadingTask.promise;
    } catch (e) {
      if (seq !== this.loadSeq) return;
      this.cb.onError(reasonOfError(e instanceof Error ? e : null));
      return;
    }
    if (seq !== this.loadSeq) {
      void loadingTask.destroy();
      return;
    }

    // Validate document structure & first/target page bounds BEFORE handing to PDFViewer.
    const inAll = doc.numPages;
    const numPages = Math.min(inAll, MAX_PAGES);
    if (inAll > numPages) Object.defineProperty(doc, "numPages", { value: numPages });
    if (!Number.isInteger(numPages) || numPages <= 0) {
      void loadingTask.destroy();
      this.cb.onError("empty");
      return;
    }

    const wantedPage = Math.max(1, Math.min(this.wantedPage ?? place.page, numPages));
    const checkPage = async (n: number): Promise<{ readonly ok: number } | { readonly reason: PdfReason }> => {
      let page: pdfjs.PDFPageProxy;
      try {
        page = await doc.getPage(n);
      } catch (e) {
        return { reason: reasonOfError(e instanceof Error ? e : null) };
      }
      const vp = page.getViewport({ scale: 1 });
      if (!Number.isFinite(vp.width) || !Number.isFinite(vp.height) || vp.width <= 0 || vp.height <= 0) {
        return { reason: "damaged" };
      }
      return { ok: Math.max(vp.width, vp.height) };
    };

    const firstCheck = await checkPage(1);
    if (seq !== this.loadSeq) {
      void loadingTask.destroy();
      return;
    }
    if ("reason" in firstCheck) {
      void loadingTask.destroy();
      this.cb.onError(firstCheck.reason);
      return;
    }
    let longestPt = firstCheck.ok;
    if (wantedPage !== 1) {
      const targetCheck = await checkPage(wantedPage);
      if (seq !== this.loadSeq) {
        void loadingTask.destroy();
        return;
      }
      if ("reason" in targetCheck) {
        void loadingTask.destroy();
        this.cb.onError(targetCheck.reason);
        return;
      }
      longestPt = Math.max(longestPt, targetCheck.ok);
    }

    this.maxScale = Math.min(MAX_ZOOM, MAX_EDGE / Math.max(1, longestPt));
    this.doc = doc;
    const getPage = doc.getPage.bind(doc);
    doc.getPage = (n) => {
      const page = getPage(n);
      page.catch(() => {
        const div = this.doc === doc ? this.viewer?.getPageView(n - 1)?.div : undefined;
        if (div) this.cb.onMissing(div, "page");
      });
      return page;
    };
    this.targetPage = wantedPage;
    this.passwordSubmit = null;

    const viewer = this.viewer!;
    const linkService = this.linkService!;
    const findController = this.findController!;
    linkService.setDocument(doc, null);
    findController.setDocument(doc);
    viewer.setDocument(doc);

    await viewer.pagesPromise?.catch(() => undefined);
    if (seq !== this.loadSeq || this.doc !== doc) return;

    viewer.pagesRotation = place.rotation;
    this.applyScaleValue(place.scale);
    if (!this.userMoved) {
      viewer.currentPageNumber = wantedPage;
      if (this.wantedPage === null && (place.top > 0 || place.left > 0)) {
        requestAnimationFrame(() => {
          if (seq !== this.loadSeq || this.userMoved) return;
          this.scrollTo({ ...place, page: wantedPage });
        });
      }
    }
    this.cb.onPage(viewer.currentPageNumber, numPages);

    const rawOutline = await doc.getOutline().catch(() => null);
    if (seq !== this.loadSeq) return;
    const outline = rawOutline as readonly RawOutlineItem[] | null;
    renderOutline(this.outlineEl, outline, {
      onDest: (dest: PdfDest) => {
        this.userMoved = true;
        void linkService.goToDestination(dest);
      },
      onExternal: this.cb.onExternal,
    });
    this.cb.onLoaded(numPages, inAll);
    if (search) this.find(search, false, false);
    this.schedulePlace();
  }

  submitPassword(password: string): void {
    this.passwordSubmit?.(password);
  }

  async unload(): Promise<void> {
    clearTimeout(this.calmTimer);
    clearTimeout(this.placeTimer);
    this.probeAbort?.abort();
    this.probeAbort = null;
    this.transport?.abort();
    this.transport = null;
    this.passwordSubmit = null;
    this.viewer?.setDocument(null);
    this.linkService?.setDocument(null, null);
    this.findController?.setDocument(null);
    this.viewer?.cleanup();
    OwnTextLayer.cleanup();
    const task = this.loadingTask;
    this.doc = null;
    this.loadingTask = null;
    if (task) await task.destroy().catch(() => undefined);
  }

  destroy(): void {
    ++this.loadSeq;
    void this.unload();
    this.detachSelection?.();
    this.detachSelection = null;
  }

  jumpTo(page: number): void {
    if (!this.viewer || !this.doc) return void (this.wantedPage = page); // it is being read, or waits for its password
    const clamped = Math.max(1, Math.min(Math.trunc(page), this.doc.numPages));
    this.userMoved = true;
    this.targetPage = clamped;
    this.viewer.currentPageNumber = clamped;
    this.schedulePlace();
  }

  private scrollTo({ page, top, left }: ParsedPlace): void {
    const div = this.viewer?.getPageView(page - 1)?.div;
    if (!div) return;
    if (top > 0) this.container.scrollTop = div.offsetTop + top * div.offsetHeight;
    if (left > 0) this.container.scrollLeft = left * div.offsetWidth;
  }

  /** Goes somewhere by a link, so that one can come back. */
  follow(goes: () => void): void {
    const from = this.currentKept();
    if (from !== null) {
      this.ways.Back.push(from);
      this.ways.Forward.length = 0;
      this.cb.onWays(true, false);
    }
    goes();
  }

  stepWay(way: "Back" | "Forward"): void {
    const [from, to] = [this.currentKept(), this.ways[way].pop()];
    if (from === null || to === undefined) return;
    this.ways[way === "Back" ? "Forward" : "Back"].push(from);
    this.cb.onWays(this.ways.Back.length > 0, this.ways.Forward.length > 0);
    const place = parsePlace(to);
    this.jumpTo(place.page);
    this.scrollTo(place);
  }

  stepPage(delta: 1 | -1): void {
    if (!this.viewer) return;
    this.jumpTo(this.viewer.currentPageNumber + delta);
  }

  currentPage(): number {
    return this.viewer?.currentPageNumber ?? 1;
  }

  currentScale(): number {
    return this.viewer?.currentScale ?? 1;
  }

  setScalePreset(preset: "page-width" | "page-fit"): void {
    if (!this.viewer) return;
    this.scalePreset = preset;
    this.viewer.currentScaleValue = preset;
    if (this.viewer.currentScale > this.maxScale) {
      this.viewer.currentScale = this.maxScale;
    }
  }

  setNumericScale(scale: number): void {
    if (!this.viewer) return;
    const clamped = Math.min(this.maxScale, Math.max(MIN_ZOOM, scale));
    this.scalePreset = clamped.toFixed(3);
    this.viewer.currentScale = clamped;
  }

  private applyScaleValue(value: string): void {
    if (!this.viewer) return;
    if (value === "page-width" || value === "page-fit") {
      this.setScalePreset(value);
      return;
    }
    const num = Number(value);
    if (Number.isFinite(num) && num > 0) this.setNumericScale(num);
    else this.setScalePreset("page-width");
  }

  zoomStep(direction: 1 | -1): void {
    const now = this.currentScale();
    if (direction > 0) {
      const next = ZOOM_STEPS.find((s) => s > now + 0.01 && s <= this.maxScale) ?? this.maxScale;
      this.setNumericScale(next);
    } else {
      const prev = [...ZOOM_STEPS].reverse().find((s) => s < now - 0.01) ?? MIN_ZOOM;
      this.setNumericScale(prev);
    }
  }

  private zoomAround(nextScale: number, clientX: number, clientY: number): void {
    if (!this.viewer) return;
    const oldScale = this.viewer.currentScale;
    const clamped = Math.min(this.maxScale, Math.max(MIN_ZOOM, nextScale));
    if (Math.abs(clamped - oldScale) < 0.002) return;
    const rect = this.container.getBoundingClientRect();
    const ox = clientX - rect.left;
    const oy = clientY - rect.top;
    const ratio = clamped / oldScale;
    const nextLeft = (this.container.scrollLeft + ox) * ratio - ox;
    const nextTop = (this.container.scrollTop + oy) * ratio - oy;
    this.setNumericScale(clamped);
    this.container.scrollLeft = Math.max(0, nextLeft);
    this.container.scrollTop = Math.max(0, nextTop);
  }

  rotateClockwise(): void {
    if (!this.viewer || !this.doc) return;
    const page = this.viewer.currentPageNumber;
    const beforePv = this.viewer.getPageView(page - 1);
    const relTop =
      beforePv && beforePv.div.offsetHeight > 0
        ? Math.max(0, Math.min(1, (this.container.scrollTop - beforePv.div.offsetTop) / beforePv.div.offsetHeight))
        : 0;
    this.userMoved = true;
    this.targetPage = page;
    this.viewer.pagesRotation = (this.viewer.pagesRotation + 90) % 360;
    if (this.viewer.currentScale > this.maxScale) {
      this.viewer.currentScale = this.maxScale;
    }
    this.viewer.currentPageNumber = page;
    const restore = (): void => {
      if (!this.viewer || !this.doc) return;
      const pv = this.viewer.getPageView(page - 1);
      if (pv && pv.div.offsetHeight > 0) {
        this.container.scrollTop = pv.div.offsetTop + relTop * pv.div.offsetHeight;
      }
      this.viewer.update();
    };
    restore();
    requestAnimationFrame(restore);
    this.schedulePlace();
  }

  setOutlineOpen(open: boolean): void {
    this.outlineOpen = open;
    this.schedulePlace();
  }

  relayout(): void {
    if (!this.viewer) return;
    if (this.scalePreset === "page-width" || this.scalePreset === "page-fit") {
      this.setScalePreset(this.scalePreset);
    } else {
      this.viewer.update();
    }
  }

  find(query: string, again: boolean, findPrevious: boolean): void {
    this.currentQuery = query;
    if (!this.eventBus) return;
    if (!query) {
      this.eventBus.dispatch("findbarclose", { source: window });
      this.cb.onFind({ state: "idle", current: 0, total: 0 });
      return;
    }
    this.eventBus.dispatch("find", {
      source: window,
      type: again ? "again" : "",
      query,
      phraseSearch: true,
      caseSensitive: false,
      entireWord: false,
      highlightAll: true,
      findPrevious,
    });
  }

  clearFind(): void {
    this.currentQuery = "";
    this.eventBus?.dispatch("findbarclose", { source: window });
    this.cb.onFind({ state: "idle", current: 0, total: 0 });
  }

  currentKept(): string | null {
    if (!this.viewer || !this.doc) return null;
    const page = this.viewer.currentPageNumber;
    const pv = this.viewer.getPageView(page - 1);
    let top = 0;
    let left = 0;
    if (pv && pv.div.offsetHeight > 0) {
      top = Math.max(0, Math.min(1, (this.container.scrollTop - pv.div.offsetTop) / pv.div.offsetHeight));
    }
    if (pv && pv.div.offsetWidth > 0) {
      left = Math.max(0, Math.min(1, this.container.scrollLeft / pv.div.offsetWidth));
    }
    return formatPlace({
      page,
      top,
      left,
      scale: this.scalePreset,
      rotation: this.viewer.pagesRotation,
      outline: this.outlineOpen,
    });
  }

  private schedulePlace(): void {
    clearTimeout(this.placeTimer);
    this.placeTimer = window.setTimeout(() => {
      const kept = this.currentKept();
      if (kept === null) return;
      this.began ??= kept;
      this.saidCalm = !this.isDrawing && kept !== this.began;
      this.cb.onPlace(kept, this.saidCalm);
    }, PLACE_REST_MS);
  }

  /** Told at once: a new reader may be on its way for the place where he was. */
  private leavesRest(): void {
    if (!this.saidCalm) return;
    this.saidCalm = false;
    const kept = this.currentKept();
    if (kept !== null) this.cb.onPlace(kept, false);
  }
}

export { FileChangedError };
