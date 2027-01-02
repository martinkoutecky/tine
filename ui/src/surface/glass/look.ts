// How rows look: depth, bullets and guides as decorations of lines, marks of the text as decorations of letters; for the
// lines on the screen only (W7, W8). Bullets are drawn by the style sheet, so that a row holds nothing but its text.
import { type EditorState, type Extension, type Range, type RangeSet, StateField } from "@codemirror/state";
import { BlockWrapper, Decoration, type DecorationSet, Direction as Reading, EditorView, ViewPlugin, type ViewUpdate, WidgetType } from "@codemirror/view";
import type { DateKind, Direction, Mark, MarkKind, Slot, SlotKind, State } from "../../channel";
import type { InRow } from "./asks";
import { type CodeRange, onlyCodeField, rowWithSigns } from "./only-code";
import { type Answer, answerOf, answerWith } from "./answers";
import { Codes, coloursAnew, edgeKeys, isCode, placeOfCode, seenInItsBox } from "./code";
import { howMany } from "./cut";
import { coloursOf, type Dress, dressOf, groundOf, hasFromRight, Instead, instead, isOfLines, isPressed, type LineLook, readApart, type Way, wayOf } from "./dress";
import { areSameOffers, focusField, focusOf, isChosen, isPutUnder, looksAnew, type Offer, pressedField, type Section, sectionsField, sectionsOf, writtenAt, writtenRow } from "./focus";
import { lookOfFound, setFound } from "./found";
import { type Group, type Layout, layoutField, layoutOf, withinRows } from "./layout";
import { type Behind, type Holds, RowBox } from "./row-box";
import { lengthOf } from "./sheet";
import { type Boxes, boxesAnew, kindOf, nthOf } from "./slots";
import { type AskedByTables, type Stretch, tables } from "./table";
import { guideOf, GUIDES } from "./thread";
import { type Asks, bracket, type Bracketed, bracketsIn, drawWords, endingOf, isBareTag, pathOf, typedAs, wearMark, wordsOf, wornBy } from "./words";

/** What the rows are asked for. */
export interface Asked extends Asks {
  readonly inRow: InRow;
  /** Its text is that of a moment ago, and its marks would be those of the new one. */
  isLate(group: Group): boolean;
  /** The keyboard composes in it: no box may come or go there (W4). */
  isLeftAlone(group: Group): boolean;
  readonly boxes: Boxes;
  /** He has changed its state himself, a moment ago. */
  isJustToggled(group: Group): boolean;
  /** Long lines of code are broken; else the code scrolls sideways. */
  wrapsCode(): boolean;
}
interface Known {
  /** Told anew with the same text it may look different: by other settings. */
  readonly group: Group;
  readonly text: string;
  /** Of the heading that the block is by its property. */
  readonly size: number | null;
  readonly direction: Direction | null;
  /** Some of its letters are read from the right. */
  readonly isMixed: boolean;
  readonly marks: readonly Mark[];
  readonly slots: readonly Slot[];
  /** That whose box stands for it, as long as nobody writes in the row. */
  readonly query: { readonly from: number; readonly to: number } | null;
  /** The slots and the plain signs in whose place something else was drawn last. */
  instead: ReadonlySet<string>;
}

/** Brackets that one sees in the place of a link's signs. */
class Bracket extends WidgetType {
  private readonly which: Bracketed;
  constructor(which: Bracketed) {
    super();
    this.which = which;
  }
  override toDOM(): HTMLElement {
    return bracket(this.which);
  }
  override ignoreEvent(): boolean {
    return false;
  }
}
const hidden = Decoration.replace({});
const [opens, closes] = [Decoration.replace({ widget: new Bracket("opens") }), Decoration.replace({ widget: new Bracket("closes") })];
/** Signs of the text that are not drawn as such. */
const undrawn: ReadonlySet<Decoration> = new Set([hidden, opens, closes]);
const PLAIN: Dress = { name: "", style: "" };
const known = new Map<string, Decoration>();
/** Each link has its own; when there are so many, one begins again. */
const KNOWN = 5000;
function remembered(name: string, make: () => Decoration): Decoration {
  let found = known.get(name);
  if (!found && known.size > KNOWN) known.clear();
  if (!found) known.set(name, (found = make()));
  return found;
}
/** It may stand around a name of which only the end is shown, or end with one whose signs are hidden. */
const holdsName = (kind: MarkKind): boolean => typeof kind !== "string" && ("PageLink" in kind || "Tag" in kind || "Heading" in kind);
const readByItself = new WeakSet<Decoration>();
/** Whether the cursor stands within this name: a link ends with its brackets, a tag with its last letter. */
const isWrittenIn = (kind: MarkKind, from: number, to: number, cursor: number): boolean =>
  typeof kind !== "string" && (("PageLink" in kind && from < cursor && cursor < to) || ("Tag" in kind && from <= cursor && cursor <= to));
/** `written`: in the row one writes in, where a click puts the cursor. */
function letters(kind: MarkKind, written: boolean, more: string, dir: Way | null): Decoration {
  const { element, name, data } = wornBy(kind, `${more}${written ? " written" : ""}`);
  const style = coloursOf(kind);
  // it begins before what stands in the place of all its letters, and so holds that
  const inclusive = !written && holdsName(kind);
  const made = remembered(`${name} ${style} ${Object.values(data).join(" ")} ${dir}`, () => Decoration.mark({ tagName: element, class: name, inclusive, ...(dir && { bidiIsolate: dir === "ltr" ? Reading.LTR : null }), attributes: { ...data, ...(style && { style }), ...(dir && { dir }) } }));
  if (dir) readByItself.add(made);
  return made;
}

/** The same for the same name, always. */
const hueOf = (name: string): number => [...name].reduce((sum, letter) => (sum * 31 + letter.codePointAt(0)!) % 360, 0);

const kindOfBox = ({ under, isPlain }: Answer): string => `${under === null ? "" : " in-row"}${isPlain ? " lineless" : ""}`;
const placeOf = ({ under, lines, depth }: Answer, own: number): string => `;--under:${under ?? 0};--lines:${lines};--inner:${own - depth}`;

/** The line left of what is embedded, under the row that holds it, has a colour of its own, and is wider. */
function guideOfEmbed(state: EditorState, g: Group): string {
  const layout = layoutOf(state);
  const row = layout.find(g.section, g.block) ?? 0;
  const { depth, holder } = [row, ...layout.over(row)].map((r) => layout.groups[r]!).filter((o) => o.section === g.section).at(-1)!;
  const level = Math.max(0, holder ? depth : depth - 1); // one that is embedded by its number stands in the place of the row that does so
  const nth = (level % GUIDES) + 1;
  return `;--guide-${nth}:var(--embed);--wide-${nth}:2px`;
}

