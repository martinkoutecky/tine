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
import { backend } from "./interface";
import type { createPage, favoritesArrangementBlocks, favoritesArrangementPage } from "./document";
import { graphConfig } from "./graphSession";
import { FAVORITES_MARKER, GRAPH_CONFIG_DEFAULTS } from "./graphConfigDefaults.gen";
import { changed, pageChangeKey } from "./changeKeys";
import { seedGraphSignal, writeGraphSignal } from "./prefs/state";
import { bindingOwner, readOwned, writeOwned } from "./owned";
import { t } from "./i18n";
import { nameIdentity, namesArrived } from "./nameIndex";
import { pageIdentityKey } from "./pageIdentity";
import { pushToast } from "./toasts";
import type { BlockDto, Format, PageDto, PageKind } from "./types";
import {
  DEFAULT_FAVORITES_PAGE, type FavItem, type FavLayout, type FavNode,
  carriesArrangement, favoriteNode, blockFavoriteNode, isLabel, itemKind, keepRows, labelNode, layoutFromBlocks, layoutMembers,
  layoutToMarkdown, moveNode, placeOf, uniqueGroupName, updateAt, withGroupName,
} from "./favoritesLayout";

export type { FavItem } from "./favoritesLayout";

const [layout, setRows] = createSignal<FavLayout>([]);
/** The only way the list is set: rows that did not go stay the same rows (`keepRows`). */
const setLayout = (next: FavLayout, shown = layout()): void => { setRows(keepRows(shown, next)); };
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
/** The page text Tine is writing: a read that finds it is that write's echo. */
let writingText: string | null = null;
let generation = 0;
/** Counts Tine's own page writes, so a read that began before one is not
 *  mistaken for an outside edit. */
let ownWrites = 0;
/** The marker pre-block in the page's own format: a Markdown page property,
 *  or an Org `#+` file property (og reads `tine.favorites:: true` in an .org
 *  file as body text, not a property). */
const markerFor = (format: Format) =>
  format === "org" ? `#+${FAVORITES_MARKER}: true` : `${FAVORITES_MARKER}:: true`;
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


/** A favorite is written text, as config.edn and the Favorites page store it.
 *  Two are one when they open one thing (`nameIdentity`), as a rename's merge
 *  counts them; so a page and a journal of one title are one favorite, the one
 *  that text opens. One index per arrangement or name change. */
const favoriteNames = createRoot(() => createMemo(() => new Set(favorites().map((f) => nameIdentity(f.name)))));

/** Is this page a favorite, under any of its names? Undefined until the names tell: offer no toggle then. O(1) after the index. */
export const isFavorite = (name: string): boolean | undefined => favoriteNames().has(nameIdentity(name)) || (namesArrived() ? false : undefined);

/** Replace the arrangement with a flat membership list, without writing. */
export function setFavorites(names: readonly string[]): void {
  setLayout(names.map(favoriteNode));
}

type FavoritesChange = Parameters<ReturnType<typeof backend>["changeFavorites"]>[0];
/** `base`: the page text of the tree the change was made on; the page is
 *  written only over that text. `change`: what the change does to config.edn's
 *  flat list, for one that list can hold. */
function commit(next: FavLayout, change?: FavoritesChange): void {
  const base = layoutToMarkdown(layout());
  next = keepRows(layout(), next); // the saved tree and the shown one name their rows alike
  writeGraphSignal("favorites", layout, setLayout, next, (tree, landed) => persistArrangement(tree, base, landed, change), msg("toast-save-favorites-failed"));
}
/** The tree without the rows `hit` selects; their children move up. */
const dropRows = (nodes: FavNode[], hit: (node: FavNode) => boolean): FavNode[] => nodes.flatMap((node) =>
  hit(node) ? dropRows(node.children, hit) : [{ ...node, children: dropRows(node.children, hit) }]);

/** Every favorites mutator below (toggleFavorite, favoriteOfDeleted,
 *  and the arrangement edits) applies to the tree at once and returns before
 *  anything is saved; saves are queued in order (`persistArrangement`). Any
 *  failure rolls the tree back to the last saved one (if no newer change was
 *  made) and toasts "Could not save favorites.". */

