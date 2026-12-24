import { msg } from "../i18n";
// Print / export-to-PDF: render a whole page to a self-contained HTML document in
// the Rust core (assets inlined, no sidebar — see publish::page_print_html), drop
// it into a hidden same-origin <iframe>, and print that document. The system's
// print dialog then offers "Save as PDF"; who opens it is answered by
// `printFrame` below.
//
// Why an iframe and not window.print() on the live app: the editor virtualizes
// blocks (only the on-screen ones are in the DOM), so printing the live page would
// drop most of a long page. The core-rendered document is complete and unstyled by
// the app chrome, so the PDF is the page, nothing else.
import { backend, isTauri } from "../interface";
import { isMac } from "../nativeChrome";
import { exportSheets } from "../sheet";
import { graphOwner, readOwned } from "../owned";
import { clearOnBindingInvalidated } from "../binding";
import { pushToast } from "../toasts";
import { flushAll } from "../document";
import type { PrintOpts } from "../types";
import { mainWindow } from "../windowRealm";
import { fitMathToPaper } from "./fitMath";

/** The default export options (match the Rust `PrintOpts::default`). */
export const DEFAULT_PRINT_OPTS: PrintOpts = {
  include_comments: true,
  expand_collapsed: true,
  font_px: 16,
  margin_mm: 16,
};

export const PRINT_IFRAME_SANDBOX = "allow-same-origin allow-modals";
let activePrint: AbortController | null = null;
clearOnBindingInvalidated(() => activePrint?.abort());

let printRenderers: Promise<{
  katex: typeof import("katex").default;
  hljs: typeof import("highlight.js/lib/common").default;
}> | null = null;

function loadPrintRenderers() {
  if (!printRenderers) {
    printRenderers = Promise.all([
      import("katex").then(async (module) => {
        await import("katex/contrib/mhchem");
        return module.default;
      }),
      import("highlight.js/lib/common").then((module) => module.default),
    ]).then(([katex, hljs]) => ({ katex, hljs }));
  }
  return printRenderers;
}

function bundledStylesheets(): HTMLLinkElement[] {
  const current = new URL(document.baseURI);
  // The bundle's stylesheets live in the main window's <head> (popups mirror it).
  return [...mainWindow.document.querySelectorAll<HTMLLinkElement>('link[rel="stylesheet"][href]')]
    .filter((link) => {
      try {
        const url = new URL(link.href, document.baseURI);
        return url.protocol === current.protocol
          && url.host === current.host
          && /\/assets\/[A-Za-z0-9_-]+\.css$/.test(url.pathname);
      } catch {
        return false;
      }
    })
    .map((link) => link.cloneNode(true) as HTMLLinkElement);
}

class PrintQueryLimitError extends Error {
  constructor(readonly detail: string) {
    super(`PDF export stopped at the Print query limit. ${detail}`);
    this.name = "PrintQueryLimitError";
  }
}

/**
 * Upgrade the core's inert print markup using only code already bundled with
 * Tine. The returned document contains no scripts or remote stylesheets; it
 * is safe to load in a same-origin iframe whose sandbox does not allow scripts.
 * Cost scales with the supplied markup and math/code spans. Optional renderer
 * failures leave readable raw markup. Renderer-declared query limits reject
 * before rendering: no partial page may enter the print dialog. The core owns
 * admission; this adapter reads its markup.
 */
export async function preparePrintHtml(html: string): Promise<string> {
  const parsed = new DOMParser().parseFromString(html, "text/html");
  const refusedQuery = parsed.querySelector(".query-too-large");
  if (refusedQuery) throw new PrintQueryLimitError(refusedQuery.textContent?.trim() ?? "");
  // Defense in depth against a future core regression: never pass executable or
  // remote stylesheet markup into the privileged app origin.
  parsed.querySelectorAll("script, link[rel=\"stylesheet\"]").forEach((element) => element.remove());

  try {
    const { katex, hljs } = await loadPrintRenderers();
    for (const span of parsed.querySelectorAll<HTMLElement>("span.math")) {
      const raw = span.textContent ?? "";
      const display = span.classList.contains("math-display");
      const left = display ? "\\[" : "\\(";
      const right = display ? "\\]" : "\\)";
      const tex = raw.startsWith(left) && raw.endsWith(right)
        ? raw.slice(left.length, -right.length)
        : raw;
      span.innerHTML = katex.renderToString(tex, { throwOnError: false, displayMode: display });
    }
    for (const code of parsed.querySelectorAll<HTMLElement>("pre.code-block > code")) {
      const source = code.textContent ?? "";
      const language = [...code.classList]
        .find((name) => name.startsWith("language-"))
        ?.slice("language-".length);
      try {
        code.innerHTML = language && hljs.getLanguage(language)
          ? hljs.highlight(source, { language }).value
          : hljs.highlightAuto(source).value;
      } catch {
        code.textContent = source;
      }
      code.classList.add("hljs");
    }
  } catch (error) {
    // A failed optional renderer must not make printing unavailable. The core
    // markup already contains readable raw TeX and escaped plain code.
    console.error("local print rendering failed");
  }

  for (const link of bundledStylesheets()) parsed.head.appendChild(link);
  return `<!doctype html>${parsed.documentElement.outerHTML}`;
}