/** `dir`: how its words are read; null for what is no text of his. `answer`: the box in which it stands; `isHead`: it is no block there, and says something about those. */
function lineOf(state: EditorState, g: Group, first: boolean, chosen: Chosen | null, dress: Dress, dir: Way | null, answer: Answer | null = answerWith(state, g), isHead = false): LineLook {
  const bullet = !first ? "further" : g.folded ? "folded" : g.has_children ? "open" : "leaf";
  const embed = g.section === g.within || isPutUnder(state, g.section) ? "" : g.holder && first ? " embed begins" : " embed";
  const guide = embed ? guideOfEmbed(state, g) : "";
  const number = first ? (g.number ?? "") : "";
  const author = g.author?.name ?? "";
  const signed = g.author ? ` signed${first && g.author.begins ? " named" : ""}${g.author.begins ? "" : " author-run-continued"}${g.author.continues ? " author-run-continues" : ""} authored` : "";
  const ground = groundOf(g.look.ground);
  const inAnswer = answer ? ` answer${kindOfBox(answer)}${isHead ? " saying" : ""}` : "";
  const name = `row ${g.state}${first && g.state === "Block" ? " ls-block" : ""} ${bullet}${number && " numbered"}${embed}${signed}${ground.name}${inAnswer}${chosen ? " selected" : ""}${chosen?.isLast ? " last" : ""}${dress.name}`;
  const from = embed.includes("begins") ? (sectionsOf(state).find((s) => s.section === g.section)?.from ?? "") : "";
  const style = `--depth:${g.depth}${g.depth && g.depth !== answer?.depth ? `;--branch:${guideOf(g.depth - 1)}` : ""}${chosen ? `;--root:${chosen.root}` : ""}${answer ? placeOf(answer, g.depth) : ""}${guide}${author && `;--author:${hueOf(author)}`}${ground.style}${dress.style}`;
  return { name, style, data: { ...(dir && { dir }), ...(number && { "data-number": number }), ...(author && { "data-author": author }), ...(from && { "data-from": from }) } };
}
function line({ name, style, data }: LineLook): Decoration {
  return remembered(`${Object.values(data).join(" ")} ${style} ${name}`, () => Decoration.line({ class: name, attributes: { style, ...data } }));
}

/** An arrow or a dash instead of the plain signs in the file. */
class Typed extends WidgetType {
  private readonly sign: string;
  private readonly source: string;
  private readonly look: string;
  constructor(sign: string, source: string, look: string) {
    super();
    this.sign = sign;
    this.source = source;
    this.look = look;
  }
  override eq(other: Typed): boolean {
    return other.source === this.source && other.look === this.look;
  }
  override toDOM(): HTMLElement {
    const box = document.createElement("span");
    box.className = this.look;
    box.textContent = this.sign;
    box.dataset["source"] = this.source; // `readRightly` puts it back into the line
    return box;
  }
  override ignoreEvent(): boolean {
    return false;
  }
}
class Ending extends WidgetType {
  private readonly name: string;
  private readonly shown: string;
  private readonly source: string;
  constructor(name: string, shown: string, source: string) {
    super();
    this.name = name;
    this.shown = shown;
    this.source = source;
  }
  override eq(other: Ending): boolean {
    return other.name === this.name && other.shown === this.shown && other.source === this.source;
  }
  override toDOM(): HTMLElement {
    return endingOf(this.name, this.shown, this.source);
  }
  override ignoreEvent(): boolean {
    return false;
  }
}
/** The box before the word of a task. It stands there while one writes, too. */
class Tick extends WidgetType {
  private readonly state: State;
  private readonly name: string;
  private readonly isNew: boolean;
  constructor(state: State, name: string, isNew: boolean) {
    super();
    this.state = state;
    this.name = name;
    this.isNew = isNew;
  }
  override eq(other: Tick): boolean {
    return other.state === this.state && other.name === this.name && other.isNew === this.isNew;
  }
  override toDOM(): HTMLElement {
    const box = document.createElement("span");
    const isDone = this.state === "Done";
    box.classList.add("tick", "block-task-checkbox", "of-row", this.state, ...(isDone ? ["done", "over"] : []), ...(this.isNew ? ["just-toggled"] : []));
    box.role = "checkbox";
    box.ariaChecked = String(isDone);
    box.ariaLabel = this.name;
    box.title = this.name;
    return box;
  }
  override ignoreEvent(): boolean {
    return false;
  }
}
const isOver = (state: State): boolean => state === "Done" || state === "Canceled" || state === "Cancelled";
/** Of what is over: its word, and what follows, which has a line through it. */
const over = Decoration.mark({ class: "over" });
const finished = Decoration.mark({ class: "finished" });

/** A date of a task, away from the cursor. A press on it is one on the date in the text. */
class DateChip extends WidgetType {
  private readonly mark: Mark;
  private readonly which: DateKind;
  private readonly name: string;
  private readonly words: string;
  /** `source`: as written, `DEADLINE: <2026-12-31 Thu>`. */
  constructor(mark: Mark, which: DateKind, name: string, source: string) {
    super();
    this.name = name;
    this.mark = mark;
    this.which = which;
    this.words = source.slice(source.indexOf(":") + 1).trim().slice(1, -1); // without its brackets
  }
  override eq(other: DateChip): boolean {
    return other.which === this.which && other.words === this.words && other.name === this.name && other.mark.from === this.mark.from;
  }
  override toDOM(): HTMLElement {
    const box = document.createElement("span");
    box.className = `date-chip ${this.which}`;
    box.textContent = this.words;
    box.dir = "ltr";
    box.title = this.name;
    wearMark(box, this.mark);
    return box;
  }
  override ignoreEvent(): boolean {
    return false;
  }
}
const dateIn = ({ kind }: Mark): DateKind | null => (typeof kind !== "string" && "Date" in kind ? kind.Date.which : null);
/** The lines of a text that have only dates, by where they begin. */
function onlyDates(text: string, marks: readonly Mark[]): ReadonlySet<number> {
  const dates = marks.filter((m) => dateIn(m) !== null);
  const lines = new Set<number>();
  if (!dates.length) return lines;
  let from = 0;
  for (const line of text.split("\n")) {
    const its = dates.filter((m) => m.from >= from && m.to <= from + line.length);
    let at = from;
    const isOnly = its.length > 0 && its.every((m) => !text.slice(at, m.from).trim() && ((at = m.to), true)) && !text.slice(at, from + line.length).trim();
    if (isOnly && from) lines.add(from); // the first line stays: the bullet stands beside it
    from += line.length + 1;
  }
  return lines;
}

/**
 * What stands behind the first line of a row, whoever draws that line: the row, or a box in its place. Who adds a kind that no text says adds
 * it here. `marks`: where one writes none, and the dates stand as they are written.
 */
