import { type BlockDto, type Format, type PageDto, type RefGroup } from "../types";
import { type ReadonlyNode, Node, FeedPage, DocState, doc, freshId, loadedPage, setDoc, type ReadonlyFeedPage } from "./model";
import { facetsFromDto, acquireSeededFacets, trimBlockTrailingSpace, headerForFold, hides, commentEditorHide, isPropertiesOnly, pagePropertyEntries, readPropertyValue, titleSpan, withTitleLines } from "../text";
import { blockRegions } from "../text/parse";
import { utf8ByteLength } from "../text/utf16Cursor";
import { page_file_format } from "../interface/wasm/lsdoc_wasm.js";
import { rawWithCollapsed } from "./edits/properties";
import { existingBlockId, orgRawWithProperty } from "./edits/identity";
import { exactAuthoredId } from "../names";
import { pageIdentityKey } from "../pageIdentity";
import { pageClock } from "./queryResultsEpoch";
import { unwrap } from "solid-js/store";

/** Wire DTO constructors live here; callers choose the intent and supply content.
 * `file`: the file the page will be written to, whose format it is then held in. */
export function emptyPage(name: string, kind: PageDto["kind"], file?: string | null): PageDto {
  return { name, kind, title: name, pre_block: null, blocks: [], ...(file ? { format: formatOfFile(file) } : {}) };
}

/** The format of the graph text file `path` names: the store's `Format::from_path`
 * through wasm, never a copy of its rule. Needs the parser loaded:
 * the main window binds the host and renames only after `initParser()`. O(path). */
export function formatOfFile(path: string): Format {
  return page_file_format(path) as Format;
}

/** `dto` held in the format of the file it is written to (ORG-CREATED-FORMAT):
 * the store serializes by the target's extension, so a created page whose DTO
 * named no format (or another) would have later edits spelled for the wrong
 * syntax, e.g. a Markdown `id::` line in an `.org` file. */
export function inFileFormat(dto: PageDto, path: string): PageDto {
  return { ...dto, format: formatOfFile(path) };
}

export function captureScratchPage(name: string, blockId: string): PageDto {
  if (!blockId.trim()) throw new Error("Quick Capture scratch block id must not be empty");
  return { name, kind: "page", title: name, pre_block: null, blocks: [{ id: blockId, raw: "", collapsed: false, children: [] }], rev: null };
}

export function captureEmptyPage(name: string, kind: "journal" | "page"): PageDto {
  return { name, kind, title: name, pre_block: null, blocks: [], rev: null };
}

export function journalTemplatePage(title: string, blocks: BlockDto[], existing?: PageDto | null): PageDto {
  return { name: title, kind: "journal", title, pre_block: existing?.pre_block ?? null, blocks, format: existing?.format };
}

/** A saved query workspace: one query block whose properties are written where
 *  the page's FORMAT keeps them. Markdown appends `key:: value` lines (the bytes
 *  it always wrote); Org puts them in a `:PROPERTIES:` drawer, because a markdown
 *  line in an Org file is visible body text that is never read back (GH #25).
 *  `format` is the extension of the id the backend resolved for the new page. */
export function queryWorkspacePage(name: string, query: string, properties: ReadonlyArray<readonly [string, string]>, file: string): PageDto {
  const format = formatOfFile(file);
  const raw = queryBlockRaw(query, properties, format);
  return { name, kind: "page", title: name, pre_block: null, format, blocks: [{ id: "", raw, collapsed: false, children: [] }] };
}

/** A query block's raw text with its `key:: value` properties, written where the page's FORMAT keeps them
 *  (the one spelling for a saved workspace and for a definition appended to the exports page). */
export function queryBlockRaw(query: string, properties: ReadonlyArray<readonly [string, string]>, format: Format): string {
  return properties.reduce(
    (text, [key, value]) => (format === "org" ? orgRawWithProperty(text, key, value) : `${text}\n${key}:: ${value}`), query);
}

