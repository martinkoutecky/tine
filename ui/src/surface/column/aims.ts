// What a command means: what it would act on where one is, in what a menu was opened for, or at a place that was pressed; and what it may
// ask before it says what it would do. Nothing is changed here.
import type { BlockId, Day, Expects, Folding, Holding, PageId, Row, Seen, UndoWhich, What, ReadOnly } from "../../channel";
import type { Act, Aim, On, Seeing } from "../act";
import type { Glass, OnPicture } from "../glass";
import type { Reference } from "../later";
import type { Window } from "../window";
import type { Found, InRow } from "./in-row";
import type { Stand } from "./stand";
import type { Whereabouts } from "./where";

export class Aims {
  private readonly window: Window;
  private readonly stand: Stand;
  private readonly inRow: InRow;
  private readonly where: Whereabouts;
  private readonly glass: () => Glass;
  /** The page with the cursor, else the topmost on the screen. */
  private readonly pageSeen: () => PageId | null;

  constructor(window: Window, stand: Stand, inRow: InRow, where: Whereabouts, glass: () => Glass, pageSeen: () => PageId | null) {
    this.window = window;
    this.stand = stand;
    this.inRow = inRow;
    this.where = where;
    this.glass = glass;
    this.pageSeen = pageSeen;
  }

  /** Why nothing can be written where he is; null: one can. */
  get readOnly(): ReadOnly | null {
    const section = this.glass().target.section ?? this.glass().standsIn;
    return section === null ? null : (this.window.pageOf(section)?.read_only ?? null);
  }

  /** What a command would act on now. A menu asks when it opens, and acts on that, whatever has happened since. */
  now(): Aim {
    return this.aimed(this.on(), this.on(true));
  }

  aimed(on: On | null, whole: On | null): Aim {
    const result = on && this.resultOf(on);
    return { on, whole, ...(result && { result }), words: on ? this.wordsOf(on) : "Nothing", seen: whole ? this.window.near.seen(whole.section, [...whole.blocks]) : [] };
  }

  private resultOf({ section, blocks, at, code }: On): string | null {
    if (blocks.length !== 1 || (at && !code)) return null;
    const block = blocks[0]!;
    const caret = this.glass().target.caret;
    const here = caret?.section === section && caret.block === block ? caret : null;
    let only: string | null = null;
    for (const { from, what } of this.inRow.slots({ section, block })) {
      if (!("Calculated" in what)) continue;
      const { beside } = what.Calculated;
      if (beside === "Nothing" || !("Result" in beside)) continue;
      if (here) {
        if (from >= here.at) return this.glass().textOf(here).slice(here.at, from).includes("\n") ? null : beside.Result;
      } else {
        if (only !== null) return null;
        only = beside.Result;
      }
    }
    return only;
  }

  /** `aim`: from when a menu was opened. */
  seeing(aim?: Aim): Seeing {
    const { near } = this.window;
    return {
      seen: (section, blocks) => (aim ? [...aim.seen] : near.seen(section, [...blocks])),
      pageSeen: this.pageSeen,
      hides: (section, blocks) => this.hides(section, blocks),
      undoes: (on) => this.undoes(on),
      signed: (section, blocks) => near.signed(section, [...blocks]),
      children: (section, blocks) => near.children(section, [...blocks]),
      folding: (section, blocks, how) => this.folding(section, blocks, how),
      dayBeside: (section, isBelow) => this.stand.dayBeside(section, isBelow),
      is_numbered: (block) => near.is_numbered(block),
      shape: (block) => near.shape(block),
    };
  }

  /** The last step; if the setting holds Undo to the page one is on, the last one there. null: one is on none. */
  private undoes(on: On | null): UndoWhich | null {
    if (!this.window.around.habits().undoesHere) return { page: null, step: null };
    const page = on?.page ?? this.pageSeen();
    return page === null ? null : { page, step: null };
  }

  /** The blocks for which a menu was opened are not gone: one is there, or none was; an empty row is a block only when something is done to it (W7). */
  hasStill({ on, seen }: Aim): boolean {
    const isOne = (all: readonly Seen[]): boolean => all.some((s) => on!.blocks.includes(s.block));
    return on === null || !isOne(seen) || isOne(this.window.near.seen(on.section, [...on.blocks]));
  }

  /** Would this do anything there? What would not is left out of a menu. */
  means(act: Act, aim: Aim): boolean {
    const on = act.ofWhole ? aim.whole : aim.on;
    return (!act.ofSeveral || (on?.blocks.length ?? 0) > 1) && act.what(on, this.seeing(aim)) !== null;
  }

  /** What this command would act on now, or in what was aimed at. */
  onFor(act: Act, aim?: Aim): On | null {
    return !aim ? this.on(act.ofWhole) : act.ofWhole ? aim.whole : aim.on;
  }

  /** At the cursor, or at the beginning of its first block; null: that is not on the screen. */
  boxOf({ on }: Aim): ReturnType<Glass["boxOf"]> {
    const block = on?.blocks[0];
    const at = on?.at ? this.window.near.place_of(on.at) : on && block !== undefined ? { section: on.section, block, at: 0 } : null;
    return at && this.glass().boxOf(at, at.at);
  }

