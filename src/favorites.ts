import { msg } from "./i18n";
// Favorites: membership, identity and the arrangement page (family 22).
//
// ONE state: the arrangement tree. `favorites()` is its flat pre-order
// membership, so the sidebar, the star buttons and config.edn can never
// disagree. Every change goes through `commit`, a graph-scoped preference write
// that rolls the whole tree back (and toasts) when persisting fails.
//
// Persisting writes the arrangement page first (only once the tree holds a
// label or a nested row — a graph that never groups never grows a page), then
// membership and the page's name in ONE config write. The page is user data:
// Tine writes it only over the version it last saw; a page that changed on disk
// is adopted instead, and an edit to it (in Tine or outside) is a membership
// statement, projected to config.edn without writing the page back.
import { createEffect, createMemo, createRoot, createSignal, on } from "solid-js";
import { backend } from "./backend";
import type { createPage, favoritesArrangementBlocks, favoritesArrangementPage } from "./document";
import { graphMeta } from "./graphSession";
import { hasMarker } from "./tineKeys";
import { changed, pageChangeKey } from "./changeKeys";
import { graphSignalChangedElsewhere, seedGraphSignal, writeGraphSignal } from "./graphPreferences";
import { bindingOwner, ownedWhen, readOwned, writeOwned } from "./owned";
import { navigationName } from "./pageIndex";
import { pageIdentityKey } from "./pageIdentity";
import { pushToast } from "./toasts";
import type { BlockDto, FavoritesAfter, Format, PageDto, PageKind } from "./types";
import {
  DEFAULT_FAVORITES_PAGE, FAVORITES_PAGE_PROPERTY, type FavItem, type FavLayout, type FavNode,
  carriesArrangement, favoriteNode, blockFavoriteNode, itemKind, labelNode, layoutFromBlocks, layoutMembers,
  layoutToMarkdown, moveNode, nodeAt, reconcileLayout, uniqueGroupName, updateAt,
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
let arrangementPage: string | null = null;
const [arrangementRevision, setArrangementRevision] = createSignal(0);
function setArrangementPage(name: string | null): void {
  arrangementPage = name;
  setArrangementRevision(n => n + 1);
}
/** The arrangement page's content as Tine last saw it on disk (Markdown of its
 *  tree), or null when unknown. A write proceeds only over this version. */
let pageBase: string | null = null;
/** Counts seeds (a publication, a graph open, an adopted refusal), so a reply
 *  older than one shows nothing. */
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
 *  core `refs::page_key`. Membership, arrangement and deletion all use it. */
export function favoriteKey(name: string, kind: PageKind): string {
  return `${kind}\0${pageIdentityKey(kind === "page" ? navigationName(name) : name)}`;
}
const memberKey = (name: string) => favoriteKey(name, itemKind(name));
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

/** The config names each shown tree was derived against. A save sends its
 *  tree's as `expected`, so config.edn is written only over the list the change
 *  was made on. A tree keeps the first; a tree without one sends none. */
const bases = new WeakMap<FavLayout, string[]>();
function derived(tree: FavLayout, names: string[]): FavLayout {
  if (!bases.has(tree)) bases.set(tree, names);
  return tree;
}
/** `:tine/favorites-page` as this window last knew config.edn to hold it, untrimmed. */
let configPage: string | null = null;

function commit(next: FavLayout): void {
  const expected = bases.get(layout());
  const names = layoutMembers(next).map((f) => f.name);
  const seen = generation;
  derived(next, names);
  writeGraphSignal("favorites", layout, setLayout, next,
    (tree, bound) => persistArrangement(tree, names, expected, seen, bound), msg("toast-save-favorites-failed"));
}
/** The tree without the rows `hit` selects; their children move up. */
const dropRows = (nodes: FavNode[], hit: (node: FavNode) => boolean): FavNode[] => nodes.flatMap((node) =>
  hit(node) ? dropRows(node.children, hit) : [{ ...node, children: dropRows(node.children, hit) }]);
/** The tree without the favorite(s) matching `key`; their children move up. */
const without = (nodes: FavNode[], key: string): FavNode[] =>
  dropRows(nodes, (node) => node.target !== null && nodeKey(node) === key);

/** Every favorites mutator below (toggleFavorite, forgetDeletedFavorite,
 *  and the arrangement edits) applies to the tree at once and
 *  returns before anything is saved; saves are queued in order. Persisting
 *  writes the arrangement page first, only once the tree holds a label or a
 *  nested row or a page already exists (a new page is "Favorites", else the
 *  first free "Favorites N", never an unmarked user page; it takes the graph's
 *  preferred format), then `:favorites` and `:tine/favorites-page` in one
 *  config write. Any failure rolls the tree back to the last saved one (if no
 *  newer change was made) and toasts "Could not save favorites.". If the page
 *  changed on disk since Tine last saw it, the write is refused, the page is
 *  re-read and adopted, and the change is rolled back. A marked page config
 *  never recorded (an interrupted save) is recovered instead of overwritten:
 *  the change is refused with an info toast asking to repeat it. */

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

/** A rename (or a title:: change) moved config.edn's favorites; the backend
 *  answered with the new membership and arrangement page (one answerer:
 *  `pages::commit_config`, which also rewrote the arrangement page's links).
 *  Adopt them without writing: config.edn and the page already say this. A
 *  flat list takes the backend's order; an arrangement page is re-read, so its
 *  groups and order come from disk. O(favorites). */
export function adoptRenamedFavorites(next: FavoritesAfter): void {
  const page = next.page?.trim() || null;
  const current = favorites().map((f) => f.name);
  derived(layout(), next.names);
  configPage = next.page;
  if (page === arrangementPage && current.length === next.names.length
    && current.every((name, i) => name === next.names[i])) return;
  setArrangementPage(page);
  if (page) {
    setLayout(derived(reconcileLayout(layout(), next.names, memberKey), next.names));
    seedGraphSignal("favorites");
    void readArrangement({ open: next.names });
  } else {
    setFavorites(next.names.map((name) => ({ name, kind: itemKind(name) })));
    derived(layout(), next.names);
    seedGraphSignal("favorites");
  }
}

/** Adopt a freshly opened graph's favorites. `names` (config.edn) decides
 *  WHICH pages are favorites; the arrangement page, when named, decides where
 *  they sit. Nothing is written. */
export function seedFavorites(names: string[], page: string | null = null): void {
  generation += 1;
  setArrangementPage(page?.trim() || null);
  configPage = page;
  pageBase = null;
  pendingMode = null;
  setFavorites(names.map((name) => ({ name, kind: itemKind(name) })));
  derived(layout(), names);
  seedGraphSignal("favorites");
  if (arrangementPage) void readArrangement({ open: names });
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
    // Seeding/recovery already owns its initial read and membership policy.
    // Retargeting establishes a subscription without starting a competing read.
    if (next && next.page === previous?.page && next.revision !== previous.revision) void readArrangement(null);
  })));
}

