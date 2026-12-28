/** The notice for blocks that another program changed and the user changed too (`docs/storage-contract.md`): both
 * versions stand, or a block stays that one side removed, or stands under another one. One per page, the newest in place
 * of the last. It stays until closed, takes no focus and changes no text; "Show" puts the caret in each block in turn.
 * O(blocks told of). Exemplar of a kept notice: `toasts.ts` `pushReferenceChangeNotice`. */
import { clearOnBindingInvalidated } from "../binding";
import { loadedPage, node as docNode, startEditing } from "../document";
import { msg } from "../i18n";
import { installBothVersions } from "../modeHooks";
import { fromRow } from "../names";
import { focusedSurfaceOwner, open } from "../navigation/index";
import { blockSummary } from "../render/block";
import type { PageKind } from "../types";
import { dismissToast, pushToast } from "../toasts";

type Row = { name: string; pageKind: PageKind; path?: string };

/** Each page's notice. */
const told = new Map<string, number>();
clearOnBindingInvalidated(() => { for (const toast of [...told.values()]) dismissToast(toast); told.clear(); });

/** `at`: the page as it was when its blocks were told of; it may be closed by now. */
function show(at: Row, id: string): void {
  open(fromRow({ ...at, block: id }), "here", { show: "in-page" });
  // The page may be drawn only after this; a later move of the user's ends the wait.
  const owner = focusedSurfaceOwner();
  setTimeout(() => { if (owner() && docNode(id)) startEditing(id, 0, null, "main"); }, 60);
}

installBothVersions((name, ids) => {
  const page = loadedPage(name);
  if (!page) return;
  const at = { name, pageKind: page.kind, path: page.id ?? undefined };
  const last = told.get(name);
  if (last !== undefined) dismissToast(last);
  let next = 0;
  const block = ids.length === 1 ? docNode(ids[0]) : undefined;
  const text = block ? blockSummary(block.raw, page.format) : "";
  const options = {
    sticky: true,
    action: { label: msg("both-versions-show"), stays: true, run: () => { show(at, ids[next++ % ids.length]); } },
    onDismiss: () => { told.delete(name); },
  };
  const toast = text
    ? pushToast(msg("both-versions-block", { text }), "info", options)
    : pushToast(msg("both-versions-blocks", { count: ids.length }), "info", options);
  told.set(name, toast);
});