function behind({ says, boxes }: Asked, { section, block, worked, hidden, id }: Group, text: string, marks: readonly Mark[]): readonly Behind[] {
  const lines = onlyDates(text, marks);
  const dates = marks.flatMap((mark): Behind[] => {
    const which = dateIn(mark);
    if (which === null || !lines.has(text.lastIndexOf("\n", mark.from) + 1)) return [];
    return [{ name: `date ${mark.from}`, widget: new DateChip(mark, which, says.dateName(which), text.slice(mark.from, mark.to)) }];
  });
  const kinds: SlotKind[] = [...(worked.length ? [{ Worked: worked }] : []), ...(hidden ? [{ Hidden: hidden }] : []), ...(id === null ? [] : [{ Referred: id }])];
  return [...dates, ...kinds.map((what) => ({ name: kindOf(what), widget: boxes.inRow({ section, block, what, nth: 0 }, "") }))];
}

/** What a page says of itself and its title shows already: its name and its icon. By where these lines begin. */
const SHOWN_ABOVE = new Set(["icon", "title"]);
const shownAbove = (text: string, marks: readonly Mark[]): ReadonlySet<number> =>
  new Set(marks.flatMap((m) => (m.kind === "PropertyName" && SHOWN_ABOVE.has(text.slice(m.from, m.to).toLowerCase()) ? [text.lastIndexOf("\n", m.from) + 1] : [])));

/** The first and the last line round properties, in Org and of front matter; not where the bullet stands beside it. */
function signsRound(text: string, marks: readonly Mark[], isHead: boolean): number[] {
  const all = marks.filter((m) => m.kind === "Property");
  const fences = all.filter((m) => text.slice(m.from, m.to) === "---").map((m) => m.from);
  const lines = all.flatMap((m) => [text.lastIndexOf("\n", m.from - 2) + 1, m.to + 1]);
  const ofOrg = lines.filter((at) => (at > 0 || isHead) && /^[ \t]*:(properties|end):[ \t]*(\n|$)/i.test(text.slice(at, at + 40)));
  return [...ofOrg, ...fences];
}

/** Its answer stands for it: in the words round it, it is a sign as others are, drawn while one writes there. */
function withoutQuery(marks: readonly Mark[], query: { readonly from: number; readonly to: number } | null): readonly Mark[] {
  return query ? [...marks.filter((m) => m.to <= query.from || m.from >= query.to || (m.from <= query.from && m.to >= query.to)), { ...query, kind: "Sign" }] : marks;
}
/** The lines that have nothing but the query that is not shown, by where they begin. The first stays: the bullet stands beside it. */
function linesOfQuery(text: string, query: Known["query"]): number[] {
  if (!query) return [];
  const { from, to } = query;
  const [first, behind] = [text.lastIndexOf("\n", from - 1) + 1, text.indexOf("\n", to)];
  if (text.slice(first, from).trim() || text.slice(to, behind < 0 ? undefined : behind).trim()) return [];
  return [first, ...[...text.slice(from, to).matchAll(/\n/g)].map((m) => from + m.index + 1)].filter((at) => at > 0);
}

/** Lines that say something of the block, one under the other, stand in one box. */
function together<T extends { readonly kind: MarkKind; readonly from: number; readonly to: number }>(marks: readonly T[]): T[] {
  const found: T[] = [];
  for (const mark of marks) {
    const last = found.at(-1);
    if (mark.kind === "Property" && last?.kind === "Property" && mark.from <= last.to + 1) found[found.length - 1] = { ...last, to: mark.to };
    else found.push(mark);
  }
  return found;
}

/** The signs beside the name of a property: none before it, and one colon behind. */
const colon = Decoration.replace({ widget: new Instead("colon", ": ") });

/** The words of a line in a quotation or in code: what a style sheet says of these gives them colour and letters; the line itself holds the outline. */
const [quotation, code] = (["blockquote", "pre"] as const).map((tagName) => Decoration.mark({ tagName, class: "of-line" })) as [Decoration, Decoration];

/** A nested name that is shown whole. */
const named = (name: string): Decoration => remembered(`name ${name}`, () => Decoration.mark({ attributes: { "data-name": name } }));

/** Why an embed isn't shown, behind the text that names it. */
class Why extends WidgetType {
  private readonly words: string;
  constructor(words: string) {
    super();
    this.words = words;
  }
  override eq(other: Why): boolean {
    return other.words === this.words;
  }
  override toDOM(): HTMLElement {
    const box = document.createElement("span");
    box.className = "not-shown";
    box.textContent = this.words;
    return box;
  }
}

/**
 * What stands above the first row of a section: its title, and why it can only be read. A block of its own, not a padding of
 * the row: CodeMirror takes the height of one short row for that of all, and with a wrong one it gives up a long way's scrolling.
 */
class Above extends WidgetType {
  private readonly kind: "space" | "title" | "only-read";
  private readonly words: string;
  private readonly offers: readonly Offer[];
  private readonly day: readonly string[];
  /** `day`: the classes of a title that is one. */
  constructor(kind: "space" | "title" | "only-read", words: string, offers: readonly Offer[] = [], day: readonly string[] = []) {
    super();
    this.kind = kind;
    this.words = words;
    this.offers = offers;
    this.day = day;
  }
  override eq(other: Above): boolean {
    return other.kind === this.kind && other.words === this.words && `${other.day}` === `${this.day}` && areSameOffers(this.offers, other.offers);
  }
  override toDOM(): HTMLElement {
    const box = document.createElement(this.kind === "title" ? "h1" : "div");
    box.className = this.kind;
    if (this.kind === "title") {
      if (this.words) box.dataset["title"] = this.words;
      box.classList.add(...this.day);
      const words = document.createElement("span"); // before it there may be an icon
      words.className = "words";
      words.dataset["words"] = this.words; // drawn by the style sheet, as it is no text of the page
      box.append(words);
    } else box.textContent = this.words;
    for (const offer of this.offers) {
      const button = document.createElement("button");
      if (offer.picture) button.classList.add("of-title", offer.picture);
      else button.className = offer.isSign ? "offer sign" : "offer";
      if (offer.isOn !== undefined) button.ariaPressed = String(offer.isOn);
      if (offer.hint ?? offer.picture) button.title = offer.hint ?? offer.words;
      button.ariaLabel = offer.words; // drawn by the style sheet, too
      button.addEventListener("mousedown", (e) => e.preventDefault()); // the cursor stays where it is
      button.addEventListener("click", (e) => e.detail < 2 && offer.does(button)); // a double click means it once
      box.append(button);
    }
    return box;
  }
  /** What a press on it means, `glass` says; the button does it alone. */
  override ignoreEvent(e: Event): boolean {
    return e.target instanceof Element && e.target.closest(".offer, .of-title") !== null;
  }
}
/** The upper or the lower edge of an answer's box. */
class Edge extends WidgetType {
  private readonly look: string;
  private readonly style: string;
  private readonly high: `--${string}`;
  constructor(answer: Answer, isUpper: boolean) {
    super();
    this.high = `--${answer.under === null ? "" : "inner-"}answer-${isUpper ? "over" : "under"}`;
    this.look = `edge ${isUpper ? "upper" : "lower"} answer${kindOfBox(answer)}`;
    this.style = `--depth:${answer.lines}${placeOf(answer, answer.depth)}`;
  }
  override get estimatedHeight(): number {
    return lengthOf(this.high);
  }
  override eq(other: Edge): boolean {
    return other.look === this.look && other.style === this.style;
  }
  override toDOM(): HTMLElement {
    const box = document.createElement("div");
    box.className = this.look;
    box.setAttribute("style", this.style);
    return box;
  }
}

