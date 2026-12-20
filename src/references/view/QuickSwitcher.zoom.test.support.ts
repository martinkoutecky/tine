import { expect, vi } from "vitest";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { focusedPaneId } from "../../navigation/panes";
import { backend } from "../../interface/backend";
import { activatePdfOwnership, resetPdfOwnershipForTest } from "../../pdf/pdfOwnership";
import { PdfViewer } from "../../pdf/view/PdfViewer";
import { interfaceZoom } from "../../prefs/zoom";
import { current } from "../../navigation";
import { activeDocument, windowOf } from "../../windowRealm";

export function focusZoomPane(paneId = current().paneId): void {
  const doc = activeDocument();
  const input = doc.createElement("input");
  input.dataset.paneId = paneId;
  doc.body.append(input);
  input.focus();
  input.remove();
}

vi.mock("pdfjs-dist", () => ({
  GlobalWorkerOptions: {},
  getDocument: () => ({ promise: Promise.resolve({
    numPages: 1, getOutline: async () => [], loadingTask: { destroy: async () => {} },
    getPage: async () => ({
      getViewport: ({ scale }: { scale: number }) => ({ width: 612 * scale, height: 792 * scale }),
      getTextContent: async () => ({ items: [] }), cleanup() {},
      render: () => ({ promise: Promise.resolve(), cancel() {} }),
    }),
  }) }),
}));

export async function checkDocumentZoom() {
  const router = current(), route = router.route();
  if (route.kind !== "pdf") throw new Error("Expected a focused PDF");
  const owner = activatePdfOwnership("/test/zoom");
  const doc = activeDocument();
  const host = doc.createElement("div");
  host.dataset.paneId = router.paneId;
  doc.body.append(host);
  vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
  vi.spyOn(backend(), "openPdf").mockResolvedValue({ highlights: [], page: 1, scale: 1 });
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({} as CanvasRenderingContext2D);
  const dispose = render(() => createComponent(PdfViewer, {
    filename: route.filename, label: route.label, owner, focused: () => focusedPaneId() === router.paneId,
  }), host);
  try {
    await vi.waitFor(() => expect(host.querySelector("[data-pdf-ready=true]")).toBeTruthy());
    // jsdom has no layout. Give fit-width an interior scale, clear of the zoom limits.
    Object.defineProperty(host.querySelector(".pdf-scroll")!, "clientWidth", { value: 800 });
    const ui = interfaceZoom();
    const key = (key: string, metaKey = false) => {
      const event = new KeyboardEvent("keydown", { key, metaKey, ctrlKey: !metaKey, cancelable: true });
      windowOf(host).dispatchEvent(event);
      expect(event.defaultPrevented).toBe(true);
      expect(interfaceZoom()).toBe(ui);
      return parseFloat(host.querySelector(".pdf-zoom-level")!.textContent!);
    };
    const fit = key("0");
    const larger = key("+");
    expect(larger).toBeGreaterThan(fit);
    expect(key("-", true)).toBeLessThan(larger);
    expect(key("+", true)).toBeGreaterThan(fit);
    expect(key("0", true)).toBe(fit);
  } finally {
    dispose();
    host.remove();
    resetPdfOwnershipForTest();
    vi.restoreAllMocks();
  }
}
