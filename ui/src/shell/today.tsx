// What shows with today, under its blocks (chapter 06): open tasks with a date, the queries of the settings; or in place of
// all these what one page of the user's says, which arranges it. Nothing is written by looking, and what says nothing takes no room.
import { createEffect, createRoot, createSignal, For, type JSX, onCleanup, Show as When } from "solid-js";
import { unwrap } from "solid-js/store";
import type { Answer, Asking, BlockId, Core, Name, OutlineRow, PageId, PageName as Page, Question, QueryText } from "../channel";
import { say, sayCount } from "../speech";
import { arrangesToday, type Part, sectionsOfToday, tasksOfPage } from "../surface";
import { freePage } from "./arranged";
import { isSameDay, onNewDay, today } from "./days";
import { boxed, inText, More, PageName, underPage } from "./entries";
import type { Frame, LeftBox } from "./frame";
import { answerTo, type Live, once } from "./leading";
import { type Ahead, Answers, saysNothing, type Stands } from "./queries";
import type { Giver, Under } from "./under";
import "./today.css";
import "./tree.css";

const theQuery = ({ text, language, looks }: QueryText, here: Page | null): Question => ({ Query: { text, language, looks, here, within: null, draw: 0, half: null, seen: [], stays: [] } });
const whichArranges = (): Question => theQuery(arrangesToday(), null);
const firstOf = (answer: Answer): Name | undefined => ("Names" in answer.rows ? answer.rows.Names[0] : undefined);

const sections = (frame: Frame): ReturnType<typeof sectionsOfToday> => sectionsOfToday(unwrap(frame.settings), say("today.due"), say("today.overdue"));

/** The page that arranges it; undefined: none does, and the settings say what shows. */
export const arrangesIt = async (frame: Frame, place: AbortSignal): Promise<Page | undefined> => {
  const answer = await once(frame.core, whichArranges(), 1, place);
  return answer ? firstOf(answer)?.name : undefined;
};

/** The page that arranges it, to go there; the first time it is made, with what shows now. */
export async function arrangeToday(frame: Frame): Promise<boolean> {
  const { signal } = frame;
  const answer = await once(frame.core, whichArranges(), 1, signal);
  if (!answer) throw new Error();
  const there = firstOf(answer);
  if (there) return frame.go({ Page: there.name }), true;
  const free = await freePage(frame, say("today.title"), signal);
  if (!free || !(await frame.window.accept({ ArrangeToday: { page: free.page, sections: sections(frame).map(({ text }) => text) } }))) return false;
  if (!signal.aborted) frame.go({ Page: free.name }); // else he has gone elsewhere himself
  return true;
}

/** What stands round an answer is made to stand under a row, and begins where that has its text; here it is under a page. */
/** One of the two ways in which it is arranged. */
interface Way {
  parts(): readonly Part[];
  /** They are folded otherwise now, or the settings name others. */
  anew?(): void;
  end(): void;
}

/** Under the page of today, and of no other day. */
export class Today implements Giver {
  private readonly under: Under;
  private readonly undo: () => void;
  private asking: Asking | null = null;
  private hasTaskLine = false;
  private way: (Way & { readonly page: PageId | null }) | null = null;

  constructor(under: Under) {
    this.under = under;
    const endsLine = createRoot((end) => {
      createEffect(() => {
        const { made, style } = under.frame.device.dress;
        const has = made?.has_task_line === true && style === null;
        if (has === this.hasTaskLine) return;
        this.hasTaskLine = has;
        under.changed();
      });
      return end;
    });
    const endsDay = onNewDay(() => this.begin());
    this.undo = () => (endsLine(), endsDay());
    this.begin();
  }

  /** Perhaps this page is today only now, or no longer. */
  private begin(): void {
    const { core, column, section, changed } = this.under;
    const day = column.stands.dayAt(section);
    if (!day || !isSameDay(day, today())) return this.leave(), changed();
    this.asking ??= core.ask(whichArranges(), 1, (answer) => {
      if (!answer) return; // Tine broke down over it: what shows stays
      const page = firstOf(answer);
      if (!page && answer.whole !== "Yes") return;
      const id = page?.page ?? null;
      if (this.way && this.way.page === id) return;
      this.way?.end();
      this.way = page && id !== null ? new Arranged(this.under, id) : new Standard(this.under);
      changed();
    });
  }
  private leave(): void {
    this.asking?.end();
    this.way?.end();
    [this.asking, this.way] = [null, null];
  }
  end(): void {
    this.undo();
    this.leave();
  }
  sectionsOfToday(): void {
    this.way?.anew?.();
  }

