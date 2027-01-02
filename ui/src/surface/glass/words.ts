// Words as they look where nobody writes in them, outside of the editor's lines: in a cell of a table, in the place of signs, and in a
// reference, which shows those of another block. Whoever is pressed there is found by its box.
import type { Mark, MarkKind, PageName, Quoted, Slot, SlotKind } from "../../channel";
import type { Says } from "./asks";
import { idAsWritten, nameKey, said } from "../near/near.js";
import { coloursOf, dressOf, type Endings, instead, isOfLines, isPressed, nameOf, readApart } from "./dress";

/** A heading's rank, a state's word: what the style sheet has to know besides the kind. */
export function detail(kind: MarkKind): string {
  if (typeof kind === "string") return "";
  return "Heading" in kind ? String(kind.Heading) : "State" in kind ? kind.State : "Priority" in kind ? kind.Priority : "";
}

/** What the parts of a note are in a page of the web, so that a style sheet of the user's finds them as it would there; how each looks says glass.css. */
const ELEMENTS: Readonly<Record<string, string>> = { Bold: "strong", Italic: "em", Strike: "del", Underline: "u", Highlight: "mark", Code: "code", Keys: "kbd", Raised: "sup", Lowered: "sub", PageLink: "a", Tag: "a", BlockLink: "a", Address: "a" };
/** And the names by which it may ask for them (chapter 17). */
const HOOKS: Readonly<Record<string, string>> = { PageLink: " page-ref", Tag: " tag", Address: " external-link", State: " block-marker" };
export interface Worn {
  readonly element: string;
  readonly name: string;
  readonly data: Readonly<Record<string, string>>;
}
/** How a mark stands in the page, whoever draws it. */
export function wornBy(kind: MarkKind, more: string): Worn {
  const name = nameOf(kind);
  const [to, page] = [leadsTo(kind), pageIn(kind)];
  return {
    element: name === "Heading" ? `h${detail(kind)}` : (ELEMENTS[name] ?? "span"),
    name: `mark ${name}${HOOKS[name] ?? ""} ${detail(kind)}${more}`,
    data: { ...(to === null ? {} : { "data-to": to }), ...(page === null ? {} : { "data-ref": nameKey(page) }) },
  };
}

/** A link that is only the name in its two brackets, or that names a page which is embedded there, is seen in brackets: which of its signs `opens` and which `closes`, and which link `embeds`. */
export type Bracketed = "opens" | "closes" | "embeds";
export function bracketsIn(marks: readonly Mark[]): ReadonlyMap<Mark, Bracketed> {
  const seen = new Map<Mark, Bracketed>();
  for (const link of marks) {
    if (typeof link.kind === "string" || !("PageLink" in link.kind)) continue;
    const [first, last] = [marks.find((m) => m.kind === "Sign" && m.from === link.from), marks.find((m) => m.kind === "Sign" && m.to === link.to)];
    if (!first || !last) continue;
    const isEmbed = last.to - last.from >= 4; // that of a label is shorter
    if (isEmbed || first.to === link.from + 2) seen.set(first, "opens").set(last, "closes");
    if (isEmbed) seen.set(link, "embeds");
  }
  return seen;
}
/** They are no words of the text, and who presses them presses beside the link. */
export function bracket(which: Bracketed): HTMLElement {
  const box = document.createElement("span");
  box.className = `bracket ${which}`;
  return box;
}
export const isBracket = (target: EventTarget | null): boolean => target instanceof Element && target.matches(".bracket");

/** One in a list of names, as the tags of a page are, looks as a link. */
export const isBareTag = ({ kind, from }: Mark, text: string): boolean => typeof kind !== "string" && "Tag" in kind && text[from] !== "#";