/** How a landing read folds the page in. `open`: into config's membership at
 *  graph open, seeding without a write. `recover`: an arrangement page config
 *  never recorded (a crash between the two writes) keeps its arrangement, with
 *  the current membership (config's) authoritative, and is written back. */
type ReadMode = { open: string[] } | "recover";
/** The strongest mode a superseded read still owed; the newest read takes it. */
let pendingMode: ReadMode | null = null;
/** Only the newest read may land: an older one completing later is stale. */
let latestRead = 0;

/** Read the arrangement page. With a mode, fold it as that mode says; without
 *  (a later change), adopt the page as the user's statement of membership when
 *  it differs from what Tine saw. */
async function readArrangement(mode: ReadMode | null): Promise<void> {
  watchArrangement();
  if (mode) pendingMode = mode;
  const page = arrangementPage!;
  const gen = generation;
  const writes = ownWrites;
  const seq = ++latestRead;
  const owner = bindingOwner(() => gen === generation && writes === ownWrites && seq === latestRead);
  const read = await readOwned(owner, backend().getPage(page, "page")).catch((error: unknown) => {
    pushToast(msg("favorites-could-not-read-the-favorites-page", { page: String(page), error: String(error) }), "error");
    return null;
  });
  if (read?.kind !== "current" || !read.value) return;
  const disk = diskLayout(read.value);
  const text = layoutToMarkdown(disk);
  const owed = pendingMode;
  pendingMode = null;
  if (owed === "recover") {
    pageBase = text;
    commit(reconcileLayout(disk, favorites().map((f) => f.name), memberKey));
  } else if (owed) {
    pageBase = text;
    setLayout(derived(reconcileLayout(disk, owed.open, memberKey), owed.open));
    seedGraphSignal("favorites");
  } else if (text !== pageBase) {
    pageBase = text;
    commit(disk);
  }
}

