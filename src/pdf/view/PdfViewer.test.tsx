import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { readFileSync } from "node:fs";
import { Show, createEffect, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { makePdfRoute } from "../../navigation/router";
import type { PdfRoute } from "../../navigation/routeTypes";
import { publishPdfNavigationIntent } from "../../navigation/pdfNavigation";
import { backend } from "../../interface/backend";
import { PUBLISHED_META_NAME } from "../../interface/publishedFlags";
import { setToasts, toasts } from "../../toasts";
import type { Highlight } from "../../interface/ipc.gen";
import { loadFeed, resetStore } from "../../document";
import {
  KeyedPdfViewer as OwnedKeyedPdfViewer,
  PdfViewer as OwnedPdfViewer,
  PDF_CANVAS_CACHE_PIXEL_BUDGET,
  PDF_FIND_MATCH_CAP,
  isPdfAreaModifier,
} from "./PdfViewer";
import {
  activatePdfOwnership,
  currentPdfOwnership,
  drainPdfWork,
  resetPdfOwnershipForTest,
  retirePdfOwnership,
  type PdfOwnership,
} from "../pdfOwnership";
import { pdfHighlightSessionCount } from "./pdfHighlightState";
import { sharedPdfDocumentCount } from "./pdfDocumentShare";
import {
  clearTransientLayersForTest,
  dismissTopTransient,
  registerTransientLayer,
} from "../../actions/transientLayers";

const getDocumentMock = vi.hoisted(() => vi.fn());

function testPdfOwner(): PdfOwnership {
  return currentPdfOwnership() ?? activatePdfOwnership("/test/pdf-graph");
}

function PdfViewer(props: {
  filename: string;
  label: string;
  owner?: PdfOwnership;
  page?: number;
  navigation?: () => any;
  onViewState?: (state: { page: number; scale: number }) => void;
  focused?: () => boolean;
}) {
  return <OwnedPdfViewer {...props} owner={props.owner ?? testPdfOwner()} />;
}

function KeyedPdfViewer(props: { target: () => any }) {
  const [route, setRoute] = createSignal<PdfRoute | null>(null);
  createEffect(() => {
    const target = props.target();
    if (!target) { setRoute(null); return; }
    const previous = route();
    if (previous && previous.filename === target.filename) {
      if (target.page !== undefined || target.highlightId !== undefined) {
        publishPdfNavigationIntent(previous.viewId, { page: target.page, highlightId: target.highlightId });
      }
    } else {
      const next = makePdfRoute(target.filename, target.label, { page: target.page });
      setRoute(next);
      publishPdfNavigationIntent(next.viewId, { page: target.page, highlightId: target.highlightId });
    }
  });
  return <OwnedKeyedPdfViewer route={route} owner={() => props.target()?.owner ?? testPdfOwner()} />;
}

vi.mock("pdfjs-dist", () => ({
  GlobalWorkerOptions: {},
  getDocument: getDocumentMock,
  TextLayer: class {
    render() {
      return Promise.resolve();
    }

    update() {
      return Promise.resolve();
    }
  },
}));

vi.mock("pdfjs-dist/legacy/build/pdf.worker.min.mjs?url", () => ({
  default: "pdf.worker.test.js",
}));

async function flush() {
  for (let i = 0; i < 16; i++) await Promise.resolve();
}

class TestIntersectionObserver {
  static instances: TestIntersectionObserver[] = [];
  readonly elements: Element[] = [];

  constructor(private readonly callback: IntersectionObserverCallback) {
    TestIntersectionObserver.instances.push(this);
  }

  observe(element: Element) {
    this.elements.push(element);
  }

  unobserve() {}
  disconnect() {}
  takeRecords() { return []; }

  show(element: Element) {
    this.callback([{ isIntersecting: true, target: element } as IntersectionObserverEntry], this as unknown as IntersectionObserver);
  }

  hide(element: Element) {
    this.callback([{ isIntersecting: false, target: element } as IntersectionObserverEntry], this as unknown as IntersectionObserver);
  }
}

function page(width: number, height: number) {
  return {
    getViewport: vi.fn(({ scale }: { scale: number }) => ({ width: width * scale, height: height * scale })),
    getTextContent: vi.fn().mockResolvedValue({ items: [] }),
    render: vi.fn().mockReturnValue({ promise: Promise.resolve(), cancel: vi.fn() }), cleanup: vi.fn(() => true),
  };
}

function documentWithPages(pages: ReturnType<typeof page>[]) {
  return {
    numPages: pages.length,
    getPage: vi.fn((number: number) => Promise.resolve(pages[number - 1])),
    getOutline: vi.fn().mockResolvedValue([]),
    getDestination: vi.fn().mockResolvedValue(null),
    getPageIndex: vi.fn().mockResolvedValue(0),
    loadingTask: { destroy: vi.fn().mockResolvedValue(undefined) },
  };
}

/** View position never reaches the graph: the only graph writers left on the
 *  PDF surface are annotation writes (highlights, area crops). Spy on both. */
function spyGraphWrites(failure?: Error) {
  const highlights = vi.spyOn(backend(), "writeHighlights");
  const crops = vi.spyOn(backend(), "savePdfAreaImage");
  if (failure) { highlights.mockRejectedValue(failure); crops.mockRejectedValue(failure); }
  else { highlights.mockResolvedValue([]); crops.mockResolvedValue(""); }
  return { calls: () => [...highlights.mock.calls, ...crops.mock.calls] };
}

describe("PdfViewer resource safety", () => {
  beforeEach(() => {
    getDocumentMock.mockReset();
    TestIntersectionObserver.instances = [];
    vi.stubGlobal("IntersectionObserver", TestIntersectionObserver);
    Object.defineProperty(HTMLElement.prototype, "scrollIntoView", {
      configurable: true,
      value: vi.fn(),
    });
    Object.defineProperty(document, "elementFromPoint", {
      configurable: true,
      value: vi.fn(),
    });
    vi.spyOn(backend(), "readHighlights").mockResolvedValue([]);
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
    document.body.replaceChildren();
    resetPdfOwnershipForTest(); // a viewless session with unsaved work outlives its view
    Reflect.deleteProperty(HTMLElement.prototype, "scrollIntoView");
    Reflect.deleteProperty(document, "elementFromPoint");
  });

  it("shows an error and creates no page wrappers when pdf.js rejects the document", async () => {
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1, 2, 3]));
    getDocumentMock.mockReturnValue({ promise: Promise.reject(new Error("invalid pdf")), destroy: vi.fn().mockResolvedValue(undefined) });

    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="bad.pdf" label="Bad PDF" />, host);
    try {
      await flush();

      expect(host.querySelector(".pdf-load-error")?.textContent).toContain("Couldn't load this PDF");
      expect(host.querySelector(".pdf-load-error")?.textContent).toContain("invalid pdf");
      expect(host.querySelector(".pdf-page")).toBeNull();
    } finally {
      dispose();
    }
  });

  it("renders visible high-zoom tiles through the mounted reader", async () => {
    vi.spyOn(backend() as any, "openPdf").mockResolvedValue({ highlights: [], page: 1, scale: 4 });
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({} as CanvasRenderingContext2D);
    const pdfPage = page(612, 792);
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(documentWithPages([pdfPage])) });
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="large.pdf" label="Large" />, host);
    try {
      await flush();
      const scroller = host.querySelector<HTMLElement>(".pdf-scroll")!;
      const wrapper = host.querySelector<HTMLElement>(".pdf-page")!;
      const box = (width: number, height: number) => ({ left: 0, top: 0, right: width,
        bottom: height, width, height, x: 0, y: 0, toJSON: () => ({}) }) as DOMRect;
      vi.spyOn(scroller, "getBoundingClientRect").mockReturnValue(box(900, 800));
      vi.spyOn(wrapper, "getBoundingClientRect").mockReturnValue(box(2448, 3168));
      TestIntersectionObserver.instances.at(-1)!.show(wrapper);
      await vi.waitFor(() => expect(wrapper.querySelectorAll(".pdf-tile-layer canvas").length).toBeGreaterThan(0));
      expect(pdfPage.render.mock.calls.some(([options]) => Array.isArray(options.transform)
        && options.transform.length === 6)).toBe(true);
    } finally {
      dispose();
    }
  });

  it("inverts high-zoom tiles in the dark theme like the page canvas", async () => {
    localStorage.setItem("ls-pdf-viewer-theme", "dark");
    vi.spyOn(backend() as any, "openPdf").mockResolvedValue({ highlights: [], page: 1, scale: 4 });
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({} as CanvasRenderingContext2D);
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(documentWithPages([page(612, 792)])) });
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="large.pdf" label="Large" />, host);
    try {
      await flush();
      const scroller = host.querySelector<HTMLElement>(".pdf-scroll")!;
      const wrapper = host.querySelector<HTMLElement>(".pdf-page")!;
      const box = (width: number, height: number) => ({ left: 0, top: 0, right: width,
        bottom: height, width, height, x: 0, y: 0, toJSON: () => ({}) }) as DOMRect;
      vi.spyOn(scroller, "getBoundingClientRect").mockReturnValue(box(900, 800));
      vi.spyOn(wrapper, "getBoundingClientRect").mockReturnValue(box(2448, 3168));
      TestIntersectionObserver.instances.at(-1)!.show(wrapper);
      await vi.waitFor(() => expect(wrapper.querySelectorAll(".pdf-tile-layer canvas").length).toBeGreaterThan(0));
      // Every rule that inverts page pixels in the dark theme, applied the way the cascade would.
      const css = readFileSync("src/styles/pdf-workspace.css", "utf8");
      const inverting = [...css.matchAll(/([^{}]+)\{[^}]*filter:\s*invert\(1\)[^}]*\}/g)].map((m) => m[1].trim());
      const inverted = (el: Element) => {
        for (let node: Element | null = el; node; node = node.parentElement) {
          if (inverting.some((selector) => node!.matches(selector))) return true;
        }
        return false;
      };
      expect(inverted(wrapper.querySelector("canvas:not(.pdf-tile-layer canvas)")!)).toBe(true);
      for (const tile of wrapper.querySelectorAll(".pdf-tile-layer canvas")) expect(inverted(tile)).toBe(true);
    } finally {
      dispose();
      localStorage.removeItem("ls-pdf-viewer-theme");
    }
  });

  it("keeps the outline usable when PDF metadata is deeply nested", async () => {
    vi.spyOn(backend(), "openPdf").mockResolvedValue({ highlights: [], page: 1, scale: 1 });
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    const pdf = documentWithPages([page(612, 792)]);
    const root: { title: string; dest: unknown[]; items: unknown[] } = { title: "Top", dest: [0], items: [] };
    let cursor = root;
    for (let i = 0; i < 12000; i++) {
      const child = { title: `Level ${i}`, dest: [0], items: [] };
      cursor.items = [child];
      cursor = child;
    }
    pdf.getOutline.mockResolvedValue([root]);
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(pdf) });
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="paper.pdf" label="Paper" />, host);
    try {
      await flush();
      (host.querySelector('button[title="Outline"]') as HTMLButtonElement).click();
      await flush();
      expect(document.querySelector(".pdf-outline-label")?.textContent).toBe("Top");
    } finally {
      dispose();
    }
  });

  it("rejects an oversized PDF before handing its bytes to pdf.js", async () => {
    const byteLength = 256 * 1024 * 1024 + 1;
    vi.spyOn(backend(), "readAsset").mockResolvedValue({ length: byteLength, byteLength } as Uint8Array);

    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="huge.pdf" label="Huge PDF" />, host);
    try {
      await flush();

      expect(host.querySelector(".pdf-load-error")?.textContent).toContain("larger than 256 MiB");
      expect(getDocumentMock).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });

  it("rejects a page count that would create too many layout nodes", async () => {
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    const pdf = {
      numPages: 5001,
      getPage: vi.fn(),
      loadingTask: { destroy: vi.fn().mockResolvedValue(undefined) },
    };
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(pdf) });

    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="many.pdf" label="Many pages" />, host);
    try {
      await flush();

      expect(host.querySelector(".pdf-load-error")?.textContent).toContain("at most 5000 pages");
      expect(host.querySelector(".pdf-page")).toBeNull();
      expect(pdf.getPage).not.toHaveBeenCalled();
      expect(pdf.loadingTask.destroy).toHaveBeenCalledOnce();
    } finally {
      dispose();
    }
  });

  it("rejects unsafe dimensions on the first page before building the layout", async () => {
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    const pdf = documentWithPages([page(14_401, 792)]);
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(pdf) });

    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="wide.pdf" label="Wide PDF" />, host);
    try {
      await flush();

      expect(host.querySelector(".pdf-load-error")?.textContent).toContain("page 1 is too large");
      expect(host.querySelector(".pdf-page")).toBeNull();
    } finally {
      dispose();
    }
  });

  it("serializes duplicate visibility requests before the page canvas is rendered", async () => {
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({} as CanvasRenderingContext2D);
    const visiblePage = page(612, 792);
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(documentWithPages([visiblePage])) });
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="race.pdf" label="Race PDF" />, host);
    try {
      await flush();
      const pageElement = host.querySelector(".pdf-page")!;
      const observer = TestIntersectionObserver.instances[0];
      observer.show(pageElement);
      observer.show(pageElement);
      await flush();
      expect(visiblePage.render).toHaveBeenCalledOnce();
      expect(host.querySelector(".pdf-load-error")).toBeNull();
    } finally { dispose(); }
  });

  function deferredRender() {
    let resolve = () => {};
    const promise = new Promise<void>((done) => { resolve = done; });
    const task: { promise: Promise<void>; cancel: ReturnType<typeof vi.fn>; onContinue?: (cont: () => void) => void } =
      { promise, cancel: vi.fn() };
    return { task, resolve };
  }

  it("keeps a page's raster on screen while a zoom re-renders it, then swaps in the new one", async () => {
    vi.useFakeTimers();
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({} as CanvasRenderingContext2D);
    const pdfPage = page(612, 792);
    const rerender = deferredRender();
    pdfPage.render
      .mockReturnValueOnce({ promise: Promise.resolve(), cancel: vi.fn() })
      .mockReturnValueOnce(rerender.task);
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(documentWithPages([pdfPage])) });
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="zoom.pdf" label="Zoom" />, host);
    try {
      await flush();
      const wrapper = host.querySelector<HTMLElement>(".pdf-page")!;
      TestIntersectionObserver.instances.at(-1)!.show(wrapper);
      await flush();
      const shown = wrapper.querySelector("canvas")!;
      const shownWidth = shown.width;
      expect(shownWidth).toBeGreaterThan(0);
      (host.querySelector('button[title="Zoom in"]') as HTMLButtonElement).click();
      await vi.advanceTimersByTimeAsync(400);
      await flush();
      expect(pdfPage.render).toHaveBeenCalledTimes(2);
      // While the new raster paints, the old one is still the page's canvas, intact.
      expect(wrapper.querySelector("canvas")).toBe(shown);
      expect(shown.width).toBe(shownWidth);
      rerender.resolve();
      await flush();
      const swapped = wrapper.querySelector("canvas")!;
      expect(swapped).not.toBe(shown);
      expect(swapped.width).toBeGreaterThan(shownWidth);
      expect(shown.width).toBe(0);
    } finally {
      dispose();
      vi.useRealTimers();
    }
  });

  it("pauses a page render that scrolled away so the page now in view paints first", async () => {
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({} as CanvasRenderingContext2D);
    const pages = Array.from({ length: 6 }, () => page(612, 792));
    const passed = deferredRender();
    const current = deferredRender();
    pages[0].render.mockReturnValueOnce(passed.task);
    pages[3].render.mockReturnValueOnce(current.task);
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(documentWithPages(pages)) });
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="fast.pdf" label="Fast" />, host);
    try {
      await flush();
      const wrappers = host.querySelectorAll<HTMLElement>(".pdf-page");
      const observer = TestIntersectionObserver.instances.at(-1)!;
      observer.show(wrappers[0]);
      await flush();
      observer.hide(wrappers[0]);
      observer.show(wrappers[3]);
      await flush();
      expect(pages[3].render).toHaveBeenCalledOnce();
      const resumePassed = vi.fn();
      passed.task.onContinue!(resumePassed);
      expect(resumePassed, "the passed page yields at its next chunk").not.toHaveBeenCalled();
      const continueCurrent = vi.fn();
      current.task.onContinue!(continueCurrent);
      expect(continueCurrent, "the page in view keeps painting").toHaveBeenCalledOnce();
      current.resolve();
      passed.resolve();
      await flush();
    } finally { dispose(); }
  });

  it("zooms one step for a run of small Ctrl+wheel deltas, not one step per event", async () => {
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(documentWithPages([page(612, 792)])) });
    vi.spyOn(backend(), "openPdf").mockResolvedValue({ highlights: [], page: 1, scale: 1 });
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="wheel.pdf" label="Wheel" />, host);
    try {
      await flush();
      const scroller = host.querySelector<HTMLElement>(".pdf-scroll")!;
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "Control", ctrlKey: true }));
      for (let i = 0; i < 10; i++) {
        scroller.dispatchEvent(new WheelEvent("wheel", { deltaY: -3, deltaMode: 0, ctrlKey: true, bubbles: true, cancelable: true }));
      }
      await flush();
      expect(host.querySelector(".pdf-zoom-level")?.textContent).toBe("110%");
    } finally { dispose(); }
  });

  it("stretches a built text layer during a zoom instead of re-laying out its text", async () => {
    vi.useFakeTimers();
    vi.spyOn(backend(), "openPdf").mockResolvedValue({ highlights: [], page: 1, scale: 1 });
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({} as CanvasRenderingContext2D);
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(documentWithPages([page(612, 792)])) });
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="text.pdf" label="Text" />, host);
    try {
      await flush();
      const wrapper = host.querySelector<HTMLElement>(".pdf-page")!;
      TestIntersectionObserver.instances.at(-1)!.show(wrapper);
      await vi.advanceTimersByTimeAsync(150);
      await flush();
      const text = wrapper.querySelector<HTMLElement>(".textLayer")!;
      expect(text.style.getPropertyValue("--scale-factor")).toBe("1");
      (host.querySelector('button[title="Zoom in"]') as HTMLButtonElement).click();
      await flush();
      // Mid-zoom the spans keep their laid-out size; only a transform follows the page.
      expect(text.style.getPropertyValue("--scale-factor")).toBe("1");
      expect(text.style.transform).toBe("scale(1.1)");
    } finally {
      dispose();
      vi.useRealTimers();
    }
  });

  it("prefetches the pages below after a jump back up the document", async () => {
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({} as CanvasRenderingContext2D);
    const pages = Array.from({ length: 10 }, () => page(612, 792));
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(documentWithPages(pages)) });
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="jump.pdf" label="Jump" />, host);
    try {
      await flush();
      const scroller = host.querySelector<HTMLElement>(".pdf-scroll")!;
      Object.defineProperty(scroller, "clientHeight", { configurable: true, value: 800 });
      scroller.scrollTop = 6000;
      scroller.dispatchEvent(new Event("scroll"));
      // An outline or page-number jump lands above: the reader reads on downward.
      scroller.scrollTop = 1800;
      scroller.dispatchEvent(new Event("scroll"));
      await flush();
      TestIntersectionObserver.instances.at(-1)!.show(host.querySelectorAll<HTMLElement>(".pdf-page")[2]);
      await flush();
      expect(pages[2].render).toHaveBeenCalledOnce();
      expect(pages[3].render, "the next page down is prefetched").toHaveBeenCalledOnce();
      expect(pages[1].render, "not the page above the jump target").not.toHaveBeenCalled();
    } finally { dispose(); }
  });

  it("keeps a typed page jump when Enter blurs the page field", async () => {
    vi.spyOn(backend(), "openPdf").mockResolvedValue({ highlights: [], page: 1, scale: 1 });
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(documentWithPages([page(612, 792), page(612, 792)])) });
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="paper.pdf" label="Paper" />, host);
    try {
      await flush();
      const input = host.querySelector(".pdf-page-input") as HTMLInputElement;
      input.focus();
      input.value = "2";
      input.dispatchEvent(new InputEvent("input", { bubbles: true }));
      input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
      await flush();
      expect(document.activeElement).not.toBe(input);
      expect(input.value).toBe("2");
    } finally { dispose(); }
  });

  // Master GH #549 sibling: a published export opens PDFs but has no sidecar to
  // write. The debounced save after a zoom, and the flush on close, were refused
  // and each toasted "Couldn't save PDF view position".
  it("does not try to save the view position in a published export", async () => {
    const meta = document.createElement("meta");
    meta.name = PUBLISHED_META_NAME;
    meta.content = "snapshot.json";
    document.head.append(meta);
    setToasts([]);
    vi.spyOn(backend(), "openPdf").mockResolvedValue({ highlights: [], page: 2, scale: 2 });
    const graphWrites = spyGraphWrites(new Error("read-only export"));
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(documentWithPages([page(612, 792), page(612, 792)])) });
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="paper.pdf" label="Paper" />, host);
    try {
      await flush();
      vi.useFakeTimers();
      (host.querySelector('button[title="Zoom in"]') as HTMLButtonElement).click();
      await vi.advanceTimersByTimeAsync(4_000);
      expect(host.querySelector(".pdf-zoom-level")?.textContent).toBe("220%");
    } finally {
      dispose();
      await vi.advanceTimersByTimeAsync(0);
      vi.useRealTimers();
      meta.remove();
    }
    expect(graphWrites.calls()).toEqual([]);
    expect(toasts()).toEqual([]);
    setToasts([]);
  });

  it("does not publish a false page one while zoom is settling", async () => {
    vi.spyOn(backend(), "openPdf").mockResolvedValue({ highlights: [], page: 2, scale: 1 });
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(documentWithPages([page(612, 792), page(612, 792)])) });
    vi.stubGlobal("requestAnimationFrame", (callback: FrameRequestCallback) => { callback(0); return 1; });
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="paper.pdf" label="Paper" />, host);
    try {
      await flush();
      const scroller = host.querySelector<HTMLElement>(".pdf-scroll")!;
      const pages = host.querySelectorAll<HTMLElement>(".pdf-page");
      Object.defineProperty(pages[0], "offsetTop", { configurable: true, value: 0 });
      Object.defineProperty(pages[1], "offsetTop", { configurable: true, value: 800 });
      scroller.scrollTop = 800;
      (host.querySelector('button[title="Zoom in"]') as HTMLButtonElement).click();
      scroller.scrollTop = 0; // browser clamps during the partial wrapper resize
      scroller.dispatchEvent(new Event("scroll", { bubbles: true }));
      await flush();
      expect((host.querySelector(".pdf-page-input") as HTMLInputElement).value).toBe("2");
    } finally { dispose(); }
  });

  it("rejects unsafe dimensions discovered on a later page", async () => {
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    const pdf = documentWithPages([page(612, 792), page(20_000, 100)]);
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(pdf) });

    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="mixed.pdf" label="Mixed PDF" />, host);
    try {
      await flush();
      const secondPage = host.querySelectorAll(".pdf-page")[1];
      TestIntersectionObserver.instances[0].show(secondPage);
      await flush();

      expect(host.querySelector(".pdf-load-error")?.textContent).toContain("page 2 is too large");
      expect(host.querySelector(".pdf-page")).toBeNull();
    } finally {
      dispose();
    }
  });

  it("downsamples a valid large page to a bounded canvas allocation", async () => {
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(1400);
    vi.spyOn(window, "devicePixelRatio", "get").mockReturnValue(2);
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({} as CanvasRenderingContext2D);
    const largePage = page(1000, 14_000);
    const pdf = documentWithPages([largePage]);
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(pdf) });

    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="poster.pdf" label="Poster PDF" />, host);
    try {
      await flush();
      const pageElement = host.querySelector(".pdf-page")!;
      TestIntersectionObserver.instances[0].show(pageElement);
      await flush();

      const canvas = pageElement.querySelector("canvas")!;
      expect(host.querySelector(".pdf-load-error")).toBeNull();
      expect(canvas.width).toBeLessThanOrEqual(16_384);
      expect(canvas.height).toBeLessThanOrEqual(16_384);
      expect(canvas.width * canvas.height).toBeLessThanOrEqual(16_777_216);
      expect(largePage.render).toHaveBeenCalledOnce();
      expect(largePage.render.mock.calls[0][0].transform[0]).toBeLessThan(2);
    } finally {
      dispose();
    }
  });

  it("bounds all retained backing stores by pixels and zeroes each evicted canvas", async () => {
    vi.spyOn(backend() as any, "openPdf").mockResolvedValue({ highlights: [], page: 1, scale: 4 });
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    vi.spyOn(window, "devicePixelRatio", "get").mockReturnValue(2);
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({} as CanvasRenderingContext2D);
    const pdf = documentWithPages(Array.from({ length: 5 }, () => page(612, 792)));
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(pdf) });

    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="long.pdf" label="Long PDF" />, host);
    try {
      await flush();
      const pageElements = [...host.querySelectorAll<HTMLElement>(".pdf-page")];
      const observer = TestIntersectionObserver.instances[0];
      let firstCanvas: HTMLCanvasElement | null = null;
      for (const element of pageElements) {
        observer.show(element);
        await flush();
        firstCanvas ??= element.querySelector("canvas");
        observer.hide(element);
      }

      const retained = [...host.querySelectorAll<HTMLCanvasElement>(".pdf-page canvas")];
      const retainedPixels = retained.reduce((total, canvas) => total + canvas.width * canvas.height, 0);
      expect(retainedPixels).toBeLessThanOrEqual(PDF_CANVAS_CACHE_PIXEL_BUDGET);
      expect(retained.length).toBeLessThan(pageElements.length);
      expect(firstCanvas?.isConnected).toBe(false);
      expect(firstCanvas?.width).toBe(0);
      expect(firstCanvas?.height).toBe(0);
    } finally {
      dispose();
    }
  });
});

