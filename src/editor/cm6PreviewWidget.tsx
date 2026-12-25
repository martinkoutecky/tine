import { runWithOwner, type Owner } from "solid-js";
import { render } from "solid-js/web";
import { EditorView, WidgetType } from "@codemirror/view";
import { BodySourceContext, PageRef, renderBlocks, renderInlines, drawingOf } from "../render";
import { CalGlyph } from "../render/blockParts";
import { taskCheckboxState } from "../markers";
import type { PreviewSpan } from "./cm6Preview";
import { codeSourceCaret } from "../text";

const ownControl = (e: Event) => !!(e.target as Element | null)?.closest?.("button.code-language");

/** A finger or pen shows the source at once; the mouse's press is the editor's own (cm6Press.ts). */
function takePreviewPress(e: MouseEvent): boolean {
  if (ownControl(e) || e.type !== "click" && e.button !== 0) return false;
  e.stopPropagation();
  if (e.type === "pointerdown" && (e as PointerEvent).pointerType === "mouse") return false;
  e.preventDefault();
  return e.type !== "click";
}

/** The construct that draws `target`, which is a picture of its source: a press on it is the editor's, whatever is drawn
 *  there (another block's text, its checkbox). Only the language button of code keeps its own. */
export const drawnConstruct = (target: Element) => target.closest("button.code-language") ? null : target.closest(".cm6-preview");

const presses = new WeakMap<Element, (at: Pick<MouseEvent, "clientX" | "clientY" | "target">) => { pos: number; assoc: 1 | -1 }>();
/** The character of the source that a drawn construct shows at a point, and the side of it that the point is on. */
export function pressedInPreview(target: Element, clientX: number, clientY: number) {
  const el = target.closest(".cm6-preview");
  return el && presses.get(el)?.({ clientX, clientY, target });
}

const points = new WeakMap<Element, { point(pos: number, edge: "start" | "end"): { node: Node; offset: number } | null; top(pos: number, side: 1 | -1): number | undefined }>();
/** Where the block draws a place of its source, also inside a drawn construct. */
export function drawnAt(view: EditorView, pos: number, edge: "start" | "end") {
  for (const el of view.contentDOM.querySelectorAll(".cm6-preview")) { const at = points.get(el)?.point(pos, edge); if (at) return at; }
  return view.domAtPos(pos, edge === "start" ? 1 : -1);
}
/** The top of the character at that side of a place, wherever it is drawn. */
export const drawnTop = (view: EditorView, widget: Element | undefined, pos: number, side: 1 | -1) => widget ? points.get(widget)?.top(pos, side) : view.coordsAtPos(pos, side)?.top;

/** The marker as the view draws it (Rendered.tsx): the task checkbox and the marker chip are SIBLINGS joined by a space
 * (the checkbox colour is `.block-task-checkbox:has(+ .marker-x)`, and the chip must not wrap the box), and CANCELED has no box.
 * The pointer reveals the source instead of toggling. */