/** The Favorites arrangement page (family 22), written whole through
 *  `createPage`. `marker` is the verbatim pre-block text (the caller picks
 *  `tine.favorites:: true` or, in Org, `#+tine.favorites: true`). Collapse
 *  persists in the raw in the page's own format (`collapsed:: true` / an Org
 *  `:PROPERTIES:` drawer), since the save path writes raw only. */
export function favoritesArrangementPage(name: string, marker: string, blocks: BlockDto[], format: Format): PageDto {
  const persist = (nodes: BlockDto[]): BlockDto[] => nodes.map((b) =>
    ({ ...b, raw: rawWithCollapsed(b.raw, b.collapsed, format), children: persist(b.children) }));
  return { name, kind: "page", title: name, pre_block: marker, blocks: persist(blocks) };
}
interface TitledBlock extends BlockDto { title: [from: number, to: number]; children: TitledBlock[] }
/** Read side: the page's blocks with the collapsed property left in the flag only, each with the place of its
 *  title words in its raw (`titleSpan`). */
export function favoritesArrangementBlocks(blocks: readonly BlockDto[], format: Format): TitledBlock[] {
  return blocks.map((b) => {
    const raw = rawWithCollapsed(b.raw, false, format);
    return { ...b, raw, title: titleSpan(raw, format), children: favoritesArrangementBlocks(b.children, format) };
  });
}

/** Today's sections use an ordinary page, published through createPage. The
 * caller supplies the marker in the graph's preferred format and seeded blocks. */
export function journalSectionsPage(name: string, marker: string, blocks: BlockDto[]): PageDto {
  return { name, kind: "page", title: name, pre_block: marker, blocks };
}

/** The exports page (docs/contracts/export-definitions.md): an ordinary page, published through createPage, whose
 * pre-block is the marker in the graph's format and whose one block is the `overview` query listing every definition.
 * `format` is carried on the DTO because the host keeps the created page as given: without it the page is loaded
 * as Markdown and a definition appended before the next disk read would be spelled for the wrong format. */
export function exportsPage(name: string, marker: string, overview: string, format: Format): PageDto {
  return { name, kind: "page", title: name, pre_block: marker, format, blocks: [{ id: "", raw: overview, collapsed: false, children: [] }] };
}

export function appendAliasDraft(owner: PageDto, draft: PageDto): PageDto {
  return { ...owner, blocks: [...owner.blocks, ...aliasDraftBlocks(draft)] };
}

/** The blocks an alias draft contributes to its owner, as appended. */
export function aliasDraftBlocks(draft: PageDto): BlockDto[] {
  return draft.pre_block
    ? [{ id: "", raw: draft.pre_block, collapsed: false, children: [] }, ...draft.blocks]
    : draft.blocks;
}

/** `owner` with the copy of a draft that already landed at its end (`landed`)
 *  replaced by the draft's current blocks, or null when the owner's tail is no
 *  longer exactly that copy (the owner changed since: the caller refuses).
 *  Compared by text and nesting; block ids are assigned per load. O(owner). */
export function replaceLandedAliasDraft(owner: PageDto, landed: BlockDto[], draft: PageDto): PageDto | null {
  const shape = (blocks: BlockDto[]): string =>
    JSON.stringify(blocks.map(function strip(b): unknown { return [b.raw.trimEnd(), b.children.map(strip)]; }));
  const keep = owner.blocks.length - landed.length;
  if (keep < 0 || shape(owner.blocks.slice(keep)) !== shape(landed)) return null;
  return { ...owner, blocks: [...owner.blocks.slice(0, keep), ...aliasDraftBlocks(draft)] };
}

// ---------------------------------------------------------------------------
// Loading / serializing
// ---------------------------------------------------------------------------

