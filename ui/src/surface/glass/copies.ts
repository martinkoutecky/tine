// One block may stand in the column many times. The letter one types is drawn at once, the text of the other copies when that is
// on the screen: they are a frame behind, and nothing else ever is (W14). Whatever goes by places in their texts, or draws
// anything else, brings them up first.
import type { Text } from "@codemirror/state";
import type { Row } from "../../channel";
import { afterPaint } from "./after-paint";
import type { Drawing } from "./glass";
import type { Group, Layout } from "./layout";
import { fresh } from "./redraw";

/** Milliseconds; for a window that nobody sees, which is given no frames. */
const AT_LATEST = 200;

type Named = Pick<Row, "section" | "block">;
const name = (r: Named): string => `${r.section} ${r.block}`;

export class Copies {
  private readonly late = new Map<string, Row>();
  private readonly bring: () => void;
  private timer = 0;

  /** `bring`: draw what is late. */
  constructor(bring: () => void) {
    this.bring = bring;
  }

  /** True: this gives nothing but another text to rows that stand there without the cursor, and is drawn later. */
  wait({ rows: changes, caret }: Drawing, layout: Layout, doc: Text): boolean {
    const others: Row[] = [];
    for (const { section, at, gone, rows } of changes) {
      if (gone !== rows.length) return false;
      const first = layout.groups.findIndex((g) => g.within === section) + at;
      for (const [i, row] of rows.entries()) {
        const old = layout.groups[first + i];
        if (old?.within !== section || !isSame(old, row)) return false;
        if (layout.text(doc, first + i) !== row.text) others.push(row); // `near` tells all from the first that is another to the last
      }
    }
    if (!others.length || (caret && others.some((row) => name(row) === name(caret)))) return false;
    // letters that follow put nothing off further
    if (!this.late.size) {
      afterPaint(this.bring);
      this.timer = window.setTimeout(this.bring, AT_LATEST);
    }
    for (const row of others) this.late.set(name(row), row);
    return true;
  }

  get areLate(): boolean {
    return this.late.size > 0;
  }

  has(row: Named): boolean {
    return this.late.has(name(row));
  }

  /** The rows with the texts that were late; from now on none is. */
  brought(groups: readonly Group[]): readonly Group[] {
    if (!this.late.size) return groups;
    const now = groups.map((g) => {
      const row = this.late.get(name(g));
      return row ? fresh(g.within, row) : g;
    });
    this.forget();
    return now;
  }

  forget(): void {
    clearTimeout(this.timer);
    this.late.clear();
  }
}

const isSame = (g: Group, r: Row): boolean =>
  name(g) === name(r) && g.depth === r.depth && g.folded === r.folded && g.has_children === r.has_children && g.state === r.state && g.ends === r.ends && g.id === r.id && g.holder?.section === r.holder?.section && g.holder?.block === r.holder?.block && JSON.stringify(g.worked) === JSON.stringify(r.worked);