/** The page or block a link or tag names: whoever knows of it, that it is missing or has an icon, finds the link by this. */
export function leadsTo(kind: MarkKind): string | null {
  if (typeof kind === "string") return null;
  if ("PageLink" in kind) return said(kind.PageLink);
  if ("Tag" in kind) return said(kind.Tag);
  return "BlockLink" in kind ? idAsWritten(kind.BlockLink) : null;
}
const isLink = ({ kind }: Mark): boolean => leadsTo(kind) !== null || (typeof kind !== "string" && "Address" in kind);

/** The marks that are drawn in `box`, for who presses there. */
const marked = new WeakMap<Element, Mark>();
/** This box is that mark, for who presses it. */
export const wearMark = (box: Element, mark: Mark): void => void marked.set(box, mark);
/** Where the letters of such a box stand in the text of the row. */
const placed = new WeakMap<Node, number>();
export function placeAt(x: number, y: number): number | null {
  const at = document.caretRangeFromPoint(x, y);
  const from = at && placed.get(at.startContainer);
  return at && from !== null && from !== undefined ? from + at.startOffset : null;
}
export const markOf = (target: EventTarget | null): Mark | undefined => {
  for (let box = target instanceof Element ? target.closest(".mark, .instead, .date-chip") : null; box; box = box.parentElement) {
    const mark = marked.get(box);
    if (mark && isPressed(mark)) return mark;
  }
  return undefined;
};

const kindOf = (mark: Mark | undefined): Exclude<MarkKind, string> | null => (mark && typeof mark.kind !== "string" ? mark.kind : null);
const pageIn = (kind: MarkKind): PageName | null => (typeof kind === "string" ? null : "PageLink" in kind ? kind.PageLink : "Tag" in kind ? kind.Tag : null);
/** The page that this leads to, a link or a tag. */
export function pageOf(mark: Mark | undefined): PageName | null {
  return mark ? pageIn(mark.kind) : null;
}
export const isReference = (mark: Mark | undefined): boolean => "BlockLink" in (kindOf(mark) ?? {});

/** The box of a reference is that link, whatever is drawn in it. `from`: where it stands in the text of its row or cell. */
export function wearReference(box: HTMLElement, what: SlotKind, from: number): void {
  if (!("Reference" in what)) return;
  box.classList.add("reference", "mark", "BlockLink");
  box.dataset["to"] = idAsWritten(what.Reference);
  marked.set(box, { from, to: from, kind: { BlockLink: what.Reference } });
}
/** That in which this is drawn, where it is written: one may stand in the words of another. */
export function referenceAround(target: EventTarget | null): HTMLElement | null {
  let found: HTMLElement | null = null;
  for (let box = target instanceof Element ? target.closest<HTMLElement>(".slot.reference") : null; box; box = box.parentElement?.closest<HTMLElement>(".slot.reference") ?? null) found = box;
  return found;
}

export interface Asks {
  readonly says: Says;
  /** Arrows and dashes in plain signs are drawn as the real ones. */
  showsArrows(): boolean;
  /** What is shown of nested names (`Habits.endings`). */
  endings(): Endings | null;
}

/** The boxes among words that are drawn outside of the editor's lines, and how each is put in. */
interface Among {
  readonly slots: readonly Slot[];
  put(box: HTMLElement, slot: Slot): void;
  /** They are another block's: what is pressed there is a link, or the whole. */
  readonly areQuoted?: true;
}
const NONE_AMONG: Among = { slots: [], put: () => {} };