export type Marks = Pick<Node, "givenAt" | "underAt">;
/** Of a block made now. */
export const newMarks = (): Marks => ({ givenAt: pageClock(), underAt: pageClock() });
/** The marks of a block that comes in under a key `existing` had, on this page, or none. */
type Mark = (d: BlockDto, existing?: Node) => Marks;
const keepMarks: Mark = (_, existing) => existing ? { givenAt: existing.givenAt, underAt: existing.underAt } : newMarks();

/** I-12: decides, once, where another program's text comes in, which blocks of the page are still the ones that were shown:
 * those whose text is the same and which their `id::`, or else that text, names alone, before and now (the text above the
 * first block is one of the texts). The others, and those over a text or block that changed, came or went, carry the
 * clock's number `at` from here on. O(page). */
function marksOf(page: FeedPage, dto: PageDto, byId: Record<string, Node>, at: number): Mark {
  const texts = new Map<string, string>(), changedBelow = new Set<string>(), times = [new Map<string, number>(), new Map<string, number>()];
  const nameOf = (raw: string) => {
    const id = /id\s*:/i.test(raw) ? existingBlockId(raw, page.format) : null;
    return id === null ? raw : `\0${exactAuthoredId(id)}`;
  };
  const count = (raw: string, side: number) => { const name = nameOf(raw); times[side].set(name, (times[side].get(name) ?? 0) + 1); };
  const was = (id: string) => { const node = byId[id], raw = textToSave(node); texts.set(id, raw); count(raw, 0); node.children.forEach(was); };
  const now = (d: BlockDto) => {
    count(d.raw, 1);
    d.children.forEach(now);
    const under = byId[d.id]?.children;
    if (under?.length !== d.children.length || d.children.some((child, i) =>
      child.id !== under[i] || child.raw !== texts.get(child.id) || changedBelow.has(child.id))) changedBelow.add(d.id);
  };
  [page.preBlock, dto.pre_block].forEach((head, side) => { if (head?.trim()) count(head.trim(), side); });
  page.roots.forEach(was); dto.blocks.forEach(now);
  return (d, existing) => {
    const name = nameOf(d.raw), same = texts.get(d.id) === d.raw && times.every(all => all.get(name) === 1);
    if (!same) savedTexts.get(page)?.delete(d.id);
    return { givenAt: same && existing ? existing.givenAt : at, underAt: changedBelow.has(d.id) || !existing ? at : existing.underAt };
  };
}

function flatten(
  dtos: BlockDto[],
  parent: string | null,
  pageName: string,
  byId: Record<string, Node>,
  format: Format,
  mark: Mark,
  retain = false
): string[] {
  return dtos.map((d) => {
    // Seed the header-facet cache from the backend (one Rust lsdoc parse, shipped) so
    // the rendered chip reads off the DTO — zero frontend parse on load (M1 / P1).
    // Cross-page id:: collision guard: if another LOADED page already owns this
    // id (two files share a persisted `id::` — copy-pasted raw, or a sync hiccup),
    // give this block a fresh store key instead of overwriting the other page's
    // node. Without this, the global byId entry is clobbered and saving one page
    // serializes the other's content. The block's raw (incl. its id:: line) is
    // untouched, so the file on disk is unchanged. Rust dedups ids WITHIN a page,
    // so this only fires across pages.
    // A DTO built in the window (a created page, a template, the welcome
    // journal) has no runtime ids yet: each such block gets a fresh one, or
    // they would all collapse into one node.
    const existing = d.id ? byId[d.id] : undefined;
    const key = !d.id ? freshId() : existing && existing.page !== pageName ? `dup~${crypto.randomUUID()}` : d.id;
    const childIds = flatten(d.children, key, pageName, byId, format, mark, retain);
    // Same structural key, same loaded block: leave its live object alone.
    // Changed blocks still get a new object, retiring deferred editor actions.
    if (retain && existing && existing.page === pageName && existing.raw === d.raw
      && existing.collapsed === d.collapsed && existing.parent === parent
      && !existing.originatedFromPageHeader) {
      if (existing.loadedRaw !== d.raw) existing.loadedRaw = d.raw;
      if (!sameKeys(existing.children, childIds)) existing.children = childIds;
      Object.assign(unwrap(existing), mark(d, unwrap(existing)));
      return key;
    }
    // A block without an id was built by the window from text alone and carries no
    // facets, so they come from its text, as an edited block's do (GH #1036).
    // Seeding its empty fields would also overwrite another block's seed for the same text.
    if (d.id) acquireSeededFacets(d.raw, format, facetsFromDto(d), () => doc.byId[key]);
    byId[key] = {
      id: key,
      raw: d.raw,
      loadedRaw: d.raw,
      ...mark(d, existing?.page === pageName ? unwrap(existing) : undefined),
      collapsed: d.collapsed,
      parent,
      page: pageName,
      children: childIds,
    };
    return key;
  });
}

