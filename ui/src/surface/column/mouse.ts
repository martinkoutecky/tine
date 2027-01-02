// What a press of the mouse does, by what stands there: an arrow, a bullet, a date, a picture, a link; also for a menu, and when the mouse
// goes away with it. Which of these lies under the mouse, `glass` says. Most open a box of the shell, and are told to it with their aim.
import type { Caret, DateKind, Holding, PageName } from "../../channel";
import type { Column } from "../column";
import { drag } from "../dragging";
import type { Glass, OnPicture, Point, Pressed, Mouse as Pressable } from "../glass";
import type { Window } from "../window";
import type { Aims } from "./aims";
import type { Doing } from "./doing";
import type { Folds } from "./folds";
import { type InRow, leadsTo } from "./in-row";

export class Mouse implements Pressable {
  private readonly window: Window;
  private readonly inRow: InRow;
  private readonly aims: Aims;
  private readonly folds: Folds;
  /** Where it was pressed, for the shell; not asked anything here. */
  private readonly column: Column;
  private readonly glass: () => Glass;
  private readonly does: Doing;

  constructor(window: Window, inRow: InRow, aims: Aims, folds: Folds, column: Column, glass: () => Glass, does: Doing) {
    this.window = window;
    this.inRow = inRow;
    this.aims = aims;
    this.folds = folds;
    this.column = column;
    this.glass = glass;
    this.does = does;
  }

  press(on: Pressed, by: MouseEvent): boolean {
    if ("arrow" in on) return this.folds.fold(on.arrow);
    if ("beside" in on) {
      const does = this.besides[on.what];
      if (by.button === 0) does?.(on.beside, by);
      return !!does;
    }
    if ("picture" in on) {
      const aim = this.aims.aimAtPicture(on.picture);
      if (aim) this.window.around.large(this.column, aim);
      return true;
    }
    if ("bullet" in on) {
      this.window.around.open(this.column, on.bullet, by);
      return true;
    }
    if ("guide" in on) return this.folds.foldUnder(on.guide);
    if ("tick" in on) return this.tick(on.tick);
    const { mark, at } = on;
    const plain = by.button === 0 && !by.ctrlKey && !by.metaKey && !by.shiftKey;
    if (mark === "Language") return plain && !this.glass().isWhole(at) && this.pressCode(at, by);
    const isWritten = this.glass().target.caret?.block === at.block && !this.window.pageOf(at.section)?.read_only;
    if (typeof mark === "string" || (plain && isWritten)) return false; // where one writes, a click puts the cursor
    if ("State" in mark) return plain && this.aims.aimAt(at.section, [at.block]) !== null && this.onClick(by, () => this.switchState(at));
    if ("Check" in mark) return plain && this.inRow.boxAt(at) !== null && this.onClick(by, () => this.tickBox(at));
    if ("Priority" in mark) return plain && this.pressPriority(at, by);
    if ("Date" in mark) return plain && this.pressDate(at, mark.Date.which);
    const link = leadsTo(mark);
    if (link) this.window.around.follow(link, by);
    return link !== null;
  }

  private tickBox(at: Caret): void {
    const part = this.inRow.boxAt(at);
    if (part) this.does.inItsTurn({ wish: { Check: { letters: part.letters } }, section: at.section, sees: "stays" });
  }

  menuOfPicture(on: OnPicture, at: Point): void {
    const aim = this.aims.aimAtPicture(on);
    if (aim) this.window.around.menuOfPicture(this.column, aim, at);
  }

  resize({ at, to }: OnPicture, width: number): void {
    const part = this.window.near.part(at, to);
    if (part) this.does.inItsTurn({ wish: { Resize: { letters: part.letters, width } }, section: at.section, sees: "stays" });
  }

  private pressCode(at: Caret, by: MouseEvent): boolean {
    const code = this.window.near.code_at(at);
    const aim = code && this.aims.aimAt(at.section, [at.block], { code });
    if (aim) this.window.around.code(this.column, aim, by);
    return aim !== null;
  }

  private switchState({ section, block }: Caret): void {
    const aim = this.aims.aimAt(section, [block]);
    if (aim) this.does.act({ what: (on) => on && { Switch: { page: on.page, block } }, goesByWords: true }, aim);
  }

  /** Done, or open again. */
  private tick({ section, block }: Caret): boolean {
    const aim = this.aims.aimAt(section, [block]);
    return aim !== null && this.does.act({ what: (on) => on && { Tick: { page: on.page, block } }, goesByWords: true }, aim);
  }

  private pressDate({ section, block }: Caret, which: DateKind): boolean {
    const date = this.inRow.dateMark({ section, block }, which);
    const aim = this.aims.aimAt(section, [block]);
    if (!aim || !date) return false;
    this.window.around.date(this.column, aim, which, this.glass().boxOf({ section, block, at: date.from }, date.to));
    return true;
  }

  /** What a press does on that which stands beside the words, by its kind. Of one that is not here it is a press on the row; on the others the
   *  cursor never goes there, also where nothing can be done. */
  private readonly besides: { readonly [what: string]: ((at: Caret, by: MouseEvent) => void) | undefined } = {
    Code: (at, by) => void this.pressCode(at, by),
    Referred: (at) => this.pressReferred(at),
    Worked: (at) => this.pressWorked(at),
  };

  private pressWorked({ section, block }: Caret): void {
    const aim = this.aims.aimAt(section, [block]);
    if (aim) this.window.around.worked(this.column, aim);
  }

  private pressReferred({ section, block }: Caret): void {
    const id = this.inRow.idOf({ section, block });
    const at = this.glass().boxOf({ section, block, at: 0 }, 0);
    if (id) this.window.around.referred(this.column, { section, block }, id, at);
  }

  private pressPriority({ section, block }: Caret, by: MouseEvent): boolean {
    const aim = this.aims.aimAt(section, [block]);
    if (aim) this.window.around.priority(this.column, aim, by);
    return aim !== null;
  }

  /** What a click writes is not written when one pulls from there. */
  private onClick(by: MouseEvent, does: () => void): true {
    this.glass().onClick(by, does);
    return true;
  }

  drag(what: Holding, button: number, now: MouseEvent): void {
    const blocks = this.aims.heldBy(what);
    drag(blocks, button, now, (at) => this.window.columnAt(at), (lands, isReference) => {
      const [from, to] = [this.window.pageOf(what.section)?.page, this.window.pageOf(lands.section)?.page];
      if (from !== undefined && to !== undefined) this.does.inItsTurn({ lands, of: { section: what.section, page: from, blocks }, to, isReference });
    });
  }

  menu(of: Holding, at: Point): void {
    const aim = this.aims.aimAt(of.section, this.aims.heldBy(of));
    if (aim) this.window.around.menu(this.column, aim, at);
  }

  menuOfPage(name: PageName, by: MouseEvent): void {
    this.window.around.menuOfPage(name, by);
  }

  menuOfReference(at: Caret, by: Point): void {
    const reference = this.inRow.referenceAt(at);
    if (reference) this.window.around.menuOfReference(this.column, reference, by);
  }

  menuInText(at: Point): void {
    this.window.around.menuInText(this.column, at);
  }
}