/** A part of a text. */
export function drawWords(box: HTMLElement, text: string, marks: readonly Mark[], from: number, to: number, asked: Asks, among: Among = NONE_AMONG, brackets: ReadonlyMap<Mark, Bracketed> = bracketsIn(marks)): void {
  let at = from;
  const letters = (from: number, to: number): void => {
    if (to <= from) return;
    const node = box.appendChild(document.createTextNode(text.slice(from, to)));
    if (!among.areQuoted) placed.set(node, from);
  };
  const words = (to: number): void => {
    let next = at;
    for (const slot of among.slots) {
      if (slot.from < next || slot.to > to) continue;
      letters(next, slot.from);
      among.put(box, slot);
      next = slot.to;
    }
    letters(next, to);
  };
  marks.forEach((mark, i) => {
    if (mark.from < at || mark.to > to || isOfLines(mark) || mark.kind === "Cell") return;
    if (among.slots.some((s) => s.from <= mark.from && mark.to <= s.to)) return; // a box stands there
    words(mark.from);
    at = mark.to;
    const seen = brackets.get(mark);
    if (mark.kind === "Sign") return void (seen && box.append(bracket(seen)));
    const sign = typedAs(mark.kind);
    if (sign && asked.showsArrows()) return void box.append(sign);
    const name = pathOf(mark.kind);
    if (name !== null) {
      const endings = asked.endings();
      if (!endings) return void (at = mark.from); // drawn as the words around it
      return void box.append(endingOf(name, endings.get(name) ?? name, text.slice(mark.from, mark.to)));
    }
    const other = instead(mark.kind, text.slice(mark.from, mark.to), asked.says.boxName, wordsOf(asked), asked.endings());
    if (other) return void box.append(other.toDOM());
    const { element, name: names, data } = wornBy(mark.kind, `${seen ? ` ${seen}` : ""}${isBareTag(mark, text) ? " bare" : ""}`);
    const inner = box.appendChild(document.createElement(element));
    inner.className = names;
    const dir = readApart(mark.kind);
    if (dir) inner.dir = dir;
    for (const [of, is] of Object.entries(data)) inner.setAttribute(of, is);
    inner.setAttribute("style", coloursOf(mark.kind));
    if (!among.areQuoted || isLink(mark)) marked.set(inner, mark);
    drawWords(inner, text, marks.slice(i + 1), mark.from, mark.to, asked, among, brackets);
  });
  words(to);
}

/** What another block says, in a box that stands for it; `put` draws the boxes among its words. */
export const drawQuoted = (box: HTMLElement, { text, marks, slots }: Quoted, asked: Asks, put: (box: HTMLElement, slot: Slot) => void): void =>
  drawWords(box, text, marks, 0, text.length, asked, { slots, put, areQuoted: true });

/** A text that may have several lines, and what marks do to these. */
export const wordsOf = (asked: Asks) => (box: HTMLElement, text: string, marks: readonly Mark[]): void => {
  if (!text.includes("\n") && !marks.some(isOfLines)) return drawWords(box, text, marks, 0, text.length, asked);
  box.classList.add("lines");
  let from = 0;
  for (const line of text.split("\n")) {
    const to = from + line.length;
    const around = marks.filter((m) => isOfLines(m) && m.from <= to && m.to >= from).map((m) => ({ kind: m.kind, begins: m.from >= from, ends: m.to <= to }));
    const { name, style } = dressOf(around, false);
    const row = box.appendChild(document.createElement("div"));
    row.className = `line${name}`;
    row.dir = around.some(({ kind }) => kind === "CodeBlock") ? "ltr" : "auto";
    row.setAttribute("style", style);
    drawWords(row, text, marks, from, to, asked);
    from = to + 1;
  }
};

/** The real sign for one that is typed in plain ones. */
export const typedAs = (kind: MarkKind): string | null => (typeof kind !== "string" && "Typed" in kind ? kind.Typed : null);

/** The nested name that these letters are. */
export const pathOf = (kind: MarkKind): string | null => (typeof kind !== "string" && "Path" in kind ? said(kind.Path) : null);
/** The end of a nested name instead of the whole, which is told on hovering. */
export function endingOf(name: string, shown: string, source: string): HTMLElement {
  const box = document.createElement("span");
  box.textContent = shown;
  box.title = name;
  box.dataset["name"] = name; // whoever finds the endings finds it by this
  box.dataset["source"] = source; // `readRightly` puts it back into the line
  return box;
}
