// Rows as the editor draws them, where there is no editor: from its own decorations, so how a row looks is said once. Nothing in it
// reacts; whoever presses it gets an editor in its place (`Picture` in `../pictures.ts`).
import { RangeSet } from "@codemirror/state";
import { type BlockWrapper, Decoration, type DecorationSet, EditorView, type WidgetType } from "@codemirror/view";

/** What CodeMirror has in them and its types don't say. */
type Point = Decoration & { readonly block?: boolean; readonly isReplace?: boolean; readonly widget?: WidgetType | null; readonly endSide: number };
type Wrapper = BlockWrapper & { readonly tagName: string; readonly attributes: Readonly<Record<string, string>> };
/** A decoration as the style sheets made it. */
interface Dressed {
  readonly spec: Look;
}
/** What `Decoration.mark` and `Decoration.line` were given, `Look` here, they hand out as anything. */
type Look = { readonly tagName?: string; readonly class?: string; readonly attributes?: Readonly<Record<string, string>> };
const OF_LINE = Decoration.line({}).startSide;

/** All that a decoration and a box ask of an editor, when nobody writes. */
export type Still = Pick<EditorView, "state" | "viewport" | "dom" | "dispatch" | "requestMeasure">;
export const isAtRest = (view: EditorView): boolean => !(view instanceof EditorView);

const element = (tag: string, { class: name, attributes }: Look): HTMLElement => wears(document.createElement(tag), { ...(name && { class: name }), ...(attributes && { attributes }) });
function wears(box: HTMLElement, { class: name, attributes = {} }: Look): HTMLElement {
  if (name) box.classList.add(...name.split(/\s+/).filter(Boolean));
  for (const [key, value] of Object.entries(attributes)) {
    if (key === "class") wears(box, { class: value });
    else if (key === "style") box.style.cssText += `;${value}`;
    else box.setAttribute(key, value);
  }
  return box;
}

/** Of a box among words: on which side of the letter it stands, if it is not in the place of some. */
const sideOf = ({ isReplace, startSide }: Point): "before" | "after" | null => (isReplace ? null : startSide > 0 ? "after" : "before");

/**
 * The elements that CodeMirror would make of this text (its `TileUpdate.emit` and `TileBuilder`, 6.44), also the empty pictures beside
 * boxes, as a line may break there. Answers with what undoes the boxes.
 */
export function drawAtRest(into: HTMLElement, view: EditorView, letters: DecorationSet, wrappers: RangeSet<BlockWrapper>): () => void {
  const { state } = view;
  const { doc } = state;
  const ofState = state.facet(EditorView.decorations).filter((set): set is DecorationSet => typeof set !== "function");
  const undo: (() => void)[] = [];
  const wrapped = new Map<BlockWrapper, HTMLElement>();
  const looks: Look[] = [];
  let line: { readonly box: HTMLElement; says: boolean } | null = null;
  /** What was put there last takes this place up, and no line of its own is needed. */
  let isCovered = false;
  /** The marks round what was drawn last, the outer ones first. */
  let marks: readonly { readonly mark: Decoration; readonly box: HTMLElement }[] = [];
  let last: { readonly in: HTMLElement; readonly side: ReturnType<typeof sideOf> } | null = null;

  const home = (at: number): HTMLElement => {
    let box = into;
    wrappers.between(at, at, (_, __, wrapper) => {
      const { tagName, attributes } = wrapper as Wrapper;
      const own = wrapped.get(wrapper) ?? box.appendChild(element(tagName, { attributes }));
      wrapped.set(wrapper, own);
      box = own;
    });
    return box;
  };
  const begins = (at: number): { readonly box: HTMLElement; says: boolean } => {
    if (line) return line;
    line = { box: home(at).appendChild(element("div", { class: "cm-line" })), says: false };
    for (const look of looks.splice(0)) wears(line.box, look);
    [marks, isCovered] = [[], true];
    return line;
  };
  const among = (at: number, active: readonly Decoration[], open: number): HTMLElement => {
    let { box } = begins(at);
    const outer = [...active].reverse();
    let same = 0;
    while (same < open && marks[same] && outer[same] && marks[same]!.mark.eq(outer[same]!)) box = marks[same++]!.box;
    const more = outer.slice(same).map((mark) => {
      const { spec: look } = mark as Dressed;
      box = box.appendChild(element(look.tagName ?? "span", look));
      return { mark, box };
    });
    marks = [...marks.slice(0, same), ...more];
    return box;
  };
  const gap = (box: HTMLElement): void => void box.append(element("img", { class: "cm-widgetBuffer", attributes: { "aria-hidden": "true" } }));
  const closesBox = (): void => {
    if (last && last.side !== "after") gap(last.in);
    last = null;
  };
  const endsLine = (): void => {
    if (!line) return;
    const endsInBox = last?.in === line.box && last.side === "after";
    closesBox();
    if (!line.says || endsInBox) line.box.append(element("br", {}));
    line = null;
  };
  const draws = (widget: WidgetType): HTMLElement => {
    const box = widget.toDOM(view);
    if (!(widget as WidgetType & { editable: boolean }).editable) box.contentEditable = "false";
    undo.push(() => widget.destroy(box));
    return box;
  };
  const needsLine = (at: number): void => void (isCovered || begins(at));

  RangeSet.spans([letters, ...ofState], 0, doc.length, {
    span: (from, to, active, open) => {
      for (let at = from; at < to; ) {
        const end = doc.lineAt(at).to;
        if (at === end) {
          needsLine(at);
          endsLine();
          isCovered = false;
          at++;
          continue;
        }
        const until = Math.min(to, end);
        closesBox();
        among(at, active, at === from ? open : active.length).append(doc.sliceString(at, until));
        line!.says = true;
        at = until;
      }
    },
    point: (from, to, decoration, active, open) => {
      const point = decoration as Point;
      if (point.startSide === OF_LINE) {
        looks.push((decoration as Dressed).spec);
        return;
      }
      if (open > active.length) return; // it goes on, and stands there already
      const side = sideOf(point);
      if (point.block) {
        if (point.startSide > 0) needsLine(from);
        home(from).append(point.widget ? draws(point.widget) : element("div", {}));
        endsLine();
        isCovered = side === "after" || (side === null && point.endSide > 0);
        return;
      }
      const isBeside = last !== null && side !== null && last.side === side;
      if (!isBeside) closesBox();
      const box = among(from, active, open);
      if (!isBeside && side !== "before") gap(box);
      box.append(point.widget ? draws(point.widget) : element("span", {}));
      if (to > from) line!.says = true;
      last = { in: box, side };
    },
  });
  needsLine(doc.length);
  endsLine();
  return () => undo.forEach((one) => one());
}
