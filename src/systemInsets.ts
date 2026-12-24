import { isTauri } from "./interface";
import type { AppPlatform } from "./interface/ipc.gen";
import { platformKind } from "./nativeChrome";

/** Which layer excludes the system bars: the native Android content root, or
 *  the page through CSS env(safe-area-inset-*). */
export type SystemInsetOwner = "native-viewport" | "css-viewport";

/**
 * The sole system-inset owner for a surface (GH #205). Only a native Tine host
 * on Android has MainActivity padding the WebView inside the system-bar and
 * cutout insets; a browser (including Android Chrome viewing a published
 * export) and iOS keep CSS ownership. Pure; O(1).
 */
export function systemInsetOwner(nativeHost: boolean, platform: AppPlatform): SystemInsetOwner {
  return nativeHost && platform === "android" ? "native-viewport" : "css-viewport";
}

/**
 * Publish the owner as `data-system-insets` on the root element before any
 * application UI renders, so app.css zeroes the `--system-inset-*` tokens
 * where the native viewport is already inset and no band is reserved twice.
 * Returns the owner it published. Call once from main.tsx before applyTheme().
 */
export function installSystemInsetOwner(
  root: HTMLElement = document.documentElement,
  nativeHost: boolean = isTauri(),
  platform: AppPlatform = platformKind,
): SystemInsetOwner {
  const owner = systemInsetOwner(nativeHost, platform);
  root.dataset.systemInsets = owner;
  return owner;
}

/**
 * Publish how much of the window an on-screen keyboard hides, as
 * `--keyboard-inset` (bottom) and `--keyboard-top` (how far the view was panned
 * down) on the root, in viewport pixels, for fitWindow.css. iOS lays the
 * keyboard over the page; where the window shrinks instead (desktop, Android)
 * both stay 0. A pinch-zoomed view is not a keyboard. Call once. O(1) per event.
 */
export function installKeyboardInset(root: HTMLElement = document.documentElement, win: Window = window): void {
  const view = win.visualViewport;
  if (!view) return;
  const publish = () => {
    const zoomed = view.scale > 1.01;
    const top = zoomed ? 0 : Math.max(0, view.offsetTop);
    const bottom = zoomed ? 0 : Math.max(0, win.innerHeight - view.height - view.offsetTop);
    root.style.setProperty("--keyboard-top", `${top}px`);
    root.style.setProperty("--keyboard-inset", `${bottom}px`);
  };
  view.addEventListener("resize", publish);
  view.addEventListener("scroll", publish);
  publish();
}