/** The title that is drawn here, if one is: for what the window does with a page. */
export const titleAt = (place: EventTarget | null): string | null => (place instanceof Element ? (place.closest<HTMLElement>(".title")?.dataset["title"] ?? null) : null);

/** Counts how often a box said another height. */
const heights = StateField.define<number>({ create: () => 0, update: (n, tr) => (tr.effects.some((e) => e.is(boxesAnew)) ? n + 1 : n) });

/**
 * What stands above a row: first what ends there, then what begins. Always as blocks of their own: drawn inside a line, a box moves the row that is
 * being written. What hangs under a row stands at the start of the next line: with a block behind a row (`side: 1`) CodeMirror 6.44 reads the next
 * letter there as joined with the following line, and it is refused.
 */
class Between {
  private readonly all = new Map<number, readonly [WidgetType[], WidgetType[]]>();
  private at(row: number): readonly [WidgetType[], WidgetType[]] {
    let found = this.all.get(row);
    if (!found) this.all.set(row, (found = [[], []]));
    return found;
  }
  ends(row: number, ...widgets: WidgetType[]): void {
    this.at(row)[0].push(...widgets);
  }
  begins(row: number, ...widgets: WidgetType[]): void {
    this.at(row)[1].push(...widgets);
  }
  draw(state: EditorState, layout: Layout): Range<Decoration>[] {
    return [...this.all].flatMap(([row, [ends, begins]]) => {
      const isEnd = row === layout.groups.length;
      const at = isEnd ? state.doc.length : layout.start(state.doc, row);
      const widgets = [...ends, ...begins];
      return widgets.map((widget, i) => Decoration.widget({ widget, block: true, side: isEnd ? i + 1 : i - widgets.length }).range(at));
    });
  }
}

/** A query whose box stands for its row: that says nothing else, no date either. */
const NO_WORDS = { text: "", marks: [] };

/**
 * From the state, as CodeMirror takes no boxes between lines from a plugin of the view. What stands above the sections. A section without a row has nothing above it either; a box alone goes to the next one, or to
 * the end. Those put under a row stand there in their order, and one box may stand in the place of its text.
 */
const headings = (asked: Asked): Extension => [
  heights,
  EditorView.decorations.compute(["doc", "selection", layoutField, sectionsField, focusField, pressedField, onlyCodeField, heights], (state) => {
    const [layout, { boxes }] = [layoutOf(state), asked];
    if (!layout.groups.length && sectionsOf(state).some((s) => s.section !== null)) return Decoration.none; // on their way
    const chosen = chosenIn(state);
    const between = new Between();
    const stands: Range<Decoration>[] = [];
    let above: WidgetType[] = [];
    /** Behind the last of what stands under the row so far. */
    const ends = new Map<number, number>();
    const answers = new Map<number, Answer>();
    const under = (s: Section): void => {
      const { section, box, under } = s;
      const holder = layout.find(under!.section, under!.block);
      if (holder === undefined) return;
      const g = layout.groups[holder]!;
      const own = section === null ? undefined : layout.firstRow(section);
      const answer = answerOf(state, s);
      const isFirst = answer !== null && !answers.has(holder);
      if (answer) answers.set(holder, answer);
      const next = own ?? ends.get(holder) ?? holder + 1;
      if (box && under!.instead === "row" && !ends.has(holder) && rowWithSigns(state) !== holder) {
        if (isFirst) between.begins(holder, new Edge(answer, true));
        const line = (): LineLook => lineOf(state, { ...g, look: { ...g.look, ground: null } }, true, chosen(holder), PLAIN, null, answer, true);
        stands.push(inPlace(asked, state, holder, { from: 0, to: layout.text(state.doc, holder).length }, "drawn", boxes.above(box.name, box.draw), line, NO_WORDS));
      } else if (box) {
        const line = lineOf(state, { ...g, depth: g.depth + 1, look: { ...g.look, ground: null } }, false, chosen(holder), PLAIN, null, answer, true);
        const widgets = [...(isFirst ? [new Edge(answer, true)] : []), new RowBox("drawn", line, boxes.above(box.name, box.draw), [])];
        if (own === undefined) between.ends(next, ...widgets);
        else between.begins(next, ...widgets);
      }
      ends.set(holder, own === undefined ? next : endOf(layout, own));
    };
    /** The answer under a page whose box is not closed yet. */
    let inBox = null as Section | null;
    for (const s of sectionsOf(state)) {
      const { section, isEmbed, title, readOnly, box, over } = s;
      if (s.under) under(s);
      const row = section === null ? undefined : layout.firstRow(section);
      if (isEmbed || (section !== null && row === undefined)) continue;
      if (s.answer !== inBox?.answer) {
        if (inBox) above.push(new Edge(answerOf(state, inBox)!, false));
        inBox = s.answer === null ? null : s;
        if (inBox) above.push(new Edge(answerOf(state, inBox)!, true));
      }
      if (box) above.push(boxes.above(box.name, box.draw));
      if (row === undefined) continue;
      const isNamed = s.isNamed === true;
      if (title && row && !isNamed) above.push(new Above("space", ""));
      if (readOnly) above.push(new Above("only-read", readOnly));
      if (title && !(isNamed && !s.offers.length)) above.push(new Above("title", isNamed ? "" : title, s.offers, !s.isDay || isNamed ? [] : s.isToday ? ["day", "today"] : ["day"]));
      if (over) above.push(boxes.above(over.name, over.draw));
      between.begins(row, ...above);
      above = [];
    }
    if (inBox) above.push(new Edge(answerOf(state, inBox)!, false));
    between.begins(layout.groups.length, ...above);
    for (const [holder, answer] of answers) between.ends(ends.get(holder)!, new Edge(answer, false));
    return Decoration.set([...between.draw(state, layout), ...stands], true);
  }),
];

/**
 * `box` stands for the lines in which this part of a row's text lies, and looks as the first of them: `line`, which is told whether the
 * row begins there, and whether it ends with the last.
 */
function inPlace(asked: Asked, state: EditorState, row: number, of: Stretch, holds: Holds, box: WidgetType, line: (begins: boolean, ends: boolean) => LineLook, { text, marks }: Pick<Known, "text" | "marks">): Range<Decoration> {
  const [layout, { doc }] = [layoutOf(state), state];
  const { from } = doc.lineAt(layout.position(doc, { row, at: of.from }));
  const { to } = doc.lineAt(layout.position(doc, { row, at: of.to }));
  const begins = from === layout.start(doc, row);
  const widget = new RowBox(holds, line(begins, to === layout.end(doc, row)), box, begins ? behind(asked, layout.groups[row]!, text, marks) : []);
  return Decoration.replace({ widget, block: true }).range(from, to);
}