describe("PdfViewer OG area-highlight selection", () => {
  beforeEach(() => {
    clearTransientLayersForTest();
    getDocumentMock.mockReset();
    TestIntersectionObserver.instances = [];
    vi.stubGlobal("IntersectionObserver", TestIntersectionObserver);
    Object.defineProperty(HTMLElement.prototype, "scrollIntoView", {
      configurable: true,
      value: vi.fn(),
    });
    Object.defineProperty(document, "elementFromPoint", {
      configurable: true,
      value: vi.fn(),
    });
    vi.spyOn(backend() as any, "openPdf").mockResolvedValue({ highlights: [], page: 1, scale: 1 });
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({
      drawImage: vi.fn(),
    } as unknown as CanvasRenderingContext2D);
    vi.spyOn(HTMLCanvasElement.prototype, "toBlob").mockImplementation((callback) => {
      callback({
        arrayBuffer: async () => new Uint8Array([1, 2, 3]).buffer,
      } as Blob);
    });
    getDocumentMock.mockReturnValue({
      promise: Promise.resolve(documentWithPages([page(612, 792)])),
    });
  });

  afterEach(() => {
    clearTransientLayersForTest();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
    document.body.replaceChildren();
    resetPdfOwnershipForTest(); // a viewless session with unsaved work outlives its view
    Reflect.deleteProperty(HTMLElement.prototype, "scrollIntoView");
    Reflect.deleteProperty(document, "elementFromPoint");
  });

  async function mountAreaViewer() {
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="paper.pdf" label="Paper" />, host);
    await flush();
    const wrap = host.querySelector(".pdf-page") as HTMLDivElement;
    vi.spyOn(wrap, "getBoundingClientRect").mockReturnValue({
      left: 0, top: 0, right: 612, bottom: 792, width: 612, height: 792, x: 0, y: 0,
      toJSON: () => ({}),
    });
    return { host, wrap, dispose };
  }

  function dragArea(
    wrap: HTMLElement,
    end: { x: number; y: number },
    modifiers: { ctrlKey?: boolean; metaKey?: boolean; shiftKey?: boolean } = {}
  ) {
    wrap.dispatchEvent(new MouseEvent("mousedown", {
      bubbles: true,
      cancelable: true,
      button: 0,
      clientX: 20,
      clientY: 30,
      ...modifiers,
    }));
    window.dispatchEvent(new MouseEvent("mousemove", {
      bubbles: true,
      clientX: end.x,
      clientY: end.y,
      ...modifiers,
    }));
    window.dispatchEvent(new MouseEvent("mouseup", {
      bubbles: true,
      clientX: end.x,
      clientY: end.y,
      ...modifiers,
    }));
  }

  it("removes only the clicked one of two highlights that share an id", async () => {
    const id = "5e8f9c7b-1234-5678-abcd-ef1234567890";
    const twin = (left: number) => {
      const bounding = { top: 10, left, width: 50, height: 40, source_width: 612, source_height: 792 };
      return { id, page: 1, color: "yellow", text: null, image: left, position: { page: 1, bounding, rects: [] } };
    };
    vi.spyOn(backend() as any, "openPdf").mockResolvedValue({ highlights: [twin(10), twin(200)], page: 1, scale: 1 });
    const write = vi.spyOn(backend(), "writeHighlights").mockImplementation(async (_pdf, _label, highlights) => highlights);
    const { host, wrap, dispose } = await mountAreaViewer();
    try {
      for (const observer of TestIntersectionObserver.instances) observer.show(wrap);
      for (const clicked of [0, 1]) {
        await vi.waitFor(() => expect(host.querySelectorAll(".pdf-hl-area")).toHaveLength(2 - clicked));
        (host.querySelector(".pdf-hl-area") as HTMLElement).click();
        (document.querySelector(".pdf-hl-remove") as HTMLButtonElement)
          .dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, cancelable: true }));
        await vi.waitFor(() => expect(write).toHaveBeenCalledTimes(clicked + 1));
        expect(write.mock.calls[clicked]![2].map((h) => h.image)).toEqual(clicked ? [] : [200]);
      }
    } finally {
      dispose();
    }
  });

  it("maps direct area selection to Command on macOS and Shift elsewhere", () => {
    expect(isPdfAreaModifier({ metaKey: true, shiftKey: false }, true)).toBe(true);
    expect(isPdfAreaModifier({ metaKey: false, shiftKey: true }, true)).toBe(false);
    expect(isPdfAreaModifier({ metaKey: false, shiftKey: true }, false)).toBe(true);
    expect(isPdfAreaModifier({ metaKey: true, shiftKey: false }, false)).toBe(false);
  });

  it("opens the area color chooser from a non-macOS Shift drag", async () => {
    const saveArea = vi.spyOn(backend(), "savePdfAreaImage").mockResolvedValue("");
    const writeHighlights = vi.spyOn(backend(), "writeHighlights").mockImplementation(async (_pdf, _label, highlights) => highlights);
    const { wrap, dispose } = await mountAreaViewer();
    try {
      dragArea(wrap, { x: 40, y: 50 }, { shiftKey: true });
      await flush();

      expect(document.querySelectorAll(".pdf-color-swatch")).toHaveLength(5);
      expect(saveArea).not.toHaveBeenCalled();
      expect(writeHighlights).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });

  it("keeps a refused area highlight and retires its crop when disk wins", async () => {
    const id = "44444444-4444-4444-8444-444444444444"; vi.spyOn(crypto, "randomUUID").mockReturnValue(id);
    vi.spyOn(Date, "now").mockReturnValue(5678); vi.spyOn(backend(), "savePdfAreaImage").mockResolvedValue("paper/1_crop.png");
    vi.spyOn(backend(), "writeHighlights").mockRejectedValue(new Error("sidecar refused"));
    vi.spyOn(backend(), "readHighlights").mockResolvedValue([]);
    const rollback = vi.spyOn(backend(), "rollbackPdfAreaImage")
      .mockRejectedValueOnce(new Error("crop trash unavailable"))
      .mockResolvedValue(undefined);
    const { host, wrap, dispose } = await mountAreaViewer(); try {
      (host.querySelector('button[title^="Area highlight"]') as HTMLButtonElement).click();
      dragArea(wrap, { x: 45, y: 55 });
      await flush();
      document.querySelectorAll<HTMLButtonElement>(".pdf-color-swatch")[2].dispatchEvent(new MouseEvent("pointerdown", { bubbles: true }));
      await flush();
      expect(host.querySelector(".pdf-viewer")?.getAttribute("data-pdf-highlights-unsaved")).toBe("true");
      expect(rollback).not.toHaveBeenCalled();
      expect(await drainPdfWork()).toBe(false);
      // A conflict lets the reader explicitly discard the local highlight.
      vi.mocked(backend().writeHighlights).mockRejectedValueOnce(new Error("conflict"));
      await drainPdfWork();
      expect(host.querySelector(".pdf-highlight-conflict")).not.toBeNull();
      [...host.querySelectorAll<HTMLButtonElement>(".pdf-highlight-conflict button")]
        .find((button) => button.textContent === "Use disk version")!.click();
      await flush();
      expect(rollback).toHaveBeenCalledWith("paper.pdf", 1, id, 5678, expect.any(Number));
      expect(host.querySelector(".pdf-highlight-conflict")).not.toBeNull();
      expect(host.querySelector(".pdf-viewer")?.getAttribute("data-pdf-highlights-unsaved")).toBe("true");
      [...host.querySelectorAll<HTMLButtonElement>(".pdf-highlight-conflict button")]
        .find((button) => button.textContent === "Use disk version")!.click();
      await flush();
      expect(rollback).toHaveBeenCalledTimes(2);
      expect(host.querySelector(".pdf-viewer")?.getAttribute("data-pdf-highlights-unsaved")).toBe("false");
    } finally { dispose(); }
  });

  it.each(["malformed EDN", "I/O failure"])("lets close and graph-switch drain proceed after confirmed discard of %s", async (failure) => {
    vi.spyOn(crypto, "randomUUID").mockReturnValue("44444444-4444-4444-8444-444444444444");
    vi.spyOn(Date, "now").mockReturnValue(5678);
    vi.spyOn(backend(), "savePdfAreaImage").mockResolvedValue("paper/1_crop.png");
    const write = vi.spyOn(backend(), "writeHighlights").mockRejectedValue(new Error("conflict"));
    vi.spyOn(backend(), "readHighlights").mockRejectedValue(new Error(failure));
    const confirm = vi.spyOn(backend(), "confirm").mockResolvedValue(true);
    const rollback = vi.spyOn(backend(), "rollbackPdfAreaImage");
    const { host, wrap, dispose } = await mountAreaViewer();
    try {
      (host.querySelector('button[title^="Area highlight"]') as HTMLButtonElement).click();
      dragArea(wrap, { x: 45, y: 55 });
      await flush();
      document.querySelectorAll<HTMLButtonElement>(".pdf-color-swatch")[2].dispatchEvent(new MouseEvent("pointerdown", { bubbles: true }));
      await flush();
      expect(host.querySelector(".pdf-highlight-conflict")).not.toBeNull();
      (host.querySelector('button[title="Close PDF"]') as HTMLButtonElement).click();
      await flush();
      expect(host.querySelector(".pdf-viewer")).not.toBeNull();
      expect(await drainPdfWork()).toBe(false);
      for (const label of ["Use disk version", "Keep mine"]) {
        [...host.querySelectorAll<HTMLButtonElement>(".pdf-highlight-conflict button")]
          .find((button) => button.textContent === label)!.click();
        await flush();
        expect(host.querySelector(".pdf-highlight-conflict")).not.toBeNull();
      }
      [...host.querySelectorAll<HTMLButtonElement>(".pdf-highlight-conflict button")]
        .find((button) => button.textContent === "Discard my changes")!.click();
      await flush();
      expect(confirm).toHaveBeenCalledOnce();
      expect(host.querySelector(".pdf-highlight-conflict")).toBeNull();
      expect(await drainPdfWork()).toBe(true);
      expect(write).toHaveBeenCalledTimes(1);
      expect(rollback).not.toHaveBeenCalled();
    } finally { dispose(); }
  });

  it("disables both PDF conflict choices throughout crop retirement", async () => {
    vi.spyOn(crypto, "randomUUID").mockReturnValue("44444444-4444-4444-8444-444444444444");
    vi.spyOn(Date, "now").mockReturnValue(5678);
    vi.spyOn(backend(), "savePdfAreaImage").mockResolvedValue("paper/1_crop.png");
    vi.spyOn(backend(), "writeHighlights").mockRejectedValue(new Error("conflict"));
    vi.spyOn(backend(), "readHighlights").mockResolvedValue([]);
    let finish!: () => void;
    vi.spyOn(backend(), "rollbackPdfAreaImage").mockImplementationOnce(() =>
      new Promise<void>((resolve) => { finish = resolve; }));
    const { host, wrap, dispose } = await mountAreaViewer();
    try {
      (host.querySelector('button[title^="Area highlight"]') as HTMLButtonElement).click();
      dragArea(wrap, { x: 45, y: 55 });
      await flush();
      document.querySelectorAll<HTMLButtonElement>(".pdf-color-swatch")[2].dispatchEvent(new MouseEvent("pointerdown", { bubbles: true }));
      await flush();
      [...host.querySelectorAll<HTMLButtonElement>(".pdf-highlight-conflict button")]
        .find((button) => button.textContent === "Use disk version")!.click();
      await vi.waitFor(() => expect(finish).toBeTypeOf("function"));
      const buttons = [...host.querySelectorAll<HTMLButtonElement>(".pdf-highlight-conflict button")];
      expect(buttons.find((button) => button.textContent === "Keep mine")?.disabled).toBe(true);
      expect(buttons.find((button) => button.textContent === "Use disk version")?.disabled).toBe(true);
      finish();
      await flush();
    } finally { dispose(); }
  });

  it.each(["both fail", "second succeeds", "first succeeds"])("keeps two overlapping area crops accounted for: %s", async (outcome) => {
    const ids = ["44444444-4444-4444-8444-444444444444", "55555555-5555-4555-8555-555555555555"] as const;
    vi.spyOn(crypto, "randomUUID").mockReturnValueOnce(ids[0]).mockReturnValueOnce(ids[1]);
    vi.spyOn(Date, "now").mockReturnValue(5678);
    const saveArea = vi.spyOn(backend(), "savePdfAreaImage").mockResolvedValue("paper/crop.png");
    const rollback = vi.spyOn(backend(), "rollbackPdfAreaImage").mockResolvedValue(undefined);
    let failFirst!: (reason: Error) => void;
    let finishFirst!: (items: Highlight[]) => void;
    const write = vi.spyOn(backend(), "writeHighlights")
      .mockImplementationOnce(() => new Promise((resolve, reject) => { finishFirst = resolve; failFirst = reject; }))
      .mockImplementationOnce(async (_pdf, _label, items) => {
        if (outcome === "both fail") throw new Error("second save failed");
        return items;
      });
    const { host, wrap, dispose } = await mountAreaViewer();
    const addArea = async () => {
      (host.querySelector('button[title^="Area highlight"]') as HTMLButtonElement).click();
      dragArea(wrap, { x: 45, y: 55 });
      await flush();
      document.querySelectorAll<HTMLButtonElement>(".pdf-color-swatch")[2].dispatchEvent(new MouseEvent("pointerdown", { bubbles: true }));
      await flush();
    };
    try {
      await addArea();
      await addArea();
      expect(saveArea).toHaveBeenCalledTimes(2);
      expect(write).toHaveBeenCalledTimes(1);
      if (outcome === "first succeeds") finishFirst(write.mock.calls[0][2]);
      else failFirst(new Error("first save failed"));
      await flush();
      expect(write).toHaveBeenCalledTimes(2);
      expect(write.mock.calls[1][2].map((h) => h.id)).toEqual(ids);
      expect(rollback).not.toHaveBeenCalled();
      expect(host.querySelector(".pdf-viewer")?.getAttribute("data-pdf-highlights-unsaved"))
        .toBe(outcome === "both fail" ? "true" : "false");
    } finally { dispose(); }
  });

  it("does not start direct area selection from Control alone off macOS", async () => {
    const saveArea = vi.spyOn(backend(), "savePdfAreaImage").mockResolvedValue("");
    const writeHighlights = vi.spyOn(backend(), "writeHighlights").mockImplementation(async (_pdf, _label, highlights) => highlights);
    const { wrap, dispose } = await mountAreaViewer();
    try {
      dragArea(wrap, { x: 40, y: 50 }, { ctrlKey: true });
      await flush();

      expect(document.querySelector(".pdf-color-menu")).toBeNull();
      expect(saveArea).not.toHaveBeenCalled();
      expect(writeHighlights).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });

  it("requires both toolbar-area dimensions to be strictly greater than 10 CSS pixels", async () => {
    vi.mocked(backend().openPdf).mockResolvedValue({ highlights: [], page: 1, scale: 2 });
    const saveArea = vi.spyOn(backend(), "savePdfAreaImage").mockResolvedValue("");
    const { host, wrap, dispose } = await mountAreaViewer();
    try {
      (host.querySelector('button[title^="Area highlight"]') as HTMLButtonElement).click();
      dragArea(wrap, { x: 30, y: 50 });
      await flush();
      expect(document.querySelector(".pdf-color-menu")).toBeNull();
      expect(saveArea).not.toHaveBeenCalled();

      dragArea(wrap, { x: 31, y: 41 });
      await flush();
      expect(document.querySelectorAll(".pdf-color-swatch")).toHaveLength(5);
      expect(saveArea).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });

  it("clears toolbar Area mode after a valid drag so ordinary drags stay ordinary", async () => {
    const saveArea = vi.spyOn(backend(), "savePdfAreaImage").mockResolvedValue("");
    const writeHighlights = vi.spyOn(backend(), "writeHighlights").mockImplementation(async (_pdf, _label, highlights) => highlights);
    const { host, wrap, dispose } = await mountAreaViewer();
    try {
      const areaButton = host.querySelector('button[title^="Area highlight"]') as HTMLButtonElement;
      areaButton.click();
      expect(areaButton.classList.contains("active")).toBe(true);

      dragArea(wrap, { x: 45, y: 55 });
      await flush();
      expect(document.querySelectorAll(".pdf-color-swatch")).toHaveLength(5);
      expect(areaButton.classList.contains("active")).toBe(false);

      document.body.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true }));
      await flush();
      expect(document.querySelector(".pdf-color-menu")).toBeNull();

      const ordinaryDown = new MouseEvent("mousedown", {
        bubbles: true,
        cancelable: true,
        button: 0,
        clientX: 20,
        clientY: 30,
      });
      expect(wrap.dispatchEvent(ordinaryDown)).toBe(true);
      window.dispatchEvent(new MouseEvent("mousemove", { bubbles: true, clientX: 45, clientY: 55 }));
      window.dispatchEvent(new MouseEvent("mouseup", { bubbles: true, clientX: 45, clientY: 55 }));
      await flush();

      expect(document.querySelector(".pdf-color-menu")).toBeNull();
      expect(saveArea).not.toHaveBeenCalled();
      expect(writeHighlights).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });

  it("defers toolbar area writes until color choice and dismisses without changing selection or view", async () => {
    const id = "33333333-3333-4333-8333-333333333333";
    vi.spyOn(crypto, "randomUUID").mockReturnValue(id);
    vi.spyOn(Date, "now").mockReturnValue(1234);
    const saveArea = vi.spyOn(backend(), "savePdfAreaImage").mockResolvedValue("");
    const writeHighlights = vi.spyOn(backend(), "writeHighlights").mockImplementation(async (_pdf, _label, highlights) => highlights);
    const writeText = vi.spyOn(backend(), "writeText").mockResolvedValue(undefined);
    const selection = { removeAllRanges: vi.fn() } as unknown as Selection;
    vi.spyOn(window, "getSelection").mockReturnValue(selection);
    const { host, wrap, dispose } = await mountAreaViewer();
    try {
      const areaButton = host.querySelector('button[title^="Area highlight"]') as HTMLButtonElement;
      areaButton.click();
      dragArea(wrap, { x: 45, y: 55 });
      await flush();

      expect(document.querySelectorAll(".pdf-color-swatch")).toHaveLength(5);
      expect(saveArea).not.toHaveBeenCalled();
      expect(writeHighlights).not.toHaveBeenCalled();
      expect(writeText).not.toHaveBeenCalled();
      document.body.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true }));
      await flush();
      expect(document.querySelector(".pdf-color-menu")).toBeNull();
      expect(saveArea).not.toHaveBeenCalled();
      expect(writeHighlights).not.toHaveBeenCalled();
      expect(writeText).not.toHaveBeenCalled();

      areaButton.click();
      dragArea(wrap, { x: 45, y: 55 });
      await flush();
      expect(document.querySelectorAll(".pdf-color-swatch")).toHaveLength(5);
      expect(dismissTopTransient("escape")).toBe(true);
      await flush();
      expect(document.querySelector(".pdf-color-menu")).toBeNull();
      expect(saveArea).not.toHaveBeenCalled();
      expect(writeHighlights).not.toHaveBeenCalled();
      expect(writeText).not.toHaveBeenCalled();
      expect(selection.removeAllRanges).not.toHaveBeenCalled();
      expect((host.querySelector(".pdf-page-input") as HTMLInputElement).value).toBe("1");
      expect(host.querySelector(".pdf-zoom-level")?.textContent).toBe("100%");

      areaButton.click();
      dragArea(wrap, { x: 45, y: 55 });
      await flush();
      const blue = document.querySelectorAll<HTMLButtonElement>(".pdf-color-swatch")[2];
      blue.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, cancelable: true }));
      await flush();
      await expect(drainPdfWork()).resolves.toBe(true);

      expect(saveArea).toHaveBeenCalledWith("paper.pdf", 1, id, 1234, new Uint8Array([1, 2, 3]), 1);
      expect(writeHighlights).toHaveBeenCalledOnce();
      expect(writeHighlights.mock.calls[0][2]).toEqual([
        expect.objectContaining({ id, page: 1, color: "blue", text: null, image: 1234 }),
      ]);
      expect(writeHighlights.mock.calls[0][3]).toEqual([]);
      expect(writeText).toHaveBeenCalledWith(`((${id}))`);
      expect(selection.removeAllRanges).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });
});

