// From a change of the rows to a change of the document that leaves the row with the cursor standing: what moves past it is
// taken out and put in, never the row itself. A composition that is taken out of the page is broken (W4, W5).
import type { ChangeSpec, Text } from "@codemirror/state";
import type { Row, Rows } from "../../channel";
import { cutsOf, withCuts, withoutCuts } from "./cut";
import { type Group, Layout } from "./layout";

export interface Redrawing {
  readonly changes: readonly ChangeSpec[];
  readonly layout: Layout;
}

/** A row that came with a change; one that nothing touched is still the old group. */
export interface Fresh extends Group {
  readonly text: string;
}
const isFresh = (g: Group): g is Fresh => "text" in g;

export function fresh(within: number, row: Row): Fresh {
  const cuts = cutsOf(row.text);
  return { ...row, within, cuts, lines: row.text.split("\n").length + cuts.length };
}
function withoutText({ text: _, ...group }: Fresh): Group {
  return group;
}

/** The rows after all changes. `sections`: in the order in which the column shows them. */
export function after(groups: readonly Group[], changes: readonly Rows[], sections: readonly number[]): readonly Group[] {
  return changes.reduce((rows, { section, at, gone, rows: come }) => {
    const order = sections.indexOf(section);
    if (order < 0) return rows;
    const next = rows.findIndex((g) => sections.indexOf(g.within) >= order);
    const start = (next < 0 ? rows.length : next) + at;
    return [...rows.slice(0, start), ...come.map((r) => fresh(section, r)), ...rows.slice(start + gone)];
  }, groups);
}

/** Those of these sections alone, and in this order. */
export function inOrder(groups: readonly Group[], sections: readonly number[]): readonly Group[] {
  const order = new Map(sections.map((s, i) => [s, i]));
  const place = (g: Group): number => order.get(g.within) ?? -1;
  if (groups.every((g, i) => place(g) >= 0 && (!i || place(groups[i - 1]!) <= place(g)))) return groups;
  return groups.filter((g) => place(g) >= 0).sort((a, b) => place(a) - place(b));
}

/** For each new row the old one that stays for it, or -1; in rising order. First `kept`, then what nothing touched, then the
 *  rows that came anew with another look or text. */
function staying(old: readonly Group[], rows: readonly Group[], kept: Group | null): number[] {
  const name = (g: Group): string => `${g.section} ${g.block}`;
  const places = new Map(old.map((g, i) => [name(g), i]));
  const stays = rows.map(() => -1);
  const keptNew = kept && places.has(name(kept)) ? rows.findIndex((g) => name(g) === name(kept)) : -1;
  const keptOld = keptNew < 0 ? -1 : places.get(name(kept!))!;
  if (keptNew >= 0) stays[keptNew] = keptOld;
  const untouched = (n: number): number => (isFresh(rows[n]!) ? -1 : places.get(name(rows[n]!))!);
  for (let [n, last] = [keptNew + 1, keptOld]; n < rows.length; n++) {
    if (untouched(n) > last) last = stays[n] = untouched(n);
  }
  for (let [n, next] = [keptNew - 1, keptOld]; n >= 0; n--) {
    const place = untouched(n);
    if (place >= 0 && place < next) next = stays[n] = place;
  }
  const next = rows.map(() => old.length);
  for (let n = rows.length - 2; n >= 0; n--) next[n] = stays[n + 1]! < 0 ? next[n + 1]! : stays[n + 1]!;
  let last = -1;
  rows.forEach((g, n) => {
    const place = places.get(name(g)) ?? -1;
    if (stays[n]! < 0 && place > last && place < next[n]!) stays[n] = place;
    last = Math.max(last, stays[n]!);
  });
  return stays;
}

/** The least change that makes one text of another. */
export function difference(old: string, now: string): { from: number; to: number; text: string } | null {
  if (old === now) return null;
  const shorter = Math.min(old.length, now.length);
  let start = 0;
  while (start < shorter && old.charCodeAt(start) === now.charCodeAt(start)) start++;
  let end = 0;
  while (end < shorter - start && old.charCodeAt(old.length - 1 - end) === now.charCodeAt(now.length - 1 - end)) end++;
  return { from: start, to: old.length - end, text: now.slice(start, now.length - end) };
}

/** `all`: the rows there are to be. */
export function redraw(before: Layout, doc: Text, all: readonly Group[], kept: Group | null): Redrawing {
  const old = before.groups;
  if (all === old) return { changes: [], layout: before };
  let head = 0;
  while (head < old.length && all[head] === old[head]) head++;
  let tail = 0;
  while (tail < Math.min(old.length, all.length) - head && all[all.length - 1 - tail] === old[old.length - 1 - tail]) tail++;
  const rows = all.slice(head, all.length - tail);
  const stays = staying(old.slice(head, old.length - tail), rows, kept);

  const changes: ChangeSpec[] = [];
  /** The old rows `a..b` make place for new ones, between two rows that stay. */
  const exchange = (a: number, b: number, texts: readonly string[]): void => {
    if (a === b && !texts.length) return;
    if (b < old.length) {
      changes.push({ from: before.start(doc, a), to: before.start(doc, b), insert: texts.map((t) => `${t}\n`).join("") });
    } else if (a > 0) {
      changes.push({ from: before.end(doc, a - 1), to: doc.length, insert: texts.map((t) => `\n${t}`).join("") });
    } else changes.push({ from: 0, to: doc.length, insert: texts.join("\n") });
  };

  let done = head;
  let texts: string[] = [];
  const groups = rows.map((g, n): Group => {
    if (stays[n]! < 0) {
      // an old row that has to be drawn anew elsewhere takes its text along
      const text = isFresh(g) ? g.text : before.text(doc, old.indexOf(g, head));
      texts.push(withCuts(text, g.cuts));
      return isFresh(g) ? withoutText(g) : g;
    }
    const same = head + stays[n]!;
    exchange(done, same, texts);
    [done, texts] = [same + 1, []];
    if (!isFresh(g)) return g;
    const start = before.start(doc, same);
    const { cuts, lines } = old[same]!;
    const drawn = doc.sliceString(start, before.end(doc, same));
    if (withoutCuts(drawn, cuts) === g.text) return { ...withoutText(g), cuts, lines };
    const change = difference(drawn, withCuts(g.text, g.cuts))!;
    changes.push({ from: start + change.from, to: start + change.to, insert: change.text });
    return withoutText(g);
  });
  exchange(done, old.length - tail, texts);
  return { changes, layout: new Layout([...old.slice(0, head), ...groups, ...old.slice(old.length - tail)]) };
}