/** Add (at the end of the top level) or remove (its children move up) a favorite. */
export function toggleFavorite(name: string): void {
  if (!isFavorite(name)) return commit([...layout(), favoriteNode(name)], { kind: "add", name });
  dropFavorites(favorites().filter((f) => nameIdentity(f.name) === nameIdentity(name)).map((f) => f.name));
}
/** Drop the favorites spelled as one of `names`; their children move up. */
const dropFavorites = (names: string[]) =>
  commit(dropRows(layout(), (node) => names.includes(node.target!)), { kind: "remove", names });

/** Remove a block favorite (the block's durable id); a row's children move up,
 *  as in `toggleFavorite`. A block that is not a favorite is a no-op. */
export function unfavoriteBlock(id: string): void {
  if (isFavoriteBlock(id)) commit(dropRows(layout(), (node) => node.blockId === id));
}

/** A page or journal is about to be deleted: what drops its favorite once it is
 *  gone, asked now because the delete changes what names open. Nothing goes when
 *  the name opens a page of the other kind, which lives on. */
export function favoriteOfDeleted(name: string, kind: PageKind): () => void {
  const gone = itemKind(name) === kind ? favorites().filter((f) => nameIdentity(f.name) === nameIdentity(name)).map((f) => f.name) : [];
  return () => { if (favorites().some((f) => gone.includes(f.name))) dropFavorites(gone); };
}

const showConfigList = (shown = layout()) => setLayout(configNames.map(favoriteNode), shown);

/** Adopt a freshly opened graph's favorites: config.edn's list until the page
 *  `page` names is read; if it exists, it decides. Nothing is written. */
export function seedFavorites(names: string[], page = GRAPH_CONFIG_DEFAULTS.favorites_page): void {
  generation += 1;
  configNames = names;
  onPage = false;
  pageText = writingText = null;
  setArrangementPage(page?.trim() || null);
  showConfigList([]); // another graph's rows are other rows
  seedGraphSignal("favorites");
  if (arrangementPage) void readArrangement();
}

/** A config.edn change: published, or a rename's (or title:: change's) own
 *  step, which the backend answers with (`pages::commit_config`; it also
 *  rewrote the Favorites page's links, so a shown page is re-read by its own
 *  change). A new page setting is read; the arrangement shown stays until that
 *  read lands. `:favorites` is shown only while there is no Favorites page; a
 *  change that is making the page stays shown, and its save adds these names.
 *  Nothing is written. O(favorites). */
export function favoritesPublished(names: string[], page: string | null): void {
  configNames = names;
  const next = page?.trim() || null;
  const moved = next !== arrangementPage;
  if (moved) {
    generation += 1;
    pageText = null;
    setArrangementPage(next);
    if (next) void readArrangement();
    else onPage = false;
  }
  const shown = favorites();
  if (onPage || (!moved && carriesArrangement(layout())) || (!moved && shown.length === names.length && shown.every((item, i) => item.name === names[i]))) return;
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
    if (text === pageText || text === writingText) return;
    pageText = text;
    setLayout(disk);
  }
  seedGraphSignal("favorites");
}

const toBlocks = (nodes: FavNode[]): BlockDto[] =>
  nodes.map((node) => ({ id: "", raw: node.raw, collapsed: node.collapsed ?? false, children: toBlocks(node.children) }));

/** config.edn's list as flat rows, collapsed as those of `shown`. O(favorites). */
function configRows(shown: FavLayout): FavLayout {
  const collapsed = new Set(shown.flatMap((node) => node.collapsed && !node.children.length ? [node.row] : []));
  return keepRows(shown, configNames.map(favoriteNode)).map((node) => collapsed.has(node.row) ? { ...node, collapsed: true } : node);
}

/** Save a change. Without the Favorites page, `:favorites` takes the change,
 *  unless the change needs the page (a label, nesting or a block favorite):
 *  then the page is created, its name recorded first, so an interrupted save
 *  leaves config.edn's list in charge, and it is seeded with what that list
 *  holds by then. A new page takes "Favorites", else
 *  "Favorites 2", …, never an existing page. With the page, only the page is
 *  written, over `base`; a page that changed since is re-read and the change
 *  rolls back. However a save ends, while no page decides, what is shown and
 *  rolled back to is config.edn's list as last answered or published: another
 *  program's edits arrive with it and are never merged into the tree. */
