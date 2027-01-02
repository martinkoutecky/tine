import { measure, whenMoved } from "../placement";
// PDF view (design/22, O5; design/24-pdf.md): hosts an isolated child webview over its box,
// remembers place without writing into the graph, handles changed/missing/outside/crashed states,
// and renews the child webview at rest past 700 MB RSS.
import { createEffect, createSignal, type JSX, on, onCleanup, onMount, Show as When } from "solid-js";
import { fileUrl, readerHost, type About, type Dress, type FromReader, type InLanguage, type PdfFile } from "../../channel";
import { say } from "../../speech";
import { askForFolder, notAllowed } from "../attachments";
import { askToOpenPdfApproval } from "../outside";
import {
  focusNotes,
  focusReader,
  tellReader,
  hasActiveOverlay,
  nextReaderId,
  pdfTitle,
  registerReader,
  unregisterReader,
  updateReaderBounds,
  watchOutsidePdf,
} from "../pdf-host";
import type { On, View } from "./view";
import "./pdf.css";

const RENEW_MB = 700;
const MEMORY_CHECK_MS = 5_000;
const RENEW_TIMEOUT_MS = 15_000;
const OUTSIDE_CHECK_MS = 3_000;

type Status = "loading" | "ready" | "outsideLocked" | "missing" | "attachmentsNotAllowed" | "crashed";

function reasonText(status: Status): string {
  if (status === "outsideLocked") return say("pdf.reason.outsideNotAllowed");
  if (status === "attachmentsNotAllowed") return say("pdf.reason.attachmentsNotAllowed");
  if (status === "crashed") return say("pdf.reason.crashed");
  return say("pdf.reason.missing");
}

const fileIn = (about: About | null): PdfFile | null => (about && "File" in about ? about.File : null);

export const pdf: View = {
  title: (about) => {
    const file = fileIn(about);
    return file ? pdfTitle(file) : say("view.pdf");
  },
  draw: (on) => <PdfView {...on} />,
};

