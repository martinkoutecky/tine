/** The notice for blocks the page host kept twice, once from each of two versions of a page: only the user can say which
 * is the one to keep. It stays until closed, takes no focus and changes no text; "Show" puts the caret in each block in
 * turn. O(blocks told of). Exemplar of a kept notice: `toasts.ts` `pushReferenceChangeNotice`. */
import { clearOnBindingInvalidated } from "../binding";
import { loadedPage, node as docNode, startEditing } from "../document";
import { msg, type Msg } from "../i18n";
import { installBothVersions } from "../modeHooks";
import { fromRow } from "../names";
import { focusedSurfaceOwner, open } from "../navigation/index";
import { blockSummary } from "../render/block";
import type { PageKind } from "../types";
import { dismissToast, pushToast } from "../toasts";

type Row = { name: string; pageKind: PageKind; path?: string };

/** Each page's notice, and the blocks it leads to. */
const told = new Map<string, { toast: number; ids: string[] }>();
clearOnBindingInvalidated(() => { for (const { toast } of [...told.values()]) dismissToast(toast); told.clear(); });

/** `at`: the page as it was when its blocks were told of; it may be closed by now. */
function show(at: Row, id: string): void {
  open(fromRow({ ...at, block: id }), "here", { show: "in-page" });
  // The page may be drawn only after this; a later move of the user's ends the wait.
  const owner = focusedSurfaceOwner();
  setTimeout(() => { if (owner() && docNode(id)) startEditing(id, 0, null, "main"); }, 60);
}

installBothVersions((name, blocks) => {
  const page = loadedPage(name);
  if (!page) return;
  const at = { name, pageKind: page.kind, path: page.id ?? undefined };
  const before = told.get(name);
  const ids = [...new Set([...before?.ids ?? [], ...blocks.map(([mine, theirs]) => mine ?? theirs)])];
  if (before) dismissToast(before.toast);
  let next = 0;
  const block = docNode(ids[0]);
  const text = ids.length === 1 && block ? blockSummary(block.raw, page.format) : "";
  const say = (words: Msg) => pushToast(words, "info", {
    sticky: true,
    action: { label: msg("both-versions-show"), stays: true, run: () => { show(at, ids[next++ % ids.length]); } },
    onDismiss: () => { told.delete(name); },
  });
  const toast = say(text ? msg("both-versions-block", { text }) : msg("both-versions-blocks", { count: ids.length, page: name }));
  told.set(name, { toast, ids });
});