/** Behind a block and all under it. */
function endOf({ groups }: Layout, row: number): number {
  const { depth, within } = groups[row]!;
  let end = row + 1;
  while (groups[end] && groups[end]!.within === within && groups[end]!.depth > depth) end++;
  return end;
}

/** A sum in the line one writes is not wrong, only not finished. */
const isUnmet = (what: SlotKind): boolean => "Calculated" in what && typeof what.Calculated.beside === "object" && "Marked" in what.Calculated.beside;

/** From a place in a row's text to one in what is drawn of it. */
const pastCuts = (at: number, cuts: readonly number[], atEnd: boolean): number =>
  at + howMany(cuts, (c) => (atEnd ? c < at : c <= at));

/** Where a letter goes, the row the cursor left, the row it came to. */
const FEW = 3;

/** The rows that may look different, if they are few and all others are as they were; else null. `shown`: the viewport before. */
function changedRows({ startState, state, changes, view }: ViewUpdate, shown: { readonly from: number; readonly to: number }): ReadonlySet<number> | null {
  if (view.viewport.from !== changes.mapPos(shown.from, -1) || view.viewport.to !== changes.mapPos(shown.to, 1)) return null;
  if (typeof focusOf(startState) !== "string" || typeof focusOf(state) !== "string" || sectionsOf(startState) !== sectionsOf(state)) return null;
  const [old, now] = [layoutOf(startState).groups, layoutOf(state).groups];
  if (!now.length || now.length !== old.length || !withinRows(startState, changes)) return null;
  const rows = new Set<number>();
  if (now !== old) now.forEach((g, row) => g !== old[row] && rows.add(row));
  if ([...rows].some((row) => now[row]!.within !== old[row]!.within)) return null; // its title stands above another row
  changes.iterChangedRanges((_, __, from) => rows.add(layoutOf(state).place(state.doc, from)!.row));
  for (const row of [writtenRow(startState), writtenRow(state)]) if (row !== undefined) rows.add(row);
  return rows.size <= FEW ? rows : null;
}

/** Of a row that is selected, or stands under a selected block: how deep that is, and is this its last line? */
export interface Chosen {
  readonly root: number;
  readonly isLast: boolean;
}

/** Which rows look selected: those of the blocks that are, and all under them. */
export function chosenIn(state: EditorState): (row: number) => Chosen | null {
  const focus = focusOf(state);
  if (typeof focus === "string") return () => null;
  const [layout, isRoot] = [layoutOf(state), isChosen(focus)];
  return (row) => {
    const over = layout.rowOver(row, isRoot);
    if (over === undefined) return null;
    const [g, next, root] = [layout.groups[row]!, layout.groups[row + 1], layout.groups[over]!.depth];
    return { root, isLast: !next || isRoot(next) || next.within !== g.within || next.depth <= root };
  };
}

const NO_LINES: ReadonlySet<number> = new Set();
const NOTHING: ReadonlySet<string> = new Set();
/** `name`: among those of its row. */
type Stands = (name: string, part: { readonly from: number; readonly to: number }) => boolean;

class Look {
  decorations: DecorationSet;
  /** Round code that scrolls sideways. */
  wrappers: RangeSet<BlockWrapper> = BlockWrapper.set([]);
  private apartOf: DecorationSet = Decoration.none;
  private areApart: DecorationSet = Decoration.none;
  private readonly codes: Codes;
  private shown: { readonly from: number; readonly to: number };
  private readonly asked: Asked;
  private known = new Map<string, Known>();

  constructor(view: EditorView, asked: Asked) {
    this.asked = asked;
    this.codes = new Codes(() => asked.wrapsCode());
    this.decorations = this.build(view);
    this.shown = view.viewport;
  }

  anew(view: EditorView): this {
    this.decorations = this.build(view);
    this.codes.goOn(view);
    return this;
  }

  /** What is read by itself among the letters round it. */
  apart(): DecorationSet {
    if (this.apartOf !== this.decorations) this.areApart = (this.apartOf = this.decorations).update({ filter: (_, __, decoration) => readByItself.has(decoration) });
    return this.areApart;
  }

  update(u: ViewUpdate): void {
    if (!looksAnew(u)) return;
    this.wrappers = this.wrappers.map(u.changes);
    const rows = u.transactions.some((t) => t.effects.some((e) => e.is(boxesAnew) || e.is(coloursAnew) || e.is(setFound))) ? null : changedRows(u, this.shown);
    this.decorations = rows ? this.buildRows(u, rows) : this.build(u.view);
    this.shown = u.view.viewport;
    this.codes.goOn(u.view);
  }

  codeBlocks({ state }: EditorView, row: number): readonly CodeRange[] {
    const layout = layoutOf(state);
    const marks = this.known.get(this.name(layout.groups[row]!))?.marks ?? [];
    return marks.filter((m) => m.kind === "CodeBlock").map((m) => placeOfCode(state, layout, row, m));
  }

  /** The code round this place of the document. */
  codeAt({ state }: EditorView, position: number): CodeRange | null {
    const layout = layoutOf(state);
    const place = layout.place(state.doc, position);
    const marks = (place && this.known.get(this.name(layout.groups[place.row]!))?.marks) ?? [];
    const mark = marks.find((m) => isCode(m) && m.from <= place!.at && place!.at <= m.to);
    return mark ? placeOfCode(state, layout, place!.row, mark) : null;
  }

  markAt(view: EditorView, position: number): Mark | undefined {
    const layout = layoutOf(view.state);
    const place = layout.place(view.state.doc, position);
    if (!place) return undefined;
    const marks = this.known.get(this.name(layout.groups[place.row]!))?.marks ?? [];
    return marks.filter((m) => isPressed(m) && m.from <= place.at && place.at <= m.to).sort((a, b) => a.to - a.from - (b.to - b.from))[0];
  }

  /**
   * Signs that are not drawn stand here, so this place looks like the one behind them (before them): that one, if they close
   * (open) what they stand at. What has only a sign before it, as a heading, has no place before that.
   */
  outside({ state }: EditorView, position: number, isEnd: boolean): number {
    const layout = layoutOf(state);
    let at = position;
    for (;;) {
      let next = at;
      this.decorations.between(at, at, (from, to, look) => {
        if (undrawn.has(look) && (isEnd ? from : to) === at) next = isEnd ? to : from;
      });
      const [a, b] = [Math.min(at, next), Math.max(at, next)].map((p) => layout.place(state.doc, p));
      if (next === at || !a || !b) return at;
      const marks = this.known.get(this.name(layout.groups[a.row]!))?.marks ?? [];
      const begins = marks.filter((m) => m.kind !== "Sign" && m.from === a.at && m.to > b.at);
      const isLeft = isEnd
        ? !begins.length && marks.some((m) => m.kind !== "Sign" && m.from < a.at && b.at <= m.to)
        : begins.some((m) => marks.some((s) => s.kind === "Sign" && s.from >= b.at && s.to === m.to));
      if (!isLeft) return at;
      at = next;
    }
  }