describe("PdfViewer OG state and reference behavior", () => {
  beforeEach(() => {
    getDocumentMock.mockReset();
    TestIntersectionObserver.instances = [];
    vi.stubGlobal("IntersectionObserver", TestIntersectionObserver);
    Object.defineProperty(HTMLElement.prototype, "scrollIntoView", {
      configurable: true,
      value: vi.fn(),
    });
    Object.defineProperty(document, "elementFromPoint", {
      configurable: true,
      value: vi.fn(),
    });
  });

  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
    document.body.replaceChildren();
    resetPdfOwnershipForTest(); // a viewless session with unsaved work outlives its view
    Reflect.deleteProperty(HTMLElement.prototype, "scrollIntoView");
    Reflect.deleteProperty(document, "elementFromPoint");
  });

  it("serializes highlight edits and keeps the newest response as the next save baseline", async () => {
    const id = "11111111-1111-4111-8111-111111111111";
    const rect = { top: 40, left: 20, width: 80, height: 12 };
    const loaded = { id, page: 1, position: { page: 1, bounding: rect, rects: [rect] }, color: "yellow", text: "text", image: null };
    vi.spyOn(backend(), "openPdf").mockResolvedValue({ highlights: [loaded], page: 1, scale: 1 });
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({} as CanvasRenderingContext2D);
    let finishFirst!: (value: typeof loaded[]) => void;
    const secondResponse = Promise.resolve([{ ...loaded, color: "blue" }]);
    const write = vi.spyOn(backend(), "writeHighlights")
      .mockImplementationOnce(() => new Promise((resolve) => { finishFirst = resolve; }))
      .mockImplementationOnce(() => secondResponse)
      .mockImplementation(async (_pdf, _label, items) => items);
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(documentWithPages([page(612, 792)])) });
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="paper.pdf" label="Paper" />, host);
    const recolor = async (swatch: number) => {
      (host.querySelector(`[data-highlight-id="${id}"]`) as HTMLElement).click();
      await flush();
      (document.querySelectorAll<HTMLButtonElement>(".pdf-color-swatch")[swatch]).dispatchEvent(
        new MouseEvent("pointerdown", { bubbles: true, cancelable: true })
      );
      await flush();
    };
    try {
      await flush();
      TestIntersectionObserver.instances[0].show(host.querySelector(".pdf-page")!);
      await flush();
      await recolor(1); // green waits in native write
      await recolor(2); // blue's response is already ready, but its write cannot start yet
      await secondResponse;
      expect(write).toHaveBeenCalledTimes(1);
      finishFirst([{ ...loaded, color: "green" }]);
      await flush();
      expect(write).toHaveBeenCalledTimes(2);
      expect(write.mock.calls[1][2][0].color).toBe("blue");
      await recolor(3); // red must build on the completed blue write
      expect(write.mock.calls[2][3][0].color).toBe("blue");
    } finally {
      dispose();
    }
  });

  it("shares one highlight state between two views of the same PDF", async () => {
    const id = "22222222-2222-4222-8222-222222222222";
    const rect = { top: 40, left: 20, width: 80, height: 12 };
    const loaded = { id, page: 1, position: { page: 1, bounding: rect, rects: [rect] }, color: "yellow", text: "text", image: null };
    vi.spyOn(backend(), "openPdf").mockResolvedValue({ highlights: [loaded], page: 1, scale: 1 });
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({} as CanvasRenderingContext2D);
    const write = vi.spyOn(backend(), "writeHighlights").mockImplementation(async (_pdf, _label, items) => items);
    getDocumentMock.mockImplementation(() => ({ promise: Promise.resolve(documentWithPages([page(612, 792)])) }));
    const hostA = document.createElement("div"), hostB = document.createElement("div");
    document.body.append(hostA, hostB);
    const [showB, setShowB] = createSignal(true);
    const disposeA = render(() => <PdfViewer filename="paper.pdf" label="Paper" />, hostA);
    const disposeB = render(() => <Show when={showB()}><PdfViewer filename="paper.pdf" label="Paper" /></Show>, hostB);
    const overlay = (host: HTMLElement) => host.querySelector<HTMLElement>(`[data-highlight-id="${id}"]`);
    const recolor = async (host: HTMLElement, swatch: number) => {
      overlay(host)!.click();
      await flush();
      document.querySelectorAll<HTMLButtonElement>(".pdf-color-swatch")[swatch].dispatchEvent(
        new MouseEvent("pointerdown", { bubbles: true, cancelable: true })
      );
      await flush();
    };
    try {
      await flush();
      for (const observer of TestIntersectionObserver.instances) {
        for (const element of observer.elements) if (element.classList.contains("pdf-page")) observer.show(element);
      }
      await flush();
      const yellow = overlay(hostB)!.style.background;
      await recolor(hostA, 1); // green, made in view A
      await flush();
      expect(overlay(hostA)!.style.background).not.toBe(yellow);
      expect(overlay(hostB)!.style.background).toBe(overlay(hostA)!.style.background);
      await recolor(hostB, 2); // blue, made in view B on top of A's committed green
      expect(write).toHaveBeenCalledTimes(2);
      expect(write.mock.calls[1][3][0].color).toBe("green");
      expect(write.mock.calls[1][2][0].color).toBe("blue");
      expect(overlay(hostA)!.style.background).toBe(overlay(hostB)!.style.background);
      expect(pdfHighlightSessionCount()).toBe(1);
      // Closing one view keeps the other's state; draining writes nothing more.
      setShowB(false);
      await flush();
      expect(pdfHighlightSessionCount()).toBe(1);
      expect(await drainPdfWork()).toBe(true);
      expect(write).toHaveBeenCalledTimes(2);
    } finally {
      disposeA();
      disposeB();
    }
    expect(pdfHighlightSessionCount()).toBe(0);
  });

  it("reads and parses a PDF once for two views and frees it with the last", async () => {
    vi.spyOn(backend(), "openPdf").mockResolvedValue({ highlights: [], page: 1, scale: 1 });
    const read = vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({} as CanvasRenderingContext2D);
    const doc = documentWithPages([page(612, 792)]);
    getDocumentMock.mockImplementation(() => ({ promise: Promise.resolve(doc) }));
    const hostA = document.createElement("div"), hostB = document.createElement("div");
    document.body.append(hostA, hostB);
    const [showB, setShowB] = createSignal(true);
    const disposeA = render(() => <PdfViewer filename="paper.pdf" label="Paper" />, hostA);
    const disposeB = render(() => <Show when={showB()}><PdfViewer filename="paper.pdf" label="Paper" /></Show>, hostB);
    try {
      await flush();
      expect(hostA.querySelector(".pdf-viewer")?.getAttribute("data-pdf-ready")).toBe("true");
      expect(hostB.querySelector(".pdf-viewer")?.getAttribute("data-pdf-ready")).toBe("true");
      expect(read).toHaveBeenCalledTimes(1);
      expect(getDocumentMock).toHaveBeenCalledTimes(1);
      setShowB(false);
      await flush();
      expect(doc.loadingTask.destroy).not.toHaveBeenCalled(); // view A still reads it
      expect(sharedPdfDocumentCount()).toBe(1);
    } finally {
      disposeA();
      disposeB();
    }
    expect(doc.loadingTask.destroy).toHaveBeenCalledTimes(1);
    expect(sharedPdfDocumentCount()).toBe(0);
  });

  it("saves a view's edit while a sibling view of the same PDF is still loading", async () => {
    const id = "33333333-3333-4333-8333-333333333333";
    const rect = { top: 40, left: 20, width: 80, height: 12 };
    const loaded = { id, page: 1, position: { page: 1, bounding: rect, rects: [rect] }, color: "yellow", text: "text", image: null };
    vi.spyOn(backend(), "openPdf").mockResolvedValue({ highlights: [loaded], page: 1, scale: 1 });
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({} as CanvasRenderingContext2D);
    const write = vi.spyOn(backend(), "writeHighlights").mockImplementation(async (_pdf, _label, items) => items);
    getDocumentMock
      .mockImplementationOnce(() => ({ promise: Promise.resolve(documentWithPages([page(612, 792)])) }))
      .mockImplementationOnce(() => ({ promise: new Promise(() => {}), destroy: async () => {} })); // view B never finishes parsing
    const hostA = document.createElement("div"), hostB = document.createElement("div");
    document.body.append(hostA, hostB);
    const disposeA = render(() => <PdfViewer filename="paper.pdf" label="Paper" />, hostA);
    const disposeB = render(() => <PdfViewer filename="paper.pdf" label="Paper" />, hostB);
    try {
      await flush();
      for (const observer of TestIntersectionObserver.instances) {
        for (const element of observer.elements) if (element.classList.contains("pdf-page")) observer.show(element);
      }
      await flush();
      hostA.querySelector<HTMLElement>(`[data-highlight-id="${id}"]`)!.click();
      await flush();
      document.querySelectorAll<HTMLButtonElement>(".pdf-color-swatch")[1].dispatchEvent(
        new MouseEvent("pointerdown", { bubbles: true, cancelable: true })
      );
      await flush();
      expect(write).toHaveBeenCalledTimes(1);
      expect(write.mock.calls[0][2][0].color).toBe("green");
      expect(write.mock.calls[0][2][0].position.bounding.source_width).toBe(612); // A's page geometry
    } finally {
      disposeA();
      disposeB();
    }
  });

  it("shows the disk highlights when one view's annotation read failed and a sibling's succeeded", async () => {
    const id = "44444444-4444-4444-8444-444444444444";
    const rect = { top: 40, left: 20, width: 80, height: 12 };
    const loaded = { id, page: 1, position: { page: 1, bounding: rect, rects: [rect] }, color: "yellow", text: "text", image: null };
    vi.spyOn(backend(), "openPdf")
      .mockRejectedValueOnce(new Error("annotations busy"))
      .mockResolvedValue({ highlights: [loaded], page: 1, scale: 1 });
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({} as CanvasRenderingContext2D);
    getDocumentMock.mockImplementation(() => ({ promise: Promise.resolve(documentWithPages([page(612, 792)])) }));
    const hostA = document.createElement("div"), hostB = document.createElement("div");
    document.body.append(hostA, hostB);
    const disposeA = render(() => <PdfViewer filename="paper.pdf" label="Paper" />, hostA);
    const disposeB = render(() => <PdfViewer filename="paper.pdf" label="Paper" />, hostB);
    try {
      await flush();
      for (const observer of TestIntersectionObserver.instances) {
        for (const element of observer.elements) if (element.classList.contains("pdf-page")) observer.show(element);
      }
      await flush();
      expect(hostA.querySelector(`[data-highlight-id="${id}"]`)).not.toBeNull();
      expect(hostB.querySelector(`[data-highlight-id="${id}"]`)).not.toBeNull();
    } finally {
      disposeA();
      disposeB();
    }
  });

  it("keeps overlapping failed recolors marked unsaved until close can retry", async () => {
    const id = "11111111-1111-4111-8111-111111111111";
    const rect = { top: 40, left: 20, width: 80, height: 12 };
    const loaded = { id, page: 1, position: { page: 1, bounding: rect, rects: [rect] }, color: "yellow", text: "text", image: null };
    vi.spyOn(backend(), "openPdf").mockResolvedValue({ highlights: [loaded], page: 1, scale: 1 });
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({} as CanvasRenderingContext2D);
    let failFirst!: (reason: Error) => void;
    const write = vi.spyOn(backend(), "writeHighlights")
      .mockImplementationOnce(() => new Promise((_resolve, reject) => { failFirst = reject; }))
      .mockRejectedValueOnce(new Error("second save failed"))
      .mockImplementation(async (_pdf, _label, items) => items);
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(documentWithPages([page(612, 792)])) });
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="paper.pdf" label="Paper" />, host);
    const recolor = async (swatch: number) => {
      (host.querySelector(`[data-highlight-id="${id}"]`) as HTMLElement).click();
      await flush();
      document.querySelectorAll<HTMLButtonElement>(".pdf-color-swatch")[swatch].dispatchEvent(
        new MouseEvent("pointerdown", { bubbles: true, cancelable: true })
      );
      await flush();
    };
    try {
      await flush();
      TestIntersectionObserver.instances[0].show(host.querySelector(".pdf-page")!);
      await flush();
      await recolor(1);
      await recolor(2);
      failFirst(new Error("first save failed"));
      await flush();
      expect(write).toHaveBeenCalledTimes(2);
      expect(host.querySelector(".pdf-viewer")?.getAttribute("data-pdf-highlights-unsaved")).toBe("true");
      expect(await drainPdfWork()).toBe(true);
      expect(write.mock.calls[2][3][0].color).toBe("yellow");
    } finally {
      dispose();
    }
  });

  it("uses the second committed recolor after the first overlapping write fails", async () => {
    const id = "11111111-1111-4111-8111-111111111111";
    const rect = { top: 40, left: 20, width: 80, height: 12 };
    const loaded = { id, page: 1, position: { page: 1, bounding: rect, rects: [rect] }, color: "yellow", text: "text", image: null };
    vi.spyOn(backend(), "openPdf").mockResolvedValue({ highlights: [loaded], page: 1, scale: 1 });
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({} as CanvasRenderingContext2D);
    let failFirst!: (reason: Error) => void;
    const write = vi.spyOn(backend(), "writeHighlights")
      .mockImplementationOnce(() => new Promise((_resolve, reject) => { failFirst = reject; }))
      .mockImplementation(async (_pdf, _label, items) => items);
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(documentWithPages([page(612, 792)])) });
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="paper.pdf" label="Paper" />, host);
    const recolor = async (swatch: number) => {
      (host.querySelector(`[data-highlight-id="${id}"]`) as HTMLElement).click();
      await flush();
      document.querySelectorAll<HTMLButtonElement>(".pdf-color-swatch")[swatch].dispatchEvent(
        new MouseEvent("pointerdown", { bubbles: true, cancelable: true })
      );
      await flush();
    };
    try {
      await flush();
      TestIntersectionObserver.instances[0].show(host.querySelector(".pdf-page")!);
      await flush();
      await recolor(1);
      await recolor(2);
      failFirst(new Error("first save failed"));
      await flush();
      expect(write).toHaveBeenCalledTimes(2);
      expect(host.querySelector(".pdf-viewer")?.getAttribute("data-pdf-highlights-unsaved")).toBe("false");
      await recolor(3);
      expect(write.mock.calls[2][3][0].color).toBe("blue");
    } finally { dispose(); }
  });

  it("offers Keep mine after a disk deletion and rebases onto current disk highlights", async () => {
    const id = "11111111-1111-4111-8111-111111111111";
    const rect = { top: 40, left: 20, width: 80, height: 12 };
    const loaded = { id, page: 1, position: { page: 1, bounding: rect, rects: [rect] }, color: "yellow", text: "text", image: null };
    const diskOnly = { ...loaded, id: "22222222-2222-4222-8222-222222222222" };
    vi.spyOn(backend(), "openPdf").mockResolvedValue({ highlights: [loaded], page: 1, scale: 1 });
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    vi.spyOn(backend(), "readHighlights").mockResolvedValue([diskOnly]);
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({} as CanvasRenderingContext2D);
    const write = vi.spyOn(backend(), "writeHighlights")
      .mockRejectedValueOnce(new Error("conflict"))
      .mockImplementation(async (_pdf, _label, items) => items);
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(documentWithPages([page(612, 792)])) });
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="paper.pdf" label="Paper" />, host);
    try {
      await flush();
      TestIntersectionObserver.instances[0].show(host.querySelector(".pdf-page")!);
      await flush();
      (host.querySelector(`[data-highlight-id="${id}"]`) as HTMLElement).click();
      await flush();
      document.querySelectorAll<HTMLButtonElement>(".pdf-color-swatch")[1].dispatchEvent(new MouseEvent("pointerdown", { bubbles: true }));
      await flush();
      expect(host.querySelector(".pdf-highlight-conflict")?.textContent).toContain("Keep mine");
      (host.querySelector('button[title="Close PDF"]') as HTMLButtonElement).click();
      await flush();
      expect(host.querySelector(".pdf-highlight-conflict")).not.toBeNull();
      (host.querySelector(`[data-highlight-id="${id}"]`) as HTMLElement).click();
      await flush();
      document.querySelectorAll<HTMLButtonElement>(".pdf-color-swatch")[3].dispatchEvent(new MouseEvent("pointerdown", { bubbles: true }));
      await flush();
      expect(write).toHaveBeenCalledTimes(1);
      setToasts([]);
      expect(await drainPdfWork()).toBe(false);
      expect(toasts().at(-1)?.message).toContain("paper.pdf");
      expect(toasts().at(-1)?.message).toContain("Keep mine or Use disk version");
      vi.mocked(backend().readHighlights).mockRejectedValueOnce(new Error("sidecar unreadable"));
      [...host.querySelectorAll<HTMLButtonElement>(".pdf-highlight-conflict button")]
        .find((button) => button.textContent === "Use disk version")!.click();
      await flush();
      expect(host.querySelector(".pdf-highlight-conflict")).not.toBeNull();
      expect(host.querySelector(".pdf-viewer")?.getAttribute("data-pdf-highlights-unsaved")).toBe("true");
      [...host.querySelectorAll<HTMLButtonElement>(".pdf-highlight-conflict button")]
        .find((button) => button.textContent === "Keep mine")!.click();
      await flush();
      expect(write.mock.calls[1][3]).toEqual([diskOnly]);
      expect(write.mock.calls[1][2]).toEqual(expect.arrayContaining([
        expect.objectContaining({ id: diskOnly.id, color: "yellow" }),
        expect.objectContaining({ id, color: "green" }),
      ]));
      expect(host.querySelector(".pdf-highlight-conflict")).toBeNull();
      expect(host.querySelector(".pdf-viewer")?.getAttribute("data-pdf-highlights-unsaved")).toBe("false");
      expect(await drainPdfWork()).toBe(true);
    } finally { dispose(); }
  });

  it("keeps a local deletion after a disk recolor only when Keep mine is chosen", async () => {
    const id = "11111111-1111-4111-8111-111111111111";
    const rect = { top: 40, left: 20, width: 80, height: 12 };
    const loaded = { id, page: 1, position: { page: 1, bounding: rect, rects: [rect] }, color: "yellow", text: "text", image: null };
    const disk = { ...loaded, color: "green" };
    vi.spyOn(backend(), "openPdf").mockResolvedValue({ highlights: [loaded], page: 1, scale: 1 });
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    vi.spyOn(backend(), "readHighlights").mockResolvedValue([disk]);
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({} as CanvasRenderingContext2D);
    const write = vi.spyOn(backend(), "writeHighlights")
      .mockRejectedValueOnce(new Error("conflict"))
      .mockImplementation(async (_pdf, _label, items) => items);
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(documentWithPages([page(612, 792)])) });
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="paper.pdf" label="Paper" />, host);
    try {
      await flush();
      TestIntersectionObserver.instances[0].show(host.querySelector(".pdf-page")!);
      await flush();
      (host.querySelector(`[data-highlight-id="${id}"]`) as HTMLElement).click();
      await flush();
      (document.querySelector('button[title="Remove highlight"]') as HTMLButtonElement).dispatchEvent(
        new MouseEvent("pointerdown", { bubbles: true, cancelable: true })
      );
      await flush();
      expect(host.querySelector(".pdf-highlight-conflict")).not.toBeNull();
      expect(await drainPdfWork()).toBe(false);
      [...host.querySelectorAll<HTMLButtonElement>(".pdf-highlight-conflict button")]
        .find((button) => button.textContent === "Keep mine")!.click();
      await flush();
      expect(write.mock.calls[1][3]).toEqual([disk]);
      expect(write.mock.calls[1][2]).toEqual([]);
      expect(await drainPdfWork()).toBe(true);
    } finally { dispose(); }
  });

  it("restores OG position and reports reading position without writing graph annotations", async () => {
    const openPdf = vi.spyOn(backend() as any, "openPdf").mockResolvedValue({
      highlights: [],
      page: 2,
      scale: 2,
    });
    const graphWrites = spyGraphWrites();
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    const pdf = documentWithPages([page(612, 792), page(612, 792)]);
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(pdf) });

    const host = document.createElement("div");
    document.body.appendChild(host);
    const onViewState = vi.fn();
    const dispose = render(() => <PdfViewer filename="paper.pdf" label="Paper" onViewState={onViewState} />, host);
    try {
      await flush();
      expect(openPdf).toHaveBeenCalledWith("paper.pdf", "Paper", 1);
      expect((host.querySelector(".pdf-page-input") as HTMLInputElement).value).toBe("2");
      expect(host.querySelector(".pdf-zoom-level")?.textContent).toBe("200%");
      expect(graphWrites.calls()).toEqual([]);

      vi.useFakeTimers();
      (host.querySelector('button[title="Zoom in"]') as HTMLButtonElement).click();
      await vi.advanceTimersByTimeAsync(3999);
      expect(graphWrites.calls()).toEqual([]);
      await vi.advanceTimersByTimeAsync(1);
      expect(onViewState).toHaveBeenLastCalledWith({ page: 2, scale: 2.2 });
      await expect(drainPdfWork()).resolves.toBe(true);
      expect(graphWrites.calls()).toEqual([]);
    } finally {
      dispose();
    }
  });

  it("keeps reading and drain independent of unavailable graph sidecar writes", async () => {
    vi.spyOn(backend(), "openPdf").mockResolvedValue({ highlights: [], page: 1, scale: 1 });
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    const graphWrites = spyGraphWrites(new Error("disk full"));
    const onViewState = vi.fn();
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(documentWithPages([page(612, 792)])) });
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="paper.pdf" label="Paper" onViewState={onViewState} />, host);
    try {
      await flush();
      vi.useFakeTimers();
      const zoom = host.querySelector<HTMLButtonElement>('button[title="Zoom in"]')!;
      zoom.click();
      await vi.advanceTimersByTimeAsync(4000);
      zoom.click();
      await vi.advanceTimersByTimeAsync(4000);
      expect(onViewState).toHaveBeenLastCalledWith({ page: 1, scale: 1.21 });
      await expect(drainPdfWork()).resolves.toBe(true);
      expect(graphWrites.calls()).toEqual([]);
    } finally { dispose(); }
  });

  it("remounts same-name PDFs across graphs without graph view-state writes", async () => {
    vi.useFakeTimers();
    resetPdfOwnershipForTest();
    const ownerA = activatePdfOwnership("/graphs/A");
    const graphWrites = spyGraphWrites();
    vi.spyOn(backend() as any, "openPdf").mockResolvedValue({ highlights: [], page: 1, scale: 1 });
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    const first = documentWithPages([page(612, 792)]);
    const second = documentWithPages([page(612, 792)]);
    getDocumentMock
      .mockReturnValueOnce({ promise: Promise.resolve(first) })
      .mockReturnValueOnce({ promise: Promise.resolve(second) });
    const [target, setTarget] = createSignal<any>({
      filename: "shared.pdf",
      label: "Graph A shared PDF",
      owner: ownerA,
    });
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <KeyedPdfViewer target={target} />, host);
    try {
      await flush();
      const viewerA = host.querySelector(".pdf-viewer");
      (host.querySelector('button[title="Zoom in"]') as HTMLButtonElement).click();
      await flush();

      await expect(drainPdfWork()).resolves.toBe(true);
      expect(graphWrites.calls()).toEqual([]);

      retirePdfOwnership();
      setTarget(null);
      await flush();
      const ownerB = activatePdfOwnership("/graphs/B");
      setTarget({ filename: "shared.pdf", label: "Graph B shared PDF", owner: ownerB });
      await flush();

      expect(first.loadingTask.destroy).toHaveBeenCalledOnce();
      expect(host.querySelector(".pdf-viewer")).not.toBe(viewerA);
      expect(host.querySelector(".pdf-viewer")?.getAttribute("data-pdf-filename")).toBe("shared.pdf");
      await vi.advanceTimersByTimeAsync(4_000);
      await flush();
      expect(graphWrites.calls()).toEqual([]);
    } finally {
      dispose();
      resetPdfOwnershipForTest();
    }
  });

  it("copies a newly persisted highlight block reference like OG", async () => {
    vi.spyOn(backend() as any, "openPdf").mockResolvedValue({ highlights: [], page: null, scale: null });
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    const writeHighlights = vi.spyOn(backend(), "writeHighlights").mockImplementation(async (_pdf, _label, highlights) => highlights);
    const writeText = vi.spyOn(backend(), "writeText").mockResolvedValue(undefined);
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(documentWithPages([page(612, 792)])) });
    vi.spyOn(crypto, "randomUUID").mockReturnValue("11111111-1111-4111-8111-111111111111");

    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="paper.pdf" label="Paper" />, host);
    try {
      await flush();
      const wrap = host.querySelector(".pdf-page") as HTMLDivElement;
      vi.spyOn(wrap, "getBoundingClientRect").mockReturnValue({
        left: 0, top: 0, right: 612, bottom: 792, width: 612, height: 792, x: 0, y: 0,
        toJSON: () => ({}),
      });
      vi.mocked(document.elementFromPoint).mockReturnValue(wrap);
      const selection = {
        isCollapsed: false,
        toString: () => "selected text",
        getRangeAt: () => ({
          getClientRects: () => [{ left: 10, top: 20, right: 110, bottom: 32, width: 100, height: 12 }],
        }),
        removeAllRanges: vi.fn(),
      } as unknown as Selection;
      vi.spyOn(window, "getSelection").mockReturnValue(selection);

      host.querySelector(".pdf-scroll")!.dispatchEvent(new MouseEvent("mouseup", {
        bubbles: true,
        clientX: 20,
        clientY: 30,
      }));
      await flush();
      (document.querySelector(".pdf-color-swatch") as HTMLButtonElement).dispatchEvent(
        new MouseEvent("pointerdown", { bubbles: true })
      );
      await flush();

      expect(writeHighlights).toHaveBeenCalledOnce();
      expect(writeText).toHaveBeenCalledWith("((11111111-1111-4111-8111-111111111111))");
    } finally {
      dispose();
    }
  });

  it("keeps a failed new highlight visible and retries it before graph retirement", async () => {
    vi.spyOn(backend() as any, "openPdf").mockResolvedValue({ highlights: [], page: null, scale: null });
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    const writeHighlights = vi.spyOn(backend(), "writeHighlights")
      .mockRejectedValueOnce(new Error("io:Other"))
      .mockImplementation(async (_pdf, _label, highlights) => highlights);
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(documentWithPages([page(612, 792)])) });
    vi.spyOn(crypto, "randomUUID").mockReturnValue("11111111-1111-4111-8111-111111111111");
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="paper.pdf" label="Paper" />, host);
    try {
      await flush();
      const wrap = host.querySelector(".pdf-page") as HTMLDivElement;
      vi.spyOn(wrap, "getBoundingClientRect").mockReturnValue({
        left: 0, top: 0, right: 612, bottom: 792, width: 612, height: 792, x: 0, y: 0,
        toJSON: () => ({}),
      });
      vi.mocked(document.elementFromPoint).mockReturnValue(wrap);
      vi.spyOn(window, "getSelection").mockReturnValue({
        isCollapsed: false, toString: () => "selected text",
        getRangeAt: () => ({ getClientRects: () => [{ left: 10, top: 20, right: 110, bottom: 32, width: 100, height: 12 }] }),
        removeAllRanges: vi.fn(),
      } as unknown as Selection);
      host.querySelector(".pdf-scroll")!.dispatchEvent(new MouseEvent("mouseup", { bubbles: true, clientX: 20, clientY: 30 }));
      await flush();
      (document.querySelector(".pdf-color-swatch") as HTMLButtonElement).dispatchEvent(new MouseEvent("pointerdown", { bubbles: true }));
      await flush();
      expect(host.querySelector(".pdf-viewer")?.getAttribute("data-pdf-highlights-unsaved")).toBe("true");
      expect(await drainPdfWork()).toBe(true);
      expect(writeHighlights).toHaveBeenCalledTimes(2);
      expect(writeHighlights.mock.calls[1][2].map((h) => h.id)).toContain("11111111-1111-4111-8111-111111111111");
      expect(host.querySelector(".pdf-viewer")?.getAttribute("data-pdf-highlights-unsaved")).toBe("false");
    } finally {
      dispose();
    }
  });

  it("offers OG reference actions for existing text and area highlights", async () => {
    const textId = "11111111-1111-4111-8111-111111111111";
    const areaId = "22222222-2222-4222-8222-222222222222";
    const rect = { top: 40, left: 20, width: 80, height: 12 };
    vi.spyOn(backend() as any, "openPdf").mockResolvedValue({
      highlights: [
        {
          id: textId,
          page: 1,
          position: { page: 1, bounding: rect, rects: [rect] },
          color: "yellow",
          text: "existing text highlight",
          image: null,
        },
        {
          id: areaId,
          page: 1,
          position: { page: 1, bounding: { ...rect, top: 80 }, rects: [] },
          color: "green",
          text: null,
          image: 1234,
        },
      ],
      page: 1,
      scale: 1,
    });
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    const writeHighlights = vi.spyOn(backend(), "writeHighlights").mockImplementation(async (_pdf, _label, highlights) => highlights);
    const writeText = vi.spyOn(backend(), "writeText").mockResolvedValue(undefined);
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(documentWithPages([page(612, 792)])) });

    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="paper.pdf" label="Paper" />, host);
    try {
      await flush();
      TestIntersectionObserver.instances[0].show(host.querySelector(".pdf-page")!);
      await flush();
      const textHighlight = host.querySelector(`[data-highlight-id="${textId}"]`) as HTMLElement;
      expect(textHighlight).not.toBeNull();
      textHighlight.click();
      await flush();

      const actionLabels = [...document.querySelectorAll<HTMLButtonElement>(".pdf-color-menu button")]
        .map((button) => button.textContent?.trim())
        .filter(Boolean);
      expect(actionLabels).toEqual(expect.arrayContaining(["Copy ref", "Linked references"]));

      const copy = [...document.querySelectorAll<HTMLButtonElement>(".pdf-color-menu button")]
        .find((button) => button.textContent?.trim() === "Copy ref")!;
      copy.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, cancelable: true }));
      await flush();
      expect(writeHighlights).toHaveBeenCalledOnce();
      expect(writeHighlights.mock.calls[0][2].map((highlight) => highlight.id)).toEqual([textId, areaId]);
      expect(writeHighlights.mock.calls[0][3].map((highlight) => highlight.id)).toEqual([textId, areaId]);
      expect(writeText).toHaveBeenCalledWith(`((${textId}))`);

      const areaHighlight = host.querySelector(`[data-highlight-id="${areaId}"]`) as HTMLElement;
      const contextMenu = new MouseEvent("contextmenu", {
        bubbles: true,
        cancelable: true,
        clientX: 30,
        clientY: 90,
      });
      areaHighlight.dispatchEvent(contextMenu);
      await flush();
      expect(contextMenu.defaultPrevented).toBe(true);
      const areaActionLabels = [...document.querySelectorAll<HTMLButtonElement>(".pdf-color-menu button")]
        .map((button) => button.textContent?.trim())
        .filter(Boolean);
      expect(areaActionLabels).toEqual(expect.arrayContaining(["Copy ref", "Linked references"]));
    } finally {
      dispose();
    }
  });

  it("keeps the committed highlight baseline after notes reload fails", async () => {
    const id = "11111111-1111-4111-8111-111111111111";
    const rect = { top: 40, left: 20, width: 80, height: 12 };
    const loaded = { id, page: 1, position: { page: 1, bounding: rect, rects: [rect] }, color: "yellow", text: "text", image: null };
    resetStore();
    loadFeed([{ id: "pages/hls__paper.md", name: "hls__paper", title: "hls__paper", kind: "page", pre_block: null, rev: "old", blocks: [] }]);
    vi.spyOn(backend(), "openPdf").mockResolvedValue({ highlights: [loaded], page: 1, scale: 1 });
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    vi.spyOn(backend(), "getPage").mockRejectedValue(new Error("reload failed"));
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({} as CanvasRenderingContext2D);
    vi.spyOn(backend(), "writeText").mockResolvedValue(undefined);
    const write = vi.spyOn(backend(), "writeHighlights").mockImplementation(async (_pdf, _label, highlights) => highlights.map((h) => ({ ...h, color: "green" })));
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(documentWithPages([page(612, 792)])) });
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="paper.pdf" label="Paper" />, host);
    try {
      await flush();
      TestIntersectionObserver.instances[0].show(host.querySelector(".pdf-page")!);
      await flush();
      for (let i = 0; i < 2; i++) {
        (host.querySelector(`[data-highlight-id="${id}"]`) as HTMLElement).click();
        await flush();
        const copy = [...document.querySelectorAll<HTMLButtonElement>(".pdf-color-menu button")]
          .find((button) => button.textContent?.trim() === "Copy ref")!;
        copy.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, cancelable: true }));
        await flush();
      }
      expect(write).toHaveBeenCalledTimes(2);
      expect(write.mock.calls[1][3][0].color).toBe("green");
      expect(host.querySelector(".pdf-viewer")?.getAttribute("data-pdf-highlights-unsaved")).toBe("false");
    } finally {
      dispose();
      resetStore();
    }
  });

  it("tears down the complete document identity before opening another PDF", async () => {
    const openPdf = vi.spyOn(backend() as any, "openPdf").mockImplementation(async (...args: unknown[]) => {
      const filename = String(args[0]);
      return {
        highlights: [],
        page: filename === "a.pdf" ? 2 : 1,
        scale: filename === "a.pdf" ? 2 : 1,
      };
    });
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    const first = documentWithPages([page(612, 792), page(612, 792)]);
    const second = documentWithPages([page(612, 792)]);
    getDocumentMock
      .mockReturnValueOnce({ promise: Promise.resolve(first) })
      .mockReturnValueOnce({ promise: Promise.resolve(second) });
    const [target, setTarget] = createSignal({ filename: "a.pdf", label: "A" });

    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <KeyedPdfViewer target={target} />, host);
    try {
      await flush();
      expect(host.querySelector(".pdf-viewer")?.getAttribute("data-pdf-filename")).toBe("a.pdf");

      setTarget({ filename: "b.pdf", label: "B" });
      await flush();

      expect(openPdf.mock.calls.map(([filename]) => filename)).toEqual(["a.pdf", "b.pdf"]);
      expect(first.loadingTask.destroy).toHaveBeenCalledOnce();
      expect(host.querySelectorAll(".pdf-viewer")).toHaveLength(1);
      expect(host.querySelector(".pdf-viewer")?.getAttribute("data-pdf-filename")).toBe("b.pdf");
      expect(host.querySelector(".pdf-viewer")?.getAttribute("data-pdf-ready")).toBe("true");
      expect((host.querySelector(".pdf-page-input") as HTMLInputElement).value).toBe("1");
      expect(host.querySelector(".pdf-zoom-level")?.textContent).toBe("100%");
    } finally {
      dispose();
    }
  });

  it("destroys a late document load after its asset identity was replaced", async () => {
    vi.spyOn(backend() as any, "openPdf").mockResolvedValue({ highlights: [], page: 1, scale: 1 });
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    const stale = documentWithPages([page(612, 792)]);
    const current = documentWithPages([page(612, 792)]);
    let resolveStale!: (document: typeof stale) => void;
    const staleLoad = new Promise<typeof stale>((resolve) => { resolveStale = resolve; });
    const destroyLoadingTask = vi.fn(async () => { await staleLoad; await stale.loadingTask.destroy(); });
    getDocumentMock
      .mockReturnValueOnce({ promise: staleLoad, destroy: destroyLoadingTask })
      .mockReturnValueOnce({ promise: Promise.resolve(current) });
    const [target, setTarget] = createSignal({ filename: "a.pdf", label: "A" });

    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <KeyedPdfViewer target={target} />, host);
    try {
      await flush();
      setTarget({ filename: "b.pdf", label: "B" });
      await flush();
      expect(destroyLoadingTask).toHaveBeenCalledOnce();
      resolveStale(stale);
      await flush();

      expect(stale.loadingTask.destroy).toHaveBeenCalledOnce();
      expect(current.loadingTask.destroy).not.toHaveBeenCalled();
      expect(host.querySelector(".pdf-viewer")?.getAttribute("data-pdf-filename")).toBe("b.pdf");
      expect(host.querySelector(".pdf-viewer")?.getAttribute("data-pdf-ready")).toBe("true");
    } finally {
      dispose();
    }
  });

  it.each([false, true])("does not replay navigation on scroll or route updates (highlight=%s)", async (withHighlight) => {
    vi.useFakeTimers();
    const id = "11111111-1111-4111-8111-111111111111";
    const rect = { top: 40, left: 20, width: 80, height: 12 };
    vi.spyOn(backend(), "readHighlights").mockResolvedValue(withHighlight ? [{
      id, page: 1, position: { page: 1, bounding: rect, rects: [rect] },
      color: "yellow", text: "target", image: null,
    }] : []);
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({} as CanvasRenderingContext2D);
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(documentWithPages([page(612, 792), page(612, 792)])) });
    const initial = makePdfRoute("paper.pdf", "Paper", { page: 1 });
    const [route, setRoute] = createSignal<PdfRoute | null>(initial);
    const intent = { page: 1, ...(withHighlight ? { highlightId: id } : {}) };
    publishPdfNavigationIntent(initial.viewId, intent);
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <OwnedKeyedPdfViewer route={route} owner={testPdfOwner}
      onViewState={(state) => setRoute((current) => current ? { ...current, ...state } : null)} />, host);
    try {
      await flush();
      await vi.advanceTimersByTimeAsync(150);
      await flush();
      const scrollIntoView = vi.mocked(HTMLElement.prototype.scrollIntoView);
      expect(scrollIntoView).toHaveBeenCalled();
      scrollIntoView.mockClear();
      const scroll = host.querySelector(".pdf-scroll") as HTMLElement;
      for (const [index, element] of [...host.querySelectorAll(".pdf-page")].entries()) {
        Object.defineProperty(element, "offsetTop", { configurable: true, value: index * 800 });
      }
      scroll.scrollTop = 900;
      scroll.dispatchEvent(new Event("scroll"));
      await vi.advanceTimersByTimeAsync(250);
      await flush();
      expect(route()?.page).toBe(2);
      expect(scrollIntoView).not.toHaveBeenCalled();
      setRoute((current) => current ? { ...current, scale: 1.5 } : null);
      window.dispatchEvent(new Event("resize"));
      await flush();
      expect(scrollIntoView).not.toHaveBeenCalled();
      publishPdfNavigationIntent(initial.viewId, intent);
      await flush();
      expect(route()?.page).toBe(1);
      expect(scrollIntoView).toHaveBeenCalled();
      expect(getDocumentMock).toHaveBeenCalledOnce();
    } finally {
      dispose();
      vi.useRealTimers();
    }
  });

  // GH #672 late replay: opening a reader at a saved zoom arms the zoom-settle
  // timer (the scale signal starts at a placeholder). That pending settle used to
  // write the zoom anchor (the top of the page) 120 ms later, over the backlink's
  // exact-highlight scroll or over the reader's own scrolling.
  it.each(["highlight scroll", "reader scroll"] as const)("a mount-time zoom settle does not move the reader after the %s", async (kind) => {
    vi.useFakeTimers();
    const id = "11111111-1111-4111-8111-111111111111";
    const rect = { top: 500, left: 20, width: 80, height: 12 };
    vi.spyOn(backend() as any, "openPdf").mockResolvedValue({
      highlights: [{ id, page: 1, position: { page: 1, bounding: rect, rects: [rect] },
        color: "yellow", text: "target", image: null }],
      page: 1, scale: 1.25,
    });
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({} as CanvasRenderingContext2D);
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(documentWithPages([page(612, 792), page(612, 792)])) });
    const initial = makePdfRoute("paper.pdf", "Paper", { page: 1 });
    publishPdfNavigationIntent(initial.viewId, { page: 1, highlightId: id });
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <OwnedKeyedPdfViewer route={() => initial} owner={testPdfOwner} />, host);
    try {
      const scroll = () => host.querySelector(".pdf-scroll") as HTMLElement;
      // The exact-highlight scroll lands mid-page, as a real browser would do.
      vi.mocked(HTMLElement.prototype.scrollIntoView).mockImplementation(function (this: HTMLElement) {
        if (this.classList.contains("pdf-hl")) scroll().scrollTop = 514;
      });
      await flush();
      for (const [index, element] of [...host.querySelectorAll(".pdf-page")].entries()) {
        Object.defineProperty(element, "offsetTop", { configurable: true, value: 80 + index * 1006 });
      }
      expect(scroll().scrollTop).toBe(514);
      if (kind === "reader scroll") {
        scroll().scrollTop = 1086;
        scroll().dispatchEvent(new Event("scroll"));
      }
      await vi.advanceTimersByTimeAsync(400);
      await flush();
      expect(scroll().scrollTop).toBe(kind === "highlight scroll" ? 514 : 1086);
    } finally {
      dispose();
      vi.useRealTimers();
    }
  });

  // Card hCAoxs: a backlink into a PDF that is not open yet opened it and marked
  // the highlight but left it off-screen. The navigation's own raster of the target
  // page is superseded by the observer's request for the same page (the page scrolls
  // into view), so its `await renderPage` returned before the overlay was painted
  // and the exact-highlight scroll was skipped.
  async function mountUnopenedWithSupersededRaster(pageNumber: number, userScroll?: (scroll: HTMLElement) => void) {
    const id = "33333333-3333-4333-8333-333333333333";
    const rect = { top: 500, left: 20, width: 80, height: 12 };
    vi.spyOn(backend() as any, "openPdf").mockResolvedValue({
      highlights: [{ id, page: pageNumber, position: { page: pageNumber, bounding: rect, rects: [rect] },
        color: "yellow", text: "target", image: null }],
      page: 1, scale: 1,
    });
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({} as CanvasRenderingContext2D);
    const pdf = documentWithPages([page(612, 792), page(612, 792), page(612, 792)]);
    const resolvers: Array<() => void> = [];
    const realGetPage = pdf.getPage.getMockImplementation()!;
    // Page 1 is measured immediately; every later request waits, so the
    // observer's request can arrive while the navigation's raster is in flight.
    let first = true;
    pdf.getPage.mockImplementation((number: number) => {
      if (first) { first = false; return realGetPage(number); }
      return new Promise((resolve) => { resolvers.push(() => resolve(realGetPage(number))); });
    });
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(pdf) });
    const initial = makePdfRoute("paper.pdf", "Paper", { page: pageNumber });
    publishPdfNavigationIntent(initial.viewId, { page: pageNumber, highlightId: id });
    const calls: string[] = [];
    vi.mocked(HTMLElement.prototype.scrollIntoView).mockImplementation(function (this: HTMLElement) {
      calls.push(this.classList.contains("pdf-hl") ? `hl:${this.dataset.highlightId}` : `page:${this.dataset.page}`);
    });
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <OwnedKeyedPdfViewer route={() => initial} owner={testPdfOwner} />, host);
    await flush();
    const target = host.querySelector(`.pdf-page[data-page="${pageNumber}"]`)!;
    TestIntersectionObserver.instances[0].show(target);
    await flush();
    if (userScroll) userScroll(host.querySelector(".pdf-scroll") as HTMLElement);
    while (resolvers.length) resolvers.shift()!();
    await flush();
    return { id, host, calls, dispose };
  }

  it.each([1, 3])("scrolls to the highlight on page %i of a PDF that was not open yet", async (pageNumber) => {
    const { id, host, calls, dispose } = await mountUnopenedWithSupersededRaster(pageNumber);
    try {
      expect(host.querySelector(".pdf-hl-target")?.getAttribute("data-highlight-id")).toBe(id);
      expect(calls.filter((call) => call === `hl:${id}`)).toHaveLength(1);
      // Scrolled once: a later raster of the same page does not scroll again.
      TestIntersectionObserver.instances[0].show(host.querySelector(`.pdf-page[data-page="${pageNumber}"]`)!);
      await flush();
      expect(calls.filter((call) => call === `hl:${id}`)).toHaveLength(1);
    } finally { dispose(); }
  });

  it("does not pull the reader back to a pending highlight after they scrolled away", async () => {
    const { id, host, calls, dispose } = await mountUnopenedWithSupersededRaster(1, (scroll) => {
      scroll.dispatchEvent(new WheelEvent("wheel", { deltaY: 200, bubbles: true }));
    });
    try {
      expect(calls).not.toContain(`hl:${id}`);
      expect(host.querySelector(".pdf-hl-target")?.getAttribute("data-highlight-id")).toBe(id);
    } finally { dispose(); }
  });

  it("keeps one PDF mounted and scrolls repeated references to the exact highlight", async () => {
    const firstId = "11111111-1111-4111-8111-111111111111";
    const secondId = "22222222-2222-4222-8222-222222222222";
    const rect = (top: number) => ({ top, left: 20, width: 80, height: 12 });
    const openPdf = vi.spyOn(backend() as any, "openPdf").mockResolvedValue({
      highlights: [
        {
          id: firstId,
          page: 1,
          position: { page: 1, bounding: rect(40), rects: [rect(40)] },
          color: "yellow",
          text: "first",
          image: null,
        },
        {
          id: secondId,
          page: 1,
          position: { page: 1, bounding: rect(500), rects: [rect(500)] },
          color: "green",
          text: "second",
          image: null,
        },
      ],
      page: 1,
      scale: 1,
    });
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({} as CanvasRenderingContext2D);
    const pdf = documentWithPages([page(612, 792)]);
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(pdf) });
    const [target, setTarget] = createSignal({
      filename: "paper.pdf",
      label: "Paper",
      page: 1,
      highlightId: firstId,
    });

    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <KeyedPdfViewer target={target} />, host);
    try {
      await flush();
      const viewer = host.querySelector(".pdf-viewer");
      expect(viewer?.querySelector(".pdf-hl-target")?.getAttribute("data-highlight-id")).toBe(firstId);

      setTarget({ filename: "paper.pdf", label: "Paper", page: 1, highlightId: secondId });
      await flush();

      expect(openPdf).toHaveBeenCalledOnce();
      expect(host.querySelector(".pdf-viewer")).toBe(viewer);
      expect(pdf.loadingTask.destroy).not.toHaveBeenCalled();
      expect(viewer?.getAttribute("data-pdf-highlight-target")).toBe(secondId);
      expect(viewer?.querySelector(".pdf-hl-target")?.getAttribute("data-highlight-id")).toBe(secondId);
    } finally {
      dispose();
    }
  });

  // L7s6-03: Mod+F belongs to the focused pane; the page's own Find answers it there.
  it("leaves Mod+F to the focused pane when this PDF's pane is not focused", async () => {
    vi.spyOn(backend() as any, "openPdf").mockResolvedValue({ highlights: [], page: 1, scale: 1 });
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({} as CanvasRenderingContext2D);
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(documentWithPages([page(612, 792)])) });
    const host = document.createElement("div");
    document.body.appendChild(host);
    const [focused, setFocused] = createSignal(false);
    const dispose = render(() => <PdfViewer filename="paper.pdf" label="Paper" focused={focused} />, host);
    try {
      await flush();
      const press = () => window.dispatchEvent(new KeyboardEvent("keydown", { key: "f", ctrlKey: true, bubbles: true, cancelable: true }));
      press();
      expect(host.querySelector(".pdf-find-bar")).toBeNull();
      setFocused(true);
      press();
      expect(host.querySelector(".pdf-find-bar")).not.toBeNull();
    } finally { dispose(); }
  });

  it("caps PDF Find occurrences and labels the result as truncated", async () => {
    vi.useFakeTimers();
    vi.spyOn(backend() as any, "openPdf").mockResolvedValue({ highlights: [], page: 1, scale: 1 });
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    const textPage = page(612, 792);
    textPage.getTextContent.mockResolvedValue({ items: [{ str: "a".repeat(PDF_FIND_MATCH_CAP + 500) }] });
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(documentWithPages([textPage])) });

    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="search.pdf" label="Search" />, host);
    try {
      await flush();
      (host.querySelector('button[title="Find in document (Ctrl+F)"]') as HTMLButtonElement).click();
      const input = host.querySelector(".pdf-find-input") as HTMLInputElement;
      input.value = "a";
      input.dispatchEvent(new InputEvent("input", { bubbles: true }));
      await vi.advanceTimersByTimeAsync(180);
      await flush();

      expect(host.querySelector(".pdf-find-count")?.textContent).toBe(`1 / ${PDF_FIND_MATCH_CAP}+`);
    } finally {
      dispose();
    }
  });
});

