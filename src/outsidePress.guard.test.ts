import { readdirSync, readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const OWNER = "src/actions/FloatingBox.tsx";
/** Every non-test frontend source under `src/`, so an ownership rule cannot be
 *  escaped by putting the offending copy in a directory the scan forgot. */
const sources = readdirSync("src", { recursive: true, encoding: "utf8" }).map((path) => `src/${path.replaceAll("\\", "/")}`)
  .filter((path) => path !== OWNER && /\.(tsx?|css)$/.test(path) && !/\.(test|spec)\.tsx?$/.test(path))
  .map((path) => ({ path, text: readFileSync(path, "utf8").replace(/\/\*[\s\S]*?\*\//g, "") }));
const code = sources.filter(({ path }) => !path.endsWith(".css"));

describe("where a floating box stands, what it lies over and what closes it has one owner", () => {
  it("keeps 'the user pressed outside' on it (GH #472)", () => {
    // Popovers had hand-rolled this capture listener, drifting between mousedown/pointerdown and document/window, and a
    // popover that forgot it stayed open while the user clicked away. (A capture listener with no layer, blockDrag's
    // drag start, is not this question and is not scanned.)
    const users = code.filter(({ path, text }) => path !== "src/actions/transientLayers.ts" && /registerTransientLayer|<FloatingBox\b/.test(text));
    for (const { path, text } of users) for (const type of ["pointerdown", "mousedown"]) {
      expect(text, `${path} shows a layer and has its own "${type}" listener; ${OWNER} dismisses on an outside press`)
        .not.toMatch(new RegExp(`(document|doc|window|win|ownerWindow)\\.addEventListener\\("${type}"`));
    }
    expect(users.length).toBeGreaterThanOrEqual(20);
  });

  it("numbers a layer only in the one list", () => {
    const loose = sources.filter(({ path }) => path !== "src/styles/floating.css").flatMap(({ path, text }) =>
      [...text.matchAll(/(?:z-index|zIndex)["']?\s*:\s*([^;,}\n]*)/g)].map((m) => m[1].replace(/["'`]/g, "").trim())
        .filter((value) => /\d{2,}/.test(value)).map((value) => `${path}: ${value}`));
    expect(loose, "a number from 10 up is a layer of the window: name one of src/styles/floating.css").toEqual([]);
    expect(sources.filter(({ text }) => text.includes("var(--layer-")).length).toBeGreaterThanOrEqual(8);
  });

  it("fixes no other element to the window but the ones that are no boxes", () => {
    const known = new Set([
      // bars, strips and marks of the window or a pane
      ".parser-error-banner", ".left-sidebar", ".right-sidebar", ".mobile-drawer-scrim", ".resize-grip", ".pane-select-hint", ".focus-exit",
      ".mobile-keyboard-toolbar", ".sel-toolbar-mobile", "body.file-drop-active::after", ".sheet-board-drag-ghost", ".inpage-find-overlays",
      ".inpage-find-overlay", ".graph-transition-shield", ".focus-refresh-status", ".page-conflict-dock", ".help-corner", ".quick-share-banner",
      // notices, a whole view, and the parts of one
      ".toast-stack", ".toast.clear-of-dock", ".welcome-overlay", ".welcome-winchrome", ".lightbox-count", ".lightbox-copy", ".lightbox-close",
      // the owner's own
      ".floating-veil", ".floating-box", ".ctx-submenu-menu",
    ]);
    const loose = sources.filter(({ path }) => path.endsWith(".css")).flatMap(({ path, text }) =>
      [...text.matchAll(/([^{};]+)\{([^{}]*)\}/g)].filter((m) => /position:\s*fixed/.test(m[2]))
        .flatMap((m) => m[1].trim().split(/,\s*/)).filter((selector) => !known.has(selector.trim().split(/\s+/).at(-1)!)).map((s) => `${path}: ${s}`))
      .concat(code.filter(({ path, text }) => path !== "src/pdf/print.ts" /* the printed page */ && /position:\s*"?fixed/.test(text)).map(({ path }) => path));
    expect(loose, `a box over the page is made with ${OWNER}`).toEqual([]);
  });
});
