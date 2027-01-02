// What a tab, a parked page and a row of the side bar are called, and which of them are the same.
import type { About, PageName, Search, Show, Zoomed } from "../channel";
import { say, sayList, sayNumber } from "../speech";
import { nameKey, pageName, said } from "../surface";
import { isKnown, views } from "./views";

export const nameOfBlock = (words: string): string => words || say("block.empty");

export const viewOf = (show: Show): { readonly name: string; readonly about: About | null } | null => (typeof show !== "string" && "View" in show ? show.View : null);

export function nameOfShow(show: Show): string {
  if (show === "Journal") return say("place.journals");
  if ("View" in show) return nameOfView(show.View);
  return "Page" in show ? said(show.Page) : nameOfBlock(show.Block.words);
}
/** One that isn't known is called as it is written, and by what it is about. */
function nameOfView({ name, about }: NonNullable<ReturnType<typeof viewOf>>): string {
  if (isKnown(name)) return views[name].title?.(about) ?? say(`view.${name}`);
  return about && isShown(about) ? say("text.labelled", { label: name, value: nameOfShow(about) }) : name;
}

/** It is a page or a block, as a place of its own is. */
const isShown = (about: About): about is Extract<Show, About> => "Page" in about || "Block" in about;

/** null: not one page as a whole, but the journal, a view or a block. */
export const wholePage = (show: Show): PageName | null => (typeof show !== "string" && "Page" in show ? show.Page : null);

/** The page on which that stands which a column shows; null: it is not one page, or no column. */
export function pageOfShow(show: Show): PageName | null {
  if (typeof show === "string" || "View" in show) return null;
  return "Page" in show ? show.Page : show.Block.page;
}

/** For `data-page` at its name: that of the page whose icon it bears. */
export function iconOfShow(show: Show): string | undefined {
  const page = pageOfShow(show);
  return page === null ? undefined : said(page);
}

/** The same under the name its page has now. */
export function renamedIn(show: Show, newName: (page: PageName) => PageName | undefined, inSearch: (search: Search) => Search): Show {
  if (typeof show === "string") return show;
  if ("View" in show) {
    const { name, about } = show.View;
    if (about && "Search" in about) {
      const { here } = about.Search;
      return { View: { name, about: { Search: { ...inSearch(about.Search), here: here && (newName(here) ?? here) } } } };
    }
    return about && isShown(about) ? { View: { name, about: renamedIn(about, newName, inSearch) as About } } : show;
  }
  const name = newName("Page" in show ? show.Page : show.Block.page);
  if (name === undefined) return show;
  return "Page" in show ? { Page: name } : { Block: { ...show.Block, page: name } };
}

/** What a view keeps, if it is written as `key=value`: a value whose key begins so is the name of a page, and follows too. */
export const OF_PAGE = "page ";
export function keptRenamed(kept: string, newName: (page: PageName) => PageName | undefined): string {
  const all = [...new URLSearchParams(kept)];
  const now = all.map(([key, value]): [string, string] => [key, key.startsWith(OF_PAGE) ? said(newName(pageName(value)) ?? pageName(value)) : value]);
  return now.some(([, value], i) => value !== all[i]![1]) ? String(new URLSearchParams(now)) : kept;
}

export const isSamePage = (a: PageName, b: PageName): boolean => nameKey(a) === nameKey(b);
const isSameBlock = (a: Zoomed, b: Zoomed): boolean =>
  a.block !== null && b.block !== null ? a.block === b.block : isSamePage(a.page, b.page) && a.nth === b.nth && a.print === b.print;

export function isSame(a: Show, b: Show): boolean {
  if (typeof a === "string" || typeof b === "string") return a === b;
  if ("View" in a) return "View" in b && a.View.name === b.View.name && isSameAbout(a.View.about, b.View.about);
  if ("Block" in a) return "Block" in b && isSameBlock(a.Block, b.Block);
  return "Page" in b && isSamePage(a.Page, b.Page);
}
function isSameAbout(a: About | null, b: About | null): boolean {
  if (!a || !b) return a === b;
  return isShown(a) && isShown(b) ? isSame(a, b) : JSON.stringify(a) === JSON.stringify(b);
}

/** "Pine (pages∕Tx.md)": what a page is called while another file has its name. That is only shown: soon it may lead nowhere, so
 *  nothing of Tine's writes it into a text or a setting (Q-second-file). The slash in it is none that one types. */
const withFile = /^(.+?) \([^()]*\u2215.*\)$/su;
export const isOnlyShown = (page: PageName): boolean => withFile.test(said(page));
/** What the page itself says it is called. */
export const ownName = (page: PageName): string => withFile.exec(said(page))?.[1] ?? said(page);

/** So many are named in a sentence. */
const NAMED = 10;
/** Names of pages in a sentence, but not hundreds. */
export const some = (names: readonly PageName[]): string => few(names.map(said));

export function few(words: readonly string[]): string {
  const more = words.length - NAMED;
  return sayList(words.slice(0, NAMED)) + (more > 0 ? ` (+${sayNumber(more)})` : "");
}
