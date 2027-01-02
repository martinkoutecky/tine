// By what a list of references is narrowed (chapter 04): words, pages and states of tasks that must stand in an entry or
// must not. One box for all; each choice is done at once, and the box stays for the next.
import { createSignal } from "solid-js";
import type { Core, Filters, PageName, Question } from "../channel";
import { say, sayCount, sayList } from "../speech";
import { holds, said } from "../surface";
import { isOnlyShown, isSamePage } from "./names";
import { openPicker } from "./parts";
import type { Under } from "./under";

/** So many names are offered. */
const MOST = 200;

/** What a list of references is narrowed by, and how it is told of a change. */
export interface Narrowing {
  readonly page: PageName;
  /** It is the list of places that only say the name. */
  readonly unlinked?: true;
  readonly words: string;
  /** As the page says, or this device. */
  readonly filters: Filters;
  /** Null: the page itself has them. */
  readonly given: Filters | null;
  readonly narrow: (words: string, filters: Filters) => Narrowing;
}

function beside({ page, words, given: filters, unlinked }: Narrowing, typed: string): Question {
  const of = { page, words, filters, typed };
  return unlinked ? { BesideMentions: of } : { BesideLinksTo: of };
}

/** `with Soil, TODO, without Rain` */
export function narrowedBy(words: string, { with: must, without }: Filters): string {
  const all = [...(words ? [`"${words}"`] : []), ...must.map(said)];
  const parts = [...(all.length ? [say("references.with", { names: sayList(all) })] : []), ...(without.length ? [say("references.without", { names: sayList(without.map(said)) })] : [])];
  return say("references.narrowed", { by: parts.join("; ") });
}

/** On the page, as Logseq does; as long as nothing is written there, on this device. */
export function keepFilters({ frame, column, section, page }: Under, filters: Filters): void {
  const given = column.told.given.find((g) => g.section === section);
  if (!given) return;
  const isBare = frame.window.rows(section).every((row) => row.state === "Empty");
  frame.keepList(page, (list) => void (list.filters = isBare ? filters : null));
  if (!isBare) frame.window.wish({ Filter: { page: given.page, filters } }, "Nothing", null, section);
}

type Line = { readonly words: string } | { readonly name: PageName; readonly is: "with" | "without" | null; readonly entries: number | null };

export function openFilters(core: Core, first: Narrowing): void {
  const [now, setNow] = createSignal(first);
  const chosen = (): readonly Line[] => {
    const { words, filters } = now();
    return [
      ...(words ? [{ words }] : []),
      ...filters.with.map((name): Line => ({ name, is: "with", entries: null })),
      ...filters.without.map((name): Line => ({ name, is: "without", entries: null })),
    ];
  };
  const isChosen = (name: PageName): boolean => [...now().filters.with, ...now().filters.without].some((n) => isSamePage(n, name));
  openPicker<Line>({
    hint: say("filters.hint"),
    asks: { core, needs: 1, questions: (typed) => [{ asks: beside(now(), typed), most: MOST }] },
    entries: (typed, [answer]) => {
      const names = answer && "Names" in answer.rows ? answer.rows.Names : [];
      const offered = names.filter((n) => !isChosen(n.name) && !isOnlyShown(n.name)).map((n): Line => ({ name: n.name, is: null, entries: n.links }));
      if (!typed.trim()) return [...chosen(), ...offered];
      return [...chosen().filter((line) => "name" in line && holds(said(line.name), typed)), ...offered, { words: typed.trim() }];
    },
    same: (line) => ("words" in line ? "words" : `name ${line.name}`),
    // also when the box is closed before the answer has come that an Enter waits for: the choice holds
    stays: true,
    draw: (line) =>
      "words" in line ? (
        <span>{line.words === now().words ? say("filters.words", { words: line.words }) : say("filters.byWords", { words: line.words })}</span>
      ) : (
        <>
          <span>{line.is === "with" ? say("filters.with", { name: said(line.name) }) : line.is === "without" ? say("filters.without", { name: said(line.name) }) : said(line.name)}</span>
          <kbd>{line.entries === null ? "" : sayCount("filters.entries", line.entries)}</kbd>
        </>
      ),
    pick: (line) => {
      const { words, filters, narrow } = now();
      setNow("words" in line ? narrow(line.words === words ? "" : line.words, filters) : narrow(words, turned(filters, line.name, line.is)));
    },
    none: () => say("filters.none"),
    foot: () => say("filters.foot"),
  });
}

/** What is chosen goes from "must" to "must not", and then away. */
function turned(filters: Filters, name: PageName, is: "with" | "without" | null): Filters {
  const others = { with: filters.with.filter((n) => !isSamePage(n, name)), without: filters.without.filter((n) => !isSamePage(n, name)) };
  if (is === "with") return { ...others, without: [...others.without, name] };
  return is === "without" ? others : { ...others, with: [...others.with, name] };
}