function TaskMarker(props: { label: string }) {
  const state = taskCheckboxState(props.label);
  return <>
    {state !== null && <><span class="block-task-checkbox" classList={{ checked: state }} aria-hidden="true" />{" "}</>}
    <span class={`block-marker marker-${props.label.toLowerCase()}`}>{props.label}</span>
  </>;
}
/** The priority chip with the view's text: the span covers `[#A]` and the view shows it whole. */
function PriorityChip(props: { label: string }) {
  return <span class={`block-priority priority-${props.label}`}>[#{props.label}]</span>;
}

/** The Solid root of each drawn element. CodeMirror may draw one widget again (it rebuilds a line while an input
 * method composes) and then destroys the element it replaced, so a root belongs to its element, not to the widget:
 * disposing by widget emptied the element still on screen (GH #767). */
const roots = new WeakMap<HTMLElement, () => void>();

/** Reuse the read renderer, with a disposable Solid owner for each drawn element.
 * A pointer edits the host source instead of following a link or mutating a
 * nested rendered control. This boundary is shared by every construct. */
export class PreviewWidget extends WidgetType {
  constructor(readonly span: PreviewSpan, readonly raw: string, readonly format: "md" | "org", readonly owner: Owner | null, readonly blockId: string) { super(); }
  eq(other: PreviewWidget) {
    return this.raw === other.raw && this.format === other.format && this.blockId === other.blockId
      && this.span.from === other.span.from && this.span.to === other.span.to && this.span.kind === other.span.kind;
  }
  toDOM(view: EditorView) {
    const el = view.dom.ownerDocument.createElement("span");
    el.className = "cm6-preview";
    el.dataset.cm6Construct = this.span.kind;
    const { span, format, blockId } = this;
    const dispose = runWithOwner(this.owner, () => render(() => {
      // The view's own date chip (Rendered.tsx). The pointer reveals the source instead of opening the date picker.
      if (span.planning) return <span class={`date-chip ${span.planning.ts === "Deadline" ? "deadline" : "scheduled"}`}><CalGlyph /> {span.planning.value}</span>;
      if (span.inline) return renderInlines([span.inline], blockId, true, false, format);
      if (span.block) {
        const header = span.block.kind === "bullet" || span.block.kind === "heading" ? span.block : null;
        return <>
          {header?.marker && <TaskMarker label={header.marker} />}
          {header?.priority && <PriorityChip label={header.priority} />}
          <BodySourceContext.Provider value={{ codeEditAction: () => view.state.readOnly ? undefined : byte => {
            const caret = codeSourceCaret(view.state.doc.toString(), format, byte);
            if (caret === null) return;
            view.dispatch({ selection: { anchor: caret }, scrollIntoView: true });
            view.focus();
          } }}>
            {renderBlocks([span.block], blockId, span.block.kind === "bullet" ? span.block.size : undefined, false, format)}
          </BodySourceContext.Provider>
          {header?.htags?.map(name => <PageRef origin="written" name={name} blockId={blockId} tag />)}
        </>;
      }
      if (span.headerTags) return span.headerTags.map(name => <PageRef origin="written" name={name} blockId={blockId} tag />);
      if (span.kind === "task") return <TaskMarker label={span.label!} />;
      return <PriorityChip label={span.label!} />;
    }, el));
    if (dispose) roots.set(el, dispose);
    // Read once for each event: a move of the mouse asks for the place under it and for both ends of the highlight.
    let read: ReturnType<typeof drawingOf> | undefined;
    const drawing = () => { if (!read) { read = drawingOf(el, this.raw, format, undefined, span.from); queueMicrotask(() => { read = undefined; }); } return read; };
    presses.set(el, at => {
      const lo = span.revealFrom ?? span.from;
      // The widget outlives edits before it.
      const moved = view.posAtDOM(el) - span.from, place = drawing().press(at) ?? { at: lo, side: 1 as const };
      return { pos: Math.max(lo, Math.min(span.to, place.at)) + moved, assoc: place.side };
    });
    const here = (pos: number) => pos - view.posAtDOM(el) + span.from;
    points.set(el, { point: (pos, edge) => here(pos) > span.from && here(pos) < span.to ? drawing().point(here(pos), edge) : null, top: (pos, side) => drawing().top({ at: here(pos), side }) });
    el.addEventListener("pointerdown", event => {
      if (!takePreviewPress(event)) return;
      const { pos: head } = presses.get(el)!(event);
      view.dispatch({ selection: { anchor: event.shiftKey ? view.state.selection.main.anchor : head, head }, scrollIntoView: true });
      view.focus();
    }, true);
    el.addEventListener("click", takePreviewPress, true);
    return el;
  }
  destroy(dom: HTMLElement) { roots.get(dom)?.(); roots.delete(dom); }
  ignoreEvent() { return true; }
}

/** A replaced ASCII sequence (`--`, `->`) drawn as the view's glyph (`render/typography.ts`). Display only: the document
 * keeps the ASCII, and the editor handles pointer events itself, so a click places the caret beside the glyph, which
 * touches the sequence and reveals it. */
export class GlyphWidget extends WidgetType {
  constructor(readonly glyph: string) { super(); }
  eq(other: GlyphWidget) { return this.glyph === other.glyph; }
  toDOM(view: EditorView) {
    const el = view.dom.ownerDocument.createElement("span");
    el.className = "cm6-glyph";
    el.textContent = this.glyph;
    return el;
  }
  ignoreEvent() { return false; }
}