const sameKeys = (a: readonly string[], b: readonly string[]): boolean => a.length === b.length && a.every((id, i) => id === b[i]);

export type WorkingPage = PageDto & { id?: string; day?: number; proposed?: boolean; proposalPath?: string };

/** `at`: the page clock as the page comes into memory. */
export function toFeedPage(dto: WorkingPage, byId: Record<string, Node>, at: number, mark: Mark = () => ({ givenAt: at, underAt: at }), retain = false): FeedPage {
  const roots = flatten(dto.blocks, null, dto.name, byId, dto.format ?? "md", mark, retain);
  return {
    name: dto.name,
    kind: dto.kind,
    title: dto.title,
    preBlock: dto.pre_block,
    roots,
    format: dto.format ?? "md",
    readOnly: dto.read_only ?? false,
    guide: dto.guide ?? false,
    id: dto.id,
    day: dto.day,
    proposalPath: dto.proposalPath,
    loadedAt: at,
    filed: fileTitle(dto),
  };
}

/** Reload the same physical page without replacing its mounted outline owner.
 * Only changed nodes are replaced; vanished keys are removed after the new tree
 * exists. `at`: the page clock of another program's text; null for a text of this window or its own save.
 * O(old + new page blocks), no I/O and no changes to save/conflict admission. */
export function reconcileLoadedPage(dto: WorkingPage, state: DocState, at: number | null): void {
  const page = state.pages.find(p => p.name === dto.name)!;
  const old = new Set<string>();
  const collect = (id: string) => { old.add(id); state.byId[id]?.children.forEach(collect); };
  page.roots.forEach(collect);
  const next = toFeedPage(dto, state.byId, page.loadedAt, at === null ? keepMarks : marksOf(unwrap(page), dto, unwrap(state.byId), at), page.format === (dto.format ?? "md"));
  const keep = (id: string) => { old.delete(id); state.byId[id].children.forEach(keep); };
  next.roots.forEach(keep);
  for (const id of old) delete state.byId[id];
  if (sameKeys(page.roots, next.roots)) next.roots = page.roots;
  Object.assign(page, next);
}

function removeNodeSubtree(s: DocState, id: string) {
  const n = s.byId[id];
  if (!n) return;
  for (const c of n.children) removeNodeSubtree(s, c);
  delete s.byId[id];
}

/** Drop a page's blocks from the shared byId map (before replacing it). Walks the
 *  page's own root subtrees — O(page size) — rather than sweeping all of `byId`
 *  (which made loading K pages into an N-node feed O(K·N)). */
export function purgePageNodes(s: DocState, pageName: string) {
  const page = s.pages.find((p) => p.name === pageName);
  if (!page) return;
  for (const r of page.roots) removeNodeSubtree(s, r);
}

/** A short number for a text; two texts may share one. */
const fingerprint = (text: string): number => { let h = 0; for (let i = 0; i < text.length; i++) h = Math.imul(h, 31) + text.charCodeAt(i) | 0; return h; };
/** For each page in memory, the fingerprints of the texts its blocks were saved with, or typed over, since another
 * program last gave them one. */
