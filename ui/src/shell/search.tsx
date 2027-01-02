// The one box to jump and to search (chapter 07): pages and days by name, blocks by their words, commands. With nothing typed
// it lists the pages visited last. The core finds and orders; a new page is offered here, as every name leads to one (P6).
import { createSignal, type JSX } from "solid-js";
import { type Answer, type Hit, isPublished, type PageId, type PageName, type Question, type Section, type Show } from "../channel";
import { inEnglish, say, sayCount } from "../speech";
import { begins, pageName, said } from "../surface";
import type { Do } from "./do";
import { Marked } from "./entries";
import type { Frame, Here, How } from "./frame";
import { howOf, type Pressed } from "./how";
import { type Named, named, NameLine } from "./name-line";
import { nameOfShow, isSamePage } from "./names";
import { commandLines, type CommandLine, ranked } from "./palette";
import { layers, openPicker, type Part, type Picking } from "./parts";
import { view, type ViewName, views } from "./views";
import { forWords } from "./views/search";
import "./hits.css";

interface OfPage {
  readonly page: Named;
}
interface OfBlock {
  readonly block: Hit;
  readonly on: Section;
}
interface OfCommand {
  readonly command: CommandLine;
}
/** A place that is no page and has a name of its own. */
interface OfPlace {
  readonly place: Show;
}
/** So many more there are, and the question that knows them. */
interface OfMore {
  readonly more: number;
  readonly question: number;
  readonly of: keyof typeof MORE;
}
const MORE = { pages: "search.morePages", blocks: "search.moreBlocks", templates: "search.moreTemplates" } as const;
/** What was typed, to go on with in a tab that stays; `pages`: these are looked for too. */
interface OfKept {
  readonly keep: string;
  readonly pages: boolean;
}
type Line = OfPage | OfPlace | OfBlock | OfCommand | OfMore | OfKept;

/** What is asked: for the page of just this name, for names, for the words of blocks. */
type Asked = "exact" | "names" | "words";
/** Among what one looks. */
type Way = "all" | "names" | "blocks" | "page";
const ASKED: Readonly<Record<Way, readonly Asked[]>> = { all: ["exact", "names", "words"], names: ["exact", "names"], blocks: ["words"], page: ["words"] };
const PAGES = 20;
const BLOCKS = 50;
/** As many as today's Tine has room for before the blocks: with three, one of the two sidebars was missing. */
const COMMANDS = 9;

const question = (asked: Asked, typed: string, on: PageId | null): { readonly asks: Question; readonly most: number } =>
  ({
    exact: { asks: { Named: { names: [pageName(typed)] } }, most: 1 },
    names: { asks: { Names: { typed } }, most: PAGES },
    words: { asks: { Words: { typed, on } }, most: BLOCKS },
  })[asked];

const namesIn = (answer: Answer | null | undefined): readonly Named[] => (answer && "Names" in answer.rows ? answer.rows.Names.map(named) : []);
const moreOf = (answer: Answer | null | undefined, question: number, of: OfMore["of"]): readonly OfMore[] => (answer?.more ? [{ more: answer.more, question, of }] : []);

const allPlaces = (): readonly OfPlace[] => [{ place: "Journal" }, ...(Object.keys(views) as ViewName[]).filter((name) => !views[name].title).map((name) => ({ place: view(name) }))];

const englishOfPlace = (place: Show): string => (place === "Journal" ? inEnglish("place.journals") : typeof place !== "string" && "View" in place ? inEnglish(`view.${place.View.name}` as "view.all-pages") : "");

/**
 * The page of exactly this name comes first, then a place that is called so. One that only begins so stands behind the pages
 * if one of them does, too; a new page is first only if nothing begins with what was typed.
 */
function pages(typed: string, [its, all]: readonly (Answer | null | undefined)[]): readonly Line[] {
  const own = typed.trim();
  const names = namesIn(all);
  const doesBegin = (n: Named): boolean => n.by_sound === "Begins" || begins(said(n.name), own);
  const places = allPlaces().filter(({ place }) => begins(nameOfShow(place), own) || begins(englishOfPlace(place), own));
  const isCalledSo = places.some(({ place }) => isSamePage(pageName(nameOfShow(place)), pageName(own)) || isSamePage(pageName(englishOfPlace(place)), pageName(own)));
  const found = names.map((page) => ({ page }));
  const more = moreOf(all, 1, "pages");
  if (names.some((n) => isSamePage(n.name, pageName(own)))) return [...found.slice(0, 1), ...places, ...found.slice(1), ...more];
  const [exact] = namesIn(its);
  if (exact && !exact.is_missing && isSamePage(exact.name, pageName(own))) return [{ page: exact }, ...places, ...found, ...more];
  const anew = { page: { name: pageName(own), alias_of: null, is_day: exact?.is_day ?? false, is_missing: true } };
  // in four steps: the letters go before the sound, and in each what begins so goes first; "new page" stands behind the last that does
  const step = (bySound: boolean, does: boolean) => found.filter(({ page }) => !!page.by_sound === bySound && doesBegin(page) === does);
  const [begin, hold, soundSo, holdSound] = [step(false, true), step(false, false), step(true, true), step(true, false)];
  const [ahead, behind] = soundSo.length ? [[...begin, ...hold, ...soundSo], holdSound] : [begin, [...hold, ...holdSound]];
  const first = isCalledSo ? [...places, ...ahead] : [...ahead, ...places];
  return [...first, ...(isPublished ? [] : [anew]), ...behind, ...more];
}

