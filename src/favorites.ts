import { msg } from "./i18n";
// Favorites: membership, identity and the arrangement page (family 22).
//
// ONE state: the arrangement tree. `favorites()` is its flat pre-order
// membership. One source decides it at a time: while the Favorites page (named
// by `:tine/favorites-page`) exists, the page alone decides which pages are
// favorites and their order, and config.edn's `:favorites` is neither read nor
// written; without it, `:favorites` is the list (Logseq's). Every change goes
// through `commit`, a graph-scoped preference write that rolls the tree back
// (and toasts) when persisting fails. The page is created on the first label,
// nested row or block favorite, seeded from the list shown; the user can copy
// its page links into `:favorites` (`writeFavoritesToConfig`). The page is user
// data: Tine writes it only over the version the change was made on.
import { createEffect, createMemo, createRoot, createSignal, on } from "solid-js";
import { backend } from "./backend";
import type { createPage, favoritesArrangementBlocks, favoritesArrangementPage } from "./document";
import { graphConfig } from "./graphSession";
import { GRAPH_CONFIG_DEFAULTS } from "./graphConfigDefaults.gen";
import { changed, pageChangeKey } from "./changeKeys";
import { seedGraphSignal, writeGraphSignal } from "./graphPreferences";
import { bindingOwner, readOwned, writeOwned } from "./owned";
import { t } from "./i18n";
import { navigationName } from "./pageIndex";
import { pageIdentityKey } from "./pageIdentity";
import { pushToast } from "./toasts";
import type { BlockDto, Format, PageDto, PageKind } from "./types";
import type { FavoritesAfter } from "./ipc.gen";
import {
  DEFAULT_FAVORITES_PAGE, FAVORITES_PAGE_PROPERTY, type FavItem, type FavLayout, type FavNode,
  carriesArrangement, favoriteNode, blockFavoriteNode, itemKind, labelNode, layoutFromBlocks, layoutMembers,
  layoutToMarkdown, moveNode, nodeAt, uniqueGroupName, updateAt,
} from "./favoritesLayout";

export type { FavItem } from "./favoritesLayout";

const [layout, setLayout] = createSignal<FavLayout>([]);
export const favoritesLayout = layout;
export const favorites = (): FavItem[] => layoutMembers(layout());
// One derived index per arrangement update. References read membership in O(1)
// instead of walking the Favorites tree once for every displayed reference.
const favoriteSummary = createRoot(() => createMemo(() => {
  const blocks = new Set<string>();
  let count = 0;
  const visit = (nodes: FavLayout): void => nodes.forEach(node => {
    if (node.target !== null || node.blockId) count++;
    if (node.blockId) blocks.add(node.blockId);
    visit(node.children);
  });
  visit(layout());
  return { blocks, count };
}));
/** Membership is derived from the same arrangement tree as page favorites. */
export function isFavoriteBlock(id: string): boolean {
  return favoriteSummary().blocks.has(id);
}
export function favoriteCount(): number {
  return favoriteSummary().count;
}
export function isFavoritesPage(name: string | undefined): boolean {
  return !!name && !!arrangementPage && pageIdentityKey(name) === pageIdentityKey(arrangementPage);
}
/** Stamp and publish the source ID first, then save its ordinary Favorites row. */
export async function favoriteBlock(id: string): Promise<void> {
  const owner = bindingOwner();
  const { ensureBlockId } = await import("./document");
  if (!owner()) return;
  const uuid = await ensureBlockId(id);
  if (uuid && owner() && !isFavoriteBlock(uuid)) commit([...layout(), blockFavoriteNode(uuid)]);
}

/** The page named by `:tine/favorites-page`, once this graph has one. */
let arrangementPage = GRAPH_CONFIG_DEFAULTS.favorites_page;
const [arrangementRevision, setArrangementRevision] = createSignal(0);
function setArrangementPage(name: string | null): void {
  arrangementPage = name;
  setArrangementRevision(n => n + 1);
}
/** config.edn's `:favorites` as this window last saw or wrote (or showed, when
 *  the page appeared): the list shown when the page goes away. */
let configNames = GRAPH_CONFIG_DEFAULTS.favorites;
/** The Favorites page exists and decides the list (its last read found it). */
let onPage = false;
/** The page text Tine last read or wrote: a read that finds it again (the echo
 *  of Tine's own write) changes nothing. */
let pageText: string | null = null;
let generation = 0;
/** Counts Tine's own page writes, so a read that began before one is not
 *  mistaken for an outside edit. */
