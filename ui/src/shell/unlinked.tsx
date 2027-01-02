// Under a page, below what links to it: where its name or another name of it stands as mere words (chapter 04). They are looked
// for only while the list is open.
import { type Accessor, createSignal, For, type JSX, onCleanup, type Setter, Show as When } from "solid-js";
import type { Answer, Filters, Hit, Letters, Mentioned, PageName } from "../channel";
import { say, sayCount, sayNumber } from "../speech";
import { nameKey, type Part } from "../surface";
import { boxed, Lacks, sectionsOf } from "./entries";
import { keepFilters, type Narrowing, narrowedBy, openFilters } from "./filters";
import { howOf } from "./how";
import { answerTo, type Live } from "./leading";
import { Listed } from "./listed";
import type { Giver, Under } from "./under";
import "./references.css";
import "./unlinked.css";

/** So many are shown at first, and so many more each time one asks for more. */
const FIRST = 20;
const MORE = 50;
const NONE: Filters = { with: [], without: [] };

export class Unlinked implements Giver {
  private readonly under: Under;
  private readonly list: Listed;
  private most = FIRST;
  private words = "";
  /** By which filters it has asked. */
  private asked = "";
  /** While it is open. */
  private readonly live: Accessor<Live | null>;
  private readonly setLive: Setter<Live | null>;
  private readonly isOpen: Accessor<boolean>;
  private readonly setOpen: Setter<boolean>;
  /** Whole blocks to write in, or the words round each place. */
  private readonly isWhole: Accessor<boolean>;
  private readonly setWhole: Setter<boolean>;
  /** How many there were when it was open last. */
  private readonly last: Accessor<number | null>;
  private readonly setLast: Setter<number | null>;
  private readonly folded = new Set<string>();
  private readonly drawn: Drawn[] = [];
  private heading: HTMLElement | null = null;

  constructor(under: Under) {
    this.under = under;
    const { left, frame } = under;
    this.words = left.unlinked?.words ?? "";
    [this.live, this.setLive] = createSignal<Live | null>(null);
    [this.isOpen, this.setOpen] = createSignal(false);
    [this.isWhole, this.setWhole] = createSignal(left.unlinked?.whole ?? false);
    [this.last, this.setLast] = createSignal<number | null>(frame.mentionsBefore.get(nameKey(under.page)) ?? null);
    this.list = new Listed({
      frame: under.frame,
      answer: () => this.answer(),
      isFolded: (page) => this.folded.has(nameKey(page)),
      fold: (page) => {
        if (!this.folded.delete(nameKey(page))) this.folded.add(nameKey(page));
        under.changed();
      },
      more: () => this.live()?.most((this.most += MORE)),
      changed: under.changed,
      beside: (name, hit, isAlone) => this.found(name, hit, isAlone),
      isShort: () => !this.isWhole(),
    });
    if (left.unlinked) this.opens();
  }

  end(): void {
    this.live()?.end();
  }

  kept(): void {
    if (this.isOpen() && JSON.stringify(this.filters()) !== this.asked) this.ask();
  }

  parts(): readonly Part[] {
    const head: Part = { key: "head", box: boxed(70, () => this.head()), shows: null, levels: null };
    return this.isOpen() ? [head, ...this.list.parts()] : [head];
  }

  private filters(): Filters | null {
    return this.under.frame.listOf(this.under.page)?.filters ?? null;
  }

  private answer(): Answer | null {
    return this.live()?.() ?? null;
  }

  private ask(): void {
    const filters = this.filters();
    this.asked = JSON.stringify(filters);
    this.live()?.replace({ Mentions: { page: this.under.page, words: this.words, filters } }, this.most);
  }

  private told(): void {
    const answer = this.answer();
    if (this.isOpen() && answer?.whole === "Yes" && !answer.not_read.length && !this.isNarrowed()) this.counted(this.count()!);
    this.movesOn();
    this.under.changed();
  }

  /** null: that is not known. */
  private count(): number | null {
    const answer = this.answer();
    if (!answer || answer.whole === "StillLooking") return null;
    return sectionsOf(answer).reduce((n, page) => n + page.blocks.length, answer.more);
  }

  private isNarrowed(): boolean {
    const filters = this.answer()?.filters;
    return this.words !== "" || (!!filters && filters.with.length + filters.without.length > 0);
  }

  private narrowing(): Narrowing {
    return {
      page: this.under.page,
      unlinked: true,
      words: this.words,
      filters: this.answer()?.filters ?? NONE,
      given: this.filters(),
      narrow: (words, filters) => {
        this.words = words;
        this.leaves();
        keepFilters(this.under, filters);
        this.ask();
        return { ...this.narrowing(), filters, given: filters };
      },
    };
  }

  private counted(count: number): void {
    this.setLast(count);
    this.under.frame.mentionsBefore.set(nameKey(this.under.page), count);
  }

  private press(): void {
    if (!this.isOpen()) this.opens();
    else {
      this.live()?.end();
      this.setLive(null);
      this.setOpen(false);
      this.leaves();
    }
    this.under.changed();
  }
  private opens(): void {
    this.setLive(() => answerTo(this.under.core, { changed: () => this.told() }));
    this.setOpen(true);
    this.leaves();
    this.ask();
  }
  private leaves(): void {
    const { left } = this.under;
    if (this.isOpen()) left.unlinked = { whole: this.isWhole(), words: this.words };
    else delete left.unlinked;
  }