function blocks(answers: readonly (Answer | null | undefined)[], at: number): readonly Line[] {
  const answer = answers[at];
  const all = answer && "Blocks" in answer.rows ? answer.rows.Blocks : [];
  return [...all.flatMap((on) => on.blocks.map((block) => ({ block, on }))), ...moreOf(answer, at, "blocks")];
}

const keyOf = (line: Line): string => {
  if ("page" in line) return `page ${line.page.name}`;
  if ("place" in line) return `place ${JSON.stringify(line.place)}`;
  if ("block" in line) return `block ${JSON.stringify(line.block.block)}`;
  if ("keep" in line) return "keep";
  return "command" in line ? `command ${line.command.name}` : `more ${line.question}`;
};

function partOf(line: Line): Part {
  if ("page" in line && line.page.is_missing) return { head: say("search.part.new"), sign: say("search.sign.new"), kind: "new" };
  if ("page" in line || "place" in line) return { head: say("search.part.pages"), sign: say("search.sign.page") };
  if ("command" in line) return { head: say("search.part.commands"), sign: say("search.sign.command"), kind: "command" };
  if ("block" in line) return { head: say("search.part.blocks"), sign: say("search.sign.block") };
  return "more" in line ? { head: say(line.of === "blocks" ? "search.part.blocks" : "search.part.pages"), number: line.more } : {};
}

/** The pages visited last. */
const visited = (frame: Frame): readonly Line[] => frame.recent().map((name) => ({ page: { name, alias_of: null, is_day: false, is_missing: false } }));

/** One comes here to go to one place: a new tab is shown at once, not left behind as one from a link is (Q-result-in-a-new-tab). */
const howFound = (by: Pressed): How => {
  const how = howOf(by);
  return how === "tab" ? "front" : how;
};

/** With words that are selected it looks for them; whatever one types takes their place. `words`: he has just typed these; `there`: what is chosen opens there. */
export function openSearch(all: Do, at: Here, first: Way = "all", words?: string, there: How = "here"): void {
  const { frame } = all;
  const commands = commandLines(all, at);
  const here = at.column.pageHere();
  const ways: readonly Way[] = ["all", "names", "blocks", ...(here ? (["page"] as const) : [])];
  const [way, setWay] = createSignal<Way>(ways.includes(first) ? first : "all");
  const on = (): PageId | null => (way() === "page" ? here!.page : null);
  const typed = words ?? at.column.selectedWords?.replace(/\s+/g, " ").trim() ?? "";
  const to = (by: Pressed): How => {
    const how = howFound(by);
    return how === "here" ? there : how;
  };
  openPicker<Line>({
    get hint() {
      return say("command.go/search");
    },
    typed,
    goesOn: words !== undefined,
    asks: {
      core: frame.core,
      questions: (now) => (now.trim() ? ASKED[way()].map((asked) => question(asked, now, on())) : []),
      get needs() {
        return way() === "all" ? 2 : ASKED[way()].length; // the words of blocks may come after an Enter that is for a name
      },
    },
    among: {
      get words() {
        return say("search.among");
      },
      get ways() {
        return ways.map((w) => ({ sign: say(`search.short.${w}`), words: w === "page" ? say("search.among.page", { page: said(here!.name) }) : say(`search.among.${w}`) }));
      },
      chosen: () => ways.indexOf(way()),
      choose: (at) => void setWay(ways[at]!),
    },
    entries(now, answers) {
      const asked = ASKED[way()];
      if (!now.trim()) return asked.includes("names") ? visited(frame) : [];
      const found = ranked(commands, now).slice(0, COMMANDS);
      const lines = [
        ...(asked.includes("names") ? pages(now, answers) : []),
        ...(way() === "all" ? found.map((command) => ({ command })) : []),
        ...(asked.includes("words") ? blocks(answers, asked.indexOf("words")) : []),
      ];
      // nothing found is said as that; and a tab looks on all pages, always for blocks
      const canBeKept = lines.length && (way() === "all" || way() === "blocks");
      return canBeKept ? [...lines, { keep: now, pages: way() === "all" }] : lines;
    },
    same: keyOf,
    draw: (line) => <LineOf line={line} />,
    part: partOf,
    pick(line, by, more, typed) {
      if ("page" in line) {
        if (typed.trim()) frame.core.tell({ Chose: { typed, name: line.page.name } });
        frame.go({ Page: line.page.name }, to(by));
      } else if ("place" in line) frame.go(line.place, to(by));
      else if ("block" in line) frame.goToBlock(line.on.name, line.block.block, to(by));
      else if ("command" in line) line.command.does();
      else if ("keep" in line) frame.go(view("search", { Search: forWords(line.keep, line.pages) }), howOf(by) !== "here" ? howOf(by) : there === "here" ? "front" : there);
      else more(line.question);
    },
    homeless: (words) => frame.window.around.homeless(words),
    menu(line, by) {
      if ("page" in line) frame.menuOf({ Page: line.page.name }, by);
      else if ("place" in line) frame.menuOf(line.place, by);
    },
    after: (keys) => void (layers().length || all.presses(keys)),
    stays: (_, line) => "more" in line,
    none: (now) => (now.trim() ? say("search.none") : ""),
    foot: (now) => (now.trim() ? null : say("search.forms")),
    get keys() {
      const commands = all.keys().label("command-palette/toggle");
      const first = [["↑↓", say("search.keys.move")], ["↵", say("search.keys.open")]] as const;
      return commands ? [...first, [commands, say("search.keys.commands")] as const] : first;
    },
  });
}

