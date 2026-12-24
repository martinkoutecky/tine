// Emoji and symbols look the same edited as shown: the view's own splitter and element (render/emoji.tsx: a
// Twemoji image, or the native emoji font list) is drawn over the characters, which stay in the document.
// Code is drawn as typed, as in the view.
import type { EditorState, Range } from "@codemirror/state";
import { Decoration, type DecorationSet, EditorView, ViewPlugin, type ViewUpdate, WidgetType } from "@codemirror/view";
import { emojiRuns } from "../render";

class EmojiWidget extends WidgetType {
  constructor(readonly emoji: string, private readonly draw: () => HTMLElement) { super(); }
  eq(other: EmojiWidget) { return other.emoji === this.emoji; }
  toDOM() { return this.draw(); }
  ignoreEvent() { return false; }
}

export type LiteralRanges = readonly { from: number; to: number }[];

/** `literal` answers which ranges the view would draw as typed (null: the whole buffer). O(text in view). */
export function cm6Emoji(literal: (state: EditorState) => LiteralRanges | null) {
  const build = (view: EditorView): DecorationSet => {
    const skip = literal(view.state);
    if (!skip) return Decoration.none;
    const ranges: Range<Decoration>[] = [];
    let done = 0; // two visible ranges can meet in one line
    for (const visible of view.visibleRanges) {
      const at = Math.max(done, view.state.doc.lineAt(visible.from).from), end = view.state.doc.lineAt(visible.to).to;
      if (at >= end) continue;
      done = end;
      for (const run of emojiRuns(view.state.doc.sliceString(at, end))) {
        const from = at + run.from, to = at + run.to;
        if (skip.some(range => range.from < to && from < range.to)) continue;
        ranges.push(Decoration.replace({ widget: new EmojiWidget(run.emoji, run.draw) }).range(from, to));
      }
    }
    return Decoration.set(ranges);
  };
  const plugin = ViewPlugin.fromClass(class {
    decorations: DecorationSet;
    constructor(view: EditorView) { this.decorations = build(view); }
    update(u: ViewUpdate) {
      // A selection move changes nothing here; a document change or an effect (parser ready, calc, code) can.
      if (u.docChanged || u.viewportChanged || u.transactions.some(tr => tr.effects.length)) this.decorations = build(u.view);
    }
  }, { decorations: value => value.decorations });
  // The caret steps over a drawn emoji as over the one character it stands for.
  return [plugin, EditorView.atomicRanges.of(view => view.plugin(plugin)?.decorations ?? Decoration.none)];
}