  parts(): Part[] {
    const parts = this.way?.parts() ?? [];
    const tasks: Part[] = this.way && this.hasTaskLine ? [{ key: "tasks", box: underPage(boxed(0, () => <TaskLine core={this.under.core} page={this.under.page} />), true), shows: null, levels: null }] : [];
    if (!parts.length) return tasks;
    // sections stand in boxes; the blocks of the page that arranges it do not, and are told from those of the day by a line
    const line: Part[] = this.way instanceof Arranged ? [{ key: "line", box: boxed(21, () => <hr class="today-line" />), shows: null, levels: null }] : [];
    return [...tasks, ...line, ...parts, { key: "arrange", box: boxed(46, () => this.foot()), shows: null, levels: null }];
  }
  private foot(): JSX.Element {
    return (
      <footer class="today-foot">
        <button title={say("command.go/arrange-today")} onClick={() => this.under.frame.choose("go/arrange-today", { column: this.under.column })}>
          {say("today.arrange")}
        </button>
      </footer>
    );
  }
}

/** How many tasks of the page are open, and how many in progress; a theme may ask for it. Without any it takes no room. */
function TaskLine(props: { readonly core: Core; readonly page: Page }): JSX.Element {
  const [open, inProgress] = [false, true].map((areInProgress) => answerTo(props.core, () => ({ asks: theQuery(tasksOfPage(areInProgress), props.page), most: 0 }))) as [Live, Live];
  const words = (): string => [open()?.more ? sayCount("today.open", open()!.more) : "", inProgress()?.more ? sayCount("today.inProgress", inProgress()!.more) : ""].filter(Boolean).join(" · ");
  return <When when={words()}>{(words) => <p class="today-tasks">{words()}</p>}</When>;
}

/** The sections of Tine, and those of the settings. */
class Standard implements Way {
  readonly page = null;
  private readonly under: Under;
  private readonly all = new Map<string, { readonly answers: Answers; readonly parts: { now: readonly Part[] } }>();
  private isWhole = false;

  constructor(under: Under) {
    this.under = under;
    this.anew();
  }

  /** As the settings are now, and as they were folded. */
  anew(): void {
    const { frame, core, column, section, changed } = this.under;
    const old = new Map(this.all);
    this.all.clear();
    this.isWhole = false;
    for (const { key: name, query, folded: usual } of sections(frame)) {
      if (this.all.has(name)) continue; // written twice it says the same
      const before = old.get(name);
      const parts = before?.parts ?? { now: [] };
      const folded = frame.now.today.find((left) => left.section === name)?.folded ?? usual;
      const stands: Stands = {
        key: name,
        query: { ...query, collapsed: false },
        folded,
        gathers: true,
        within: null,
        show: (its) => {
          parts.now = its.map((part) => ({ ...part, key: `${name} ${part.key}`, box: part.box && underPage(part.box) }));
          if (this.isWhole) changed();
        },
        fold: () => frame.keepToday(name, !folded),
        unfold: (levels) => column.unfoldFeet(section, levels, (key) => parts.now.some((part) => key.endsWith(part.key))),
        copy: (coming) => column.transfer.copyText(coming),
        written: null,
      };
      old.delete(name);
      this.all.set(name, { answers: before?.answers ?? new Answers(frame, core, stands), parts });
      before?.answers.take(stands);
    }
    for (const { answers } of old.values()) answers.end();
    this.isWhole = true;
    changed();
  }

  parts(): readonly Part[] {
    const all = [...this.all.values()];
    // what can't be read is missing in each of them, and said once
    return all.flatMap(({ answers, parts }, at) => (!answers.isSilent() || (at === 0 && answers.hasUnread()) ? parts.now : []));
  }

  end(): void {
    for (const { answers } of this.all.values()) answers.end();
    this.all.clear();
  }
}

/** Something on that page, and what stands under it. */
interface Node {
  readonly row: OutlineRow;
  readonly under: Node[];
}
function treeOf(rows: readonly OutlineRow[]): readonly Node[] {
  const top: Node[] = [];
  const above: Node[] = [];
  for (const row of rows) {
    const node = { row, under: [] };
    while (above.length && above.at(-1)!.row.depth >= row.depth) above.pop();
    (above.at(-1)?.under ?? top).push(node);
    above.push(node);
  }
  return top;
}

