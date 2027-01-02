// What is written in cells of tables and stands nowhere else yet (chapter 09; design/24, TB4): this window's, whatever becomes
// of the cell on the screen. It goes only when the core has it or he has thrown it away.
import { type Accessor, createSignal } from "solid-js";
import { each } from "../channel";
import type { BlockId, Core, DraftLeft, Field, FieldRow, PageId, PageName, Print, PropertyName, Reason, What } from "../channel";
import { say } from "../speech";
import { nameOfField } from "./look";
import type { Owner } from "./parts";

/** A cell as it is when it is opened. */
export interface Cell {
  readonly page: PageId;
  readonly pageName: PageName;
  /** null: it is the page's. */
  readonly block: BlockId | null;
  readonly field: Field;
  readonly was: Print;
  /** As it is written there. */
  readonly text: string;
  /** What its row is called, for who is told of it when it is out of sight. */
  readonly row: string;
}
export interface Draft {
  readonly cell: Cell;
  /** While it is open only its field shows the letters: nothing else is drawn for one. */
  text: string;
  readonly is: "open" | "sent" | "refused";
  readonly why: string | null;
  /** What this window had written there by then: his own word is nobody else's change. */
  readonly or: string | null;
  /** What was refused there before he wrote this over it: it is there again if he gives this up. */
  readonly over: Draft | null;
  /** Which sending it is, once it was sent. */
  readonly sending: number | null;
}
type Named = Pick<Cell, "page" | "block" | "field">;
/** A column has another name, in these rows (`Told`). */
export interface Renamed {
  readonly old: PropertyName;
  readonly new: PropertyName;
  readonly rows: readonly FieldRow[];
}

/** What was in this cell is in this one now; else it is the same. */
export const inNew = <T extends Named>(cell: T, { old, new: name, rows }: Renamed): T =>
  typeof cell.field === "object" && "Property" in cell.field && cell.field.Property === old && rows.some(({ page, block }) => page === cell.page && block === cell.block) ? { ...cell, field: { Property: name } } : cell;

const leftOf = ({ cell, text }: Draft): DraftLeft => ({ row: cell.row, field: nameOfField(cell.field), text });
const nameOf = ({ page, block, field }: Named): string => JSON.stringify([page, block, field]);

/** What this window wrote last in a cell, over what, and what it wrote there before that: an answer may know of that only. */
interface Written {
  readonly on: Print;
  readonly text: string;
  readonly before: readonly string[];
}

export interface Hears {
  /** It could not be written; null: that is over. */
  readonly refused: (name: string, draft: (DraftLeft & { readonly why: string }) | null) => void;
  readonly why: (reason: Reason) => string;
  readonly tell: (text: string) => void;
  /** These words have no place: he gets them back. */
  readonly homeless: (words: string) => void;
  /** Something is to be there again after the next start. */
  readonly changed: () => void;
  /** One of them has come to its end. */
  readonly settled: () => void;
}

export class Drafts {
  private readonly core: Core;
  private readonly asks: (what: What) => Promise<Reason | null>;
  private readonly hears: Hears;
  private readonly all: Accessor<ReadonlyMap<string, Draft>>;
  private readonly setAll: (all: ReadonlyMap<string, Draft>) => void;
  /** From before the start, by names of their own. */
  private readonly before = new Map<string, DraftLeft>();
  /** What was written last, on what: until all answers know of it. */
  private readonly written: Accessor<ReadonlyMap<string, Written>>;
  private readonly setWritten: (all: ReadonlyMap<string, Written>) => void;

  /** On their way to the core: a column may get another name before they are there. */
  private readonly underway = new Set<{ cells: readonly Cell[]; isMoved: boolean }>();
  private readonly renames = new Set<(renamed: Renamed) => void>();

  /** A box over the table in which he is writing, with what would be lost of it (`computed.tsx`). */
  box: { readonly left: () => DraftLeft | null; readonly close: () => void } | null = null;
  /** So many that were written in a box are on their way. */
  private ofBoxes = 0;
  private sendings = 0;
  private isClosing = false;
  /** Refused while the window was closing. */
  private readonly unread = new Set<string>();

  constructor(core: Core, asks: Drafts["asks"], hears: Hears) {
    [this.core, this.asks, this.hears] = [core, asks, hears];
    [this.all, this.setAll] = createSignal<ReadonlyMap<string, Draft>>(new Map());
    [this.written, this.setWritten] = createSignal<ReadonlyMap<string, Written>>(new Map());
  }

  /** What is written in this cell is its draft, whether the cell is on the screen or not. */
  ownerOf(cell: Cell): Owner {
    return { writes: (words) => this.write(cell, words), hands: (words) => (this.write(cell, words), this.leave(cell)), drops: () => this.drop(cell) };
  }