  /** The keys go to its head, and it is open. */
  enter(): void {
    if (!this.isOpen()) this.press();
    void this.under.toPart("head").then(() => this.heading?.focus({ preventScroll: true }));
  }

  private draws(one: Drawn): void {
    this.drawn.push(one);
    onCleanup(() => this.drawn.splice(this.drawn.indexOf(one), 1));
  }

  /** The entry where the keys are has left the list: they go on to the next one, before the browser gives them to the text. */
  private movesOn(): void {
    const at = this.drawn.findIndex(({ entry }) => entry.contains(document.activeElement));
    if (at < 0) return;
    const stays = ({ hit }: Drawn): boolean => hit() !== undefined;
    const here = this.drawn[at]!;
    if (stays(here)) return;
    this.drawn.sort((a, b) => (a.entry.compareDocumentPosition(b.entry) & Node.DOCUMENT_POSITION_FOLLOWING ? -1 : 1));
    const nth = this.drawn.indexOf(here);
    const next = this.drawn.slice(nth).find(stays) ?? this.drawn.slice(0, nth).filter(stays).at(-1);
    (next?.entry ?? this.heading)?.focus({ preventScroll: true });
  }

  private head(): JSX.Element {
    const number = (): number | null => (this.isOpen() ? this.count() : this.last());
    const title = (): string | undefined => (this.isOpen() || this.last() === null ? undefined : say("unlinked.old"));
    return (
      <header class="references unlinked">
        <button ref={(it) => (this.heading = it)} class="list-name folds" aria-expanded={this.isOpen()} title={title()} onClick={() => this.press()}>
          {say("unlinked.title")}
          <When when={number() !== null}>
            <span class="chip" classList={{ old: !this.isOpen() }}>
              {this.isOpen() ? sayNumber(number()!) : say("unlinked.before", { n: sayNumber(number()!) })}
            </span>
          </When>
        </button>
        <When when={this.isOpen()}>
          <When when={this.count() === 0 && this.answer()?.whole === "Yes"}>
            <span class="none">{say("unlinked.none")}</span>
          </When>
          <button
            class="quiet open-all"
            aria-pressed={this.isWhole()}
            onClick={() => {
              this.setWhole(!this.isWhole());
              this.leaves();
              this.under.changed();
            }}
          >
            {say(this.isWhole() ? "unlinked.excerpts" : "unlinked.whole")}
          </button>
          <button class="quiet narrow" classList={{ drawn: !this.isNarrowed() }} title={say("references.narrow")} aria-pressed={this.isNarrowed()} onClick={() => void openFilters(this.under.core, this.narrowing())}>
            <span>{this.isNarrowed() ? narrowedBy(this.words, this.answer()?.filters ?? NONE) : say("references.narrow")}</span>
          </button>
          <Lacks answer={this.answer()} failed={this.live()?.failed() ?? false} again={() => this.live()?.retry()} />
        </When>
      </header>
    );
  }

  /** The words round each place, each place a button that goes there, and the way to make links of them. */
  private found(name: PageName, hit: () => Hit | undefined, isAlone: boolean): JSX.Element {
    const { frame, page: to } = this.under;
    const open = (): readonly Mentioned[] => (hit()?.mentions ?? []).filter((m) => m.can_link);
    const link = (e: MouseEvent & { readonly currentTarget: HTMLElement }): void => {
      // the button goes when the links are there
      if (document.activeElement === e.currentTarget) e.currentTarget.closest<HTMLElement>(".mentions")?.focus({ preventScroll: true });
      frame.window.wish({ LinkMentions: { to, letters: open().map((m) => m.letters) } }, "Nothing", null, null);
    };
    const go = (e: MouseEvent, letters: Letters): void => frame.goToLetters(name, letters, howOf(e));
    return (
      <div class="mentions" tabIndex={-1} ref={(entry) => this.draws({ entry, hit })}>
        <span class="words" dir="auto" classList={{ whole: !isAlone }}>
          <For each={pieces(hit())}>
            {(piece) =>
              piece.mention ? (
                <button class="mention" title={say("unlinked.go")} onClick={(e) => go(e, piece.mention!.letters)} onAuxClick={(e) => e.button === 1 && go(e, piece.mention!.letters)}>
                  {piece.words}
                </button>
              ) : (
                <When when={isAlone}>{piece.words}</When>
              )
            }
          </For>
        </span>
        <When when={open().length}>
          <button class="quiet link" onClick={link}>
            {sayCount("unlinked.link", open().length)}
          </button>
        </When>
      </div>
    );
  }
}

/** An entry on the screen; `hit`: undefined when it isn't in the answer any more. */
interface Drawn {
  readonly entry: HTMLElement;
  readonly hit: () => Hit | undefined;
}

interface Piece {
  readonly words: string;
  readonly mention: Mentioned | null;
}
/** The excerpt with its places; those that stand further down come behind it, each by its number. */
function pieces(hit: Hit | undefined): readonly Piece[] {
  if (!hit) return [];
  const all: Piece[] = [];
  let at = 0;
  hit.marks.forEach(([from, to], i) => {
    all.push({ words: hit.words.slice(at, from), mention: null }, { words: hit.words.slice(from, to), mention: hit.mentions[i] ?? null });
    at = to;
  });
  all.push({ words: hit.words.slice(at), mention: null });
  hit.mentions.slice(hit.marks.length).forEach((mention, i) => all.push({ words: say("unlinked.further", { n: sayNumber(hit.marks.length + i + 1) }), mention }));
  return all.filter((piece) => piece.words);
}