describe("PdfViewer local transient ownership", () => {
  beforeEach(() => {
    clearTransientLayersForTest();
    getDocumentMock.mockReset();
    TestIntersectionObserver.instances = [];
    vi.stubGlobal("IntersectionObserver", TestIntersectionObserver);
    Object.defineProperty(HTMLElement.prototype, "scrollIntoView", {
      configurable: true,
      value: vi.fn(),
    });
    Object.defineProperty(document, "elementFromPoint", {
      configurable: true,
      value: vi.fn(),
    });
    vi.spyOn(backend() as any, "openPdf").mockResolvedValue({
      highlights: [],
      page: 2,
      scale: 2,
    });
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    getDocumentMock.mockImplementation(() => ({
      promise: Promise.resolve(documentWithPages([page(612, 792), page(612, 792)])),
    }));
  });

  afterEach(() => {
    clearTransientLayersForTest();
    vi.useRealTimers();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
    document.body.replaceChildren();
    resetPdfOwnershipForTest(); // a viewless session with unsaved work outlives its view
    Reflect.deleteProperty(HTMLElement.prototype, "scrollIntoView");
    Reflect.deleteProperty(document, "elementFromPoint");
  });

  it("owns Find above a lower transient for Escape and Back without losing viewer state or query", async () => {
    const graphWrites = spyGraphWrites();
    const selection = { removeAllRanges: vi.fn() } as unknown as Selection;
    vi.spyOn(window, "getSelection").mockReturnValue(selection);
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="search.pdf" label="Search" />, host);
    let lowerDismissals = 0;
    const unregisterLower = registerTransientLayer({
      id: "pdf-find-lower",
      dismiss: () => { lowerDismissals += 1; return true; },
    });
    try {
      await flush();
      const findButton = host.querySelector('button[title="Find in document (Ctrl+F)"]') as HTMLButtonElement;
      findButton.click();
      const input = host.querySelector(".pdf-find-input") as HTMLInputElement;
      input.value = "retained query";
      input.dispatchEvent(new InputEvent("input", { bubbles: true }));

      expect(dismissTopTransient("escape")).toBe(true);
      await flush();
      expect(host.querySelector(".pdf-find-bar")).toBeNull();
      expect(lowerDismissals).toBe(0);
      expect((host.querySelector(".pdf-page-input") as HTMLInputElement).value).toBe("2");
      expect(host.querySelector(".pdf-zoom-level")?.textContent).toBe("200%");
      expect(graphWrites.calls()).toEqual([]);

      findButton.click();
      expect((host.querySelector(".pdf-find-input") as HTMLInputElement).value).toBe("retained query");
      expect(dismissTopTransient("back")).toBe(true);
      await flush();
      expect(host.querySelector(".pdf-find-bar")).toBeNull();
      expect(lowerDismissals).toBe(0);

      expect(dismissTopTransient("escape")).toBe(true);
      expect(lowerDismissals).toBe(1);
    } finally {
      unregisterLower();
      dispose();
    }
  });

  it("dismisses the highlight menu only, preserving highlight, selection, and view state", async () => {
    const highlightId = "11111111-1111-4111-8111-111111111111";
    const rect = { top: 40, left: 20, width: 80, height: 12 };
    vi.mocked(backend().openPdf).mockResolvedValue({
      highlights: [{
        id: highlightId,
        page: 1,
        position: { page: 1, bounding: rect, rects: [rect] },
        color: "yellow",
        text: "existing text highlight",
        image: null,
      }],
      page: 2,
      scale: 2,
    });
    const writeHighlights = vi.spyOn(backend(), "writeHighlights").mockImplementation(async (_pdf, _label, highlights) => highlights);
    const selection = { removeAllRanges: vi.fn() } as unknown as Selection;
    vi.spyOn(window, "getSelection").mockReturnValue(selection);
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({} as CanvasRenderingContext2D);
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="marked.pdf" label="Marked" />, host);
    let lowerDismissals = 0;
    const unregisterLower = registerTransientLayer({
      id: "pdf-menu-lower",
      dismiss: () => { lowerDismissals += 1; return true; },
    });
    try {
      await flush();
      TestIntersectionObserver.instances[0].show(host.querySelector(".pdf-page")!);
      await flush();
      const highlight = host.querySelector(`[data-highlight-id="${highlightId}"]`) as HTMLElement;
      highlight.click();
      await flush();
      expect(document.querySelector(".pdf-color-menu")).not.toBeNull();

      expect(dismissTopTransient("escape")).toBe(true);
      await flush();
      expect(document.querySelector(".pdf-color-menu")).toBeNull();
      expect(host.querySelector(`[data-highlight-id="${highlightId}"]`)).not.toBeNull();
      expect(lowerDismissals).toBe(0);
      expect(writeHighlights).not.toHaveBeenCalled();
      expect(selection.removeAllRanges).not.toHaveBeenCalled();
      expect((host.querySelector(".pdf-page-input") as HTMLInputElement).value).toBe("2");
      expect(host.querySelector(".pdf-zoom-level")?.textContent).toBe("200%");

      highlight.click();
      await flush();
      expect(dismissTopTransient("back")).toBe(true);
      await flush();
      expect(document.querySelector(".pdf-color-menu")).toBeNull();
      expect(lowerDismissals).toBe(0);
    } finally {
      unregisterLower();
      dispose();
    }
  });

  it("closes the highlight menu, a box over the page, before Find, wherever the focus went", async () => {
    const selection = {
      isCollapsed: false,
      toString: () => "selected text",
      getRangeAt: () => ({
        getClientRects: () => [{ left: 10, top: 20, right: 110, bottom: 32, width: 100, height: 12 }],
      }),
      removeAllRanges: vi.fn(),
    } as unknown as Selection;
    vi.spyOn(window, "getSelection").mockReturnValue(selection);
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="peers.pdf" label="Peers" />, host);
    let lowerDismissals = 0;
    const unregisterLower = registerTransientLayer({
      id: "pdf-peer-lower",
      dismiss: () => { lowerDismissals += 1; return true; },
    });
    try {
      await flush();
      const findButton = host.querySelector('button[title="Find in document (Ctrl+F)"]') as HTMLButtonElement;
      findButton.click();
      const pageElement = host.querySelector(".pdf-page") as HTMLElement;
      vi.spyOn(pageElement, "getBoundingClientRect").mockReturnValue({
        left: 0, top: 0, right: 612, bottom: 792, width: 612, height: 792, x: 0, y: 0,
        toJSON: () => ({}),
      });
      pageElement.dispatchEvent(new MouseEvent("mouseup", {
        bubbles: true,
        clientX: 20,
        clientY: 30,
      }));
      await flush();
      expect(host.querySelector(".pdf-find-bar")).not.toBeNull();
      expect(document.querySelector(".pdf-color-menu")).not.toBeNull();

      const findInput = host.querySelector(".pdf-find-input") as HTMLInputElement;
      findInput.dispatchEvent(new FocusEvent("focusin", { bubbles: true }));
      expect(dismissTopTransient("escape")).toBe(true);
      await flush();
      expect(document.querySelector(".pdf-color-menu")).toBeNull();
      expect(host.querySelector(".pdf-find-bar")).not.toBeNull();
      expect(dismissTopTransient("back")).toBe(true);
      await flush();
      expect(host.querySelector(".pdf-find-bar")).toBeNull();
      expect(lowerDismissals).toBe(0);
    } finally {
      unregisterLower();
      dispose();
    }
  });

  it("keeps two same-filename viewers independently registered and removes owners on explicit close or unmount", async () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    const [showSecond, setShowSecond] = createSignal(true);
    const dispose = render(() => (
      <>
        <PdfViewer filename="same.pdf" label="First" />
        <Show when={showSecond()}>
          <PdfViewer filename="same.pdf" label="Second" />
        </Show>
      </>
    ), host);
    let lowerDismissals = 0;
    const unregisterLower = registerTransientLayer({
      id: "pdf-instance-lower",
      dismiss: () => { lowerDismissals += 1; return true; },
    });
    try {
      await flush();
      const viewers = [...host.querySelectorAll<HTMLElement>(".pdf-viewer")];
      for (const viewer of viewers) {
        (viewer.querySelector('button[title="Find in document (Ctrl+F)"]') as HTMLButtonElement).click();
      }
      expect(viewers.every((viewer) => viewer.querySelector(".pdf-find-bar"))).toBe(true);

      expect(dismissTopTransient("back")).toBe(true);
      await flush();
      expect(viewers[0].querySelector(".pdf-find-bar")).not.toBeNull();
      expect(viewers[1].querySelector(".pdf-find-bar")).toBeNull();
      expect(lowerDismissals).toBe(0);

      (viewers[1].querySelector('button[title="Find in document (Ctrl+F)"]') as HTMLButtonElement).click();
      await flush();
      expect(viewers[1].querySelector(".pdf-find-bar")).not.toBeNull();
      setShowSecond(false);
      await flush();
      expect(dismissTopTransient("escape")).toBe(true);
      await flush();
      expect(viewers[0].querySelector(".pdf-find-bar")).toBeNull();
      expect(lowerDismissals).toBe(0);

      const firstFindButton = viewers[0].querySelector('button[title="Find in document (Ctrl+F)"]') as HTMLButtonElement;
      firstFindButton.click();
      await flush();
      expect(viewers[0].querySelector(".pdf-find-bar")).not.toBeNull();
      firstFindButton.click();
      await flush();
      expect(viewers[0].querySelector(".pdf-find-bar")).toBeNull();
      expect(dismissTopTransient("escape")).toBe(true);
      expect(lowerDismissals).toBe(1);
    } finally {
      unregisterLower();
      dispose();
    }
  });
});

