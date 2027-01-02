// The menu that stays while one types (W12): `surface` says what is begun before the cursor, this offers what it could become.
// The focus stays in the text; arrows, Enter, Tab and Escape come here first.
import { type Accessor, createEffect, createSignal, type JSX, onCleanup, onMount, Show } from "solid-js";
import type { Asking, Begun, Core, Device, Found, PageName } from "../channel";
import { afterPaint, begins, type Column, nameKey, pageName } from "../surface";
import type { AnyName } from "./commands";
import { say } from "../speech";
import { kinds, type Known, type Offer } from "./offers";
import { type Box, cameUp, layers, List, over, placeAt, type Spot } from "./parts";
import "./completing.css";

interface Open {
  readonly column: Column;
  readonly begun: Begun;
  readonly offers: readonly Offer[];
  /** The line Enter takes, or -1. */
  readonly marked: number;
  /** The user has marked it himself. */
  readonly isOwnMark: boolean;
  /** It is for these letters, or nobody is asked. */
  readonly isAnswered: boolean;
}

const MOST = 30;

export class Completing {
  readonly open: Accessor<Open | null>;
  private readonly setOpen: (open: Open | null) => void;
  private readonly core: Core;
  private readonly recent: Accessor<readonly PageName[]>;
  private readonly device: Device;
  /** Does a command in place of what was begun with this sign. */
  private readonly does: (name: AnyName, column: Column, sign: Begun["sign"]) => void;
  private asking: Asking | null = null;
  private found: Found | null = null;
  /** The answer from which the list on the screen was made. */
  private shown: Found | null = null;
  /** For these words `found` holds all there is. */
  private foundTo: string | null = null;
  private isWhole = false;
  /** The words this opening has had. */
  private had = new Set<string>();
  /** Closed by Escape: it stays shut. */
  private shut: Begun["sign"] | null = null;
  /** The lists that were on the screen, from when on, and what was marked: Enter takes what was seen when it was pressed. */
  private painted: { readonly time: number; readonly typed: string; readonly offers: readonly Offer[]; readonly key: string | null; readonly isAnswered: boolean }[] = [];
  /** Enter waits for the answer. */
  private readonly awaited: (() => void)[] = [];

  constructor(core: Core, recent: Accessor<readonly PageName[]>, device: Device, does: Completing["does"]) {
    this.core = core;
    this.recent = recent;
    this.device = device;
    this.does = does;
    [this.open, this.setOpen] = createSignal<Open | null>(null);
  }

  private sees(list: (typeof this.painted)[number]): void {
    this.painted = [...this.painted.slice(-20), list];
  }
  private seenAt(time: number): (typeof this.painted)[number] | undefined {
    return this.painted.filter((p) => p.time <= time).at(-1);
  }

  begun(column: Column, begun: Begun | null): void {
    if (!begun || begun.sign === this.shut) return void (this.open() && (!begun || this.open()!.begun.sign === begun.sign) && this.close());
    const before = this.open();
    // `<` begins a box, and a placeholder as soon as `%` stands behind it
    if (before?.begun.sign !== begun.sign || before.begun.what !== begun.what) {
      this.close();
      this.had = new Set();
    }
    this.had.add(nameKey(pageName(begun.words)));
    if (before?.begun.typed !== begun.typed || !this.asking) this.ask(begun);
    this.show(column, begun);
  }

  /** Not by the keyboard of a word that is composed; those keys never come here. */
  key(name: string, time: number, column: Column): boolean | "waits" {
    const open = this.open();
    if (open?.column !== column) return false;
    const { offers, marked } = open;
    const goes = (to: number): boolean => {
      if (!offers.length) return false;
      this.mark(to);
      // who goes through a list he sees knows where he comes, also before it is drawn
      const seen = this.seenAt(time);
      const { key } = offers[to]!;
      if (seen?.offers.some((o) => o.key === key)) this.sees({ ...seen, time, key });
      return true;
    };
    switch (name) {
      case "down":
        return goes((marked + 1) % offers.length);
      case "up":
        return goes(marked <= 0 ? offers.length - 1 : marked - 1);
      case "pagedown":
        return goes(Math.min(marked + 8, offers.length - 1));
      case "pageup":
        return goes(Math.max(marked - 8, 0));
      case "enter":
      case "tab":
        return this.enter(open, time);
      case "escape": // nothing is drawn yet
        return this.dismiss(), true;
      default:
        return false;
    }
  }

  /**
   * The line that was marked on the screen when the key was pressed. If it fits no more, or he has not seen yet what is marked
   * now, the words as they are typed: a name, or a command if they call it. Else the key does what it does without a menu.
   * What fits these letters only the core says, so the key waits for that.
   */
  private enter(open: Open, time: number): boolean | "waits" {
    const seen = this.seenAt(time);
    const isOfNow = seen?.typed === open.begun.typed;
    if (isOfNow ? seen.key === null : open.marked < 0 && (seen?.key ?? null) === null) return false;
    // for the same words it is all he saw, even if a letter that was taken up again has asked for another list meanwhile (W6)
    const hasSeen = isOfNow && seen.isAnswered;
    if (!hasSeen && !open.isAnswered) {
      void open.column.keysWaitFor("answer", () => new Promise((goesOn) => this.awaited.push(goesOn)));
      return "waits";
    }
    const offer = (hasSeen ? seen : open).offers.find((o) => o.key === seen?.key) ?? open.offers.find((o) => o.isOwn) ?? calledIn(open);
    return offer !== undefined && this.pick(offer);
  }