let ownWrites = 0;
/** The marker pre-block in the page's own format: a Markdown page property,
 *  or an Org `#+` file property (og reads `tine.favorites:: true` in an .org
 *  file as body text, not a property). */
const markerFor = (format: Format) =>
  format === "org" ? `#+${FAVORITES_PAGE_PROPERTY}: true` : `${FAVORITES_PAGE_PROPERTY}:: true`;
/** The document door's page write, installed by graph.ts: document reaches
 *  this module through ui.ts, so a static import would close a cycle (I-11). */
export interface FavoritesPageDoor {
  createPage: typeof createPage; favoritesArrangementPage: typeof favoritesArrangementPage;
  favoritesArrangementBlocks: typeof favoritesArrangementBlocks;
}
let door: FavoritesPageDoor | null = null;
/** Until installed, persisting a change that needs the page throws (rolled back with a toast). */
export function installFavoritesPageDoor(installed: FavoritesPageDoor): void { door = installed; }
function pageDoor(): FavoritesPageDoor {
  if (!door) throw new Error("the Favorites page door is not installed");
  return door;
}
const diskLayout = (page: PageDto) =>
  layoutFromBlocks(pageDoor().favoritesArrangementBlocks(page.blocks, page.format ?? "md"), page.format ?? "md");


/** THE favorites identity: kind, then the alias-resolved name folded like
 *  `tine_names::page_key`. Membership, arrangement and deletion all use it. */
export function favoriteKey(name: string, kind: PageKind): string {
  return `${kind}\0${pageIdentityKey(kind === "page" ? navigationName(name) : name)}`;
}
const nodeKey = (node: FavNode) => favoriteKey(node.target!, node.kind ?? itemKind(node.target!));

/** Is this page (or journal) a favorite? True when a favorite of the same
 *  kind has the same `favoriteKey` (alias-resolved, folded name). Kind is part
 *  of the identity: a page and a journal with one title are two favorites. */
export function isFavorite(name: string, kind: PageKind): boolean {
  return isFavoriteKey(favoriteKey(name, kind));
}

/** Replace the arrangement with a flat membership list, without writing. */
export function setFavorites(items: FavItem[]): void {
  setLayout(items.map((item) => favoriteNode(item.name, item.kind)));
}

/** `base`: the page text of the tree the change was made on; the page is
 *  written only over that text. */
function commit(next: FavLayout): void {
  const base = layoutToMarkdown(layout());
  writeGraphSignal("favorites", layout, setLayout, next, (tree) => persistArrangement(tree, base), msg("toast-save-favorites-failed"));
}
/** The tree without the rows `hit` selects; their children move up. */
const dropRows = (nodes: FavNode[], hit: (node: FavNode) => boolean): FavNode[] => nodes.flatMap((node) =>
  hit(node) ? dropRows(node.children, hit) : [{ ...node, children: dropRows(node.children, hit) }]);
/** The tree without the favorite(s) matching `key`; their children move up. */
const without = (nodes: FavNode[], key: string): FavNode[] =>
  dropRows(nodes, (node) => node.target !== null && nodeKey(node) === key);

/** Every favorites mutator below (toggleFavorite, forgetDeletedFavorite,
 *  and the arrangement edits) applies to the tree at once and returns before
 *  anything is saved; saves are queued in order (`persistArrangement`). Any
 *  failure rolls the tree back to the last saved one (if no newer change was
 *  made) and toasts "Could not save favorites.". */

/** Add (at the end of the top level) or remove (its children move up) a
 *  favorite; `kind` defaults to "page", not the name's derived kind. */
export function toggleFavorite(name: string, kind: PageKind = "page"): void {
  const key = favoriteKey(name, kind);
  if (isFavoriteKey(key)) commit(without(layout(), key));
  else commit([...layout(), favoriteNode(name, kind)]);
}

/** Remove a block favorite (the block's durable id); a row's children move up,
 *  as in `toggleFavorite`. A block that is not a favorite is a no-op. */
export function unfavoriteBlock(id: string): void {
  if (isFavoriteBlock(id)) commit(dropRows(layout(), (node) => node.blockId === id));
}

/** A page or journal was deleted: drop exactly that kind's favorite. */
export function forgetDeletedFavorite(name: string, kind: PageKind): void {
  const key = favoriteKey(name, kind);
  if (isFavoriteKey(key)) commit(without(layout(), key));
}
const isFavoriteKey = (key: string) => favorites().some((f) => favoriteKey(f.name, f.kind) === key);

const showConfigList = () => setFavorites(configNames.map((name) => ({ name, kind: itemKind(name) })));

