// What a kept search finds (chapter 07): its pages or its blocks, to walk through with the arrows and to open; as a list or as a
// table. Where a query stands on a page, `queries.tsx` shows the same as blocks to write in.
import { filterOff, filterOn } from "./computed-error";
import { type Accessor, createMemo, createSignal, For, Index, type JSX, untrack, Show as When } from "solid-js";
import type { Answer, AskedQuery, BlockId, Field, Half, LookChange, NotRun, PageName, Search } from "../channel";
import { say, sayCount } from "../speech";
import { said, searchText } from "../surface";
import { AnswerTable, CellOf, TotalsOf } from "./answer-table";
import { Lacks, Marked, More, sectionsOf } from "./entries";
import type { Frame, How } from "./frame";
import { howOf, type Pressed } from "./how";
import { answerTo, once } from "./leading";
import { downFirst, isSameField, nameOfField, type ShownQuery } from "./look";
import { nameOfBlock } from "./names";
import { named, NameLine } from "./name-line";
import { boxOf, IconButton, pointOf } from "./parts";
import { Alternatives, unlessSo, whyLeftOut, whyNot } from "./queries";
import "./queries.css";
import "./entries.css";
import "./hits.css";
import "./parts/list.css";

/** So many are shown at first, and twice as many each time one asks for more. */
const FIRST = 50;
/** More than any graph has. */
const ALL = 1_000_000_000;

/** A result, or a line above some. */
type Line = { readonly at: number; readonly draw: () => JSX.Element } | { readonly at: null; readonly draw: () => JSX.Element };

/** One of the results: where it leads. */
export interface Goal {
  /** The same for the same result in the next answer, until Tine is closed: after a start the blocks have other numbers. */
  readonly key: string;
  /** Its page, and which of its results there: to find it again after a start. */
  readonly place: string;
  readonly page: PageName;
  /** Null: the page itself was found. */
  readonly block: BlockId | null;
}

export const openGoal = (frame: Frame, { page, block }: Goal, how: How): void => (block === null ? frame.go({ Page: page }, how) : frame.goToBlock(page, block, how));

/** One of the two answers of a search, or the only one. */
export interface Found extends ShownQuery {
  readonly half: Half | null;
  readonly goals: Accessor<readonly Goal[]>;
  /** What was asked last is answered, as far as it can be. */
  readonly isThere: Accessor<boolean>;
  readonly more: Accessor<number>;
  readonly showMore: () => void;
  readonly most: Accessor<number>;
  readonly answer: Accessor<Answer | null>;
  readonly notRun: Accessor<NotRun | null>;
  /** How many there are; empty if it was not run. */
  readonly words: Accessor<string>;
  readonly failed: Accessor<boolean>;
  readonly again: () => void;
}

/** The results stay where they are: what is opened comes in a tab of its own, unless he says otherwise by a key. */
export function howFrom(e: Pressed & { readonly altKey: boolean }): How {
  if (e.altKey) return "here";
  const how = howOf(e);
  return how === "here" ? "front" : how;
}

export function found(frame: Frame, search: Accessor<Search>, half: Half | null, most: number, change: (change: LookChange, ofPages: boolean) => void): Found {
  const [wanted, setWanted] = createSignal(Math.max(most, FIRST));
  const [draw, setDraw] = createSignal(Math.floor(Math.random() * 2 ** 32));
  const asked = createMemo(
    (): AskedQuery => {
      const { asks, looks, here } = search();
      return { ...searchText(asks), looks, here, within: null, draw: draw(), half, seen: [], stays: [] };
    },
    undefined,
    { equals: (a, b) => JSON.stringify(a) === JSON.stringify(b) },
  );
  let previous: AskedQuery | undefined;
  const answer = answerTo(frame.core, () => {
    const query = asked();
    if (previous && previous.text !== query.text) setWanted(FIRST);
    previous = query;
    return { asks: { Query: query }, most: untrack(wanted) };
  });
  const arranged = (): Answer["arranged"] => answer()?.arranged ?? null;
  const notRun = (): NotRun | null => {
    const rows = answer()?.rows;
    return rows && "NotRun" in rows ? rows.NotRun : null;
  };
  const words = (): string => {
    if (notRun()) return "";
    if (!arranged() || answer()!.whole === "StillLooking") return say("list.looking");
    const { results, matches } = arranged()!;
    if (results < matches) return say("query.sampled", { n: results, of: matches });
    return it.ofPages() ? sayCount("seek.pages", results) : sayCount("seek.blocks", results);
  };
  const goals = createMemo((): readonly Goal[] => {
    const now = answer();
    if (!now?.arranged) return [];
    const counted = (): ((of: string) => string) => {
      const seen = new Map<string, number>();
      return (of) => {
        const nth = (seen.get(of) ?? 0) + 1;
        seen.set(of, nth);
        return `${half} ${of} ${nth}`;
      };
    };
    // in several groups one may stand more than once
    const [key, place] = [counted(), counted()];
    if ("Names" in now.rows) return now.rows.Names.map(({ name }) => ({ key: key(said(name)), place: place(said(name)), page: name, block: null }));
    return sectionsOf(now).flatMap((on) => on.blocks.map(({ block }) => ({ key: key(String(block)), place: place(said(on.name)), page: on.name, block })));
  });
  const it: Found = {
    half,
    isSearch: true,
    isUnder: false,
    notRun,
    words,
    core: frame.core,
    arranged,
    goals,
    isThere: () => answer.failed() || (answer.current() && answer()?.whole !== "StillLooking"),
    answer,
    failed: answer.failed,
    most: wanted,
    again: answer.retry,
    more: () => answer()?.more ?? 0,
    showMore: () => answer.most(setWanted(wanted() * 2)),
    search,
    showsBlocks: () => false,
    ofPages: () => "Names" in (answer()?.rows ?? {}),
    change: (how) => (change(arranged() ? unlessSo(how, arranged()!.plain) : how, it.ofPages()), true),
    drawAgain: () => void setDraw((draw() + 1) % 2 ** 32),
    openLevels: () => {},
    asked,
    copy: async () => {
      const answer = await once(frame.core, { QueryAsText: asked() }, ALL, frame.window.signal);
      const text = answer && "Text" in answer.rows ? answer.rows.Text : null;
      if (text === null || (await frame.window.clipboard.put({ text, clip: null })) === false) frame.window.around.notCopied();
    },
  };
  return it;
}

