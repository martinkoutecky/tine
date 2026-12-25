import { msg } from "../i18n";
// GH #274: open the link at the caret without reaching for the mouse.
//
// OG bindings this reproduces (`frontend/modules/shortcut/config.cljs`):
//   :editor/follow-link          mod+o        -> editor-handler/follow-link-under-cursor!
//   :editor/open-link-in-sidebar mod+shift+o  -> editor-handler/open-link-in-sidebar!
//
// The "which link" rule lives in `editor/nearestLink.ts`, transcribed from OG's
// `thingatpt.cljs`. This module is only the dispatch: what to DO with what was
// found, and how to read the caret out of the live editor.

import { nearestLink, type NearestLink } from "./nearestLink";
import { formatForBlock, node as docNode, editingId } from "../document";
import type { Format } from "../text/ast";
import { open, openWrittenLink, focusedSurfaceOwner } from "../navigation";
import { fromRow, writtenLink, type MediaSource } from "../names";
import { labelText } from "../text";
import { pushToast } from "../toasts";
import { blockRefTarget, resolveBlockBatched } from "../resolveBatch";
import { graphOwner, readOwned } from "../owned";
import { acquireAssetBlob } from "../assetCache";
import { openLightbox } from "../ui";
import { activeElement, isElementTag } from "../windowRealm";
import { focusedEditorCommandBridge } from ".";

type CaretContext = { text: string; caret: number; format: Format };

/** The focused block editor's text, caret and source format, or null when not
 *  editing. The format is the editing block's page format: Org and Markdown
 *  disagree on what is literal (e.g. `~[[x]]~` is Org code). */
function caretContext(): CaretContext | null {
  if (typeof document === "undefined") return null;
  const active = activeElement();
  const id = editingId();
  const node = id ? docNode(id) : undefined;
  const format: Format = node && id ? formatForBlock(id) : "md";
  if (isElementTag(active, "textarea")) return { text: active.value, caret: active.selectionStart ?? 0, format };
  const bridge = focusedEditorCommandBridge();
  const caret = bridge?.blockId === id ? bridge.textCaret?.() : null;
  return caret ? { ...caret, format } : null;
}

export interface FollowLinkDeps {
  /** Source of the editor text, caret and format; defaults to the focused block editor. */
  read?(): CaretContext | null;
}

/** `mod+o`: follow the link nearest the caret in the block being edited.
 *
 *  Contract: returns false (and does nothing) when nothing is being edited or
 *  the text holds no link; otherwise dispatches and returns true. A file, a
 *  picture or an address opens as a click on it does; page refs and tags navigate in place;
 *  a bare `((uuid))` resolves its owner asynchronously through the shared
 *  block-ref resolver and toasts when the block is not found. */
export function followLinkUnderCaret(deps: FollowLinkDeps = {}): boolean {
  const context = (deps.read ?? caretContext)();
  if (!context) return false;
  const link = nearestLink(context.text, context.caret, { includeUrls: true, format: context.format });
  if (!link) return false;
  return dispatch(link, "here", context.format);
}

/** `mod+shift+o`: as `followLinkUnderCaret`, but opens in the right sidebar
 *  and never considers URLs — a URL has no sidebar representation, which is
 *  also why OG's sidebar command omits the url pattern. */
export function openLinkUnderCaretInSidebar(deps: FollowLinkDeps = {}): boolean {
  const context = (deps.read ?? caretContext)();
  if (!context) return false;
  const link = nearestLink(context.text, context.caret, { format: context.format });
  if (!link) return false;
  return dispatch(link, "sidebar", context.format);
}

/** The picture a click shows, full screen; its bytes stay held while it is up. */
async function showPicture(source: MediaSource): Promise<void> {
  if (source?.web) { openLightbox(source.web); return; }
  if (!source?.asset) return;
  const read = await readOwned(graphOwner(), acquireAssetBlob(source.asset));
  if (read.kind === "stale") return;
  const { url, release } = read.value;
  if (!url) { release(); pushToast(msg("render-couldn-t-open", { label: source.asset }), "error"); return; }
  openLightbox(url, undefined, release);
}

function dispatch(link: NearestLink, where: "here" | "sidebar", format: Format): boolean {
  if (link.link) {
    const written = writtenLink(link.link, format);
    switch (written.kind) {
      // Not graph-scoped: opening a URL stays meaningful across graph switches,
      // so the owner is always live and a failure is always surfaced (I-9).
      case "url": openWrittenLink(written, undefined, false); break;
      case "image": void showPicture(written.source); break;
      // A player starts on its own controls; the key opens the file, as its chip does.
      case "media":
        if (written.source?.asset) openWrittenLink({ kind: "asset", dest: written.dest, decision: "relative", name: written.source.asset });
        else openWrittenLink({ kind: "url", dest: written.dest }, undefined, false);
        break;
      case "pdf": case "outsidePdf": case "asset": case "file":
        openWrittenLink(written, link.link.label?.length ? labelText(link.link.label, "drawn") : undefined);
    }
    return true;
  }
  if (link.kind === "block") {
    // Raw `((uuid))` carries no page: resolve it the same way a rendered block
    // ref does (working set first, then the backend), so a block outside the
    // loaded pages is still found — master gave up there.
    const uuid = link.value;
    // The key press acts on the surface in front of the user; if they move to
    // another pane, tab or route before the resolver answers, the answer must
    // not navigate them back (I-20). `undefined` is a FAILED read that the
    // resolver already reported (I-9), or a window granted no graph read
    // (Quick Capture); only `null` means the block is absent.
    const owner = focusedSurfaceOwner();
    void readOwned(owner, resolveBlockBatched(uuid)).then((result) => {
      if (result.kind === "stale") return;
      const g = result.value;
      if (g === undefined) return;
      if (!g) { pushToast(msg("follow-link-couldn-t-find-the-referenced-block"), "error"); return; }
      const ref = blockRefTarget(uuid, g);
      open(fromRow({ name: ref.page, pageKind: ref.pageKind, path: ref.path, block: ref.uuid }), where, { show: "in-page" });
    });
    return true;
  }
  // Page and tag are the same destination; OG strips the `#` and routes both
  // through the page name.
  open(fromRow({ name: link.value, pageKind: "page" }), where, { written: link.value });
  return true;
}