/** The blocks of a page of the user's: those there, to write in, with their folds. */
class Arranged implements Way {
  readonly page: PageId;
  private readonly under: Under;
  private readonly outline: Asking;
  private tree: readonly Node[] = [];
  /** Whether what a block asks has an answer. */
  private readonly asked = new Map<BlockId, Ahead>();

  constructor(under: Under, page: PageId) {
    [this.under, this.page] = [under, page];
    this.outline = under.core.ask({ Outline: { Page: page } }, 0, (answer) => answer && "Outline" in answer.rows && this.take(answer.rows.Outline.rows));
  }

  private take(rows: readonly OutlineRow[]): void {
    this.tree = treeOf(rows);
    const asking = new Set(rows.filter((row) => row.asks).map((row) => row.block));
    for (const [block, its] of this.asked)
      if (!asking.has(block)) {
        its.end();
        this.asked.delete(block);
      }
    for (const { block, asks, folded } of rows) {
      if (!asks) continue;
      const query = asks === "Upcoming" ? null : asks.Query;
      const its = this.asked.get(block);
      if (!its) this.asked.set(block, query ? this.under.queries.askAhead(this.page, block, query, folded, this.under.changed) : this.upcoming());
      else if (query) its.take(query, folded);
    }
    this.under.changed();
  }

  /** Only how much there is: its own block shows it. */
  private upcoming(): Ahead {
    let isSilent = true;
    const asking = this.under.core.ask(daysToCome(), 0, (answer) => {
      const is = answer !== null && saysNothing(answer);
      if (is === isSilent) return;
      isSilent = is;
      this.under.changed();
    });
    return { isSilent: () => isSilent, take: () => {}, end: () => asking.end() };
  }

  private isSilent({ row, under }: Node): boolean {
    const isEmpty = "Heading" in row.is && !row.is.Heading.trim();
    const says = row.asks ? this.asked.get(row.block)?.isSilent() === false : !isEmpty && !under.length;
    return !says && under.every((node) => this.isSilent(node));
  }
  private silentUnder({ under }: Node): BlockId[] {
    return under.flatMap((node) => (this.isSilent(node) ? [node.row.block] : this.silentUnder(node)));
  }

  parts(): readonly Part[] {
    const seen = this.tree.filter((node) => !this.isSilent(node));
    return seen.map((node): Part => ({ key: `block ${node.row.block}`, box: null, shows: { page: this.page, block: node.row.block }, levels: "asThere", asks: true, isOfEachDay: true, without: this.silentUnder(node) }));
  }

  end(): void {
    this.outline.end();
    for (const its of this.asked.values()) its.end();
    this.asked.clear();
  }
}

const daysToCome = (): Question => ({ Days: { today: today(), ahead: true } });
/** So many days are shown at first, and twice as many each time one asks for more. */
const FIRST = 30;

/** In the place of `{{upcoming}}`: the days after today with notes or mentions, the nearest first. `left`: how the user has left this one. */
export function drawUpcoming(frame: Frame, core: Core, box: HTMLElement, left: LeftBox): () => void {
  return inText(box, Object.assign(document.createElement("span"), { className: "names-under upcoming" }), () => {
    const [isOpen, open] = createSignal(left.isOpen);
    const turn = (): void => left.keep(open(!isOpen()));
    const [day, turns] = createSignal(today());
    const undo = onNewDay(turns);
    const [most, setMost] = createSignal(FIRST);
    onCleanup(undo);
    const answer = answerTo(core, () => (day(), { asks: daysToCome(), most: isOpen() ? most() : 0 }));
    const days = (): readonly Name[] => {
      const rows = answer()?.rows;
      return isOpen() && rows && "Names" in rows ? rows.Names : [];
    };
    const count = (): number => {
      const now = answer();
      return now ? now.more + ("Names" in now.rows ? now.rows.Names.length : 0) : 0;
    };
    return (
      <>
        <button class="fold" aria-label={say("today.foldUpcoming")} aria-expanded={isOpen()} onClick={turn} />
        <strong>{say("today.upcoming")}</strong> <span class="none">{answer() && sayCount("today.days", count())}</span>
        <When when={days().length}>
          <ul class="tree">
            <For each={days()}>
              {({ name, page }) => (
                <li>
                  <PageName frame={frame} name={name} missing={page === null} />
                </li>
              )}
            </For>
          </ul>
          <When when={answer()?.more}>{(more) => <More left={more()} show={() => setMost(2 * most())} />}</When>
        </When>
      </>
    );
  });
}