/** `marked`: which of the results, if it is one of these. */
export function FoundView(props: { readonly frame: Frame; readonly of: Found; readonly id: string; readonly marked: number | null; readonly pick: (at: number, by: MouseEvent) => void }): JSX.Element {
  const it = props.of;
  const answer = it.answer;
  const { notRun, words } = it;
  /** By this field, then the other way round, then as it was. */
  const sort = (field: Field): void => {
    const [now] = it.arranged()?.order ?? [];
    const isBy = now !== undefined && isSameField(now.field, field);
    const first = downFirst(field);
    it.change({ Sort: isBy && now.descending !== first ? null : [{ field, descending: isBy ? !first : first }] });
  };
  const list = (): readonly Line[] => {
    const now = answer();
    const arranged = it.arranged();
    if (!now || !arranged || arranged.view === "Table") return [];
    const results: readonly (() => JSX.Element)[] =
      "Names" in now.rows
        ? now.rows.Names.map((name) => () => <NameLine of={named(name)} />)
        : sectionsOf(now).flatMap((on) =>
            on.blocks.map((hit) => () => (
              <span class="hit">
                <span class="note">{[said(on.name), ...hit.above.map((above) => nameOfBlock(above.words))].join(" › ")}</span>
                <span>
                  <Marked hit={hit} />
                </span>
                <When when={hit.inside.length}>
                  <span class="note">{sayCount("query.inside", hit.inside.length)}</span>
                </When>
              </span>
            )),
          );
    const lines = results.map((draw, at): Line => ({ at, draw }));
    if (!arranged.groups.length) return lines;
    let from = 0;
    return arranged.groups
      .filter((group) => group.shown)
      .flatMap((group) => {
        const head = (): JSX.Element => (
          <div class="group">
            <strong>{group.of.length ? <CellOf frame={props.frame} cell={group.of} /> : say("query.nothing", { field: nameOfField(arranged.group!) })}</strong>
            <span class="none">{say("query.results", { n: group.results })}</span>
            <TotalsOf totals={group.totals.filter((total) => total.of !== "Count")} />
          </div>
        );
        return [{ at: null, draw: head }, ...lines.slice(from, (from += group.shown))];
      });
  };
  const lines = createMemo(list);
  const press = (at: number) => ({
    onMouseDown: (e: MouseEvent) => (e.target as Element).closest("button") || e.preventDefault(), // the focus stays where he types
    onClick: (e: MouseEvent) => (e.target as Element).closest("button") || props.pick(at, e),
    onAuxClick: (e: MouseEvent) => e.button === 1 && !(e.target as Element).closest("button") && props.pick(at, e),
    onContextMenu: (e: MouseEvent) => {
      const goal = it.goals()[at];
      if (goal?.block === null && !(e.target as Element).closest("button")) props.frame.menuOf({ Page: goal.page }, e);
    },
  });
  return (
    <section id={`${props.id}-part`} aria-label={it.half === "Pages" ? say("seek.ofPages") : say("seek.ofBlocks")}>
      <header class="query" onContextMenu={(e) => (e.preventDefault(), props.frame.menu("query", say("query.look"), { query: it }, pointOf(e)))}>
        <strong class="count">{words()}</strong>
        <When when={!notRun()}>
          <IconButton of="settings" words={say("query.look")} does={(e) => props.frame.menu("query", say("query.look"), { query: it }, boxOf(e.currentTarget))} />
        </When>
        <Lacks answer={answer()} failed={it.failed()} again={it.again} />
        <When when={notRun()}>{(why) => <p class="problem">{whyNot(why())}</p>}</When>
        <When when={filterOn(answer())}>{(words) => <span class="none">{words()}</span>}</When>
        <When when={filterOff(answer())}>{(why) => <p class="problem">{why()}</p>}</When>
        <For each={answer()?.left_out}>{(part) => <p class="problem">{whyLeftOut(part)}</p>}</For>
        <Alternatives frame={props.frame} query={it} answer={answer()} />
        <When when={it.arranged()?.view !== "Table" && it.arranged()?.totals.length}>
          <TotalsOf totals={it.arranged()!.totals} />
        </When>
      </header>
      <When
        when={it.arranged()?.view === "Table"}
        fallback={
          <div class="list" role="listbox" id={props.id} aria-label={it.half === "Pages" ? say("seek.ofPages") : say("seek.ofBlocks")}>
            <Index each={lines()}>
              {(line) => (
                <When when={line().at !== null} fallback={line().draw()}>
                  <div role="option" id={`${props.id}-${line().at}`} aria-selected={props.marked === line().at} {...press(line().at!)}>
                    {line().draw()}
                  </div>
                </When>
              )}
            </Index>
          </div>
        }
      >
        <When when={it.arranged()!.results}>
          <AnswerTable frame={props.frame} answer={answer} sort={sort} walked={{ id: props.id, marked: () => props.marked, how: howFrom }} />
        </When>
      </When>
      <When when={it.more()}>
        <More left={it.more()} show={it.showMore} />
      </When>
    </section>
  );
}