/** A rename (or a title:: change) moved config.edn's favorites and the page
 *  setting; the backend answered with them (one answerer:
 *  `pages::commit_config`, which also rewrote the Favorites page's links, so a
 *  shown page is re-read by its own change). Adopt them without writing. */
export function adoptRenamedFavorites(next: FavoritesAfter): void {
  configNames = next.names;
  const page = next.page?.trim() || null;
  if (page !== arrangementPage) {
    setArrangementPage(page);
    if (page) void readArrangement();
    else onPage = false;
  }
  if (!onPage) {
    showConfigList();
    seedGraphSignal("favorites");
  }
}

/** Adopt a freshly opened graph's favorites: config.edn's list until the page
 *  `page` names is read; if it exists, it decides. Nothing is written. */
export function seedFavorites(names: string[], page = GRAPH_CONFIG_DEFAULTS.favorites_page): void {
  generation += 1;
  configNames = names;
  onPage = false;
  pageText = null;
  setArrangementPage(page?.trim() || null);
  showConfigList();
  seedGraphSignal("favorites");
  if (arrangementPage) void readArrangement();
}

/** A published config.edn change. A new page setting re-seeds; otherwise
 *  `:favorites` is shown only while there is no Favorites page. O(favorites). */
export function favoritesPublished(names: string[], page: string | null): void {
  if ((page?.trim() || null) !== arrangementPage) return seedFavorites(names, page);
  configNames = names;
  const shown = favorites();
  if (onPage || (shown.length === names.length && shown.every((item, i) => item.name === names[i]))) return;
  showConfigList();
  seedGraphSignal("favorites");
}

let watching = false;
/** Re-read only when the named arrangement page changes. */
function watchArrangement(): void {
  if (watching) return;
  watching = true;
  createRoot(() => createEffect(on(() => {
    arrangementRevision();
    return arrangementPage ? { page: arrangementPage, revision: changed(pageChangeKey(arrangementPage)) } : null;
  }, (next, previous) => {
    // Seeding owns its initial read. Retargeting establishes a subscription
    // without starting a competing read.
    if (next && next.page === previous?.page && next.revision !== previous.revision) void readArrangement();
  })));
}

/** Only the newest read may land: an older one completing later is stale. */
let latestRead = 0;

/** Read the Favorites page and show it; if it does not exist, show
 *  config.edn's list. */
async function readArrangement(): Promise<void> {
  watchArrangement();
  const page = arrangementPage!;
  const gen = generation;
  const writes = ownWrites;
  const seq = ++latestRead;
  const owner = bindingOwner(() => gen === generation && writes === ownWrites && seq === latestRead);
  const read = await readOwned(owner, backend().getPage(page, "page")).catch((error: unknown) => {
    pushToast(msg("favorites-could-not-read-the-favorites-page", { page: String(page), error: String(error) }), "error");
    return null;
  });
  if (read?.kind !== "current") return;
  const wasOnPage = onPage;
  onPage = !!read.value;
  if (!read.value) {
    pageText = null;
    if (!wasOnPage) return; // config.edn's list is already shown
    showConfigList();
  } else {
    if (!wasOnPage) configNames = favorites().map((f) => f.name);
    const disk = diskLayout(read.value);
    const text = layoutToMarkdown(disk);
    if (text === pageText) return;
    pageText = text;
    setLayout(disk);
  }
  seedGraphSignal("favorites");
}

const toBlocks = (nodes: FavNode[]): BlockDto[] =>
  nodes.map((node) => ({ id: "", raw: node.raw, collapsed: node.collapsed ?? false, children: toBlocks(node.children) }));

/** Save a change. Without the Favorites page, `:favorites` takes the list,
 *  unless the change needs the page (a label, nesting or a block favorite):
 *  then the page is created, its name recorded first, so an interrupted save
 *  leaves config.edn's list in charge. A new page takes "Favorites", else
 *  "Favorites 2", …, never an existing page. With the page, only the page is
 *  written, over `base`; a page that changed since is re-read and the change
 *  rolls back. */