/** The frame's document with the app's stylesheets and their fonts written
 * into it, for a print view that cannot reach the app's files. */
async function selfContainedDocument(doc: Document): Promise<string> {
  const read = async (url: URL) => {
    const response = await fetch(url);
    if (!response.ok) throw new Error("print stylesheet unavailable");
    return response;
  };
  const copy = doc.documentElement.cloneNode(true) as HTMLElement;
  for (const link of copy.querySelectorAll('link[rel="stylesheet"]')) {
    const sheet = new URL(link.getAttribute("href")!, document.baseURI);
    let css = await (await read(sheet)).text();
    const font = /url\(\s*["']?([^"')]+\.woff2)["']?\s*\)/g;
    const fonts = new Map<string, string>();
    for (const [, ref] of css.matchAll(font)) {
      if (fonts.has(ref)) continue;
      const blob = await (await read(new URL(ref, sheet))).blob();
      fonts.set(ref, await new Promise((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => resolve(reader.result as string);
        reader.onerror = () => reject(reader.error);
        reader.readAsDataURL(blob);
      }));
    }
    css = css.replace(font, (_, ref: string) => `url(${fonts.get(ref)})`);
    const style = doc.createElement("style");
    style.textContent = css;
    link.replaceWith(style);
  }
  // The print sheet sets the margins; a page rule would add to them.
  const page = doc.createElement("style");
  page.textContent = "@page{margin:0}";
  copy.querySelector("head")!.appendChild(page);
  return `<!doctype html>${copy.outerHTML}`;
}

/** Who prints the finished frame, for every system. The webview's own
 * `window.print()` does, except in the macOS app: WKWebView ignores it, so the
 * app opens the print sheet itself (src-tauri/src/print_document.rs). Resolves
 * once the frame is no longer needed, or returns at once if the webview will
 * say so with `afterprint`. */
async function printFrame(
  frame: Window,
  name: string,
  marginMm: number,
  signal: AbortSignal,
  done: () => void,
): Promise<void> {
  if (!(isMac && isTauri())) {
    frame.addEventListener("afterprint", done, { once: true });
    frame.focus();
    frame.print();
    return;
  }
  const html = await selfContainedDocument(frame.document);
  if (signal.aborted) return;
  const cancel = () => void backend().cancelPrintDocument();
  signal.addEventListener("abort", cancel, { once: true });
  try {
    await readOwned(graphOwner(() => !signal.aborted), backend().printDocument(html, name, marginMm));
  } finally {
    signal.removeEventListener("abort", cancel);
  }
  done();
}

/** Export through a hidden print frame and the OS dialog. First flush every
 * dirty page in the graph, costing O(dirty pages) writes. A failed save or any
 * unresolved conflict shows an error toast and opens no dialog. Missing pages,
 * backend errors and a frame that never gets to print also toast; this function does not reject. It resolves
 * when the frame is attached, before its load/fonts/print dialog complete.
 * Renderer-declared query limits show their reason and attach no frame. HTML
 * preparation scales with the rendered page; a newer call supersedes pending
 * preparation or an attached frame.
 * Supersession, graph retirement and window teardown silently settle pending
 * preparation. A frame releases on afterprint (macOS app: when the print sheet
 * is up), load/print failure, retirement, teardown, supersession or a 60-second
 * watchdog; print exceptions toast and remove it. Cancelling in the system's
 * dialog is silent. */
