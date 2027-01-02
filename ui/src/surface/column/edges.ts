// How one goes by keys from the text into a box among its rows and out of it again: a grid asks it of the column it stands in, and of those in
// its cells. Nothing here knows of grids.
import type { BlockId, Caret, PageId, Row } from "../../channel";
import type { Glass, Way } from "../glass";
import type { Window } from "../window";
import type { Stand } from "./stand";
import type { Whereabouts } from "./where";

export class Edges {
  private readonly window: Window;
  private readonly stand: Stand;
  private readonly where: Whereabouts;
  private readonly glass: () => Glass;
  /** The keys are the column's from now on. */
  private readonly takesKeys: () => void;

  constructor(window: Window, stand: Stand, where: Whereabouts, glass: () => Glass, takesKeys: () => void) {
    this.window = window;
    this.stand = stand;
    this.where = where;
    this.glass = glass;
    this.takesKeys = takesKeys;
  }

  get caret(): Caret | null {
    return this.glass().target.caret;
  }
  /** Where an arrow that way leads from the cursor: to another row, or nowhere, as there is none. null: it stays in its row. */
  leads(way: Way): "toRow" | "nowhere" | null {
    return this.glass().arrowLeads(way);
  }
  /** The row above or below that of this block, without what stands under it in a box. */
  beside(section: number, block: BlockId, isBelow: boolean): Row | null {
    const rows = this.window.rows(this.window.within(section));
    return rows[rows.findIndex((r) => r.section === section && r.block === block) + (isBelow ? 1 : -1)] ?? null;
  }

  /** The cursor goes to this end of a row, and the keys with it. False: there is no such row. */
  goesTo(page: PageId, block: BlockId, isBehind: boolean): boolean {
    return this.goes(this.where.goToNumber({ block, at: isBehind ? Infinity : 0 }, page, null));
  }
  /** To the beginning of all that stands here, or behind it. */
  goesInto(isBehind: boolean): boolean {
    const row = this.rows.at(isBehind ? -1 : 0);
    return row !== undefined && this.goesTo(this.page!, row.block, isBehind);
  }
  /** The first row is selected with all its words, and what is typed next stands instead of them. */
  selectsFirst(): boolean {
    const [row] = this.rows;
    return row !== undefined && this.goes(this.where.goToNumber({ block: row.block, at: row.text.length }, this.page!, 0));
  }

  private goes(stands: boolean): boolean {
    if (!stands) return false;
    this.takesKeys();
    this.glass().focus();
    return true;
  }
  private get page(): PageId | undefined {
    return this.stand.roots[0]?.page;
  }
  private get rows(): readonly Row[] {
    return this.stand.roots.flatMap(({ section }) => this.window.rows(section));
  }
}
