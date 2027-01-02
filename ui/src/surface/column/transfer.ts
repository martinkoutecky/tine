// The clipboard and files: what is copied and cut, what a paste or a drop brings, and references, whose blocks may need an id first. What
// comes later than it was asked for goes through `Waits`, so that the keys behind it wait, and takes its turn among them (W6).
import type { GivenId, Incoming, PageId, PasteAs, Seen, Stamped, What } from "../../channel";
import type { Aim, On } from "../act";
import type { Paper } from "../clipboard";
import type { Column } from "../column";
import type { Glass, SelectedText, Transfer as Transferring } from "../glass";
import type { FilePlace, Pasted } from "../later";
import { givenId } from "../near/near.js";
import { whyReadOnly } from "../read-only";
import type { Window } from "../window";
import type { Aims } from "./aims";
import type { Doing } from "./doing";
import type { InRow } from "./in-row";
import type { Stand } from "./stand";
import type { Waits } from "./waits";

export class Transfer implements Transferring {
  private readonly window: Window;
  private readonly stand: Stand;
  private readonly inRow: InRow;
  private readonly aims: Aims;
  private readonly waits: Waits;
  /** For whom files are fetched; not asked anything here. */
  private readonly column: Column;
  private readonly isAside: boolean;
  private readonly glass: () => Glass;
  private readonly does: Doing;

  constructor(window: Window, stand: Stand, inRow: InRow, aims: Aims, waits: Waits, column: Column, isAside: boolean, glass: () => Glass, does: Doing) {
    this.window = window;
    this.stand = stand;
    this.inRow = inRow;
    this.aims = aims;
    this.waits = waits;
    this.column = column;
    this.isAside = isAside;
    this.glass = glass;
    this.does = does;
  }

  /** From a key or a menu; `cut` takes away only what the clipboard has. With a mere cursor cut takes its block, copy a reference to it. */
  take(cut: boolean, aim?: Aim): boolean {
    this.glass().settle();
    const selected = this.aims.blocksOf(aim) ? null : this.glass().selectedText;
    const on = this.aims.meant(aim);
    if (!cut && !selected && on?.at) return this.refer(false, aim);
    const { clipboard } = this.window;
    const paper = this.paper(selected, on, cut);
    // a menu or the list of commands acts on what was seen when it opened (W2)
    if (paper) this.taken(clipboard.put(paper), cut, selected, on, aim?.whole ? aim.seen : undefined);
    return paper !== null;
  }

  /** The browser asks by itself: from a menu of its own, or of the system. */
  copy(e: ClipboardEvent, cut: boolean): boolean {
    this.glass().settle();
    const selected = this.glass().selectedText;
    const on = this.aims.on(true);
    const paper = this.paper(selected, on, cut);
    if (paper) this.taken(this.window.clipboard.give(e, paper), cut, selected, on);
    return paper !== null;
  }

  /** What is selected; for a mere cursor its block if that is to be cut, else nothing. */
  private paper(selected: SelectedText | null, on: On | null, cut: boolean): Paper | null {
    if (selected) return { text: selected.text, clip: null };
    if (!on || (on.at && (!cut || this.inRow.isHead({ section: on.section, block: on.blocks[0]! })))) return null;
    return this.window.near.copied(on.section, [...on.blocks]);
  }

  private taken(isThere: Promise<boolean | null>, cut: boolean, selected: SelectedText | null, on: On | null, seen?: readonly Seen[]): void {
    const { near } = this.window;
    const letters = cut && selected ? near.part(selected.from, selected.to)?.letters : undefined;
    const blocks = cut && !selected && on ? (seen ?? near.seen(on.section, [...on.blocks])) : [];
    void this.waits.until("clipboard", async (isOver) => {
      const there = await isThere;
      if (isOver()) return null;
      if (there !== false && (!cut || there)) return letters && selected ? { cuts: letters, section: selected.from.section } : cut && on ? { cutsBlocks: on, seen: blocks } : null;
      this.window.around.notCopied();
      return null;
    });
  }

  cut({ page, section }: On, blocks: Seen[]): void {
    this.does.wish({ Cut: { page, blocks, unseen: this.aims.hides(section, blocks) } }, section);
  }

  /** Copies a reference to the block, or to each that is selected; `whole`: one that shows it whole. Its `id::` comes first (chapter 04). */
  refer(whole: boolean, aim?: Aim): boolean {
    this.glass().settle();
    const on = this.aims.meant(aim);
    if (!on) return false;
    const { near, clipboard, around } = this.window;
    const blocks = [...on.blocks];
    const put = async (): Promise<void> => {
      const text = near.references(on.section, blocks, whole);
      if (text !== undefined && (await clipboard.put({ text, clip: null })) === false) around.notCopied(); // without an id, why is told already
    };
    if (near.references(on.section, blocks, whole) !== undefined) void this.waits.until("clipboard", put);
    else {
      void this.waits.until("clipboard", (isOver) => this.giveIds(on).then(() => (isOver() ? undefined : put())));
    }
    return true;
  }

  /** Those that have none; it comes when the core has answered. */
  private giveIds(on: On): Promise<void> {
    this.does.wishes({ GiveId: { page: on.page, ids: on.blocks.map((b) => [b, givenId(crypto.randomUUID())]) } }, on.section, "stays");
    return this.window.answered();
  }