describe("PdfViewer released-OG themes and outline", () => {
  beforeEach(() => {
    clearTransientLayersForTest();
    getDocumentMock.mockReset();
    TestIntersectionObserver.instances = [];
    vi.stubGlobal("IntersectionObserver", TestIntersectionObserver);
    Object.defineProperty(HTMLElement.prototype, "scrollIntoView", {
      configurable: true,
      value: vi.fn(),
    });
    Object.defineProperty(document, "elementFromPoint", {
      configurable: true,
      value: vi.fn(),
    });
    localStorage.clear();
    vi.spyOn(backend() as any, "openPdf").mockResolvedValue({ highlights: [], page: 1, scale: 1 });
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
  });

  afterEach(() => {
    clearTransientLayersForTest();
    localStorage.clear();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
    document.body.replaceChildren();
    resetPdfOwnershipForTest(); // a viewless session with unsaved work outlives its view
    Reflect.deleteProperty(HTMLElement.prototype, "scrollIntoView");
    Reflect.deleteProperty(document, "elementFromPoint");
  });

  function mountViewer(filename = "paper.pdf") {
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename={filename} label="Paper" />, host);
    return { host, dispose };
  }

  function button(host: HTMLElement, selector: string): HTMLButtonElement {
    const found = document.querySelector<HTMLButtonElement>(selector);
    expect(found).not.toBeNull();
    return found!;
  }

  function setPageOffsets(host: HTMLElement) {
    [...host.querySelectorAll<HTMLElement>(".pdf-page")].forEach((element, index) => {
      Object.defineProperty(element, "offsetTop", { configurable: true, value: (index + 1) * 100 });
      // What the browser does for scrollIntoView({ block: "start" }).
      element.scrollIntoView = () => { host.querySelector(".pdf-scroll")!.scrollTop = element.offsetTop; };
    });
  }

  it("validates the local theme, exposes all choices, and persists presentation-only changes for later mounts", async () => {
    localStorage.setItem("ls-pdf-viewer-theme", "graph-dark");
    const firstPage = page(612, 792);
    const firstPdf = documentWithPages([firstPage]);
    getDocumentMock.mockReturnValueOnce({ promise: Promise.resolve(firstPdf) });
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({} as CanvasRenderingContext2D);
    const writeHighlights = vi.spyOn(backend(), "writeHighlights").mockImplementation(async (_pdf, _label, highlights) => highlights);
    const writeText = vi.spyOn(backend(), "writeText").mockResolvedValue(undefined);
    const saveArea = vi.spyOn(backend(), "savePdfAreaImage").mockResolvedValue("");
    const first = mountViewer();
    try {
      await flush();
      const viewer = first.host.querySelector(".pdf-viewer")!;
      expect(viewer.getAttribute("data-theme")).toBe("light");

      TestIntersectionObserver.instances[0].show(first.host.querySelector(".pdf-page")!);
      await flush();
      expect(firstPage.render).toHaveBeenCalledOnce();
      const getPageCallsBeforeThemes = firstPdf.getPage.mock.calls.length;

      button(first.host, 'button[title="More settings"]').click();
      const choices = [...document.querySelectorAll<HTMLButtonElement>(".pdf-theme-choice")];
      expect(choices.map((choice) => choice.getAttribute("aria-label"))).toEqual([
        "Light PDF theme",
        "Warm PDF theme",
        "Dark PDF theme",
      ]);
      for (const theme of ["warm", "dark", "light", "dark"] as const) {
        button(first.host, `button[aria-label="${theme[0].toUpperCase()}${theme.slice(1)} PDF theme"]`).click();
        await flush();
        expect(viewer.getAttribute("data-theme")).toBe(theme);
        expect(localStorage.getItem("ls-pdf-viewer-theme")).toBe(theme === "light" ? null : theme); // the default is not stored
      }
      expect(firstPage.render).toHaveBeenCalledOnce();
      expect(firstPdf.getPage).toHaveBeenCalledTimes(getPageCallsBeforeThemes);
      expect(writeHighlights).not.toHaveBeenCalled();
      expect(writeText).not.toHaveBeenCalled();
      expect(saveArea).not.toHaveBeenCalled();
    } finally {
      first.dispose();
    }

    const secondPdf = documentWithPages([page(612, 792)]);
    getDocumentMock.mockReturnValueOnce({ promise: Promise.resolve(secondPdf) });
    const second = mountViewer("later.pdf");
    try {
      await flush();
      expect(second.host.querySelector(".pdf-viewer")?.getAttribute("data-theme")).toBe("dark");
    } finally {
      second.dispose();
    }
  });

  it("loads an empty outline once without blocking first paint", async () => {
    let resolveOutline!: (items: unknown[]) => void;
    const pendingOutline = new Promise<unknown[]>((resolve) => { resolveOutline = resolve; });
    const pdf = documentWithPages([page(612, 792)]);
    pdf.getOutline.mockReturnValue(pendingOutline);
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(pdf) });
    const view = mountViewer();
    try {
      await flush();
      expect(view.host.querySelector(".pdf-viewer")?.getAttribute("data-pdf-ready")).toBe("true");
      button(view.host, 'button[title="Outline"]').click();
      button(view.host, 'button[title="Outline"]').click();
      button(view.host, 'button[title="Outline"]').click();
      expect(pdf.getOutline).toHaveBeenCalledOnce();

      resolveOutline([]);
      await flush();
      expect(document.querySelector(".pdf-outline-empty")?.textContent).toBe("No outlines");
    } finally {
      view.dispose();
    }
  });

  it("keeps nested items collapsed, separates disclosure from labels, and resolves named, integer, and ref destinations", async () => {
    const ref = { num: 17, gen: 0 };
    const pdf = documentWithPages(Array.from({ length: 4 }, () => page(612, 792)));
    pdf.getOutline.mockResolvedValue([
      {
        title: "<img src=x onerror=alert(1)>",
        dest: "chapter-two",
        url: "https://example.invalid/must-not-open",
        items: [{ title: "Integer page", dest: [2, { name: "XYZ" }], items: [] }],
      },
      { title: "Reference page", dest: [ref, { name: "Fit" }], items: [] },
      { title: "URL only", dest: null, url: "https://example.invalid/never", items: [] },
    ] as any);
    pdf.getDestination.mockResolvedValue([1, { name: "Fit" }]);
    pdf.getPageIndex.mockResolvedValue(3);
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(pdf) });
    const open = vi.spyOn(window, "open").mockImplementation(() => null);
    const view = mountViewer();
    try {
      await flush();
      setPageOffsets(view.host);
      button(view.host, 'button[title="Outline"]').click();
      await flush();

      const labels = [...document.querySelectorAll<HTMLButtonElement>(".pdf-outline-label")];
      expect(labels.map((label) => label.textContent)).toEqual([
        "<img src=x onerror=alert(1)>",
        "Reference page",
        "URL only",
      ]);
      expect(view.host.querySelector(".pdf-outline-label img")).toBeNull();
      expect(document.querySelector(".pdf-outline-children")).toBeNull();

      const disclosure = button(view.host, ".pdf-outline-disclosure");
      disclosure.click();
      await flush();
      expect(pdf.getDestination).not.toHaveBeenCalled();
      expect(document.querySelector(".pdf-outline-children")).not.toBeNull();
      expect(disclosure.getAttribute("aria-expanded")).toBe("true");

      const scroll = view.host.querySelector<HTMLElement>(".pdf-scroll")!;
      button(view.host, ".pdf-outline-label").click();
      await flush();
      expect(pdf.getDestination).toHaveBeenCalledWith("chapter-two");
      expect(scroll.scrollTop).toBe(200);
      expect(disclosure.getAttribute("aria-expanded")).toBe("true");

      button(view.host, ".pdf-outline-children .pdf-outline-label").click();
      await flush();
      expect(scroll.scrollTop).toBe(300);
      expect(pdf.getPageIndex).not.toHaveBeenCalled();

      labels[1].click();
      await flush();
      expect(pdf.getPageIndex).toHaveBeenCalledWith(ref);
      expect(scroll.scrollTop).toBe(400);

      labels[2].click();
      await flush();
      expect(open).not.toHaveBeenCalled();
      expect(scroll.scrollTop).toBe(400);
    } finally {
      view.dispose();
    }
  });

  it("clears stale outline state on document identity teardown", async () => {
    let resolveFirst!: (items: unknown[]) => void;
    const firstOutline = new Promise<unknown[]>((resolve) => { resolveFirst = resolve; });
    const first = documentWithPages([page(612, 792)]);
    first.getOutline.mockReturnValue(firstOutline);
    const second = documentWithPages([page(612, 792)]);
    second.getOutline.mockResolvedValue([{ title: "Current document", dest: [0], items: [] }] as any);
    getDocumentMock
      .mockReturnValueOnce({ promise: Promise.resolve(first) })
      .mockReturnValueOnce({ promise: Promise.resolve(second) });
    const [target, setTarget] = createSignal({ filename: "a.pdf", label: "A" });
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <KeyedPdfViewer target={target} />, host);
    try {
      await flush();
      setTarget({ filename: "b.pdf", label: "B" });
      await flush();
      resolveFirst([{ title: "Stale document", dest: [0], items: [] }]);
      await flush();
      button(host, 'button[title="Outline"]').click();
      await flush();

      expect(first.getOutline).toHaveBeenCalledOnce();
      expect(second.getOutline).toHaveBeenCalledOnce();
      expect(document.querySelector(".pdf-outline-panel")?.textContent).toContain("Current document");
      expect(document.querySelector(".pdf-outline-panel")?.textContent).not.toContain("Stale document");
    } finally {
      dispose();
    }
  });

  it("dismisses only settings or outline on outside pointer and Escape", async () => {
    const pdf = documentWithPages([page(612, 792)]);
    pdf.getOutline.mockResolvedValue([{ title: "Chapter", dest: [0], items: [] }] as any);
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(pdf) });
    const view = mountViewer();
    try {
      await flush();
      button(view.host, 'button[title="More settings"]').click();
      expect(document.querySelector(".pdf-settings-menu")).not.toBeNull();
      document.body.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, clientX: 500 }));
      await flush();
      expect(document.querySelector(".pdf-settings-menu")).toBeNull();
      expect(view.host.querySelector(".pdf-viewer")).not.toBeNull();

      button(view.host, 'button[title="Outline"]').click();
      expect(document.querySelector(".pdf-outline-panel")).not.toBeNull();
      expect(dismissTopTransient("escape")).toBe(true);
      await flush();
      expect(document.querySelector(".pdf-outline-panel")).toBeNull();
      expect(view.host.querySelector(".pdf-viewer")).not.toBeNull();
      expect(pdf.loadingTask.destroy).not.toHaveBeenCalled();
    } finally {
      view.dispose();
    }
  });

  it("matches released OG 1.0.0 page-theme filtering without inverting highlight overlays", () => {
    const css = readFileSync("src/styles/pdf-workspace.css", "utf8");
    expect(css).toContain('.pdf-viewer[data-theme="light"], .pdf-settings-menu[data-theme="light"], .pdf-outline-panel[data-theme="light"] {\n  --pdf-container-bg: #fff;\n  --pdf-toolbar-bg: #fff;\n  --pdf-page-bg: #fff;');
    expect(css).toContain('.pdf-viewer[data-theme="warm"], .pdf-settings-menu[data-theme="warm"], .pdf-outline-panel[data-theme="warm"] {\n  --pdf-container-bg: #f6efdf;\n  --pdf-toolbar-bg: #f6efdf;\n  --pdf-page-bg: #f8eeda;');
    expect(css).not.toMatch(/\.pdf-viewer\[data-theme="warm"\][^{]*\{[^}]*filter:[^}]*\b(?:sepia|saturate)\b/s);
    expect(css).not.toMatch(/\.pdf-viewer\[data-theme="dark"\][^{]*\{[^}]*filter:[^}]*\bhue-rotate\b/s);
    expect(css).toMatch(/\.pdf-page \{[^}]*background: var\(--pdf-page-bg\);/s);
    expect(css).toContain('.pdf-viewer[data-theme="dark"], .pdf-settings-menu[data-theme="dark"], .pdf-outline-panel[data-theme="dark"] {\n  --pdf-container-bg: #202124;');
    expect(css).toMatch(/\.pdf-viewer\[data-theme="dark"\] \.pdf-page > :is\(canvas, \.textLayer, \.pdf-tile-layer\) \{[^}]*filter: invert\(1\);/s);
    expect(css).toMatch(/\.pdf-viewer\[data-theme="dark"\] \.pdf-hl \{[^}]*mix-blend-mode: screen/s);
    expect(css).not.toMatch(/\.pdf-viewer\[data-theme="dark"\] \.pdf-hl-layer \{[^}]*filter:/s);
  });
});