  private put(name: string, draft: Draft | null): void {
    const all = new Map(this.all());
    if (draft) all.set(name, draft);
    else all.delete(name);
    this.setAll(all);
    this.hears.changed();
    // the window may have waited for just this one
    if (!draft && this.isClosing) queueMicrotask(() => this.hears.settled());
  }

  of(cell: Named): Draft | null {
    return this.all().get(nameOf(cell)) ?? null;
  }
  /** What stands there in truth, if the answer that is drawn can't know it yet; else null. */
  newer(cell: Cell): string | null {
    const written = this.written().get(nameOf(cell));
    return written && (written.on === cell.was || written.before.includes(cell.text)) ? written.text : null;
  }

  /** The tables on the screen hear it too, once what was written is where it belongs. */
  onRenamed(hears: (renamed: Renamed) => void): () => void {
    this.renames.add(hears);
    return () => void this.renames.delete(hears);
  }
  renamed(renamed: Renamed): void {
    const moved = (draft: Draft): Draft => ({ ...draft, cell: inNew(draft.cell, renamed), over: draft.over && moved(draft.over) });
    const all = new Map<string, Draft>();
    for (const [name, draft] of this.all()) {
      const now = moved(draft);
      const other = nameOf(now.cell);
      all.set(other, other === name ? draft : now);
      if (other === name || now.is !== "refused") continue;
      this.hears.refused(name, null);
      this.hears.refused(other, { ...leftOf(now), why: now.why! });
    }
    this.setAll(all);
    const names = new Map(renamed.rows.map((row) => [nameOf({ ...row, field: { Property: renamed.old } }), nameOf({ ...row, field: { Property: renamed.new } })]));
    this.setWritten(new Map([...this.written()].map(([name, one]) => [names.get(name) ?? name, one])));
    for (const one of this.underway) {
      const cells = one.cells.map((cell) => inNew(cell, renamed));
      one.isMoved ||= cells.some((cell, at) => cell !== one.cells[at]);
      one.cells = cells;
    }
    this.hears.changed();
    each(this.renames, (hears) => hears(renamed));
  }

  /** Refused, and he is told of it. */
  private refuse(draft: Draft, why: string): void {
    const name = nameOf(draft.cell);
    this.put(name, { ...draft, is: "refused", why, over: null });
    this.hears.refused(name, { ...leftOf(draft), why });
  }

  /** Typed in a cell whose row is gone. */
  gone(cell: Cell, text: string): void {
    this.refuse({ cell, text, is: "open", why: null, or: null, over: null, sending: null }, say("row.gone"));
  }

  /** `text`: with these words in it, else with what stands there or was refused there. */
  open(cell: Cell, text: string | null): Draft {
    const name = nameOf(cell);
    const before = this.all().get(name);
    const over = before?.is === "refused" ? before : null;
    if (over) this.hears.refused(name, null);
    const draft: Draft = { cell, text: text ?? over?.text ?? this.newer(cell) ?? cell.text, is: "open", why: null, or: this.newer(cell), over, sending: null };
    this.put(name, draft);
    return draft;
  }
  write(cell: Cell, text: string): void {
    const now = this.of(cell);
    if (now?.is !== "open") return;
    now.text = text;
    this.hears.changed();
  }
  /** He gives up what he was writing, or what was refused. */
  drop(cell: Named): void {
    const now = this.of(cell);
    if (now?.over) return this.refuse(now.over, now.over.why!);
    if (now?.is === "refused") this.hears.refused(nameOf(cell), null);
    this.put(nameOf(cell), null);
  }

  /** He goes on elsewhere: it is written, as one step of Undo. */
  leave(cell: Cell): void {
    const draft = this.of(cell);
    if (draft?.is !== "open") return;
    if (draft.text === (draft.or ?? cell.text)) return this.put(nameOf(cell), null);
    const sending = ++this.sendings;
    this.put(nameOf(cell), { ...draft, is: "sent", sending });
    // its column may have another name by then
    void this.send([{ cell, to: draft.text, or: draft.or }], (why, [cell]) => {
      if (!cell) return;
      const now = this.of(cell);
      const isIt = now?.sending === sending;
      if (why === null) return isIt ? this.put(nameOf(cell), null) : undefined;
      const sent: Draft = { ...draft, cell, is: "refused", sending, why: this.hears.why(why), over: null };
      // also if he has opened it since and left it as it was: what he had written is told to nobody else
      if (isIt || !now) this.refuse(sent, sent.why!);
      else if (!now.over) this.put(nameOf(cell), { ...now, over: sent }); // he writes there again
      if (this.isClosing) this.unread.add(nameOf(cell));
    });
  }
  /** The window is to be closed, and may have to wait: for an answer, or till he has read that something was refused now. `nobodys`: what
      he has written and has no place, which he is to read as well, now or after the next start. */
  closes(nobodys: (DraftLeft & { readonly why: string }) | null): "goes" | "waits" | "unread" {
    this.isClosing = true;
    if (nobodys) void this.leaveBox(nobodys, nobodys.why);
    this.box?.close();
    for (const [name, { cell, is }] of this.all()) if (is === "open" && !this.unread.has(name)) this.leave(cell); // what he is putting right he leaves himself
    const all = this.all();
    for (const name of this.unread) if (!all.has(name) && !this.before.has(name)) this.unread.delete(name);
    return this.ofBoxes || [...all.values()].some(({ is }) => is === "sent") ? "waits" : this.unread.size > 0 ? "unread" : "goes";
  }

