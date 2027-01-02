// What marks do to whole lines: quotes, boxes, lists, code, a line across; and what stands in the place of signs.
import { WidgetType } from "@codemirror/view";
import type { Direction, Ground, Mark, MarkKind } from "../../channel";

/** What moves its text to the right: so far as the style sheet has it under this name. */
const IN: Readonly<Record<string, string>> = { Quote: " + var(--quote-in)", Box: " + var(--box-in)", Item: " + var(--item-in)" };

/** What has a ground or a line of its own, and so an upper and a lower end. */
const EDGED = { Quote: 1, Box: 1, CodeBlock: 1, Property: 1 };

export const nameOf = (kind: MarkKind): string => (typeof kind === "string" ? kind : Object.keys(kind)[0]!);
const ofLines = new Set(["Quote", "Box", "Item", "CodeBlock", "CodeText", "Fence", "Rule", "Table", "Property"]);
const pressed = new Set(["PageLink", "Tag", "BlockLink", "Address", "State", "Priority", "Date", "Check", "Language"]);
/** A press on it does something. */
export const isPressed = ({ kind }: Mark): boolean => pressed.has(nameOf(kind));
export const isOfLines = ({ kind }: Mark): boolean => ofLines.has(nameOf(kind));

/** How the letters of something are read, as the page says it (`dir`). */
export type Way = "ltr" | "rtl" | "auto";
/** null: no word says it, and it goes as the outline does. */
export const wayOf = (direction: Direction | null | undefined): Way | null => (direction ? (direction === "RightToLeft" ? "rtl" : "ltr") : null);
/** Only among letters that are read from the right a thing has to be read by itself. */
export const hasFromRight = (text: string): boolean => /[\u0590-\u08ff\u200f\ufb1d-\ufdff\ufe70-\ufefc\u{10800}-\u{10fff}\u{1e800}-\u{1efff}]/u.test(text);
/** Among words of both directions a link and a tag are read by themselves, each by its name, and so are code, a date, a task word and its priority: else their signs would stand at the wrong end. */
export function readApart(kind: MarkKind): Way | null {
  const name = nameOf(kind);
  return ["Code", "State", "Priority", "Date"].includes(name) ? "ltr" : ["Tag", "PageLink", "BlockLink", "Address"].includes(name) ? "auto" : null;
}

export interface Dress {
  readonly name: string;
  readonly style: string;
}

/** `data`: the number of a point of a numbered list, at its first line; and whose words they are. */
export type LineLook = Dress & { readonly data: Readonly<Record<string, string>> };

/** A box in the place of a line, or under one, looks as this line would. */
export function wear(box: HTMLElement, { name, style, data }: LineLook, more: string): void {
  box.className = `${more} ${name}`;
  box.setAttribute("style", style);
  for (const [key, value] of Object.entries(data)) box.setAttribute(key, value);
}
export const looksAs = (a: LineLook | null, b: LineLook | null): boolean => JSON.stringify(a) === JSON.stringify(b);

/** `marks`: those of lines that this line lies in, the outer ones first. `written`: one writes in the row, and signs show. */
export function dressOf(marks: readonly { readonly kind: MarkKind; readonly begins: boolean; readonly ends: boolean }[], written: boolean): Dress {
  const names: string[] = [];
  let [left, bars, bar] = ["0em", 0, ""];
  for (const { kind, begins, ends } of marks) {
    const name = nameOf(kind);
    if (name === "Item" && written) continue;
    if (name === "Rule") names.push(written ? "rule written" : "rule");
    if (name === "Fence") names.push("fence");
    if (name === "Quote" && !bars++) bar = left;
    if (typeof kind !== "string" && "Box" in kind) names.push("box", `box-${kind.Box}`);
    if (name === "CodeBlock") names.push("code");
    if (name === "Property") names.push("said");
    if (name in EDGED) names.push(...(begins ? ["starts"] : []), ...(ends ? ["ends"] : []));
    left += IN[name] ?? "";
  }
  if (bars) names.push("quote");
  return { name: names.map((n) => ` ${n}`).join(""), style: (left === "0em" ? "" : `;--in:calc(${left})`) + (bars ? `;--bars:${bars};--bar:calc(${bar})` : "") };
}

/** Letters, links and tags that are read on it: on one that is the same in light and in dark they are, too. */
function lettersOn({ is_dark }: Ground): string {
  if (is_dark === null) return "var(--on-colour,inherit)"; // a theme whose letters are too weak there says others
  const on = is_dark ? "dark" : "light";
  return `var(--on-${on})${["link", "weak-link", "tag"].map((name) => `;--${name}:var(--${name}-on-${on})`).join("")}`;
}

/** The ground that a block's own property gives it: Logseq's colours are weaker there than behind words. */
export const groundOf = (ground: Ground | null): Dress => (ground ? { name: " ground", style: `;--tint:${ground.color.replace("--ls-highlight-", "--block-")};color:${lettersOn(ground)}` } : { name: "", style: "" });

/** The colours that a text gives to words of its own. */
export function coloursOf(kind: MarkKind): string {
  if (typeof kind === "string" || !("Colored" in kind)) return "";
  const { letters, ground, line } = kind.Colored;
  const rules = { color: letters ?? (ground && lettersOn(ground)), "background-color": ground?.color, "text-decoration": line && `underline ${line}` };
  return Object.entries(rules).flatMap(([name, value]) => (value ? [`${name}:${value}`] : [])).join(";");
}

/** Words that the text does not have, in the place of signs. A press on them is one on the signs. */
type Draw = (box: HTMLElement, text: string, marks: readonly Mark[]) => void;

/** What is shown of a nested name of a page, by the name (`Habits.endings`). */
export type Endings = ReadonlyMap<string, string>;

export class Instead extends WidgetType {
  private readonly name: string;
  private readonly words: string;
  private readonly draw: ((box: HTMLElement) => void) | null;
  /** What names in it show: with another one it is drawn anew. */
  private readonly endings: Endings | null;
  constructor(name: string, words: string, draw: ((box: HTMLElement) => void) | null = null, endings: Endings | null = null) {
    super();
    this.name = name;
    this.words = words;
    this.draw = draw;
    this.endings = endings;
  }
  override eq(other: Instead): boolean {
    return other.name === this.name && other.words === this.words && other.endings === this.endings;
  }
  override toDOM(): HTMLElement {
    const box = document.createElement("span");
    box.className = `instead ${this.name}`;
    if (this.draw) this.draw(box);
    else box.textContent = this.words;
    return box;
  }
  override ignoreEvent(): boolean {
    return false;
  }
}

/** What stands for these `signs` as long as one doesn't write in the row; null: they stand for themselves. */
export function instead(kind: MarkKind, signs: string, boxName: (kind: string) => string, draw: Draw, endings: Endings | null): Instead | null {
  if (typeof kind === "string") return null;
  const put = (name: string, words: string): Instead => new Instead(name, words);
  if ("Bullet" in kind) return put("bullet", kind.Bullet);
  if ("Shown" in kind) return put("sign", kind.Shown);
  if ("BoxName" in kind) return put("box-name", boxName(kind.BoxName));
  if ("Becomes" in kind) {
    const { text, marks } = kind.Becomes;
    return new Instead("becomes", text, (box) => draw(box, text, marks), endings);
  }
  // with the sign of its entry it stands in the place of that
  if ("Check" in kind) return put(`check${kind.Check ? " done" : ""}${signs.startsWith("[") ? "" : " bullet"}`, kind.Check ? "\u2611" : "\u2610");
  return null;
}