  /**
   * What is meant by words selected where signs are not drawn: the letters one sees. The signs at its edges belong to it if the
   * other ones of their mark do, and it goes on behind them; so none is taken without the other. null: no letter is between them.
   */
  selected({ state }: EditorView, from: number, to: number): { readonly from: number; readonly to: number } | null {
    const layout = layoutOf(state);
    const past = (at: number, step: 1 | -1): number => {
      for (;;) {
        let next = at;
        this.decorations.between(at, at, (a, b, look) => {
          if (undrawn.has(look) && (step > 0 ? a : b) === at) next = step > 0 ? b : a;
        });
        if (next === at) return at;
        at = next;
      }
    };
    const inner = { from: past(from, 1), to: past(to, -1) };
    if (inner.from >= inner.to) return null;
    const [a, b] = [layout.place(state.doc, inner.from), layout.place(state.doc, inner.to)];
    if (!a || !b || a.row !== b.row) return { from, to };
    const [first, last] = [layout.place(state.doc, past(inner.from, -1)), layout.place(state.doc, past(inner.to, 1))];
    const marks = (this.known.get(this.name(layout.groups[a.row]!))?.marks ?? []).filter((m) => m.kind !== "Sign");
    const begins = marks.filter((m) => m.from >= first!.at && m.from < a.at && m.to < b.at).map((m) => m.from);
    const ends = marks.filter((m) => m.to <= last!.at && m.to > b.at && m.from > a.at).map((m) => m.to);
    const position = (at: number): number => layout.position(state.doc, { row: a.row, at });
    return { from: begins.length ? position(Math.min(...begins)) : inner.from, to: ends.length ? position(Math.max(...ends)) : inner.to };
  }

  private name = (g: Group): string => `${g.section} ${g.block}`;
  private answeredIn: readonly Section[] | null = null;
  private areAnswered: ReadonlySet<string> = new Set();

  /** Every other row keeps what it has. */
  private buildRows({ view, changes }: ViewUpdate, rows: ReadonlySet<number>): DecorationSet {
    const { state, viewport } = view;
    const layout = layoutOf(state);
    let all = this.decorations.map(changes);
    for (const row of rows) {
      const [from, to] = [layout.start(state.doc, row), layout.end(state.doc, row)];
      const [made, wrappers]: [Range<Decoration>[], Range<BlockWrapper>[]] = [[], []];
      if (from <= viewport.to && to >= viewport.from) this.row(view, layout, row, null, this.known, made, wrappers);
      this.wrappers = this.wrappers.update({ filterFrom: from, filterTo: to, filter: () => false, add: wrappers, sort: true });
      all = all.update({ filterFrom: from, filterTo: to, filter: () => false, add: made, sort: true });
    }
    return all;
  }

  private build(view: EditorView): DecorationSet {
    const { state, viewport } = view;
    const layout = layoutOf(state);
    const first = layout.rowOfLine(state.doc.lineAt(viewport.from).number);
    if (first === undefined) return Decoration.none;
    const chosen = chosenIn(state);
    const known = this.known;
    this.known = new Map();
    const [made, wrappers]: [Range<Decoration>[], Range<BlockWrapper>[]] = [[], []];
    for (let row = first; row < layout.groups.length && layout.start(state.doc, row) <= viewport.to; row++) {
      this.row(view, layout, row, chosen(row), known, made, wrappers);
    }
    this.wrappers = BlockWrapper.set(wrappers, true);
    return Decoration.set(made, true);
  }

  /** `known`: what was found before; it holds as long as the row is the same, with the same text. */
  private row(view: EditorView, layout: Layout, row: number, chosen: Chosen | null, known: ReadonlyMap<string, Known>, made: Range<Decoration>[], wrappers: Range<BlockWrapper>[]): void {
    const { state } = view;
    const g = layout.groups[row]!;
    const text = layout.text(state.doc, row);
    const old = known.get(this.name(g));
    const answered = this.answered(state).has(this.name(g));
    const { heading } = g.look;
    const size = heading === 0 ? Math.min(g.depth + 1, 6) : heading;
    const title: Mark[] = size ? [{ from: 0, to: (text + "\n").indexOf("\n"), kind: { Heading: size } }] : [];
    const isLate = this.asked.isLate(g);
    const holds = old?.text === text && old.size === size && !!old.query === answered && (old.group === g || isLate);
    const query = answered && !holds && !isLate ? this.asked.inRow.queryIn(g) : null;
    const marksNow = holds || isLate ? [] : withoutQuery(this.asked.inRow.marks(g), query);
    const now = holds ? old : isLate ? null : { group: g, text, size, direction: this.asked.inRow.direction(g), isMixed: hasFromRight(text), marks: [...title, ...marksNow], slots: this.asked.inRow.slots(g), query, instead: old?.instead ?? NOTHING };
    const withCursor = writtenRow(state) === row && !this.isOnlyCode(state, layout, row, now);
    this.lines(view, layout, row, chosen, withCursor, now?.marks.filter(isOfLines) ?? [], now && !withCursor ? this.notShown(g, now) : NO_LINES, wayOf((now ?? old)?.direction), made);
    if (!now) {
      // the marks are those of the text that comes in a moment; a box that went until then would move the word that is composed in it
      this.wrappers.between(layout.start(state.doc, row), layout.end(state.doc, row), (from, to, box) => void wrappers.push(box.range(from, to)));
      return;
    }
    this.known.set(this.name(g), now);
    const stands = this.standing(state, layout, row, now);
    const boxes = this.boxes(view, layout, row, now, stands, made);
    // of a folded block the row may hold the first line alone (02): what stands behind it is not drawn
    const shownMarks = now.marks.flatMap((m) => (m.from >= text.length ? [] : [{ ...m, to: Math.min(m.to, text.length) }]));
    const marks = boxes.length ? shownMarks.filter((m) => !boxes.some((s) => s.from <= m.from && m.to <= s.to)) : shownMarks;
    const firstEnd = (text + "\n").indexOf("\n");
    const behindIt = layout.start(state.doc, row) + pastCuts(firstEnd, g.cuts, true);
    for (const { name, widget } of behind(this.asked, g, text, withCursor ? [] : shownMarks)) {
      if (stands(name, { from: firstEnd, to: firstEnd })) made.push(Decoration.widget({ widget, side: 2 }).range(behindIt));
    }
    this.letters(view, layout, row, withCursor, now, marks, stands, made);
    this.codes.draw(view, { layout, row, text, marks: shownMarks, isLeftAlone: this.asked.isLeftAlone(g) }, (code) => this.lookIn(state, layout, row, chosen, withCursor, now.marks.filter(isOfLines), code), made, wrappers);
    const why = g.ends && !withCursor ? this.asked.says.notShown(g.ends) : null;
    if (why) made.push(Decoration.widget({ widget: new Why(why), side: 1 }).range(layout.end(state.doc, row)));
  }

