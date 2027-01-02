// What stands under the pages of a column (chapter 04; 22): each giver answers for its own part, and this alone gives the
// column the whole foot. One more is one more line in `GIVERS`.
import type { Core, GivenId, PageName } from "../channel";
import type { Column, Part } from "../surface";
import { Around } from "./around";
import type { Frame, LeftOpen } from "./frame";
import { isSamePage } from "./names";
import type { Queries } from "./queries";
import { References } from "./references";
import { Referrers } from "./referrers";
import { Today } from "./today";
import { Unlinked } from "./unlinked";

/** For whom a giver gives something, and how it says that this is otherwise now. */
export interface Under {
  readonly frame: Frame;
  readonly core: Core;
  readonly column: Column;
  readonly queries: Queries;
  readonly section: number;
  readonly page: PageName;
  /** How its lists were left, for who divides the view or comes back from another tab. */
  readonly left: LeftOpen;
  readonly changed: () => void;
  /** Brings its part with this key to the eye. */
  readonly toPart: (key: string) => Promise<HTMLElement | null>;
}
export interface Giver {
  /** What it has now, in its order; the keys are its own. */
  parts(): readonly Part[];
  /** How the user leaves the list of this page is another now, by a press here or in another column. */
  kept?(): void;
  /** What shows with today is folded otherwise now, or the settings name other sections. */
  sectionsOfToday?(): void;
  end(): void;
}

/** In the order in which their parts stand. */
const GIVERS = { today: Today, around: Around, references: References, unlinked: Unlinked } satisfies Record<string, new (under: Under) => Giver>;

/** Only under a page that one has gone to: as a head under each day of the journal it would say nothing. */
const NOT_IN_JOURNAL: readonly string[] = ["unlinked"] satisfies (keyof typeof GIVERS)[];

interface Foot {
  readonly page: PageName;
  readonly inJournal: boolean;
  readonly left: LeftOpen;
  readonly givers: readonly Giver[];
  readonly end: () => void;
}

/** The feet of the pages of one column. */
export class Feet {
  private readonly frame: Frame;
  private readonly core: Core;
  private readonly column: Column;
  private readonly queries: Queries;
  private readonly feet = new Map<number, Foot>();
  /** Under a block that is shown by itself. */
  private alone: { readonly section: number; readonly id: GivenId; readonly end: () => void } | null = null;

  constructor(frame: Frame, core: Core, column: Column, queries: Queries) {
    [this.frame, this.core, this.column, this.queries] = [frame, core, column, queries];
  }

  /** The column shows other pages now, or one is called otherwise. */
  given(): void {
    if (this.frame.isBox) return; // what one captures is no page that one reads
    const { given } = this.column.told;
    const inJournal = this.frame.isJournal(this.column);
    const left = this.frame.leftIn(this.column);
    for (const [section, foot] of this.feet)
      if (foot.inJournal !== inJournal || foot.left !== left || !given.some((g) => g.section === section && isSamePage(g.name, foot.page))) {
        foot.end();
        this.feet.delete(section);
      }
    for (const { section, name } of given) if (!this.feet.has(section)) this.feet.set(section, this.foot(section, name, inJournal, left));
    const { alone } = this.column.told;
    if (alone?.section === this.alone?.section && (alone?.id ?? null) === (this.alone?.id ?? null)) return;
    this.alone?.end();
    this.alone = alone?.id ? this.footAlone(alone.section, alone.id) : null;
  }

  private footAlone(section: number, id: GivenId): NonNullable<Feet["alone"]> {
    let referrers: Referrers | null = null;
    const changed = (): void => void (referrers && this.column.foot(section, referrers.parts()));
    referrers = new Referrers(this.frame, this.core, id, changed);
    const end = (): void => {
      referrers?.end();
      referrers = null;
      this.column.foot(section, []);
    };
    return { section, id, end };
  }

  private foot(section: number, page: PageName, inJournal: boolean, left: LeftOpen): Foot {
    const { frame, core, column, queries } = this;
    const givers: (readonly [string, Giver])[] = [];
    let isWhole = false;
    const changed = (): void => {
      if (isWhole) column.foot(section, givers.flatMap(([name, giver]) => giver.parts().map((part) => ({ ...part, key: `${name} ${part.key}`, ...(part.head !== undefined && { head: `${name} ${part.head}` }) }))));
    };
    for (const [name, Its] of Object.entries(GIVERS)) if (!inJournal || !NOT_IN_JOURNAL.includes(name)) givers.push([name, new Its({ frame, core, column, queries, section, page, left, changed, toPart: (key) => column.toPart(section, `${name} ${key}`) })]);
    isWhole = true;
    changed();
    const end = (): void => {
      isWhole = false;
      for (const [, giver] of givers) giver.end();
      column.foot(section, []);
    };
    return { page, inJournal, left, givers: givers.map(([, giver]) => giver), end };
  }

  kept(page: PageName): void {
    for (const foot of this.feet.values()) if (isSamePage(foot.page, page)) for (const giver of foot.givers) giver.kept?.();
  }
  /** To the list of places that only say the page's name. False: none stands here. */
  toUnlinked(): boolean {
    for (const { givers } of this.feet.values()) for (const giver of givers) if (giver instanceof Unlinked) return giver.enter(), true;
    return false;
  }
  sectionsOfToday(): void {
    for (const { givers } of this.feet.values()) for (const giver of givers) giver.sectionsOfToday?.();
  }

  end(): void {
    for (const foot of this.feet.values()) foot.end();
    this.feet.clear();
    this.alone?.end();
    this.alone = null;
  }
}