const savedTexts = new WeakMap<object, Map<string, Set<number>>>();
/** Whether `raw` is a text the block has had here since another program last gave it one: an answer read meanwhile
 * may show any of them. A block not yet loaded or saved has no text to compare. O(text). */
export const hadText = (n: ReadonlyNode, raw: string): boolean =>
  n.loadedRaw === undefined || [n.raw, trimBlockTrailingSpace(n.raw), n.loadedRaw].includes(raw) || !!savedTexts.get(unwrap(loadedPage(n.page)!))?.get(n.id)?.has(fingerprint(raw));

/** The text a save writes for `n`. */
function textToSave(n: ReadonlyNode): string {
  // Only an edited block gets OG's trailing-space trim. Loaded siblings must
  // retain their exact raw bytes when another block on the page is saved.
  let raw = n.loadedRaw === n.raw ? n.raw : trimBlockTrailingSpace(n.raw);
  if (raw !== n.raw) {
    // Convenience spaces belong to editor text. A final hidden property line
    // is preserved user data, including its trailing bytes. Ask the same
    // parser and hide policy as the editor, only when trimming changed bytes.
    const end = utf8ByteLength(n.raw);
    const format = loadedPage(n.page)?.format ?? "md";
    const own = blockRegions(n.raw, format).properties.filter((p) => p.primary);
    const properties = own.map((p): [string, string] => [p.key, p.value]);
    const hide = commentEditorHide(n, properties, format, (parent) => doc.byId[parent]);
    if (own.some((p) => p.line[1] === end && hides(hide, p.key, properties))) raw = n.raw;
  }
  return raw;
}

function toDto(id: string): BlockDto {
  const n = doc.byId[id], raw = textToSave(n);
  if (raw !== n.loadedRaw) {
    const page = unwrap(loadedPage(n.page)!), had = savedTexts.get(page) ?? new Map<string, Set<number>>();
    savedTexts.set(page, had.set(id, new Set([...had.get(id) ?? [], fingerprint(raw), fingerprint(n.loadedRaw ?? raw)])));
  }
  return { id: n.id, raw, collapsed: n.collapsed, children: n.children.map(toDto) };
}

/** The root a projection folded into the page's pre-block, and the text it
 *  contributed there. Evidence of that one projection, never of a later text. */
export interface Fold { id: string; text: string }

/** Compare and carry below a marked header only. For a save, also promote
 * a property-only bullet when there is no preamble (GH #198). Use the exact
 * accepted text for both the DTO and its fold evidence. O(first root bytes). */
export function foldMarkedPageHeader(p: ReadonlyFeedPage, promoteBullet = false):
  { preBlock: string | null; rootIds: readonly string[]; fold: Fold | null } | null {
  const first = doc.byId[p.roots[0]];
  const text = first && (first.originatedFromPageHeader || (promoteBullet && !p.preBlock))
    ? headerForFold(first) : null;
  if (text === null) return { preBlock: p.preBlock, rootIds: p.roots, fold: null };
  if (typeof text !== "string") return null;
  // Empty draft deletes only the header. Never reconsider the next root.
  return { preBlock: text ? text + (p.preBlock ?? "") : p.preBlock, rootIds: p.roots.slice(1),
    fold: text ? { id: first.id, text } : null };
}

/** The blank placeholder of a page body `rootIds`: its one root when that is a
 *  childless block whose text is blank (JavaScript `trim`), else null. A body
 *  with no blocks is shown as such a bullet (`ensureEmptyBlock`, the one
 *  seeder), so saving drops it and writes no body: a page that exists only for
 *  its properties keeps its file as it was. The one answer for the save, the
 *  host echo comparison and the day move's destination. O(1). */
export function lonePlaceholder(rootIds: readonly string[]): string | null {
  const only = rootIds.length === 1 ? doc.byId[rootIds[0]] : undefined;
  return only && !only.children.length && only.raw.trim() === "" ? only.id : null;
}