  /** Lines of the text for which something else stands. */
  private notShown = (g: Group, { text, marks, query }: Known): ReadonlySet<number> => new Set([...(g.state === "Head" ? shownAbove(text, marks) : onlyDates(text, marks)), ...signsRound(text, marks, g.state === "Head"), ...linesOfQuery(text, query)]);

  /** The rows in which a query stands that is answered under them. */
  private answered(state: EditorState): ReadonlySet<string> {
    const sections = sectionsOf(state);
    if (sections !== this.answeredIn) this.areAnswered = new Set((this.answeredIn = sections).flatMap(({ under }) => (under?.instead === "query" ? [`${under.section} ${under.block}`] : [])));
    return this.areAnswered;
  }

  /** He writes in the code of this row alone: that is still code, and he is in it. */
  private isOnlyCode(state: EditorState, layout: Layout, row: number, known: Known | null): boolean {
    if (rowWithSigns(state) === row) return false;
    const at = layout.place(state.doc, writtenAt(state)!.head)!.at;
    return known === null || known.marks.some((m) => isCode(m) && m.from <= at && at <= m.to);
  }

  /** How a line in the midst of this code looks. */
  private lookIn(state: EditorState, layout: Layout, row: number, chosen: Chosen | null, written: boolean, marks: readonly Mark[], code: Mark): LineLook {
    const around = marks.filter((m) => m.from <= code.from && m.to >= code.to && !isCode(m)).map(({ kind }) => ({ kind, begins: false, ends: false }));
    return lineOf(state, layout.groups[row]!, false, chosen && { ...chosen, isLast: false }, dressOf(around, written), "ltr");
  }

  /**
   * Whether something else is drawn in the place of this part of the row: not where the cursor or an end of a selection is at it.
   * While a word is composed in the row, all stays as it was.
   */
  private standing(state: EditorState, layout: Layout, row: number, known: Known): Stands {
    const at = writtenAt(state);
    const places = at ? [at.anchor, at.head].map((end) => layout.place(state.doc, end)!).filter((p) => p.row === row) : [];
    const before = this.asked.isLeftAlone(layout.groups[row]!) ? known.instead : null;
    const now = new Set<string>();
    known.instead = now;
    return (name, { from, to }) => {
      const is = before ? before.has(name) : from === to || !places.some((p) => from <= p.at && p.at <= to); // what takes no place can stay when the cursor comes there
      if (is) now.add(name);
      return is;
    };
  }

  /** The parts of the row in whose place a box is drawn. */
  private boxes({ state }: EditorView, layout: Layout, row: number, known: Known, stands: Stands, made: Range<Decoration>[]): readonly Slot[] {
    const { text, slots } = known;
    const g = layout.groups[row]!;
    if (!slots.length) return slots;
    const start = layout.start(state.doc, row);
    const at = writtenAt(state);
    const nth = nthOf(slots);
    return slots.filter((s, i) => {
      if (s.to > text.length) return false;
      const isBeside = s.from === s.to;
      const [a, b] = [start + pastCuts(s.from, g.cuts, isBeside), start + pastCuts(s.to, g.cuts, true)];
      if (state.doc.lineAt(a).to < b) return false; // the screen breaks the line in it
      if (isUnmet(s.what) && at && state.doc.lineAt(a).number === state.doc.lineAt(at.head).number) return false;
      if (!stands(`${nth[i]} ${kindOf(s.what)}`, s)) return false;
      const widget = this.asked.boxes.inRow({ section: g.section, block: g.block, what: s.what, nth: nth[i]! }, text.slice(s.from, s.to));
      made.push(isBeside ? Decoration.widget({ widget, side: 2 }).range(a) : Decoration.replace({ widget }).range(a, b));
      return true;
    });
  }

  private lines({ state, viewport }: EditorView, layout: Layout, row: number, chosen: Chosen | null, written: boolean, marks: readonly Mark[], inChips: ReadonlySet<number>, dir: Way | null, made: Range<Decoration>[]): void {
    const g = layout.groups[row]!;
    const from = layout.firstLine(row);
    const start = layout.start(state.doc, row);
    const isInChips = (n: number): boolean => inChips.size > 0 && inChips.has(layout.place(state.doc, state.doc.line(n).from)!.at);
    // a box goes on over the lines that are not shown, and begins and ends at those that are
    const ofShown = <T extends { readonly kind: MarkKind; readonly from: number; readonly to: number }>(m: T): T[] => {
      if (m.kind !== "Property" || !inChips.size) return [m];
      let [a, b] = [state.doc.lineAt(m.from).number, state.doc.lineAt(m.to).number];
      while (a <= b && isInChips(a)) a++;
      while (a <= b && isInChips(b)) b--;
      return a > b ? [] : [{ ...m, from: Math.max(m.from, state.doc.line(a).from), to: Math.min(m.to, state.doc.line(b).to) }];
    };
    const places = together(marks.map(({ from, to, kind }) => ({ kind, from: start + pastCuts(from, g.cuts, false), to: start + pastCuts(to, g.cuts, true) }))).flatMap(ofShown);
    let last = from + g.lines - 1;
    while (last > from && isInChips(last)) last--;
    for (let n = Math.max(from, state.doc.lineAt(viewport.from).number); n < from + g.lines; n++) {
      const { from: at, to } = state.doc.line(n);
      if (at > viewport.to) return;
      const around = places.filter((m) => m.from <= to && m.to >= at).map((m) => ({ kind: m.kind, begins: m.from >= at, ends: m.to <= to }));
      const isLast = n === last;
      if (at < to) for (const [kind, words] of [["Quote", quotation], ["CodeBlock", code]] as const) if (around.some((m) => m.kind === kind)) made.push(words.range(at, to));
      const look = lineOf(state, g, n === from, chosen && { ...chosen, isLast: chosen.isLast && isLast }, around.length ? dressOf(around, written) : PLAIN, around.some(({ kind }) => kind === "CodeBlock") ? "ltr" : dir);
      // Even the only line of an Org head may already stand in the page title.
      const hidden = isInChips(n) && (!isLast || (g.state === "Head" && this.asked.inRow.kindAt(g.section) === "Org"));
      const more = hidden ? " in-chips" : isLast ? " end" : "";
      made.push(line(more ? { ...look, name: look.name + more } : look).range(at));
    }
  }

