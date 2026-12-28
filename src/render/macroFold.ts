import { createComputed, createSignal, onCleanup, useContext } from "solid-js";
import { blockWritable, formatForBlock, loadedPage, node as docNode, reportQueryFoldOption, resolveBlockRef, resolveResultRow } from "../document";
import { loadSourcePage } from "../sourcePage";
import { blockFoldState } from "../text/parse";
import { copyIn, folded, setFolds } from "../actions";
import { embedBlockTarget, embedMacroArg } from "../embedTarget";
import { resolvedBlockRefSync } from "../resolveBatch";
import { CollapseSurfaceContext } from "./BlockView";
import { detectMacro } from "./Rendered";
import { isBlockEmbedMacro } from "./blockParts";

/** GH #1032: the source whose root row stands at whole-block embed host `hostId`
 *  for the fold commands, or null when the host keeps its own answer. It
 *  qualifies when the host has no children of its own and is writable, and its
 *  source is resolved, loaded, writable, not itself such a host, and still what
 *  the embed's shown row stands for (`resolveResultRow`). Cost:
 *  one macro detection of the host (and of a qualifying source) and one cache
 *  lookup; no IPC. */
export function embedHostSource(hostId: string): string | null {
  const host = docNode(hostId);
  if (!host || host.children.length || !blockWritable(hostId)) return null;
  const macro = detectMacro(host.raw, formatForBlock(hostId));
  const uuid = isBlockEmbedMacro(macro) ? embedBlockTarget(embedMacroArg(macro!.inner)) : null;
  const group = uuid ? resolvedBlockRefSync(uuid) : null;
  const dto = group?.blocks[0];
  const source = dto ? resolveResultRow({ id: dto.id, page: group.page, kind: group.kind, path: group.path, dto, readAt: group.readAt, embed: true }, "block")?.id : null;
  if (!source || !blockWritable(source)) return null;
  return isBlockEmbedMacro(detectMacro(docNode(source)!.raw, formatForBlock(source))) ? null : source;
}

/** The block whose fold a query shows when its macro is not drawn in that block: a section of the Journal
 *  sections page (GH #957). `raw` is the block as read, for the first drawing before its page is loaded. */
interface FoldSection { readonly id: string; readonly page: string; readonly raw: string; readonly format: "md" | "org" }

/** The loaded block of `section`, loading its page first; undefined until then, and on a page that cannot be read. */
function sectionBlock(section: FoldSection): () => string | undefined {
  createComputed(() => {
    if (!loadedPage(section.page)) void loadSourcePage({ page: section.page, pageKind: "page" }, "The section's fold was not changed.");
  });
  return () => resolveBlockRef({ uuid: section.id, page: section.page, pageKind: "page" }, { navigation: true }) ?? undefined;
}

/** A query's results fold. GH #619 Q8: for a query block this IS the bullet's
 *  fold, one state with two controls (OG query.cljs `custom-query*` reads the
 *  block's `:block/collapsed?`), so the query's arrow reads and writes the
 *  bullet's `collapsed::` (or a reference/query result's local fold). The `:collapsed?`
 *  option stays the default of a block that has no
 *  `collapsed::` of its own; expanding such a block writes `collapsed:: false`.
 *
 *  A journal `section` folds with its block on the sections page, as its own host.
 *  A read-only host shares the bullet's session-only presentation fold. A
 *  query with no host block (a journal default query) retains its existing
 *  device-local toggle. `remembered` and `remember` are the caller's store for
 *  what the block cannot take: on the device without a block, in memory with one. */
export function createQueryFold(remembered: boolean | null, sourceDefault: () => boolean,
  blockId: () => string | undefined, remember: (collapsed: boolean) => void, section?: FoldSection) {
  const view = useContext(CollapseSurfaceContext);
  const ofSection = section && sectionBlock(section);
  const hostId = () => blockId() ?? ofSection?.();
  const stated = section && blockFoldState(section.raw, section.format);
  // Report the authored default before the first paint, so the bullet agrees.
  createComputed(() => {
    const id = hostId();
    if (!id || !docNode(id) || !sourceDefault()) return;
    onCleanup(reportQueryFoldOption(id));
  });
  const shared = () => { const id = hostId(); return !!id && !!docNode(id); };
  const [override, setOverride] = createSignal(remembered ?? (stated === "collapsed" ? true : stated === "expanded" ? false : null));
  const bulletFolded = () => { const id = hostId(); return !!id && folded(copyIn(view, id)); };
  const collapsed = () => shared() ? bulletFolded() : bulletFolded() || (override() ?? sourceDefault());
  const toggle = () => {
    const id = hostId();
    if (shared() && id) { setFolds([copyIn(view, id)], !collapsed(), "collapse"); return; }
    const v = !collapsed();
    setOverride(v);
    remember(v);
  };
  return { collapsed, toggle };
}