export async function exportPagePdf(name: string, opts: PrintOpts = DEFAULT_PRINT_OPTS): Promise<void> {
  activePrint?.abort();
  const controller = new AbortController();
  activePrint = controller;
  const owner = graphOwner(() => activePrint === controller && !controller.signal.aborted);
  const abort = () => controller.abort();
  mainWindow.addEventListener("pagehide", abort);
  window.addEventListener("beforeunload", abort);
  let iframe: HTMLIFrameElement | undefined;
  let watchdog: ReturnType<typeof setTimeout> | undefined;
  let done = false;
  let cancel!: () => void;
  const cancelled = new Promise<undefined>((resolve) => { cancel = () => resolve(undefined); });
  const cleanup = () => {
    if (done) return;
    done = true;
    clearTimeout(watchdog);
    iframe?.remove();
    controller.signal.removeEventListener("abort", cleanup);
    mainWindow.removeEventListener("pagehide", abort);
    window.removeEventListener("beforeunload", abort);
    if (activePrint === controller) activePrint = null;
    cancel();
  };
  controller.signal.addEventListener("abort", cleanup, { once: true });
  const owned = <T,>(work: Promise<T>) => Promise.race([readOwned(owner, work), cancelled]);
  let html: string;
  try {
    const savedResult = await owned(flushAll());
    const saved = savedResult?.kind === "current" && savedResult.value;
    if (!owner()) { cleanup(); return; }
    if (!saved) {
      pushToast(msg("print-pdf-export-stopped-because-some-page-edits-could"), "error");
      cleanup();
      return;
    }
    const sheets = await owned(exportSheets([name], { kind: "print", includeComments: opts.include_comments !== false }));
    if (!sheets || sheets.kind === "stale" || !owner()) { cleanup(); return; }
    const result = await Promise.race([
      readOwned(owner, backend().pagePrintHtml(name, opts, sheets.value)), cancelled,
    ]);
    if (!result || result.kind === "stale") { cleanup(); return; }
    const prepared = await owned(preparePrintHtml(result.value));
    if (!prepared || prepared.kind === "stale") { cleanup(); return; }
    html = prepared.value;
    if (!owner()) { cleanup(); return; }
  } catch (e) {
    const current = owner();
    cleanup();
    if (!current) return;
    // `no-page` (deleted mid-action) or any core error — never leave a dangling frame.
    if (e instanceof PrintQueryLimitError) pushToast(msg("print-query-limit", { detail: e.detail }), "error");
    else pushToast(msg("print-couldn-t-prepare-for-pdf", { name }), "error");
    console.error("pagePrintHtml failed");
    return;
  }

  let handedOver = false;
  const failed = () => {
    const current = owner();
    cleanup();
    if (current) pushToast(msg("print-print-failed"), "error");
  };
  try {
    iframe = document.createElement("iframe");
    iframe.setAttribute("aria-hidden", "true");
    // Keep same-origin DOM access so the parent can wait for fonts and invoke the
    // native print dialog, but categorically disable child scripts. The core also
    // emits script-src 'none'; neither graph markup nor a remote dependency can
    // reach Tauri's privileged parent/IPC surface.
    iframe.setAttribute("sandbox", PRINT_IFRAME_SANDBOX);
    // Off-screen + hidden: the print engine paginates the document at page width
    // regardless of the iframe's on-screen box, so a hidden frame of no height prints
    // fine. Its width is only there to measure formulas in.
    iframe.style.cssText =
      "position:fixed;right:0;bottom:0;width:800px;height:0;border:0;visibility:hidden";
    iframe.srcdoc = html;

    iframe.onload = async () => {
      if (done) return;
      const win = iframe!.contentWindow;
      if (!win) {
        failed();
        return;
      }
      try {
        // Let the locally bundled styles/fonts settle so pagination measures the
        // final, already-typeset static layout.
        await win.document.fonts?.ready;
        await new Promise((r) => setTimeout(r, 400));
        await win.document.fonts?.ready; // a face the layout asked for meanwhile
        if (done) return;
        if (!owner()) { cleanup(); return; }
        fitMathToPaper(win.document);
        await printFrame(win, name, opts.margin_mm ?? DEFAULT_PRINT_OPTS.margin_mm!, controller.signal, cleanup);
        handedOver = true;
      } catch (e) {
        console.error("iframe print failed");
        failed();
      }
    };

    iframe.onerror = failed;
    // A failed load, stalled font, or missing afterprint must release the guard.
    watchdog = setTimeout(() => {
      if (!handedOver && owner()) pushToast(msg("print-print-failed"), "error");
      controller.abort();
    }, 60_000);
    // The print frame is the main window's; the OS print dialog belongs to it.
    mainWindow.document.body.appendChild(iframe);
  } catch {
    failed();
    console.error("iframe setup failed");
  }
}
