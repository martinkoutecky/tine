// The favourites (chapter 07): a list in the graph's settings, as Logseq has it, or the outline of a page that arranges them.
// Which of the two it is, only this file knows; what changes them is a wish, and what is drawn is what the core says.
import { type Accessor, createMemo, untrack } from "solid-js";
import type { BlockId, Core, Kept, Name, Outline, OutlineRow, PageId, PageName, Settings, What } from "../channel";
import { nameKey, pageName } from "../surface";
import type { Frame } from "./frame";
import { answerTo, livesOn, once } from "./leading";
import { isSamePage } from "./names";

export interface Favourite {
  readonly is: Kept;
  readonly depth: number;
  /** Its block on the page that arranges them. */
  readonly line: OutlineRow | null;
  /** Its page was deleted and its name stands nowhere any more: it is not shown, and comes back with the page. */
  readonly isGone: boolean;
}
export interface Favourites {
  /** The page that arranges them. */
  readonly page: PageId | null;
  readonly rows: readonly Favourite[];
  /** The settings name a page, and nobody can say yet what is on it. */
  readonly isAwaited: boolean;
}
/** Where one is put: before or behind another, or into a heading. */
export interface Landing {
  readonly at: number;
  readonly how: "before" | "behind" | "into";
}

/** With copies: the settings change in place, and who has taken a row means what it was. */
const listed = (kept: readonly Kept[]): readonly Favourite[] => kept.map((is) => ({ is: { ...is }, depth: 0, line: null, isGone: false }));
const arranged = (outline: Outline): readonly Favourite[] => outline.rows.filter(({ is }) => !("Heading" in is) || is.Heading).map((line) => ({ is: line.is, depth: line.depth, line, isGone: false }));

export function favouritesOf(core: Core, settings: Settings): Accessor<Favourites> {
  const page = (): PageName | null => settings.favorites_page;
  const answer = answerTo(core, () => (page() === null ? null : { asks: { Outline: { Named: page()! } }, most: 0 }));
  return createMemo(() => {
    const now = page() === null ? null : answer();
    const outline = now && "Outline" in now.rows ? now.rows.Outline : null;
    if (outline?.page) return { page: outline.page, rows: arranged(outline), isAwaited: false };
    const isAwaited = page() !== null && now?.whole !== "Yes";
    return { page: null, rows: isAwaited ? [] : listed(settings.favorites), isAwaited };
  });
}

/** With those marked that are gone. What he wrote on a page of his own shows as it stands there, and so does a name he has just made a favourite. */
export function withGone(favourites: Accessor<Favourites>, pageOf: (name: PageName) => Name | undefined): Accessor<Favourites> {
  const names = (): readonly PageName[] => favourites().rows.flatMap(({ is }) => ("Page" in is ? [is.Page] : []));
  const lived = new Set(untrack(names).map(nameKey));
  return createMemo(() => {
    const now = favourites();
    if (now.page) return now;
    for (const name of names()) if (pageOf(name) && livesOn(pageOf(name))) lived.add(nameKey(name));
    return { ...now, rows: now.rows.map((row) => ({ ...row, isGone: "Page" in row.is && lived.has(nameKey(row.is.Page)) && !livesOn(pageOf(row.is.Page)) })) };
  });
}

const wish = (frame: Frame, what: What): void => void frame.window.wish(what, "Nothing", null, null);

/** At the end. */
export function keep(frame: Frame, all: readonly Kept[]): Promise<boolean> {
  const { page } = frame.favourites();
  return page ? frame.window.accept({ Keep: { page, kept: [...all] } }) : frame.set({ Favorites: [...frame.settings.favorites, ...all] });
}

/** What stood under a heading stays. */
export function keepNoMore(frame: Frame, those: readonly Favourite[]): void {
  const { page, rows } = frame.favourites();
  if (page) those.forEach(({ line }) => line && wish(frame, { TakeOut: { page: page, block: { block: line.block, print: line.print } } }));
  else frame.set({ Favorites: rows.filter((row) => !those.includes(row)).map(({ is }) => is) });
}