  /** He goes on from a box. Each leaving has a name of its own, for he may write there again before the answer. `what`: to be done, or
      why it can't be. */
  async leaveBox(draft: DraftLeft, what: What | string): Promise<void> {
    const name = `box ${++this.sendings}`;
    this.before.set(name, draft);
    this.ofBoxes++;
    this.hears.changed();
    const why = typeof what === "string" ? what : await this.hear(what);
    this.ofBoxes--;
    if (why === null) this.before.delete(name);
    else this.hears.refused(name, { ...draft, why });
    if (why !== null && this.isClosing) this.unread.add(name);
    this.hears.changed();
    this.hears.settled();
  }

  /** What becomes of it, in words; null: it is done. */
  async hear(what: What): Promise<string | null> {
    const why = await this.asks(what);
    return why === null ? null : this.hears.why(why);
  }
  /** Done at once, without a draft. */
  ask(what: What): void {
    void this.asks(what).then((why) => why !== null && this.hears.tell(this.hears.why(why)));
  }
  set(all: readonly { readonly cell: Cell; readonly to: string }[]): void {
    void this.send(all.map((one) => ({ ...one, or: this.newer(one.cell) })), (why) => why !== null && this.hears.tell(this.hears.why(why)));
  }

  /** Several at once, or one. `ends` hears what has become of it, before anybody else goes by that. */
  private async send(all: readonly { readonly cell: Cell; readonly to: string; readonly or: string | null }[], ends: (why: Reason | null, cells: readonly Cell[]) => void): Promise<void> {
    const cells = all.map(({ cell: { page, block, field, was }, to, or }) => ({ page, block, field, was, or, to }));
    const way = { cells: all.map(({ cell }) => cell), isMoved: false };
    this.underway.add(way);
    const mine = all.map(({ cell, to, or }) => {
      const last = this.written().get(nameOf(cell));
      return [nameOf(cell), { on: cell.was, text: to, before: [...(last ? [...last.before, last.text] : []), ...(or === null ? [] : [or])] }] as const;
    });
    const asked = this.asks({ SetCells: { cells, off: null } });
    this.setWritten(new Map([...this.written(), ...mine]));
    const why = await asked;
    this.underway.delete(way);
    const forget = (): void => {
      const these = new Set<Written>(mine.map(([, one]) => one));
      this.setWritten(new Map([...this.written()].filter(([, one]) => !these.has(one))));
    };
    if (why === null) this.core.answersStand(forget);
    else forget();
    // it came after the column had got its other name
    if (why !== null && way.isMoved) return this.send(all.map((one, at) => ({ ...one, cell: way.cells[at]! })), ends);
    ends(why, way.cells);
    this.hears.settled();
  }

  tell(text: string): void {
    this.hears.tell(text);
  }
  homeless(words: string): void {
    this.hears.homeless(words);
  }
  why(reason: Reason): string {
    return this.hears.why(reason);
  }

  /** To be offered again after the next start. */
  left(): readonly DraftLeft[] {
    return [...this.before.values(), ...[this.box?.left() ?? []].flat(), ...[...this.all().values()].flatMap((one) => (one.over ? [one.over, one] : [one])).filter(({ text, cell }) => text !== cell.text).map(leftOf)];
  }
  comeBack(all: readonly DraftLeft[]): void {
    for (const one of all) {
      const name = `before ${++this.sendings}`; // more may come back with another arrangement
      this.before.set(name, one);
      this.hears.refused(name, { ...one, why: say("cell.before") });
    }
  }
  /** He has read that it was not written, and put that away. */
  forget(name: string): void {
    const isThere = this.before.delete(name) || this.all().get(name)?.is === "refused";
    if (isThere) this.put(name, null);
    if (this.isClosing) this.hears.settled();
  }
}
