// The macOS app's web view ignores window.print(), so there the finished print
// document goes to the app, which opens the system's print sheet.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { exportPagePdf } from "./pdf/print";
import { backend } from "./interface/backend";
import * as documentStore from "./document";
import { toasts, setToasts } from "./toasts";

vi.mock("./nativeChrome", async (load) => ({ ...(await load<typeof import("./nativeChrome")>()), isMac: true }));

const PAGE = `<!doctype html><html><head><style>@page{margin:24mm}</style></head><body class="print"><main>printed text</main></body></html>`;
const CSS = `@font-face{font-family:K;src:url(/assets/k.woff2) format("woff2"),url(/assets/k.ttf)}`;

/** Start an export and load its frame as a webview would. */
async function exportAndLoad(name: string) {
  await exportPagePdf(name, { margin_mm: 24 });
  const frame = document.querySelector<HTMLIFrameElement>('iframe[aria-hidden="true"]')!;
  const win = frame.contentWindow!;
  const load = frame.onload as () => Promise<void>;
  frame.onload = null; // jsdom fires its own load later
  win.document.open();
  win.document.write(frame.srcdoc);
  win.document.close();
  const print = vi.fn();
  Object.assign(win, { print, focus: vi.fn() });
  return { loaded: load(), print };
}

describe("PDF export in the macOS app", () => {
  beforeEach(() => {
    setToasts([]);
    Object.assign(window, { __TAURI_INTERNALS__: {} });
    const link = Object.assign(document.createElement("link"), { rel: "stylesheet" });
    link.setAttribute("href", "/assets/main-test.css");
    document.head.appendChild(link);
    vi.spyOn(documentStore, "flushAll").mockResolvedValue(true);
    vi.spyOn(backend(), "sheetExportInputs").mockResolvedValue([]);
    vi.spyOn(backend(), "pagePrintHtml").mockResolvedValue(PAGE);
    // Not node's Response: its Blob is not the one jsdom's FileReader takes.
    vi.stubGlobal("fetch", vi.fn(async () => ({
      ok: true, text: async () => CSS, blob: async () => new Blob(["font"], { type: "font/woff2" }),
    })));
  });
  afterEach(() => {
    window.dispatchEvent(new Event("pagehide"));
    delete (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
    document.head.querySelector('link[href="/assets/main-test.css"]')?.remove();
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
    setToasts([]);
  });

  it("hands the app a document that needs none of the app's files", async () => {
    const native = vi.spyOn(backend(), "printDocument").mockResolvedValue();
    const { loaded, print } = await exportAndLoad("My page");
    await loaded;
    expect(print).not.toHaveBeenCalled();
    expect(native).toHaveBeenCalledOnce();
    const [html, title, margin] = native.mock.calls[0];
    expect([title, margin]).toEqual(["My page", 24]);
    expect(html).toContain("printed text");
    expect(html).not.toContain("<link");
    expect(html).toContain("url(data:font/woff2;base64,");
    // This system's engine takes the page rule over the print sheet's margins,
    // so the document's own rule has to arrive as the last word.
    expect(html.match(/@page\{[^}]*\}/g)).toEqual(["@page{margin:24mm}"]);
    expect(toasts()).toHaveLength(0);
    expect(document.querySelector('iframe[aria-hidden="true"]')).toBeNull();
  });

  it("says so when the system dialog cannot be opened", async () => {
    vi.spyOn(backend(), "printDocument").mockRejectedValue(new Error("no window"));
    const { loaded } = await exportAndLoad("My page");
    await loaded;
    expect(toasts().map((toast) => toast.message)).toEqual(["Print failed"]);
    expect(document.querySelector('iframe[aria-hidden="true"]')).toBeNull();
  });

  it("retires a document whose dialog is not up yet when the graph goes away", async () => {
    let finish!: () => void;
    const native = vi.spyOn(backend(), "printDocument")
      .mockImplementation(() => new Promise<void>((resolve) => { finish = resolve; }));
    const cancel = vi.spyOn(backend(), "cancelPrintDocument").mockResolvedValue();
    const { loaded } = await exportAndLoad("My page");
    await vi.waitFor(() => expect(native).toHaveBeenCalledOnce());
    window.dispatchEvent(new Event("pagehide"));
    expect(cancel).toHaveBeenCalledOnce();
    finish();
    await loaded;
    expect(toasts()).toHaveLength(0);
  });
});