/** One of the pages there are, for a setting or a dialog, `orNew` one that is still to come. */
export function pickPage(frame: Frame, picked: (name: PageName) => void, orNew = false): void {
  openPicker<OfPage | OfMore>({
    get hint() {
      return say("search.page");
    },
    asks: { core: frame.core, questions: (typed) => [question("names", typed, null), ...(orNew ? [question("exact", typed, null)] : [])], needs: 1 },
    entries: (typed, [answer, its]) => (orNew && typed.trim() ? pages(typed, [its, answer]).flatMap((line) => ("page" in line ? [line] : [])) : [...namesIn(answer).filter((page) => !page.is_missing).map((page) => ({ page })), ...moreOf(answer, 0, "pages")]),
    same: keyOf,
    draw: (line) => <LineOf line={line} />,
    pick: (line, _, more) => ("page" in line ? picked(line.page.alias_of ?? line.page.name) : more(line.question)),
    stays: (_, line) => "more" in line,
    none: () => say("search.none"),
  });
}

/** One of the templates there are (05). */
export function pickTemplate(frame: Frame, picked: (name: string) => void, further: Pick<Picking<never>, "after" | "closed"> = {}): void {
  openPicker<string | OfMore>({
    get hint() {
      return say("search.template");
    },
    asks: { core: frame.core, questions: (typed) => [{ asks: { Values: { of: "template", typed } }, most: PAGES }], needs: 1 },
    entries: (_, [answer]) => [...(answer && "Used" in answer.rows ? answer.rows.Used.map(({ words }) => words) : []), ...moreOf(answer, 0, "templates")],
    same: (line) => (typeof line === "string" ? `name ${line}` : keyOf(line)),
    draw: (line) => (typeof line === "string" ? <span>{line}</span> : <LineOf line={line} />),
    pick: (line, _, more) => (typeof line === "string" ? picked(line) : more(line.question)),
    stays: (_, line) => typeof line !== "string",
    none: () => say("search.noTemplate"),
    homeless: (words) => frame.window.around.homeless(words),
    ...further,
  });
}

/** A line is drawn anew when it has become another, and never changes its kind. */
function LineOf({ line }: { readonly line: Line }): JSX.Element {
  if ("page" in line) {
    if (!line.page.is_missing) return <NameLine of={line.page} />;
    const [before, behind] = say("search.create", { name: "\0" }).split("\0"); // the name alone stands out, wherever a language puts it
    return (
      <span data-page={said(line.page.name)}>
        {before}
        <b>{said(line.page.name)}</b>
        {behind}
      </span>
    );
  }
  if ("place" in line) return <span>{nameOfShow(line.place)}</span>;
  if ("command" in line) {
    return (
      <>
        <span>{line.command.words}</span>
        <kbd>{line.command.keys?.() ?? ""}</kbd>
      </>
    );
  }
  if ("keep" in line) return <span class="keep">{say("search.keep", { words: line.keep.trim() })}</span>;
  if ("more" in line) return <span class="extra">{sayCount(MORE[line.of], line.more)}</span>;
  return (
    <span class="hit">
      <span class="note">{[said(line.on.name), ...line.block.above.map((parent) => parent.words)].join(" › ")}</span>
      <span>
        <Marked hit={line.block} />
      </span>
    </span>
  );
}
