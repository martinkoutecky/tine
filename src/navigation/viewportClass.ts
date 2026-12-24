// Shell layout follows available room and input capability.
import { createSignal, onCleanup } from "solid-js";
import { touchPrimary } from "../inputCapability";
import { mainWindow } from "../windowRealm";

function watchLayoutQuery(query: MediaQueryList | undefined, setMatches: (matches: boolean) => void): () => void {
  if (!query) return () => {};
  const update = () => setMatches(query.matches);
  update();
  query.addEventListener?.("change", update);
  return () => query.removeEventListener?.("change", update);
}

const drawerQuery = () => mainWindow?.matchMedia?.("(max-width: 639px)");
const [drawerMode, setMobileDrawerMode] = createSignal(drawerQuery()?.matches ?? false);
const [viewportTick, bumpViewportTick] = createSignal(0);
export function mobileDrawerMode(): boolean { return drawerMode(); }

/** Observe drawer width and split-pane room for the mounted main shell. */
export function installMainViewportLayout(): () => void {
  const stopDrawer = watchLayoutQuery(drawerQuery(), setMobileDrawerMode);
  const resize = () => bumpViewportTick((n) => n + 1);
  mainWindow.addEventListener?.("resize", resize);
  return () => {
    mainWindow.removeEventListener?.("resize", resize);
    stopDrawer();
  };
}

/** Reactive Settings phone layout for the given window, observed for the Solid owner's lifetime. */
export function settingsPhoneLayout(win: Window): () => boolean {
  const [phone, setPhone] = createSignal(false);
  onCleanup(watchLayoutQuery(win.matchMedia?.("(max-width: 480px) and (pointer: coarse)"), setPhone));
  return phone;
}

/** Tablet-or-larger: the shorter viewport edge has room for two documents
 *  side by side. iPad mini portrait is 744pt across; every iPhone in either
 *  orientation is at most 430pt. Reads the current viewport; O(1). */
export function isTabletViewport(
  width = mainWindow?.innerWidth ?? 0,
  height = mainWindow?.innerHeight ?? 0,
): boolean {
  return Math.min(width, height) >= 700;
}

/** Is the layout single-pane (no split panes, PDFs open in place, no restored
 *  multi-pane layout)? A touch-first screen too small to carry two documents.
 *  A mouse or trackpad user picks their own window size and keeps splits at
 *  any size (so a saved layout is never flattened by a narrow desktop
 *  window), and a tablet has the room (GH #446). Reactive; O(1). */
export function isSinglePaneShell(): boolean {
  viewportTick();
  return touchPrimary() && !isTabletViewport();
}

/** A phone: touch-first, on a screen too small for two documents. It reads the
 * screen, not the window, so a soft keyboard that shrinks a tablet's window does
 * not turn it into a phone. Reactive; O(1). */
export function isPhoneScreen(): boolean {
  viewportTick();
  const screen = mainWindow?.screen;
  return touchPrimary() && !isTabletViewport(screen?.width, screen?.height);
}

/** The tab strip fits when the sidebar is docked. Reactive. */
export function tabStripFits(): boolean {
  return !mobileDrawerMode();
}

/** A PDF fills its pane in a single-pane shell or in drawer mode, where half
 *  the window is too narrow for the reader toolbar. Automatic placement only. */
export function pdfTakesOverPane(): boolean {
  return isSinglePaneShell() || mobileDrawerMode();
}