  /** The day in whose journal this was aimed at, also from an embed or a reference shown there; null: that page is no day. */
  dayOf({ on }: Aim): Day | null {
    return on ? this.stand.dayAt(on.section) : null;
  }

  /**
   * The link the cursor stands in or at the edge of: the innermost, if one stands in the words of another. With blocks
   * selected all links in their own words, each target once: of what is under them none, of an embed those one sees in it.
   */
  links(): readonly Found[] {
    const { caret, section, blocks } = this.glass().target;
    if (section === null) return [];
    const rows = this.window.rows(this.window.within(section));
    if (caret) {
      const row = rows.find((r) => r.section === caret.section && r.block === caret.block);
      const at = (row ? this.inRow.linksIn(row) : []).filter((l) => l.from.at <= caret.at && caret.at <= l.to);
      return at.sort((a, b) => a.to - a.from.at - (b.to - b.from.at)).slice(0, 1);
    }
    const isSelected = (of: Pick<Row, "section" | "block">): boolean => of.section === section && blocks.includes(of.block);
    const all = rows.filter((r) => isSelected(r.holder ?? r)).flatMap((r) => this.inRow.linksIn(r).filter((l) => !this.inRow.isBox(l)));
    const leads = all.map((l) => JSON.stringify(l.link));
    return all.filter((_, i) => leads.indexOf(leads[i]!) === i);
  }

  /** The reference to a block at the cursor, or the only one in what is selected. */
  referenceHere(): Reference | null {
    const all = this.links().filter(({ link }) => "block" in link);
    return all.length === 1 ? this.inRow.referenceAt(all[0]!.from) : null;
  }

  /** Are some of them folded away here? */
  hides(section: number, blocks: readonly Seen[]): boolean {
    const drawn = new Set(this.window.rows(this.window.within(section)).flatMap((r) => (r.section === section ? [r.block] : [])));
    return blocks.some((s) => !drawn.has(s.block));
  }

  folding(section: number, blocks: readonly BlockId[], how: Folding): What | null {
    return this.window.near.folding(section, [...blocks], how, this.stand.under(section) !== null);
  }

  /** At blocks that need have neither cursor nor selection. */
  aimAt(section: number, blocks: readonly BlockId[], { picture = null, code = null }: Partial<Pick<On, "picture" | "code">> = {}): Aim | null {
    const page = this.window.pageOf(section)?.page;
    if (page === undefined) return null;
    const on: On = { page, section, at: null, blocks, part: null, picture, code, above: null, below: null, under: this.listedUnder(section, blocks), entersLines: false };
    return this.aimed(on, on);
  }

  aimAtPicture({ at, to, file, drawing }: OnPicture): Aim | null {
    const part = this.window.near.part(at, to);
    return part && this.aimAt(at.section, [at.block], { picture: { part, file, drawing } });
  }

  /** For the bullet of a selected block all that are selected, else its own with everything under it. */
  heldBy(of: Holding): readonly BlockId[] {
    const { target } = this.glass();
    return target.caret === null && target.section === of.section && target.blocks.includes(of.block) ? target.blocks : [of.block];
  }

  /** What the user sees in these blocks, without what is under them. */
  wordsOf({ page, section, blocks }: Pick<On, "page" | "section" | "blocks">): Expects {
    return { Words: { page, blocks: this.window.near.seen(section, [...blocks]).filter((s) => blocks.includes(s.block)) } };
  }

  /** The page at whose foot these blocks are listed. What stands before the first bullet of its page is no block. */
  private listedUnder(section: number, blocks: readonly BlockId[]): On["under"] {
    const foot = this.stand.under(section);
    return typeof foot !== "number" || this.inRow.isHead({ section, block: blocks[0]! }) ? null : this.window.pageOf(foot);
  }

  /** `ofWhole`: for a command on whole blocks. */
  on(ofWhole = false): On | null {
    const { target } = this.glass();
    const { caret, part } = target;
    const { blocks, section } = (ofWhole ? target.whole : null) ?? target;
    const page = section === null ? undefined : this.window.pageOf(section)?.page;
    if (section === null || page === undefined || !blocks.length) return null;
    return { page, section, at: this.where.cursor, blocks, part: part && this.window.near.part(part.from, part.to), picture: caret && this.inRow.pictureAt(caret), code: caret && this.window.near.code_at(caret), above: caret && this.glass().beside(caret, -1), below: caret && this.glass().beside(caret, 1), under: this.listedUnder(section, blocks), entersLines: this.window.around.habits().entersLines };
  }

  /** Which block a key or command means, also with a mere cursor: one answer for copy, cut, delete and move (W14). */
  meant(aim?: Aim): On | null {
    return aim?.whole ?? this.on(true);
  }

  /** The whole blocks for which a menu was opened. */
  blocksOf(aim?: Aim): On | null {
    return aim?.whole && !aim.whole.at ? aim.whole : null;
  }
}