/** Where a page's title is read from: what stands above the blocks, else (`block`) a first block of properties alone. */
interface TitleHeader { text: string; block: boolean }
const headerOf = (preBlock: string | null, first: string | undefined, format: Format): TitleHeader | null => {
  const block = !preBlock?.trim(), text = block ? first ?? "" : preBlock!;
  // A header without the word costs no parse.
  return /title/i.test(text) && (!block || (format === "md" && isPropertiesOnly(text))) ? { text, block } : null;
};
const titleIn = (header: TitleHeader | null, format: Format): string => header
  ? readPropertyValue(pagePropertyEntries(header.text, format).map((entry): [string, string] => [entry.key, entry.value]), "title") ?? "" : "";

/** The title the file of `dto`'s text has, "" for none, and the header its title lines stand in. */
export type FileTitle = { readonly title: string; readonly header: TitleHeader | null };
export function fileTitle({ pre_block, blocks, format = "md" }: PageDto): FileTitle {
  const header = headerOf(pre_block, blocks[0]?.raw, format);
  const has = header && pagePropertyEntries(header.text, format).some((entry) => /^title$/i.test(entry.key));
  return { title: titleIn(header, format), header: has ? header : null };
}

/** A title typed on a page that still has another name; `to` is "" once a title was taken away. `spelling`: the same
 *  name in other capitals. The rename gives the page the name (`typedTitle.ts`), and never a save. */
export interface TypedTitle { to: string; spelling: boolean }
function typedIn(p: ReadonlyFeedPage, to: string): TypedTitle | null {
  if (p.kind !== "page" || p.guide) return null;
  const spelling = !!to && pageIdentityKey(to) === pageIdentityKey(p.name);
  return to === (p.filed?.title ?? "") || to === p.name ? null : { to, spelling };
}
/** The loaded page's {@link TypedTitle}; undefined while its header is no text a save can send. O(header bytes). */
export function typedTitle(name: string): TypedTitle | null | undefined {
  const p = loadedPage(name), folded = p && foldMarkedPageHeader(p, true);
  return p && (folded ? typedIn(p, titleIn(headerOf(folded.preBlock, doc.byId[folded.rootIds[0]]?.raw, p.format), p.format)) : undefined);
}
/** The {@link TypedTitle} in `dto`, a text of its loaded page. O(header bytes). */
export function typedTitleOf(dto: PageDto): TypedTitle | null {
  const p = loadedPage(dto.name);
  return p ? typedIn(p, fileTitle(dto).title) : null;
}

/** The file of page `name` has the title lines of `dto`: a title that differs was typed here. A first title line that is
 *  empty or says the page's name is none of the file's: a save met it while a title was being typed. */
export function noteFileTitle(name: string, dto: PageDto): void {
  const at = doc.pages.findIndex((page) => page.name === name);
  if (at < 0) return;
  const filed = fileTitle(dto), was = doc.pages[at].filed;
  if (!was?.header && (!filed.title || filed.title === name)) return;
  if (filed.header?.text !== was?.header?.text || filed.header?.block !== was?.header?.block) setDoc("pages", at, "filed", filed);
}

/** `dto` with the title lines `from` has, all else as it is. A line of a first block goes back to that block while it
 *  is still one of properties. O(header bytes). */
export function withTitleOf(dto: PageDto, from: FileTitle): PageDto {
  const format = dto.format ?? "md", first = dto.blocks[0], had = headerOf(dto.pre_block, first?.raw, format);
  const inBlock = had ? had.block : !!from.header?.block && !dto.pre_block?.trim() && !!first && (!first.raw.trim() || isPropertiesOnly(first.raw));
  const text = withTitleLines((inBlock ? first.raw : dto.pre_block) ?? "", from.header?.text ?? "", format);
  return inBlock ? { ...dto, blocks: [{ ...first, raw: text }, ...dto.blocks.slice(1)] } : { ...dto, pre_block: text || null };
}