const toBlocks = (nodes: FavNode[]): BlockDto[] =>
  nodes.map((node) => ({ id: "", raw: node.raw, collapsed: node.collapsed ?? false, children: toBlocks(node.children) }));

/** Write the arrangement page over the version Tine last saw, creating it
 *  lazily. A new page takes "Favorites", else "Favorites 2", …, never a user's
 *  own page; an orphaned arrangement page (a write that never reached config)
 *  is reused. Returns the page's name. */
async function writeArrangementPage(next: FavLayout, text: string): Promise<string> {
  const owner = bindingOwner();
  const { createPage, favoritesArrangementPage } = pageDoor();
  for (let n = 1; ; n += 1) {
    const name = arrangementPage ?? (n === 1 ? DEFAULT_FAVORITES_PAGE : `${DEFAULT_FAVORITES_PAGE} ${n}`);
    const read = await readOwned(owner, backend().getPage(name, "page"));
    if (read.kind === "stale") throw new Error("graph changed before the Favorites page write");
    const disk = read.value;
    if (disk && !arrangementPage) {
      // Deferred document door avoids favorites -> document -> ui -> favorites
      // initialization. Read the DTO preamble through the page-property owner.
      const { pageHeaderProperties } = await import("./document");
      if (!owner()) throw new Error("graph changed before the Favorites marker read");
      if (!hasMarker(pageHeaderProperties(disk), FAVORITES_PAGE_PROPERTY)) continue;
    }
    if (disk && !arrangementPage) {
      // An arrangement page config never recorded: the only copy of an
      // interrupted edit. Adopt it (this change rolls back) rather than write over it.
      setArrangementPage(name);
      pageBase = null;
      // After this change's rollback (a microtask chain), so the fold uses
      // config's membership, not the change being refused. Only in this graph:
      // a later seed (generation) or binding must not inherit the fold (I-20).
      const gen = generation;
      setTimeout(() => { if (gen === generation && owner()) void readArrangement("recover"); }, 0);
      pushToast(msg("favorites-recovered-the-favorites-page-from-an-interrupted-save", { name: String(name) }), "info");
      throw new Error(`recovered the Favorites page "${name}"`);
    }
    if (disk && arrangementPage && layoutToMarkdown(diskLayout(disk)) !== pageBase) {
      void readArrangement(null);
      throw new Error(`the Favorites page "${name}" changed on disk; reloaded it`);
    }
    // An existing page keeps its format; a new one takes the graph's preferred
    // format, which is where the store puts it (pages/<name>.org in an Org graph).
    const format: Format = disk?.format ?? graphMeta()?.preferred_format ?? "md";
    ownWrites += 1;
    await createPage(name, favoritesArrangementPage(name, disk?.pre_block ?? markerFor(format), toBlocks(next), format), { baseRev: disk?.rev ?? null });
    if (!owner()) throw new Error("graph changed during the Favorites page write");
    setArrangementPage(name);
    pageBase = text;
    return name;
  }
}

/** Save `next`'s membership `names` over `base`, the config names it was
 *  derived against. Refused because config.edn changed since: once the queued
 *  saves settle, show the file's list unless a seed since `seen` showed a newer
 *  one, and fail (toast) without a rollback. Every consequence of the reply
 *  runs only while `bound`, the scope the change was made in, holds. */
function persistArrangement(
  next: FavLayout, names: string[], base: string[] | undefined, seen: number, bound: () => boolean,
): Promise<unknown> {
  const expectedPage = configPage;
  const text = layoutToMarkdown(next);
  const save = async (page: string | null) => {
    const done = await writeOwned(ownedWhen(bound), backend().setFavorites(names, page, base ? { names: base, page: expectedPage } : null));
    if (done.kind !== "current") return;
    const file = done.value;
    if (file) {
      graphSignalChangedElsewhere("favorites", bound, () => { if (seen === generation) seedFavorites(file.names, file.page); });
      throw new Error("the favorites changed in config.edn; showing the file's");
    }
    if (bound() && page !== null && configPage === expectedPage) configPage = page;
  };
  if (!(arrangementPage || carriesArrangement(next)) || text === pageBase)
    return save(arrangementPage);
  return writeArrangementPage(next, text).then((page) => {
    if (!bound()) throw new Error("graph changed before the favorites write");
    return save(page).catch((error: unknown) => {
      // The page is now ahead of the rolled-back tree: forget what Tine saw so
      // the next data change adopts the page and retries the projection.
      if (bound()) pageBase = null;
      throw error;
    });
  });
}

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
