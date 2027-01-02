// What the shell has been told of a column: which pages it shows, or which block, which rows on the screen hold a query, and the grids. It answers by
// putting something under them (`Column.foot`), so nothing is told before the pages themselves stand on the screen.
import type { GivenId, Grid, PageId, PageName, QueryRow } from "../../channel";
import type { Column } from "../column";
import type { Glass } from "../glass";
import type { Window } from "../window";
import { keyOf, type Stand } from "./stand";

/** A page that a column was given to show. */
export interface GivenPage {
  readonly section: number;
  readonly page: PageId;
  readonly name: PageName;
}
/** The block that a column shows by itself; `id`: null, as it has none. */
export interface Alone {
  readonly section: number;
  readonly id: GivenId | null;
}

export interface ToldThere {
  /** The pages it was given, once they have come. */
  readonly given: readonly GivenPage[];
  /** Or the block of which alone it shows a page. */
  readonly alone: Alone | null;
  /** The rows with a query that have been on the screen or near it since they are there. */
  readonly queries: readonly QueryRow[];
  /** The blocks that show what is under them as a grid. */
  readonly grids: readonly Grid[];
  /** The row of a query he is on, or the one under which he is in an answer. */
  queryHere(): QueryRow | null;
  /** From now on this one is changed from beside its text, so it is told at once, also with the cursor in its row. */
  changedBeside(row: QueryRow, isSo?: boolean): void;
}

export class Told implements ToldThere {
  private readonly window: Window;
  private readonly stand: Stand;
  /** For whom it is told; not asked anything here. */
  private readonly column: Column;
  private readonly glass: () => Glass;
  given: readonly GivenPage[] = [];
  alone: Alone | null = null;
  queries: readonly QueryRow[] = [];
  grids: readonly Grid[] = [];
  /** The pages are not on the screen yet. */
  isEarly = false;
  private readonly seen = new Set<string>();
  private readonly besides = new Set<string>();

  constructor(window: Window, stand: Stand, column: Column, glass: () => Glass) {
    this.window = window;
    this.stand = stand;
    this.column = column;
    this.glass = glass;
  }

  queryHere(): QueryRow | null {
    const { section, blocks, caret } = this.glass().target;
    if (section === null) return null;
    const under = this.stand.under(section);
    const at = under !== null && typeof under !== "number" ? under : { section, block: caret?.block ?? blocks[0] };
    return this.queries.find((q) => q.section === at.section && q.block === at.block) ?? null;
  }
  changedBeside(row: QueryRow, isSo = true): void {
    if (isSo) this.besides.add(keyOf(row));
    else this.besides.delete(keyOf(row));
  }

  /** Something else is shown from now on. */
  forgets(): void {
    this.isEarly = true;
    if (this.given.length || this.alone !== null) {
      [this.given, this.alone] = [[], null];
      this.window.around.given(this.column);
    }
    if (this.grids.length) {
      this.grids = [];
      this.window.around.grids(this.column);
    }
    if (!this.queries.length) return;
    this.queries = [];
    this.window.around.queries(this.column);
  }
  private get isToWait(): boolean {
    return this.window.isGone || (this.isEarly && this.stand.roots.length > 0);
  }

  tellsPages(): void {
    if (this.isToWait) return;
    const given = this.stand.roots.flatMap(({ section, isZoomed }) => {
      const page = this.window.pageOf(section);
      return page && !page.waiting && !isZoomed ? [{ section, page: page.page, name: page.name }] : [];
    });
    const zoomed = this.stand.roots.find((s) => s.isZoomed);
    const block = zoomed && !this.window.pageOf(zoomed.section)?.waiting ? this.stand.zoomed() : null;
    const alone = zoomed && block ? { section: zoomed.section, id: block.id } : null;
    if (JSON.stringify([given, alone]) === JSON.stringify([this.given, this.alone])) return;
    [this.given, this.alone] = [given, alone];
    this.window.around.given(this.column);
  }

  /** What stood under a block as an answer or as a grid is told off before the other is told. */
  tellsBoxes(): void {
    if (this.isToWait) return;
    const grids = this.stand.all.flatMap((section) => this.window.near.grids(section));
    const old = this.grids;
    const isSame = JSON.stringify(grids) === JSON.stringify(old);
    this.grids = grids;
    this.tellsQueries(new Set(old.map(keyOf)));
    if (!isSame) this.window.around.grids(this.column);
  }
  /** A row that one writes in still has the query that it had before; not that of `wereGrids`, which had none. */
  private tellsQueries(wereGrids: ReadonlySet<string>): void {
    const there = this.stand.all.flatMap((section) => this.window.near.queries(section));
    if (!there.length && !this.queries.length) return;
    const { caret } = this.glass().target;
    const old = new Map(this.queries.map((q) => [keyOf(q), q]));
    for (const row of this.glass().onScreen()) this.seen.add(keyOf(row));
    const has = new Set(there.map(keyOf));
    for (const row of this.seen) if (!has.has(row)) this.seen.delete(row);
    const now = there.flatMap((row) => {
      const key = keyOf(row);
      const isWritten = row.query.language !== "Under" && !this.besides.has(key) && !wereGrids.has(key) && !!caret && keyOf(caret) === key;
      const before = isWritten ? old.get(key) : row;
      return before && this.seen.has(key) ? [{ ...before, folded: row.folded }] : []; // the fold is no letter one is writing
    });
    if (JSON.stringify(now) === JSON.stringify(this.queries)) return;
    this.queries = now;
    this.window.around.queries(this.column);
  }
}
