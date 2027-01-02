// Folding and opening, by an arrow, a guide line or a command, and whether that goes into the file or is only for looking (W11).
import type { BlockId, Caret, Folding, Row, What } from "../../channel";
import type { Glass, RowOf } from "../glass";
import type { Window } from "../window";
import type { Aims } from "./aims";
import type { Doing } from "./doing";
import type { Stand } from "./stand";

export class Folds {
  private readonly window: Window;
  private readonly stand: Stand;
  private readonly aims: Aims;
  private readonly glass: () => Glass;
  private readonly does: Doing;

  constructor(window: Window, stand: Stand, aims: Aims, glass: () => Glass, does: Doing) {
    this.window = window;
    this.stand = stand;
    this.aims = aims;
    this.glass = glass;
    this.does = does;
  }

  /** Folds or opens the block of this row, as a press on its arrow does. False: it has nothing under it. */
  fold(at: { readonly section: number; readonly block: BlockId }): boolean {
    const row = this.window.rows(this.window.within(at.section)).find((r: Row) => r.block === at.block && r.section === at.section);
    const { section, block } = row?.holder ?? at;
    const page = this.window.pageOf(section)?.page;
    if (!row?.has_children || page === undefined) return false;
    if (this.isRoot(section, block)) return true; // always open (W11)
    const [shut, open] = row.folded ? [[], [block]] : [[block], []];
    this.folds({ Fold: { page, shut, open } }, section, at);
    return true;
  }

  /** By a guide line: all under its block, also what that embeds. */
  foldUnder({ section, block }: Caret): boolean {
    const rows = this.window.rows(this.window.within(section));
    const at = rows.findIndex((r) => r.section === section && r.block === block);
    const { depth, holder } = rows[at]!;
    const end = rows.findIndex((r, i) => i > at && r.depth <= depth);
    const own = [{ section, block }, ...(holder ? [holder] : [])];
    const inside = rows.slice(at + 1, end < 0 ? rows.length : end).filter((r) => r.depth === depth + 1 && !own.some((o) => o.section === r.section));
    const embedded = [...new Set(inside.map((r) => r.section))];
    const all = [
      ...own.map((o) => [o.section, this.aims.folding(o.section, [o.block], "Under")] as const),
      ...embedded.map((s) => [s, this.aims.folding(s, [], { Depth: null }) ?? this.aims.folding(s, [], "ShutAll")] as const),
    ];
    const opens = all.filter(([, what]) => what && "Fold" in what && what.Fold.open.length > 0);
    for (const [s, what] of opens.length ? opens : all) if (what) this.folds(what, s, { section, block });
    return true;
  }

  /** Folds or opens all of the page with the cursor, or of the first one; false: nothing would change. */
  foldPage(how: Folding): boolean {
    this.glass().settle();
    const at = this.glass().target.section;
    const section = at === null ? this.stand.roots[0]?.section : this.window.within(at);
    const what = section === undefined ? null : this.aims.folding(section, [], how);
    if (section === undefined || !what) return false;
    this.folds(what, section);
    return true;
  }

  /** Only for looking it is done at once. */
  folds(what: What, section: number, sees: "cursorIfMoved" | RowOf = "cursorIfMoved"): void {
    if (this.isForLooking(what, section)) this.does.wishes(what, section, sees);
    else this.does.inItsTurn({ wish: what, section, sees });
  }

  /** In a list of what is found, and on a page that can only be read, folding is only for looking (W11); what a page has put
   *  into a foot to be read there (`Part.asks`) keeps its folds, as it does on that page. */
  isForLooking(what: What, section: number): boolean {
    return "Fold" in what && (!this.stand.isAsked({ section }) || !!this.window.pageOf(section)?.read_only);
  }

  private isRoot(section: number, block: BlockId): boolean {
    return this.stand.roots.some((s) => s.section === section && s.isZoomed) && this.window.near.way(section).at(-1)?.block === block;
  }
}