export function foldHeading(frame: Frame, { line }: Favourite): void {
  const { page } = frame.favourites();
  const [shut, open] = line?.folded ? [[], [line.block]] : [line ? [line.block] : [], []];
  if (page && line) wish(frame, { Fold: { page, shut, open } });
}

/** Where the part ends that stands under this one. */
const endOf = (rows: readonly Favourite[], at: number): number => {
  const end = rows.findIndex((row, i) => i > at && row.depth <= rows[at]!.depth);
  return end < 0 ? rows.length : end;
};

/** Can it go there? Not into itself. */
export function canLand(rows: readonly Favourite[], taken: Favourite, to: Landing): boolean {
  const from = placeOf(rows, taken);
  return from >= 0 && (to.at < from || to.at >= endOf(rows, from));
}

/** Where it is now: the list may have changed since somebody took it. Less than 0: it is gone. */
const placeOf = (rows: readonly Favourite[], taken: Favourite): number =>
  rows.findIndex(({ is, line }) => (taken.line ? line?.block === taken.line.block : JSON.stringify(is) === JSON.stringify(taken.is)));

export function put(frame: Frame, taken: Favourite, { at, how }: Landing): void {
  const { page, rows } = frame.favourites();
  const moved = rows[placeOf(rows, taken)];
  if (!moved) return;
  if (!page) {
    const others = rows.filter((row) => row !== moved);
    others.splice(others.indexOf(rows[at]!) + (how === "before" ? 0 : 1), 0, moved);
    return void frame.set({ Favorites: others.map(({ is }) => is) });
  }
  const own = rows[at]!;
  const parent = how === "into" ? at : lastWhere(rows, (row, i) => i < at && row.depth < own.depth);
  const [under, depth] = parent < 0 ? [null, 0] : [rows[parent]!.line!.block, rows[parent]!.depth + 1];
  const end = how === "into" ? endOf(rows, at) : at;
  // those that stand before the place, beside it
  const beside = rows.filter((row, i) => i > parent && i < end && row.depth === depth && row !== moved);
  const after: BlockId | null = how === "behind" ? own.line!.block : (beside.at(-1)?.line!.block ?? null);
  wish(frame, { Move: { page: page, blocks: [moved.line!.block], to: { page: page, under, after } } });
}

const lastWhere = (rows: readonly Favourite[], is: (row: Favourite, i: number) => boolean): number => rows.reduce((last, row, i) => (is(row, i) ? i : last), -1);

/** What Logseq gets: the pages in their order, and the ids that stood there already (07). */
export const forLogseq = (frame: Frame): Kept[] => [...frame.favourites().rows.map(({ is }) => is).filter((is) => "Page" in is), ...frame.settings.favorites.filter((is) => "Block" in is)];

/** A page called so, or so with a number, that nobody has yet; null: it can't be told now, and why is told. */
export async function freePage(frame: Frame, first: string, place: AbortSignal): Promise<{ readonly name: PageName; readonly page: PageId } | null> {
  const free = Array.from({ length: 50 }, (_, i) => pageName(i ? `${first} ${i + 1}` : first));
  const answer = await once(frame.core, { Named: { names: free } }, free.length, place);
  if (!answer) throw new Error();
  const taken = "Names" in answer.rows ? answer.rows.Names : [];
  const name = free.find((n) => taken.some((t) => isSamePage(t.name, n) && t.page === null));
  const page = name && (await frame.window.standing(name, place))?.page;
  return name && page ? { name, page } : null;
}

/** Makes the page that arranges them from now on, with what is kept now and this heading. Its name; null: it can't be made now, and why is told. */
export async function arrangeByPage(frame: Frame, first: string, heading: string | null): Promise<PageName | null> {
  const free = await freePage(frame, first, frame.signal);
  if (!free) return null;
  const { name, page } = free;
  const all: readonly Kept[] = [...frame.favourites().rows.map((row) => row.is), ...(heading === null ? [] : [{ Heading: heading }])];
  return (await frame.window.accept({ Keep: { page, kept: [...all] } })) && (await frame.set({ FavoritesPage: name })) ? name : null;
}
