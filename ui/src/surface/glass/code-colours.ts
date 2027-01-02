// What each part of a piece of code is: a word of the language, a text, a number, a comment. CodeMirror reads the code; after a
// letter only what that has changed is read again, and never for long at a time.
import { ensureSyntaxTree, type Language } from "@codemirror/language";
import { EditorState, Text } from "@codemirror/state";
import { classHighlighter, highlightTree } from "@lezer/highlight";
import { difference } from "./redraw";

/** A stretch of the code, in units of a JavaScript string. `kind`: names of `classHighlighter`. */
export interface Stretch {
  readonly from: number;
  readonly to: number;
  readonly kind: string;
}

/** One go, in ms: less than a picture on the screen lasts. */
const GO = 8;
/** Code that isn't read after so many ms of work, or whose colours take so long to find, stays plain. */
const MOST = 500;
const MOST_TO_FIND = 60;

export class Coloured {
  private state: EditorState;
  private code: string;
  private worked = 0;
  /** It takes too long, or its language stumbles over it. */
  private isPlain = false;
  /** What was found last, moved along with what was written since. */
  private found: readonly Stretch[] = [];

  constructor(language: Language, code: string) {
    this.code = code;
    this.state = EditorState.create({ doc: textOf(code), extensions: language.extension });
  }

  /** The code reads so now. */
  becomes(code: string): void {
    const change = difference(this.code, code);
    if (!change) return;
    const { from, to, text } = change;
    this.code = code;
    const by = text.length - (to - from);
    // letters put in at the edge of a word belong to nothing yet
    const moved = (at: number, isEnd: boolean): number => (at < from || (at === from && isEnd) ? at : at >= to ? at + by : isEnd ? from + text.length : from);
    this.found = this.found.map((s) => ({ ...s, from: moved(s.from, false), to: moved(s.to, true) })).filter((s) => s.from < s.to);
    this.work(() => void (this.state = this.state.update({ changes: { from, to, insert: textOf(text) } }).state));
  }

  /** From here to there, in order, none over another. `isAll`: false as long as there is more to read. */
  stretches(from: number, to: number): { readonly found: readonly Stretch[]; readonly isAll: boolean } {
    if (this.isPlain) return { found: [], isAll: true };
    const tree = this.work(() => ensureSyntaxTree(this.state, Math.min(to, this.code.length), GO));
    if (this.isPlain) return { found: [], isAll: true };
    if (!tree) return { found: this.found, isAll: false };
    this.worked = 0;
    const found: Stretch[] = [];
    const began = performance.now();
    this.work(() => highlightTree(tree, classHighlighter, (from, to, kind) => void found.push({ from, to, kind }), from, to));
    this.isPlain ||= performance.now() - began > MOST_TO_FIND;
    this.worked = 0;
    this.found = this.isPlain ? [] : found;
    return { found: this.found, isAll: true };
  }

  /** As it was found last; while a word is composed nothing in it may be drawn anew (W4). */
  get last(): readonly Stretch[] {
    return this.found;
  }

  private work<T>(does: () => T): T | null {
    const began = performance.now();
    try {
      return does();
    } catch {
      this.isPlain = true; // so deep that it can't be walked through, or a fault of the language's own reader
      return null;
    } finally {
      this.worked += performance.now() - began + 0.1; // so that nothing is asked for ever
      this.isPlain ||= this.worked > MOST;
    }
  }
}

/** With its own line ends: `EditorState` would take `\r\n` for one letter. */
const textOf = (code: string): Text => Text.of(code.split("\n"));
