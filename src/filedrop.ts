import { msg } from "./i18n";
// OS file drag-and-drop → insert as graph assets. Tauri captures the native file
// drop (so HTML drag events never reach the webview) and hands us the absolute
// paths + a drop position (`dropPointCss` says in which unit); we map that to the
// block under the cursor and insert each file as a new sibling block (timestamped name + the
// `![](../assets/…)` media form, like the picker/paste paths).

import { getCurrentWebview } from "@tauri-apps/api/webview";
import { backend } from "./interface";
import { assetFileName, assetMarkdown } from "./media";
import { matrixGridNode, delimitedCellCount, parseDelimitedText, type DelimitedKind } from "./sheet";
import { formatForBlock, insertOutlineAfter, liveWriteTarget, loadedPage, trackAssetWrite, withUndoUnit, node as docNode } from "./document";
import { browserPlatform } from "./interface";
import { interfaceZoom } from "./prefs/state";
import { pushToast } from "./toasts";
import { reportStaleAsset } from "./assetLanding";
import { captureBinding } from "./binding";
import { bindingOwner, ownedWhen, readOwned, writeOwned } from "./owned";
import { graphMeta } from "./graphSession";
import type { OutlineNode } from "./text";
import { MAIN_WINDOW_ID, mainWindow, windowById } from "./windowRealm";

const MAX_DROPPED_CELLS = 5000;

function delimitedKind(name: string): DelimitedKind | null {
  const lower = name.toLowerCase();
  if (lower.endsWith(".csv")) return "csv";
  if (lower.endsWith(".tsv")) return "tsv";
  return null;
}

function titleWithoutExtension(name: string, kind: DelimitedKind): string {
  return name.slice(0, Math.max(0, name.length - kind.length - 1)) || "Dropped table";
}

/** The CSS-pixel point `elementFromPoint` takes for a Tauri drop position.
 * Tauri types the position as physical, but wry passes the native view
 * coordinates through unconverted: client pixels on Windows (WebView2,
 * `ScreenToClient`), so CSS = position / devicePixelRatio (Chromium's ratio
 * includes the page zoom); logical view points on Linux (GTK `drag-drop`) and
 * macOS (AppKit `draggingLocation`), so CSS = position / the webview's page
 * zoom. Pure, O(1). */
export function dropPointCss(
  position: { x: number; y: number },
  host: { windows: boolean; devicePixelRatio: number; zoom: number },
): { x: number; y: number } {
  const scale = host.windows ? host.devicePixelRatio : host.zoom;
  return { x: position.x / scale, y: position.y / scale };
}

/** Install Tauri file-drop handling and return cleanup; outside Tauri return
 * an inert cleanup. A drop onto a block imports ordinary files as assets or
 * parses CSV/TSV into a grid (up to 5000 cells), then inserts blocks; a drop
 * beside the blocks toasts and writes nothing. Work grows with dropped file
 * bytes. Errors toast; imported
 * assets from earlier files can remain if a later step fails or the target
 * retires. Installation errors reject. */
export async function installFileDrop(): Promise<() => void> {
  let webview: ReturnType<typeof getCurrentWebview>;
  try {
    webview = getCurrentWebview();
  } catch {
    return () => {};
  }
  // `getCurrentWebview()` is MAIN's webview: these OS drop events and their
  // coordinates belong to the main window only. A workspace window's
  // drops are not wired (RECEIPT-OG-MW: product gap).
  const main = windowById(MAIN_WINDOW_ID) ?? mainWindow;
  const setActive = (on: boolean) => main.document.body.classList.toggle("file-drop-active", on);

  const unlisten = await webview.onDragDropEvent(async (event) => {
    const p = event.payload;
    if (p.type === "enter" || p.type === "over") return setActive(true);
    if (p.type === "leave") return setActive(false);
    if (p.type !== "drop") return;
    setActive(false);
    const paths = p.paths ?? [];
    if (!paths.length) return;

    // The target is the block under the drop point and nothing else: a drop
    // beside the blocks is refused, as in Logseq, where only a block takes a
    // dropped file (GH #1039: the old "last visible block" fallback was the
    // journals feed's last day even when a single page was shown).
    const point = dropPointCss(p.position, {
      windows: browserPlatform(navigator.userAgent).windows,
      devicePixelRatio: main.devicePixelRatio || 1,
      zoom: interfaceZoom(),
    });
    const el = main.document.elementFromPoint(point.x, point.y);
    const afterId = el?.closest("[data-block-id]")?.getAttribute("data-block-id") ?? null;
    if (!afterId || !docNode(afterId)) {
      pushToast(msg("filedrop-drop-a-file-onto-a-block-to-insert"), "error");
      return;
    }
    const binding = captureBinding(), target = liveWriteTarget(afterId, "block");
    const dropRoot = graphMeta()?.root;
    const dropPage = docNode(afterId).page;
    const owner = bindingOwner(() => graphMeta()?.root === dropRoot && docNode(afterId)?.page === dropPage);
    const pagePath = loadedPage(dropPage)?.id;
    const format = formatForBlock(afterId);

    try {
      const nodes: OutlineNode[] = [];
      let storedAssets = 0;
      for (const path of paths) {
        // A path's name belongs to no graph, so no graph switch makes it stale.
        const named = await readOwned(ownedWhen(() => true), backend().fileName(path));
        if (named.kind === "stale") return;
        const fileName = named.value;
        const kind = delimitedKind(fileName);
        if (kind) {
          const result = await readOwned(owner, backend().readTextFile(path));
          if (result.kind === "stale") return;
          const matrix = parseDelimitedText(result.value, kind);
          const cells = delimitedCellCount(matrix);
          if (cells > MAX_DROPPED_CELLS) {
            pushToast(msg("filedrop-has-cells-csv-tsv-drops-are-limited-to", { fileName, cells: String(cells), cellLimit: String(MAX_DROPPED_CELLS) }), "error");
            continue;
          }
          nodes.push(matrixGridNode(titleWithoutExtension(fileName, kind), matrix));
          continue;
        }
        const orig = fileName || undefined;
        const result = await writeOwned(owner, trackAssetWrite(backend().importAsset(path, assetFileName(orig), binding.backendGeneration)));
        if (result.kind === "stale") { storedAssets++; continue; }
        const saved = result.value;
        storedAssets++;
        nodes.push({
          raw: assetMarkdown(saved, {
            label: orig,
            pagePath,
            format,
          }),
          children: [],
        });
      }
      if (!nodes.length) { if (storedAssets && !owner()) reportStaleAsset(); return; }
      if (!owner() || !target()) {
        if (storedAssets) reportStaleAsset();
        return;
      }
      const inserted = withUndoUnit("file-drop", [dropPage], () => insertOutlineAfter(afterId, nodes));
      if (!inserted) { pushToast(msg("filedrop-dropped-files-could-not-be-inserted-at-this"), "error"); return; }
      pushToast(msg("filedrop-inserted", { count: nodes.length }), "success");
    } catch (e) {
      pushToast(msg("filedrop-couldn-t-insert-dropped-file", { error: String(e) }), "error");
    }
  });

  return () => {
    setActive(false);
    unlisten();
  };
}
