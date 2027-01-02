// The guide lines: one under each block that has others under it, drawn by the style sheet beside those (glass.css).
import type { Answer } from "./answers";
import type { Layout } from "./layout";

/** Where the rows stand, as the style sheet says it (look.css). */
export interface Steps {
  /** The size of a letter, in pixels; the others count in it. */
  readonly letter: number;
  /** So far from the edge stands the text of an outermost row. */
  readonly first: number;
  /** So far right of the one over it stands a row. */
  readonly step: number;
  /** So far before the text stands its bullet, and the line under that. */
  readonly bullet: number;
  /** So far before the text begins what one presses, the arrow and then the bullet. */
  readonly sign: number;
  /** So far in stands what is in the box of an answer. */
  readonly inside: number;
  /** The edge is the right one: the outline begins there. */
  readonly isFromRight: boolean;
}
export function stepsOf(content: HTMLElement): Steps {
  const style = getComputedStyle(content);
  const letters = (name: string): number => parseFloat(style.getPropertyValue(name));
  return { letter: parseFloat(style.fontSize), first: letters("--first-letters"), step: letters("--step-letters"), bullet: letters("--bullet-letters"), sign: letters("--sign-letters"), inside: letters("--inside-letters"), isFromRight: style.direction === "rtl" };
}
/** So many letters from the edge is this place on the screen. */
export const acrossAt = ({ letter, isFromRight }: Steps, { left, right }: DOMRect, x: number): number => (isFromRight ? right - x : x - left) / letter;
/** What reaches from there to the other edge. */
export function beyond({ letter, isFromRight }: Steps, { left, right }: DOMRect, across: number): { readonly left: number; readonly right: number } {
  return isFromRight ? { left, right: right - across * letter } : { left: left + across * letter, right };
}
/** How far from the edge the text of a row stands. */
export function textAt({ first, step, inside }: Steps, depth: number, answer: Answer | null): number {
  if (!answer) return first + depth * step;
  return (answer.under === null ? 0 : first + answer.under * step) + inside + first + (depth - answer.depth) * step;
}
/** So far beside it one may press. */
const ROOM = 0.35;

/** The row of the block whose guide line was pressed, `across` letters from the edge and beside this row; null: none was. */
export function guideAt(across: number, steps: Steps, layout: Layout, row: number, answer: Answer | null): number | null {
  const { depth } = layout.groups[row]!;
  const outermost = answer?.depth ?? 0; // those left of the box belong to other rows
  const from = across - textAt(steps, outermost, answer) + steps.bullet; // from its line
  const level = Math.round(from / steps.step);
  if (level < 0 || level + outermost >= depth || Math.abs(from - level * steps.step) > ROOM) return null;
  return layout.rowOver(row, (g) => g.depth === level + outermost) ?? null;
}
