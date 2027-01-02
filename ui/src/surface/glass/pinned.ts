// Scrolled deep into an outline, one sees what the topmost rows stand under: these parents lie over the upper edge, one line
// each, and a click leads there (chapter 02). They move no row, and the cursor is never brought behind them.
import { Direction, EditorView, ViewPlugin, type PluginValue, type ViewUpdate } from "@codemirror/view";
import type { Extension, Text } from "@codemirror/state";
import { type Group, layoutOf } from "./layout";
import { boxesAnew } from "./slots";

export interface Pinning {
  /** So many at most, the nearest ones; 0: none. */
  readonly most: () => number;
  /** How the block of a row is called. */
  readonly called: (g: Group) => string;
  /** One was picked. */
  readonly picked: (g: Group) => void;
}

/** How high one of these is; a row of the text has some room above and under it. */
export const pinHeight = (view: EditorView): number => parseFloat(getComputedStyle(view.contentDOM).lineHeight);

/** The parents of the first row that is not covered, as far as they have gone above the edge; the outermost first. */
function pinnedRows(view: EditorView, most: number): readonly Group[] {
  const layout = layoutOf(view.state);
  const edge = view.scrollDOM.getBoundingClientRect().top - view.documentTop;
  if (!layout.groups.length || edge <= 0) return [];
  const rowAt = (height: number): number => layout.rowOfLine(view.state.doc.lineAt(view.lineBlockAtHeight(height).from).number)!;
  const isAbove = (row: number): boolean => view.lineBlockAt(layout.start(view.state.doc, row)).top < edge;
  const high = pinHeight(view);
  let pinned: number[] = [];
  for (let covers = 0; covers <= most; covers++) {
    pinned = [...layout.over(rowAt(edge + covers * high))].filter(isAbove).slice(0, most);
    if (pinned.length <= covers) break;
  }
  return pinned.reverse().map((row) => layout.groups[row]!);
}

class Pins implements PluginValue {
  high = 0;
  private readonly view: EditorView;
  private readonly how: Pinning;
  private readonly box = document.createElement("nav");
  private drawn: { readonly doc: Text | null; readonly rows: readonly Group[] } = { doc: null, rows: [] };
  private place = "";
  private readonly look = { read: () => pinnedRows(this.view, this.how.most()), write: (rows: readonly Group[]) => this.draw(rows) };
  private readonly scrolled = (): void => this.view.requestMeasure(this.look);

  constructor(view: EditorView, how: Pinning) {
    [this.view, this.how] = [view, how];
    this.box.className = "pinned";
    view.dom.append(this.box);
    view.scrollDOM.addEventListener("scroll", this.scrolled, { passive: true });
  }
  destroy(): void {
    this.view.scrollDOM.removeEventListener("scroll", this.scrolled);
    this.box.remove();
  }
  update(u: ViewUpdate): void {
    const isAnew = u.transactions.some((tr) => tr.effects.some((e) => e.is(boxesAnew)));
    if (isAnew || u.docChanged || u.geometryChanged || u.viewportChanged || layoutOf(u.startState) !== layoutOf(u.state)) this.scrolled();
  }

  private draw(rows: readonly Group[]): void {
    const { contentDOM, dom, scrollDOM } = this.view;
    const { doc } = this.view.state;
    const [column, all] = [contentDOM.getBoundingClientRect(), dom.getBoundingClientRect()];
    const place = `${scrollDOM.clientWidth}px ${this.view.textDirection === Direction.RTL ? all.right - column.right : column.left - all.left}px`;
    if (place !== this.place) [this.box.style.width, this.box.style.paddingInlineStart] = (this.place = place).split(" ") as [string, string];
    if (doc === this.drawn.doc && rows.length === this.drawn.rows.length && rows.every((g, i) => g === this.drawn.rows[i])) return;
    this.drawn = { doc, rows };
    this.box.replaceChildren(...rows.map((g) => this.one(g)));
    this.high = this.box.offsetHeight;
  }
  private one(g: Group): HTMLElement {
    const one = document.createElement("button");
    one.textContent = this.how.called(g);
    one.dir = "auto";
    one.style.setProperty("--depth", `${g.depth}`);
    one.addEventListener("mousedown", (e) => e.preventDefault()); // the cursor stays where it is
    one.addEventListener("click", () => this.how.picked(g));
    return one;
  }
}

export function pinned(how: Pinning): Extension {
  const pins = ViewPlugin.define((view) => new Pins(view, how));
  return [pins, EditorView.scrollMargins.of((view) => ({ top: view.plugin(pins)?.high ?? 0 }))];
}
