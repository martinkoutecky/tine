// Strict TypeScript declarations for pdfjs-dist/web/pdf_viewer.mjs (avoiding `any` in pdfjs's own .d.ts).
declare module "pdfjs-dist/web/pdf_viewer.css";

declare module "pdfjs-dist/web/pdf_viewer.mjs" {
  import type { PageViewport, PDFDocumentProxy } from "pdfjs-dist";

  export type PdfDest = string | readonly (string | number | boolean | null | { readonly num: number; readonly gen: number } | { readonly name: string })[];

  export interface PageRenderedEvent {
    readonly pageNumber: number;
    readonly cssTransform?: boolean;
    readonly isDetailView?: boolean;
    readonly error?: Error | null;
    readonly source: PDFPageView;
  }

  export interface PageChangingEvent {
    readonly pageNumber: number;
    readonly previous: number;
  }

  export interface ScaleChangingEvent {
    readonly scale: number;
    readonly presetValue?: string;
  }

  export interface MatchesCountEvent {
    readonly matchesCount: { readonly current: number; readonly total: number };
  }

  export interface FindControlStateEvent {
    readonly state: number;
    readonly previous: boolean;
    readonly matchesCount: { readonly current: number; readonly total: number };
  }

  export interface FindDispatchPayload {
    readonly source: Window;
    readonly type: "" | "again" | "highlightallchange" | "casesensitivitychange";
    readonly query: string;
    readonly phraseSearch: boolean;
    readonly caseSensitive: boolean;
    readonly entireWord: boolean;
    readonly highlightAll: boolean;
    readonly findPrevious: boolean;
  }

  export interface EventBusOptions {
    readonly signal?: AbortSignal;
    readonly once?: boolean;
  }

  export interface EventBusMap {
    readonly pagesinit: () => void;
    readonly pagerendered: (e: PageRenderedEvent) => void;
    readonly pagechanging: (e: PageChangingEvent) => void;
    readonly scalechanging: (e: ScaleChangingEvent) => void;
    readonly updatefindmatchescount: (e: MatchesCountEvent) => void;
    readonly updatefindcontrolstate: (e: FindControlStateEvent) => void;
  }

  export class EventBus {
    on<K extends keyof EventBusMap>(eventName: K, listener: EventBusMap[K], options?: EventBusOptions): void;
    off<K extends keyof EventBusMap>(eventName: K, listener: EventBusMap[K]): void;
    dispatch(eventName: "find", data: FindDispatchPayload): void;
    dispatch(eventName: "findbarclose", data: { readonly source: Window }): void;
  }

  export interface PDFLinkServiceOptions {
    readonly eventBus: EventBus;
    readonly externalLinkTarget?: number;
    readonly externalLinkRel?: string;
    readonly ignoreDestinationZoom?: boolean;
  }

  export class PDFLinkService {
    externalLinkEnabled: boolean;
    constructor(options?: PDFLinkServiceOptions);
    setDocument(pdfDocument: PDFDocumentProxy | null, baseUrl?: string | null): void;
    setViewer(pdfViewer: PDFViewer): void;
    goToDestination(dest: PdfDest): Promise<void>;
    goToPage(val: number | string): void;
    addLinkAttributes(link: HTMLAnchorElement, url: string, newWindow?: boolean): void;
  }

  export interface PDFFindControllerOptions {
    readonly linkService: PDFLinkService;
    readonly eventBus: EventBus;
    readonly delay?: number;
    readonly updateMatchesCountOnProgress?: boolean;
  }

  export class PDFFindController {
    constructor(options: PDFFindControllerOptions);
    setDocument(pdfDocument: PDFDocumentProxy | null): void;
  }

  export interface PDFRenderingQueue {
    renderHighestPriority(currentlyVisiblePages?: PDFVisiblePages): void;
  }

  export interface PDFVisiblePages {
    readonly views: readonly { readonly id: number }[];
  }

  export interface PDFPageView {
    readonly id: number;
    readonly div: HTMLDivElement;
    readonly renderingState: number;
    readonly viewport: PageViewport;
    /** `objs`: what is drawn on it, by names. */
    readonly pdfPage: { readonly objs: Iterable<readonly [string, ImageBitmap | null]> } | null;
    readonly textLayer?: { readonly div: HTMLDivElement } | null;
  }

  export interface PDFViewerOptions {
    readonly container: HTMLDivElement;
    readonly viewer?: HTMLDivElement;
    readonly eventBus: EventBus;
    readonly linkService?: PDFLinkService;
    readonly findController?: PDFFindController;
    readonly removePageBorders?: boolean;
    readonly textLayerMode?: number;
    readonly annotationMode?: number;
    readonly annotationEditorMode?: number;
    readonly maxCanvasPixels?: number;
    readonly maxCanvasDim?: number;
    readonly capCanvasAreaFactor?: number;
    readonly enableDetailCanvas?: boolean;
    readonly enableAutoLinking?: boolean;
  }

  export class PDFViewer {
    readonly renderingQueue: PDFRenderingQueue;
    /** Whether something is still to be drawn. */
    forceRendering(currentlyVisiblePages?: PDFVisiblePages): boolean;
    readonly pagesCount: number;
    readonly pagesPromise: Promise<void> | null;
    currentPageNumber: number;
    currentScale: number;
    currentScaleValue: string;
    pagesRotation: number;
    constructor(options: PDFViewerOptions);
    setDocument(pdfDocument: PDFDocumentProxy | null): void;
    getPageView(index: number): PDFPageView | undefined;
    cleanup(): void;
    update(): void;
  }

  export const FindState: {
    readonly FOUND: number;
    readonly NOT_FOUND: number;
    readonly WRAPPED: number;
    readonly PENDING: number;
  };
}