  private letters({ state, viewport }: EditorView, layout: Layout, row: number, withCursor: boolean, { text, isMixed }: Known, marks: readonly Mark[], stands: Stands, made: Range<Decoration>[]): void {
    const { cuts } = layout.groups[row]!;
    const start = layout.start(state.doc, row);
    const inChips = withCursor ? NO_LINES : onlyDates(text, marks);
    const brackets = bracketsIn(marks);
    const cursor = writtenAt(state)?.head ?? -1;
    let signs = 0;
    for (const mark of marks) {
      const { from, to, kind } = mark;
      if (isOfLines(mark) || kind === "Cell") continue;
      const sign = this.asked.showsArrows() ? typedAs(kind) : null;
      const isSign = sign !== null && stands(`sign ${signs++}`, mark);
      const [a, b] = [start + pastCuts(from, cuts, false), start + pastCuts(to, cuts, true)];
      if (a >= b || b < viewport.from || a > viewport.to) continue;
      const source = text.slice(from, to);
      if (kind === "PropertyName" && !withCursor) {
        const line = state.doc.lineAt(a);
        const signs = /^:{1,2}[ \t]*/.exec(state.doc.sliceString(b, line.to))?.[0].length;
        if (line.from < a) made.push(hidden.range(line.from, a));
        if (signs) made.push(colon.range(b, b + signs));
      }
      if (typeof kind !== "string" && "State" in kind) {
        const isDone = kind.State === "Done";
        if (isDone || !isOver(kind.State)) made.push(Decoration.widget({ widget: new Tick(kind.State, this.asked.says.tickName(isDone), this.asked.isJustToggled(layout.groups[row]!)), side: -1 }).range(a));
        if (isOver(kind.State) && !withCursor) {
          const [words, end] = [b + /^\s*/.exec(state.doc.sliceString(b, state.doc.lineAt(b).to))![0].length, layout.end(state.doc, row)];
          made.push(over.range(a, b));
          if (words < end) made.push(finished.range(words, end));
        }
      }
      const date = dateIn(mark);
      if (date !== null && !withCursor && !inChips.has(text.lastIndexOf("\n", from) + 1) && state.doc.lineAt(a).to >= b) {
        made.push(Decoration.replace({ widget: new DateChip(mark, date, this.asked.says.dateName(date), source) }).range(a, b));
        continue;
      }
      const name = pathOf(kind);
      if (name !== null) {
        const shown = this.asked.endings();
        if (!shown) continue;
        const ending = shown.get(name) ?? name;
        const isShort = ending !== name && !withCursor && state.doc.lineAt(a).to >= b;
        made.push((isShort ? Decoration.replace({ widget: new Ending(name, ending, source) }) : named(name)).range(a, b));
        continue;
      }
      const seen = brackets.get(mark);
      const widget = sign ? new Typed(sign, source, lookOfFound(state, a, b)) : instead(kind, source, this.asked.says.boxName, wordsOf(this.asked), this.asked.endings());
      const other = kind === "Sign" ? (seen === "opens" ? opens : seen ? closes : hidden) : widget ? Decoration.replace({ widget }) : null;
      const isElse = other !== null && (sign ? isSign : !withCursor) && !source.includes("\n") && state.doc.lineAt(a).to >= b;
      made.push((isElse ? other : letters(kind, withCursor, `${seen ? ` ${seen}` : ""}${isBareTag(mark, text) ? " bare" : ""}${isWrittenIn(kind, a, b, cursor) ? " here" : ""}${typeof kind !== "string" && "State" in kind && this.asked.isJustToggled(layout.groups[row]!) ? " just-toggled" : ""}`, isMixed ? readApart(kind) : null)).range(a, b));
    }
  }
}

export interface Looks {
  readonly extension: Extension;
  /** All rows of what stands there, for who draws them without an editor; to be asked again when that says so (`Still.dispatch`). */
  atRest(view: EditorView): () => { readonly decorations: DecorationSet; readonly wrappers: RangeSet<BlockWrapper> };
  /** What the letter at this place of the document belongs to: a link, a tag, a state. */
  markAt(view: EditorView, position: number): Mark | undefined;
  /** The code round this place, in the document. */
  codeAt(view: EditorView, position: number): CodeRange | null;
  /** The code blocks of this row with their fences, in the document. */
  codeBlocks(view: EditorView, row: number): readonly CodeRange[];
  /** The place outside the signs that are not drawn between it and this one. */
  outside(view: EditorView, position: number, isEnd: boolean): number;
  /** What of the text is meant by this selection in a row whose signs are not drawn; null: nothing. */
  selected(view: EditorView, from: number, to: number): { readonly from: number; readonly to: number } | null;
}

export function looks(asked: Asked): Looks {
  const plugin = ViewPlugin.define((view) => new Look(view, asked), { decorations: (l) => l.decorations });
  const tableLooks: AskedByTables = {
    inRow: asked.inRow,
    isLate: asked.isLate,
    chosenIn,
    showsArrows: () => asked.showsArrows(),
    endings: () => asked.endings(),
    isLeftAlone: asked.isLeftAlone,
    boxes: asked.boxes,
    draw: (box, row, text, marks, slots, from, to, changed) => {
      const nth = nthOf(slots);
      const undo: (() => void)[] = [];
      const put = (box: HTMLElement, slot: Slot): void => {
        const drawn = asked.boxes.inCell(row, slot, nth[slots.indexOf(slot)]!, text.slice(slot.from, slot.to), changed);
        undo.push(drawn.undo);
        box.append(drawn.element);
      };
      drawWords(box, text, marks, from, to, asked, { slots, put });
      return () => undo.forEach((u) => u());
    },
    inPlace: (state, row, of, holds, box, { chosen, way, words, ...is }) => {
      const line = (begins: boolean, ends: boolean): LineLook => {
        const look = lineOf(state, layoutOf(state).groups[row]!, begins, chosen && { ...chosen, isLast: chosen.isLast && ends }, PLAIN, way);
        return words ? { ...look, data: { ...look.data, "data-first": String(words[0]), "data-at": String(words[1]) } } : look;
      };
      return inPlace(asked, state, row, of, holds, box, line, is);
    },
  };
  return {
    extension: [onlyCodeField, plugin, EditorView.blockWrappers.of((view) => view.plugin(plugin)?.wrappers ?? BlockWrapper.set([])), EditorView.bidiIsolatedRanges.of((view) => view.plugin(plugin)?.apart() ?? Decoration.none), seenInItsBox, edgeKeys, headings(asked), tables(tableLooks)],
    atRest: (view) => {
      const look = new Look(view, asked);
      return () => look.anew(view);
    },
    codeBlocks: (view, row) => view.plugin(plugin)?.codeBlocks(view, row) ?? [],
    codeAt: (view, position) => view.plugin(plugin)?.codeAt(view, position) ?? null,
    markAt: (view, position) => view.plugin(plugin)?.markAt(view, position),
    outside: (view, position, isEnd) => view.plugin(plugin)?.outside(view, position, isEnd) ?? position,
    selected: (view, from, to) => {
      const look = view.plugin(plugin);
      return look ? look.selected(view, from, to) : { from, to };
    },
  };
}