  /** The `id::` of each block that a command for whole blocks goes to, given to it first if it has none; none, if one couldn't get it: why is told already. */
  async idsOf({ whole: on }: Aim): Promise<readonly GivenId[]> {
    if (!on) return [];
    const blocks = [...on.blocks];
    const ids = (): readonly GivenId[] | null => this.window.near.ids(on.section, blocks);
    if (!ids()) await this.giveIds(on);
    return ids() ?? [];
  }

  /** From a key or a menu. */
  paste(how: PasteAs): boolean {
    if (this.glass().keysWait) {
      this.glass().inTurn({ paste: how });
      return true;
    }
    if (!this.isAside) this.glass().focus();
    const hadPlace = this.aims.on() !== null;
    void this.waits.until("clipboard", async (isOver) => {
      const paper = await this.window.clipboard.ask(how);
      if (paper && !isOver()) return { puts: paper, how, hadPlace };
      if (isOver()) this.window.leave(paper?.files ?? []); // he waits for it no longer
      else this.window.around.notPasted("NoAnswer");
      return null;
    });
    return true;
  }

  pasting(e: ClipboardEvent, wasWriting: boolean): void {
    const { paper, byMiddleButton } = this.window.clipboard.brought(e);
    const hadPlace = this.waits.on !== null;
    if (!(paper instanceof Promise)) this.glass().inTurn({ puts: paper, how: "Usual", hadPlace });
    else if (wasWriting || !byMiddleButton)
      void this.waits.until("clipboard", async (isOver) => {
        const puts = await paper;
        if (!isOver()) return { puts, how: "Usual", hadPlace };
        this.window.leave(puts.files ?? []);
        return null;
      }); // the middle button only where one writes
  }

  dropped(files: readonly Incoming[], to: { readonly at: Stamped } | { readonly underAll: PageId }): void {
    this.glass().inTurn("at" in to ? { goes: to.at } : to);
    this.glass().inTurn({ files, to: null }); // where the cursor has gone by that: what he had typed before stands there by then
  }

  /** Where files go, as it is now: a dialog asks when it opens, whatever happens to the row meanwhile. null: nowhere. */
  placeForFiles(aim?: Aim): FilePlace | null {
    this.glass().settle();
    const on = aim ? aim.on : this.aims.on();
    const spot = on?.part?.at ?? on?.at?.spot;
    if (!on) return null;
    return { at: spot ? { Spot: spot } : { Blocks: { page: on.page, blocks: [...on.blocks] } }, instead_of: aim?.instead ?? on.part?.letters ?? null, section: on.section };
  }

  /** Puts files beside the notes and links to them there. Also when nothing was pressed: a dialog has answered. */
  attach(files: readonly Incoming[], place: FilePlace, after?: (file: string) => void): void {
    this.glass().inTurn({ files, to: place, ...(after && { after }) });
  }

  /** It is their turn already: queued once more, they would come behind the keys that wait for them. */
  attachTo(files: readonly Incoming[], place: FilePlace | null, after?: (file: string) => void): void {
    if (!place) {
      this.window.around.notPasted("NoPlace");
      return this.window.leave(files);
    }
    const { section: on, ...to } = place;
    const section = on || (this.glass().target.section ?? this.stand.all[0] ?? on); // the page before this one has left it
    const why = this.window.pageOf(section)?.read_only;
    if (why) {
      for (const file of files) this.window.around.notAdded(file.name, whyReadOnly(why));
      this.window.leave(files);
    } else if (files.length) this.window.attach(files, to, this.column, section, after);
  }

  /** The files are on their way; where the user is when they have come, he stays (`near`). */
  attached(what: What, section: number): void {
    this.does.wishes(what, section, "stays");
  }

  put({ puts: { text, clip, web = null, files = [], lacks }, how, hadPlace }: Pasted): void {
    if (files.length) return this.attachTo(files, this.placeForFiles());
    if (!text && !web) return lacks && this.window.around.notPasted(lacks);
    this.glass().settle();
    const on = this.aims.on();
    if (!on) return hadPlace || this.isAside ? this.window.homeless(text) : this.window.around.notPasted(this.aims.readOnly ? { isReadOnly: this.aims.readOnly } : "NoPlace");
    const movie = how === "Usual" && !clip && !on.code && !on.part ? this.window.around.asVideo?.(text) : null;
    const brought = movie ? { text: movie, web: null, clip, how } : { text, web, clip, how };
    const { caret } = this.glass().target;
    if (!caret) {
      const what = this.window.near.pasted_behind(on.section, [...on.blocks], brought);
      if (what) this.does.wish(what, on.section);
      return;
    }
    const selected = this.glass().selectedText;
    const at = selected?.from ?? caret;
    const pastes = this.window.near.pasted(at, selected?.to ?? at.at, brought);
    if (!pastes) return;
    if ("Letters" in pastes) {
      const ends = this.window.near.ends_code(at, selected?.to ?? at.at, pastes.Letters);
      this.glass().write(pastes.Letters);
      if (ends) this.window.around.codeEnds();
    } else this.does.wishes(pastes.Wish, on.section, "cursor");
  }

  /** Puts a text on the clipboard that the core is still to say; null: it can't. */
  copyText(coming: Promise<string | null>): Promise<void> {
    return this.waits.until("clipboard", async (isOver) => {
      const text = await coming;
      if (isOver()) return;
      if (text === null || (await this.window.clipboard.put({ text, clip: null })) === false) this.window.around.notCopied();
    });
  }
}