async function persistArrangement(next: FavLayout, base: string, landed: (held: FavLayout) => void, change?: FavoritesChange): Promise<void> {
  const saveChange = async () => {
    const saved = change && await writeOwned(bindingOwner(), backend().changeFavorites(change));
    if (saved?.kind === "current") configNames = saved.value;
  };
  const saveList = (reserved: boolean) => reserved || carriesArrangement(next) ? null : saveChange();
  try {
    await (saveList(!!arrangementPage) ?? writeArrangementPage(next, base, landed, saveList));
  } finally {
    if (!onPage) landed(configRows(next));
  }
}
async function writeArrangementPage(next: FavLayout, base: string, landed: (held: FavLayout) => void, saveList: (reserved: boolean) => Promise<void> | null): Promise<void> {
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
    if (!arrangementPage) {
      const started = await writeOwned(owner, backend().changeFavorites({ kind: "start_page", page: name }));
      if (started.kind !== "current") throw new Error("graph changed before the Favorites page write");
      configNames = started.value;
      const had = layoutMembers(next).map((f) => f.name);
      next = keepRows(layout(), [...next, ...configNames.filter((name) => name && !had.includes(name)).map(favoriteNode)]);
      landed(next);
      setArrangementPage(name);
    }
    // An existing page keeps its format; a new one takes the graph's preferred
    // format, which is where the store puts it (pages/<name>.org in an Org graph).
    const format: Format = read.value?.format ?? graphConfig().preferred_format;
    ownWrites += 1;
    writingText = layoutToMarkdown(next);
    try {
      await createPage(name, favoritesArrangementPage(name, read.value?.pre_block ?? markerFor(format), toBlocks(next), format), { baseRev: read.value?.rev ?? null });
    } finally { writingText = null; }
    if (!owner()) throw new Error("graph changed during the Favorites page write");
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
    const done = await writeOwned(owner, backend().changeFavorites({ kind: "copy_page" }));
    if (done.kind !== "current") return;
    configNames = done.value;
    pushToast(msg("favorites-written-to-config", { count: done.value.length }), "success");
  } catch {
    if (owner()) pushToast(msg("toast-save-favorites-failed"), "error");
  }
}
export const favoritesPageShown = (): boolean => onPage;

// Arrangement edits, addressed by row (`FavNode.row`): one that is gone is a no-op.
/** Move `row` to a place `dropPlace` gave for the list as it is now. */
export function moveFavoriteRow(row: number, parent: number[], index: number): void {
  const at = placeOf(layout(), row);
  if (!at) return;
  const { node, path } = at;
  const next = moveNode(layout(), path, parent, index);
  commit(next, node.target ? { kind: "move", name: node.target, before: next[next.indexOf(node) + 1]?.target ?? null } : undefined);
}
export function addFavoriteGroup(desired = "New group"): void {
  commit([...layout(), labelNode(uniqueGroupName(layout(), desired))]);
}
/** Changes the group's name (`groupName`) and nothing else in its bullet:
 *  trimmed and made unique against the other labels, case-insensitively
 *  ("Work 2"); a blank name or a non-label row is a no-op. */
export function renameFavoriteGroup(row: number, name: string): void {
  const at = placeOf(layout(), row);
  if (!name.trim() || !at || !isLabel(at.node)) return;
  // Unique against every OTHER label, so an unchanged name keeps its spelling.
  const others = updateAt(layout(), at.path, (target) => target.children);
  commit(updateAt(layout(), at.path, (target) => [withGroupName(target, uniqueGroupName(others, name.trim()))]));
}
/** Delete a label WITHOUT unfavoriting anything: its children take its place. */
export function deleteFavoriteGroup(row: number): void {
  const at = placeOf(layout(), row);
  if (at && isLabel(at.node)) commit(updateAt(layout(), at.path, (target) => target.children));
}
/** Collapse persists only where an arrangement page exists: collapse alone
 *  never creates one (see `carriesArrangement`). */
export function setFavoriteRowCollapsed(row: number, collapsed: boolean): void {
  const at = placeOf(layout(), row);
  if (at) commit(updateAt(layout(), at.path, (target) => [{ ...target, collapsed: collapsed || undefined }]));
}