/** What a save sends for `dto`, a text of its loaded page: while a title is typed that is not yet the page's name,
 *  the title lines are the file's. The one place where the file's text and the page's differ. O(header bytes). */
export function textForFile(dto: PageDto): PageDto {
  const typed = typedTitleOf(dto);
  return typed && !typed.spelling ? withTitleOf(dto, loadedPage(dto.name)!.filed ?? { title: "", header: null }) : dto;
}

/** Project one loaded page for guarded save. Cost: O(blocks and
 * text bytes of this page). Ordinary loaded blocks with unchanged raw keep it exactly;
 * edited ones get OG's trailing-space trim (which retains a bare list marker's
 * final space). A page-header root is folded into pre_block with terminal
 * newlines removed, and a lone empty placeholder is omitted. Returns null for
 * an absent page or invalid page-header draft; the save caller leaves an
 * invalid draft dirty for retry. The text is the page's as typed; what the file
 * gets of it is `textForFile`. Reads only the in-memory document. */
export function pageToDto(pageName: string): PageDto | null {
  return projectPage(pageName)?.dto ?? null;
}

/** `pageToDto` with the root it folded into the pre-block, if any: for
 *  the host to identify that root in the sent text. */
export function projectPage(pageName: string): { dto: PageDto; fold: Fold | null } | null {
  const p = loadedPage(pageName);
  if (!p) return null;
  const folded = foldMarkedPageHeader(p, true);
  if (!folded) return null;
  const { rootIds, preBlock, fold } = folded;
  const blocks = (lonePlaceholder(rootIds) ? [] : rootIds).map(toDto);
  return { fold, dto: {
    name: p.name,
    kind: p.kind,
    title: p.title,
    pre_block: preBlock,
    blocks,
    format: p.format,
    guide: p.guide,
    read_only: p.readOnly,
  } };
}

// ---------------------------------------------------------------------------
// Virtual-guide resolution
//
// The in-app Guide is virtual — its pages live only in this store, never on
// disk — so the backend `((uuid))` / `{{embed [[page]]}}` resolvers (which scan
// the on-disk graph) can't see them. These fall back to the LOADED guide pages
// and are consulted ONLY on a backend miss, so a real-graph ref/embed always
// prefers the disk resolver and these never shadow it.
// ---------------------------------------------------------------------------

/** The block id (`id:: <uuid>` trailer) a guide node exposes to `((uuid))`
 *  references — matching the backend, which keys a block by its persisted id::. */
function guideBlockDurableId(raw: string): string | null {
  return existingBlockId(raw, "md");
}

function findGuideNode(ids: string[], uuid: string): string | null {
  for (const id of ids) {
    const n = doc.byId[id];
    if (!n) continue;
    if (id === uuid || guideBlockDurableId(n.raw) === uuid) return id;
    const child = findGuideNode(n.children, uuid);
    if (child) return child;
  }
  return null;
}

/** Resolve a `((uuid))` block reference / block embed against the loaded guide
 *  pages. Returns null for any id not owned by a loaded guide page, so real
 *  refs fall through to the backend/disk resolver unchanged. */
export function resolveGuideBlockRef(uuid: string): RefGroup | null {
  for (const p of doc.pages) {
    if (!p.guide) continue;
    const hit = findGuideNode(p.roots, uuid);
    if (hit) return { page: p.name, kind: p.kind, blocks: [toDto(hit)], readAt: pageClock() };
  }
  return null;
}

/** Serialize a loaded guide page (matched by its bare title, e.g.
 *  "Features/Tips & shortcuts") to a PageDto for in-app `{{embed [[page]]}}` —
 *  the embed macro carries no source context to remap the name, so we match on
 *  title. Null for non-guide/unloaded titles → the backend/disk path wins. */
export function resolveGuidePageDto(title: string): PageDto & { readAt: number } | null {
  const p = doc.pages.find((x) => x.guide && x.title === title);
  const dto = p && pageToDto(p.name);
  return dto ? { ...dto, readAt: pageClock() } : null;
}