  pick(offer: Offer): boolean {
    const { column, begun } = this.open()!;
    this.close();
    if (!("command" in offer.into)) return column.complete(begun.sign, offer.into);
    this.does(offer.into.command, column, begun.sign);
    return true;
  }

  mark(to: number): void {
    const open = this.open();
    if (open && open.marked !== to) this.paint({ ...open, marked: to, isOwnMark: true });
  }

  /** Until other signs are typed. */
  dismiss(): void {
    this.shut = this.open()?.begun.sign ?? this.shut;
    this.close();
  }

  private goOn(): void {
    for (const goesOn of this.awaited.splice(0)) goesOn();
  }

  private close(): void {
    this.asking?.end();
    this.asking = null;
    this.found = null;
    this.foundTo = null;
    this.painted = [];
    this.setOpen(null);
    this.goOn();
  }

  private ask(begun: Begun): void {
    this.asking?.end();
    this.asking = null;
    const question = kinds[begun.what].question(begun);
    if (!question) return;
    this.asking = this.core.ask(question, MOST, (answer) => {
      if (answer) {
        this.found = answer.rows;
        this.foundTo = begun.typed;
        this.isWhole = answer.whole === "Yes";
      } else this.asking = null; // there is none to wait for
      const open = this.open();
      if (open) this.show(open.column, open.begun);
      this.goOn();
    });
  }

  private show(column: Column, begun: Begun): void {
    const before = this.open();
    const kind = kinds[begun.what];
    const known: Known = { found: this.found, isForThis: this.foundTo === begun.typed, isWhole: this.isWhole && this.foundTo === begun.typed, recent: this.recent().slice(0, MOST), had: this.had, ownFirst: this.device.own_words_first };
    // told twice of one letter, as after most: the same list is not drawn anew
    const isSame = before?.begun.typed === begun.typed && before.begun.words === begun.words && this.shown === this.found;
    this.shown = this.found;
    const offers = isSame ? before.offers : kind.offers(begun, known);
    // what the user has marked himself stays so, as long as he types nothing more
    const kept = before?.isOwnMark && before.begun.typed === begun.typed ? offers.findIndex((o) => o.key === before.offers[before.marked]?.key) : -1;
    this.paint({ column, begun, offers, marked: kept < 0 ? kind.first(begun, offers, known) : kept, isOwnMark: kept >= 0, isAnswered: !this.asking || known.isForThis });
  }

  private paint(open: Open): void {
    this.setOpen(open);
    afterPaint(() => {
      const open = this.open();
      if (open) this.sees({ time: performance.now(), typed: open.begun.typed, offers: open.offers, key: open.offers[open.marked]?.key ?? null, isAnswered: open.isAnswered });
    });
  }
}

/** In a list that never changes one knows a line without seeing it: `/note` is "Note box". */
function calledIn({ begun, offers }: Open): Offer | undefined {
  const { typed } = begun;
  if (!typed || kinds[begun.what].question(begun)) return undefined;
  const called = offers.filter((o) => begins(o.words, typed) && !/^[\p{L}\p{N}]/u.test(o.words.slice(typed.length)));
  return called.length > 1 ? called.find((o) => o.words.length === typed.length) : called[0];
}

export function CompletingMenu(props: { readonly of: Completing }): JSX.Element {
  return (
    <Show when={!layers().length && props.of.open()?.offers.length ? props.of.open() : null}>
      {(open) => <Menu of={props.of} open={open()} />}
    </Show>
  );
}

function Menu(props: { readonly of: Completing; readonly open: Open }): JSX.Element {
  let box!: HTMLDivElement;
  const [spot, setSpot] = createSignal<Spot | null>(null);
  /** On the side where it came up it stays. No signal: what places it would call itself. */
  let up: boolean | undefined;
  const place = (): void => {
    const { column, begun } = props.open;
    const at: Box | null = column.boxOf(begun.from, begun.to);
    // its own scrolling counts, or it would shrink to what it was given before
    const height = [...box.children].reduce((sum, child) => sum + child.scrollHeight, 2);
    const now = at && placeAt(at, { width: box.offsetWidth, height }, up);
    up = now?.up;
    setSpot(now);
  };
  const away = (e: MouseEvent): void => {
    if (!(e.target instanceof Node && box.contains(e.target))) props.of.dismiss();
  };
  const scrolled = (e: Event): void => {
    if (!(e.target instanceof Node && box.contains(e.target))) place();
  };
  createEffect(() => {
    void props.open;
    place();
  });
  onMount(() => {
    cameUp(box);
    window.addEventListener("resize", place);
    document.addEventListener("scroll", scrolled, true);
    document.addEventListener("mousedown", away, true);
  });
  onCleanup(() => {
    window.removeEventListener("resize", place);
    document.removeEventListener("scroll", scrolled, true);
    document.removeEventListener("mousedown", away, true);
  });
  const style = (): JSX.CSSProperties => {
    const s = spot();
    return s ? { left: `${s.left}px`, top: `${s.top}px`, "max-height": `${s.height}px` } : { visibility: "hidden" };
  };
  return (
    <div ref={(element) => over("completing", () => props.of.dismiss(), (column) => props.of.open()?.column !== column)((box = element))} class="completing" style={style()}>
      <List id="completing" label={say(kinds[props.open.begun.what].label as "completing.pages")} entries={props.open.offers} marked={props.open.marked} mark={(to) => props.of.mark(to)} pick={(offer) => props.of.pick(offer)}>
        {(offer) => offer.line()}
      </List>
      <span class="unseen" aria-live="polite">{props.open.offers[props.open.marked]?.words ?? ""}</span>
    </div>
  );
}