function persistArrangement(next: FavLayout, base: string): Promise<void> {
  // An unreserved flat list has only top-level targets. Config needs no derived kinds.
  const saveList = (reserved: boolean) => reserved || carriesArrangement(next) ? null : backend().setFavorites(next.map(node => node.target!).filter(Boolean), arrangementPage);
  return saveList(!!arrangementPage) ?? writeArrangementPage(next, base, saveList);
}
async function writeArrangementPage(next: FavLayout, base: string, saveList: (reserved: boolean) => Promise<void> | null): Promise<void> {
  const owner = bindingOwner();
  const { createPage, favoritesArrangementPage } = pageDoor();
  for (let n = 1; ; n += 1) {
    const name = arrangementPage ?? (n === 1 ? DEFAULT_FAVORITES_PAGE : `${DEFAULT_FAVORITES_PAGE} ${n}`);
    const read = await readOwned(owner, backend().getPage(name, "page"));
    if (read.kind === "stale") throw new Error("graph changed before the Favorites page write");
    if (read.value && !arrangementPage) continue;
    const list = saveList(!!read.value || onPage);
    if (list) return list;
    if (read.value ? layoutToMarkdown(diskLayout(read.value)) !== base : onPage) {
      pageText = null;
      void readArrangement();
      throw new Error(`the Favorites page "${name}" changed on disk; reloaded it`);
    }
    if (read.value && layoutToMarkdown(next) === base) return;
    const names = layoutMembers(next).map((f) => f.name);
    if (!arrangementPage) {
      await writeOwned(owner, backend().setFavorites(names, name));
      if (!owner()) throw new Error("graph changed before the Favorites page write");
      configNames = names;
      setArrangementPage(name);
    }
    // An existing page keeps its format; a new one takes the graph's preferred
    // format, which is where the store puts it (pages/<name>.org in an Org graph).
    const format: Format = read.value?.format ?? graphConfig().preferred_format;
    ownWrites += 1;
    await createPage(name, favoritesArrangementPage(name, read.value?.pre_block ?? markerFor(format), toBlocks(next), format), { baseRev: read.value?.rev ?? null });
    if (!owner()) throw new Error("graph changed during the Favorites page write");
    if (!onPage) configNames = names;
    onPage = true;
    pageText = layoutToMarkdown(next);
    return;
  }
}

/** Write the Favorites page's page links, in order, to config.edn's
 *  `:favorites`, after the user confirms. Labels, nesting and block favorites
 *  are left out. Offered only while the page exists. */
export async function writeFavoritesToConfig(): Promise<void> {
  if (!onPage) return;
  const owner = bindingOwner();
  const page = arrangementPage;
  const names = favorites().map((f) => f.name);
  const ok = await readOwned(owner, backend().confirm(t("favorites-write-to-config-confirm", { count: names.length }),
    { okLabel: t("command-favorites-write-to-config"), cancelLabel: t("confirm-cancel") }));
  const now = favorites();
  if (ok.kind === "stale" || !ok.value || !onPage || arrangementPage !== page
    || now.length !== names.length || now.some((f, i) => f.name !== names[i])) return;
  try {
    const done = await writeOwned(owner, backend().setFavorites(names, arrangementPage));
    if (done.kind !== "current") return;
    configNames = names;
    pushToast(msg("favorites-written-to-config", { count: names.length }), "success");
  } catch {
    if (owner()) pushToast(msg("toast-save-favorites-failed"), "error");
  }
}
export const favoritesPageShown = (): boolean => onPage;

// Arrangement edits, addressed by path (child indices from the root).
export function moveFavoriteRow(from: number[], parent: number[], index: number): void {
  commit(moveNode(layout(), from, parent, index));
}
export function addFavoriteGroup(desired = "New group"): void {
  commit([...layout(), labelNode(uniqueGroupName(layout(), desired))]);
}
/** Trimmed and made unique against the other labels, case-insensitively
 *  ("Work 2"); a blank name or a non-label path is a no-op. */
export function renameFavoriteGroup(path: number[], name: string): void {
  const node = nodeAt(layout(), path);
  if (!name.trim() || !node || node.target !== null || node.blockId) return;
  // Unique against every OTHER label, so an unchanged name keeps its spelling.
  const others = updateAt(layout(), path, (target) => target.children);
  commit(updateAt(layout(), path, (target) => [{ ...target, raw: uniqueGroupName(others, name.trim()) }]));
}
/** Delete a label WITHOUT unfavoriting anything: its children take its place. */
export function deleteFavoriteGroup(path: number[]): void {
  const node = nodeAt(layout(), path);
  if (!node || node.target !== null || node.blockId) return;
  commit(updateAt(layout(), path, (target) => target.children));
}
/** Collapse persists only where an arrangement page exists: collapse alone
 *  never creates one (see `carriesArrangement`). */
export function setFavoriteRowCollapsed(path: number[], collapsed: boolean): void {
  commit(updateAt(layout(), path, (target) => [{ ...target, collapsed: collapsed || undefined }]));
}