// Sizes and places the viewer takes from the browser, and its one zoom range.
describe("PdfViewer fit, zoom range and page jump", () => {
  beforeEach(() => {
    getDocumentMock.mockReset();
    TestIntersectionObserver.instances = [];
    vi.stubGlobal("IntersectionObserver", TestIntersectionObserver);
    Object.defineProperty(HTMLElement.prototype, "scrollIntoView", { configurable: true, value: vi.fn() });
    Object.defineProperty(document, "elementFromPoint", { configurable: true, value: vi.fn() });
    vi.spyOn(backend(), "readHighlights").mockResolvedValue([]);
    vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    vi.spyOn(backend() as any, "openPdf").mockResolvedValue({ highlights: [], page: 1, scale: 1 });
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({} as CanvasRenderingContext2D);
    const style = document.createElement("style");
    style.textContent = ".pdf-scroll { padding: 16px; }";
    document.head.appendChild(style);
  });
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
    document.body.replaceChildren();
    document.head.querySelectorAll("style").forEach((s) => s.remove());
    resetPdfOwnershipForTest();
    Reflect.deleteProperty(HTMLElement.prototype, "scrollIntoView");
    Reflect.deleteProperty(document, "elementFromPoint");
  });
  const mount = async (pages: ReturnType<typeof page>[], box: { w?: number; h?: number }) => {
    getDocumentMock.mockReturnValue({ promise: Promise.resolve(documentWithPages(pages)) });
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PdfViewer filename="probe.pdf" label="Probe" />, host);
    await flush();
    const scroller = host.querySelector<HTMLElement>(".pdf-scroll")!;
    if (box.w !== undefined) Object.defineProperty(scroller, "clientWidth", { configurable: true, value: box.w });
    if (box.h !== undefined) Object.defineProperty(scroller, "clientHeight", { configurable: true, value: box.h });
    const button = (title: string) => host.querySelector<HTMLButtonElement>(`button[title="${title}"]`)!;
    const level = () => host.querySelector(".pdf-zoom-level")?.textContent;
    return { host, dispose, scroller, button, level };
  };

  it("Fit height shows the whole page inside the scroller's padding box", async () => {
    const { dispose, button, level } = await mount([page(1000, 1000)], { w: 1200, h: 800 });
    try {
      button("Fit height").click();
      await flush();
      expect(level()).toBe("77%"); // (800 - 2 * 16) / 1000
    } finally { dispose(); }
  });

  it("zooming out never makes a fitted page larger", async () => {
    const { dispose, button, level } = await mount([page(1191, 1684)], { w: 390, h: 800 });
    try {
      button("Fit width").click();
      await flush();
      expect(level()).toBe("30%"); // (390 - 32) / 1191
      button("Zoom out").click();
      await flush();
      expect(Number.parseInt(level()!)).toBeLessThanOrEqual(30); 
    } finally { dispose(); }
  });

  it("the page box puts the page's top at the top of the view, as a link does", async () => {
    const { host, dispose } = await mount([page(612, 792), page(612, 792), page(612, 792)], { h: 600 });
    try {
      const shown = vi.fn(function (this: HTMLElement, _how: unknown) { return this.dataset.page; });
      Object.defineProperty(HTMLElement.prototype, "scrollIntoView", { configurable: true, value: shown });
      const input = host.querySelector<HTMLInputElement>(".pdf-page-input")!;
      input.value = "2";
      input.dispatchEvent(new Event("input", { bubbles: true }));
      input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
      await flush();
      expect(shown.mock.results.map((result) => result.value)).toEqual(["2"]);
      expect(shown.mock.calls[0]).toEqual([{ block: "start" }]);
    } finally { dispose(); }
  });

  // What the browser lays out: 16px padding and gaps, wrappers of these heights.
  const layOut = (host: HTMLElement, heights: number[]) => {
    const scroller = host.querySelector<HTMLElement>(".pdf-scroll")!;
    let next = 16;
    const tops = [...host.querySelectorAll<HTMLElement>(".pdf-page")].map((element, index) => {
      const top = next;
      next += heights[index] + 16;
      Object.defineProperty(element, "offsetTop", { configurable: true, value: top });
      Object.defineProperty(element, "offsetHeight", { configurable: true, value: heights[index] });
      element.scrollIntoView = () => { scroller.scrollTop = top; scroller.dispatchEvent(new Event("scroll")); };
      return top;
    });
    const input = host.querySelector<HTMLInputElement>(".pdf-page-input")!;
    // The viewer reads the page once per frame.
    const read = async () => { await new Promise((frame) => requestAnimationFrame(frame)); await flush(); return input.value; };
    const scrollTo = (top: number) => { scroller.scrollTop = top; scroller.dispatchEvent(new Event("scroll")); return read(); };
    const jump = (page: number) => {
      input.value = String(page);
      input.dispatchEvent(new Event("input", { bubbles: true }));
      input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
      return read();
    };
    return { tops, read, scrollTo, jump };
  };

  it("reads the page a jump put at the top, also when pages are shorter than a quarter of the view", async () => {
    // US letter at 20 % in a 900px view.
    const { host, dispose, scroller, button } = await mount(Array.from({ length: 20 }, () => page(612, 792)), { h: 900 });
    try {
      const view = layOut(host, Array(20).fill(158));
      expect(await view.jump(5)).toBe("5");
      button("Next page").click();
      expect(await view.read()).toBe("6");
      for (const expected of [5, 4, 3, 2, 1]) {
        button("Previous page").click();
        expect(await view.read()).toBe(String(expected));
        expect(scroller.scrollTop).toBe(view.tops[expected - 1]);
      }
      // A scroll position between two device pixels still reads the page it shows at the top.
      expect(await view.scrollTo(view.tops[4] - 0.4)).toBe("5");
    } finally { dispose(); }
  });

  it("reads the page at the top after a jump to a short page between tall ones", async () => {
    const heights = [800, 100, 800, 800];
    const { host, dispose } = await mount(heights.map((h) => page(612, h)), { h: 900 });
    try {
      const view = layOut(host, heights);
      for (const n of [1, 2, 3]) expect(await view.jump(n)).toBe(String(n));
    } finally { dispose(); }
  });

  it("changes the number a quarter of the view below the top when pages are taller than half of it", async () => {
    const { host, dispose } = await mount([page(612, 792), page(612, 792), page(612, 792)], { h: 900 });
    try {
      const view = layOut(host, [792, 792, 792]);
      const edge = view.tops[1] - 225;
      expect(await view.scrollTo(edge - 1)).toBe("1");
      expect(await view.scrollTo(edge)).toBe("2");
    } finally { dispose(); }
  });
});