function PdfView(props: On): JSX.Element {
  const { frame } = props;
  const file = fileIn(props.about);
  if (!file) {
    return (
      <div class="pdf-view">
        <div class="pdf-placeholder">
          <p>{say("pdf.reason.missing")}</p>
        </div>
      </div>
    );
  }
  const isOutside = "Outside" in file;
  const title = pdfTitle(file);
  const [status, setStatus] = createSignal<Status>("loading");
  const [banner, setBanner] = createSignal<"changed" | "removed" | null>(null);

  let hostEl!: HTMLDivElement;
  let disposed = false;
  let currentId: string | null = null;
  let openReady = false;
  /** To go there when it is open. */
  let wantedPage: number | null = null;
  let wantFocusOnOpen = false;
  let renewingId: string | null = null;
  let renewTimer = 0;
  let outsideTimer = 0;
  let activeUrl: string | null = null;
  let latestUrl: string | null = null;
  let latestKept: string | null = props.kept ?? frame.pdfPlace(file);
  let latestSearch: string | null = null;
  let ways = { back: false, forward: false };
  let awaitingOutsideReload = false;
  /** A drive may not answer for long, and then it is not asked again and again. */
  let asksOutside = false;
  let isCalm = false;
  let lastMemCheck = performance.now();
  let lastBoundsKey = "";
  let watchesMoves: (() => void) | null = null;
  let stopSource: (() => void) | null = null;

  const focusStepFromHost = (backward: boolean): void => {
    focusNotes();
    if (!hostEl) return;
    const selector = "button:not(:disabled), input, textarea, [tabindex='0'], [contenteditable='true']";
    const all = [...document.querySelectorAll<HTMLElement>(selector)].filter((el) => el.offsetParent !== null);
    if (!all.length) return;
    const pos = all.findIndex((el) => Boolean(hostEl.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING));
    const target = backward ? (pos > 0 ? all[pos - 1] : all.at(-1)) : (pos >= 0 ? all[pos] : all[0]);
    target?.focus();
  };

  const onFocused = (): void => {
    if (disposed || !hostEl) return;
    hostEl.focus({ preventScroll: true });
    hostEl.dispatchEvent(new Event("focusin", { bubbles: true }));
  };

  const closeId = (id: string | null): void => {
    if (!id) return;
    unregisterReader(id);
    void readerHost.close(id).catch(() => undefined);
  };

  const cancelRenewal = (): void => {
    clearTimeout(renewTimer);
    if (renewingId) {
      closeId(renewingId);
      renewingId = null;
    }
  };

  const handleMessage = (id: string, msg: FromReader): void => {
    if (disposed) return;
    if (id === renewingId) {
      if (msg === "Sharp") {
        clearTimeout(renewTimer);
        const oldId = currentId;
        const nextId = renewingId;
        renewingId = null;
        currentId = nextId;
        if (oldId) unregisterReader(oldId);
        void readerHost.uncover(nextId, oldId ?? undefined).catch(() => undefined);
      }
      return;
    }
    if (id !== currentId) return;
    if (msg === "Reload") {
      reloadPdf();
    } else if (typeof msg === "object" && "Place" in msg) {
      latestKept = msg.Place.kept;
      latestSearch = msg.Place.search;
      props.keep(msg.Place.kept);
      frame.keepPdfPlace(file, msg.Place.kept);
      // a new one would not know the way back
      isCalm = msg.Place.calm && !ways.back && !ways.forward;
      if (isCalm) void maybeRenew();
      else cancelRenewal(); // it would come up where he was
    } else if (typeof msg === "object" && "Ways" in msg) {
      ways = msg.Ways;
    }
  };

  const worn = (): Dress => ({ ...frame.device.dress }); // each of them read: whichever changes is told
  const spoken = (): InLanguage => (frame.device.language === "AsTheSystem" ? frame.core.opening.system_language : frame.device.language);
  const loadInto = (id: string, url: string, page: number | null): void => {
    void readerHost.send(id, {
      Load: {
        address: url,
        name: title,
        outside: isOutside,
        page,
        kept: latestKept,
        search: latestSearch,
        tone: frame.device.pdf_tone,
        dress: worn(),
        size: frame.device.size,
        language: spoken(),
      },
    });
  };

  const ensureOpen = async (url: string): Promise<void> => {
    if (disposed || !hostEl) return;
    const bounds = measure(hostEl) ?? { x: 0, y: 0, width: 1, height: 1 };
    if (currentId) {
      loadInto(currentId, url, wantedPage);
      if (openReady) wantedPage = null;
      return;
    }
    const id = nextReaderId();
    currentId = id;
    openReady = false;
    registerReader(
      {
        id,
        file,
        isOf: props.isOf,
        host: () => hostEl,
        kept: () => latestKept,
        onFocused,
        onLeave: focusStepFromHost,
        onMessage: (msg) => handleMessage(id, msg),
        onDied: () => {
          if (currentId === id) {
            currentId = null;
            openReady = false;
            cancelRenewal();
            setStatus("crashed");
          }
        },
      },
      bounds,
    );
    try {
      await readerHost.open(id, bounds);
    } catch {
      if (currentId === id) {
        currentId = null;
        openReady = false;
        unregisterReader(id);
        setStatus("crashed");
      }
      return;
    }
    if (disposed || currentId !== id) {
      closeId(id);
      return;
    }
    openReady = true;
    loadInto(id, url, wantedPage);
    wantedPage = null;
    syncBounds();
    if (wantFocusOnOpen) {
      wantFocusOnOpen = false;
      if (document.activeElement === hostEl && !hasActiveOverlay()) focusReader(id);
    }
  };

  const maybeRenew = async (): Promise<void> => {
    if (disposed || !currentId || renewingId || !activeUrl) return;
    const now = performance.now();
    if (now - lastMemCheck < MEMORY_CHECK_MS) return;
    lastMemCheck = now;
    const mb = await readerHost.memory(currentId);
    if (disposed || !currentId || renewingId || !isCalm || mb < RENEW_MB) return;
    const bounds = hostEl ? measure(hostEl) : null;
    if (!bounds) return;
    const oldId = currentId;
    const nextId = nextReaderId();
    renewingId = nextId;
    registerReader(
      {
        id: nextId,
        file,
        isOf: props.isOf,
        host: () => hostEl,
        kept: () => latestKept,
        onFocused,
        onLeave: focusStepFromHost,
        onMessage: (msg) => handleMessage(nextId, msg),
        onDied: () => {
          if (renewingId === nextId) {
            clearTimeout(renewTimer);
            renewingId = null;
          }
        },
      },
      bounds,
    );
    renewTimer = window.setTimeout(() => cancelRenewal(), RENEW_TIMEOUT_MS);
    try {
      await readerHost.open(nextId, bounds, oldId);
    } catch {
      cancelRenewal();
      return;
    }
    if (disposed || renewingId !== nextId) {
      closeId(nextId);
      return;
    }
    loadInto(nextId, activeUrl, null);
  };

  const syncBounds = (): void => {
    if (disposed || !hostEl) return;
    const bounds = measure(hostEl);
    // the same place in a window of another width: everything was made larger
    const key = bounds ? `${innerWidth}:${Math.round(bounds.x)},${Math.round(bounds.y)},${Math.round(bounds.width)},${Math.round(bounds.height)}` : "hidden";
    if (key === lastBoundsKey) return;
    lastBoundsKey = key;
    watchesMoves?.();
    watchesMoves = whenMoved(hostEl, () => {
      lastBoundsKey = "";
      syncBounds();
    });
    if (currentId) updateReaderBounds(currentId, bounds);
    if (renewingId) updateReaderBounds(renewingId, bounds);
  };

  const reloadPdf = (): void => {
    setBanner(null);
    if ("Outside" in file) {
      awaitingOutsideReload = true;
      frame.core.tell({ OutsidePdf: file.Outside });
      return;
    }
    if (latestUrl) {
      activeUrl = latestUrl;
      setStatus("ready");
      void ensureOpen(activeUrl);
    } else {
      setStatus("missing");
    }
  };

  const requestOutsideOpen = (): void => {
    if (!("Outside" in file)) return;
    void askToOpenPdfApproval(frame, file.Outside);
  };

  const observe = new ResizeObserver(syncBounds);

  const checkOutside = (): void => {
    if (disposed || !("Outside" in file) || activeUrl === null || banner() === "changed" || asksOutside) return;
    asksOutside = true;
    frame.core.tell({ OutsidePdf: file.Outside });
  };

  onMount(() => {
    props.focus(() => {
      if (currentId && openReady) {
        wantFocusOnOpen = false;
        focusReader(currentId);
      } else {
        wantFocusOnOpen = true;
        hostEl?.focus({ preventScroll: true });
      }
    });
    props.turns((page) => {
      if (!currentId || !openReady) return void (wantedPage = page);
      cancelRenewal(); // that one would come up where he was
      void readerHost.send(currentId, { Jump: { page } }).catch(() => undefined);
    });
    props.steps((by) => {
      if (!currentId || !(by < 0 ? ways.back : ways.forward)) return false;
      tellReader(currentId, by < 0 ? "Back" : "Forward");
      return true;
    });
    observe.observe(hostEl);
    window.addEventListener("resize", syncBounds);
    document.addEventListener("scroll", syncBounds, true);
    if ("Outside" in file) {
      window.addEventListener("focus", checkOutside);
      outsideTimer = window.setInterval(checkOutside, OUTSIDE_CHECK_MS);
    }

    if ("Graph" in file) {
      const path = file.Graph;
      stopSource = frame.core.file(path, (address) => {
        if (disposed) return;
        latestUrl = address;
        if (activeUrl !== null) {
          if (address === null) setBanner("removed");
          else setBanner(address === activeUrl ? null : "changed");
          return;
        }
        if (address === null) {
          setStatus(path.startsWith("assets/") && notAllowed() !== null ? "attachmentsNotAllowed" : "missing");
          return;
        }
        activeUrl = address;
        setBanner(null);
        setStatus("ready");
        void ensureOpen(address);
      });
    } else {
      const path = file.Outside;
      stopSource = watchOutsidePdf(path, (relAddress) => {
        asksOutside = false;
        if (disposed) return;
        if (relAddress === null) {
          if (activeUrl !== null) setBanner("removed");
          else setStatus("outsideLocked");
          return;
        }
        const url = fileUrl(relAddress);
        latestUrl = url;
        if (activeUrl === null || awaitingOutsideReload) {
          awaitingOutsideReload = false;
          activeUrl = url;
          setBanner(null);
          setStatus("ready");
          void ensureOpen(url);
          return;
        }
        setBanner(url === activeUrl ? null : "changed");
      });
      frame.core.tell({ OutsidePdf: path });
    }
  });

  createEffect(
    on(
      () => [worn(), frame.device.pdf_tone, spoken(), frame.device.size] as const,
      ([dress, tone, language, size]) => {
        for (const id of [currentId, renewingId]) if (id) void readerHost.send(id, { Dress: { dress, tone, language, size } }).catch(() => undefined);
      },
      { defer: true },
    ),
  );

  onCleanup(() => {
    disposed = true;
    clearInterval(outsideTimer);
    stopSource?.();
    stopSource = null;
    observe.disconnect();
    watchesMoves?.();
    window.removeEventListener("resize", syncBounds);
    window.removeEventListener("focus", checkOutside);
    document.removeEventListener("scroll", syncBounds, true);
    cancelRenewal();
    closeId(currentId);
    currentId = null;
    openReady = false;
  });

  return (
    <div class="pdf-view">
      <When when={banner()}>
        {(kind) => (
          <div class="pdf-banner-host">
            <span>{say(kind() === "removed" ? "pdf.removedBanner" : "pdf.changedBanner")}</span>
            <When when={kind() === "changed"}>
              <button type="button" onClick={reloadPdf}>
                {say("pdf.reload")}
              </button>
            </When>
          </div>
        )}
      </When>
      <div class="pdf-stage-host" tabindex={-1} ref={hostEl}>
        <When when={status() !== "ready" && status() !== "loading"}>
          <div class="pdf-placeholder">
            <p>{reasonText(status())}</p>
            <When when={status() === "outsideLocked"}>
              <button type="button" onClick={requestOutsideOpen}>
                {say("pdf.openOutside")}
              </button>
            </When>
            <When when={status() === "attachmentsNotAllowed"}>
              <button type="button" onClick={askForFolder}>
                {say("notice.allow")}
              </button>
            </When>
            <When when={status() === "missing" || status() === "crashed"}>
              <button type="button" onClick={reloadPdf}>
                {say("pdf.reload")}
              </button>
            </When>
          </div>
        </When>
      </div>
    </div>
  );
}
