import { bodyOf } from "../windowRealm";
import { buildMirror, textareaCaretPoints } from "../base/caretGeometry";
// Visual-row detection for a <textarea>. Vertical caret navigation (Arrow and
// Shift+Arrow) must move WITHIN a block's wrapped text and only cross to an
// adjacent block when the caret is on the first/last VISUAL row. A source-`\n`
// test isn't enough: one long line with no newline still wraps into several
// visual rows, and treating it as a single line makes Up/Down (and shift-select)
// jump to the neighbouring block from the middle of a wrapped line.
//
// We measure by mirroring the textarea into an off-screen div with identical
// wrapping metrics and reading the offsetTop of a marker placed at the caret.
// Where there is no real layout (jsdom/tests), offsetHeight is 0; we then return
// `true` so callers fall back to their cheap source-`\n` heuristic (old behaviour)
// rather than misfiring.

/** The viewport-space vertical extent of the visual line holding caret `offset`
 *  in a <textarea>, and the caret's `left` there: where an anchored popup should hang so it sits against the
 *  caret's own line, not against the bottom of a tall multi-line editor (GH #737).
 *  Cost: one mirror build, O(value length) layout; no graph or disk access.
 *  Returns null when layout is unavailable (jsdom) so callers fall back to the
 *  textarea's box. */
export function textareaCaretLineRect(ta: HTMLTextAreaElement, offset: number): { top: number; bottom: number; left: number } | null {
  if (typeof document === "undefined") return null;
  const box = ta.getBoundingClientRect();
  if (!ta.offsetHeight || !box.height) return null;
  const div = buildMirror(ta);
  bodyOf(ta).appendChild(div); // measure in the textarea's own window (P1)
  try {
    const at = Math.min(Math.max(0, offset), ta.value.length);
    div.appendChild(document.createTextNode(ta.value.slice(0, at)));
    const span = document.createElement("span");
    // The glyph at the caret sits on the caret's row; a zero-width marker at
    // end-of-text gives the final row without forcing a wrap.
    span.textContent = ta.value.slice(at, at + 1) || "\u200b";
    div.appendChild(span);
    div.appendChild(document.createTextNode(ta.value.slice(at + 1)));
    if (!div.offsetHeight) return null;
    const lineHeight = parseFloat(getComputedStyle(ta).lineHeight) || span.offsetHeight;
    if (!(lineHeight > 0)) return null;
    // CSS zoom / transforms make rect units differ from layout units.
    const scale = box.height / ta.offsetHeight;
    const top = box.top + (ta.clientTop + span.offsetTop - ta.scrollTop) * scale;
    const clampedTop = Math.min(Math.max(top, box.top), box.bottom);
    const left = box.left + (ta.clientLeft + span.offsetLeft - ta.scrollLeft) * scale;
    return { top: clampedTop, bottom: Math.min(clampedTop + lineHeight * scale, box.bottom), left };
  } finally {
    div.remove();
  }
}

// Visual-row index (0-based) of every requested caret offset, computed in one
// mirror build. Returns null when layout is unavailable (no real line height).
function measureRows(ta: HTMLTextAreaElement, offsets: number[]): number[] | null {
  if (typeof document === "undefined") return null;
  const div = buildMirror(ta);
  bodyOf(ta).appendChild(div); // measure in the textarea's own window (P1)
  try {
    div.textContent = "M";
    const lh = div.offsetHeight;
    if (!lh) return null; // no layout (tests) → caller uses its fallback
    return offsets.map((off) => {
      div.textContent = "";
      div.appendChild(document.createTextNode(ta.value.slice(0, off)));
      const span = document.createElement("span");
      // The char at the caret sits exactly on the caret's row; a zero-width
      // marker at end-of-text gives the final row without forcing a wrap.
      span.textContent = ta.value.slice(off, off + 1) || "​";
      div.appendChild(span);
      div.appendChild(document.createTextNode(ta.value.slice(off + 1)));
      return Math.round(span.offsetTop / lh);
    });
  } finally {
    div.remove();
  }
}

/** Resolve `col` characters into the textarea's LAST visual row. Returns null
 * when layout is unavailable so callers can retain their source-line fallback.
 *
 * Cross-block ArrowUp needs this distinction: a target with one long wrapped
 * source line has a bottom visual row even though `lastIndexOf("\n")` is -1. */
export function caretOffsetOnLastRow(ta: HTMLTextAreaElement, col: number): number | null {
  const end = ta.value.length;
  const endRows = measureRows(ta, [end]);
  if (!endRows) return null;
  const lastRow = endRows[0];

  // Visual row indices are monotone with caret offsets. Find the first offset
  // belonging to the final row without measuring every character in a large
  // block (cross-block navigation is rare, but should still stay logarithmic).
  let lo = 0;
  let hi = end;
  while (lo < hi) {
    const mid = Math.floor((lo + hi) / 2);
    const rows = measureRows(ta, [mid]);
    if (!rows) return null;
    if (rows[0] < lastRow) lo = mid + 1;
    else hi = mid;
  }

  return lo + Math.min(Math.max(0, col), end - lo);
}

/** Column of `offset` within its CURRENT visual row. Returns null when layout
 * is unavailable so callers can fall back to the current source-line column.
 *
 * Cross-block ArrowDown needs this distinction: on the bottom row of a long
 * wrapped source line, the source-line column includes all preceding visual
 * rows and therefore commonly clamps to the end of the next block. */
export function caretColumnOnVisualRow(ta: HTMLTextAreaElement, offset: number): number | null {
  const clamped = Math.min(Math.max(0, offset), ta.value.length);
  const rows = measureRows(ta, [clamped]);
  if (!rows) return null;
  const targetRow = rows[0];

  // Find the first caret offset on the target row. Row indices are monotone,
  // so this remains logarithmic even for very large blocks.
  let lo = 0;
  let hi = clamped;
  while (lo < hi) {
    const mid = Math.floor((lo + hi) / 2);
    const measured = measureRows(ta, [mid]);
    if (!measured) return null;
    if (measured[0] < targetRow) lo = mid + 1;
    else hi = mid;
  }

  return clamped - lo;
}

/** True if the caret at `offset` is on the FIRST visual row of the textarea (so
 *  Up / shift-select-up should leave the block). Degrades to true if unmeasurable. */
export function caretAtFirstRow(ta: HTMLTextAreaElement, offset: number): boolean {
  // The start of the value is necessarily on its first visual row. Besides
  // avoiding needless layout work, this keeps an exact boundary independent of
  // browser-specific mirror rounding.
  if (offset === 0) return true;
  const rows = measureRows(ta, [offset]);
  return rows ? rows[0] === 0 : true;
}

/** True if the caret at `offset` is on the LAST visual row of the textarea, or of
 *  its text up to `end` (so Down / shift-select-down should leave the block).
 *  Degrades to true if unmeasurable. */
export function caretAtLastRow(ta: HTMLTextAreaElement, offset: number, end = ta.value.length): boolean {
  // The end of the value is necessarily on its last visual row. WebKitGTK can
  // round the off-screen mirror's end marker onto a phantom following row,
  // which must not trap ArrowDown at the end of an editor.
  if (offset === end) return true;
  const rows = measureRows(ta, [offset, end]);
  return rows ? rows[0] === rows[1] : true;
}

/** The x, in content coordinates, of `offset` in a NO-WRAP textarea (a code
 *  card's editor). Used to reveal the caret horizontally; returns null where
 *  there is no layout (jsdom), so callers simply leave the scroll alone.
 *
 *  Use the shared style mirror without a width constraint to measure the
 *  whole logical line, including portions outside the textarea viewport. */
export function textareaCaretLeft(ta: HTMLTextAreaElement, offset: number): number | null {
  if (typeof document === "undefined") return null;
  const div = buildMirror(ta);
  div.style.whiteSpace = "pre";
  div.style.wordWrap = "normal";
  div.style.overflowWrap = "normal";
  div.style.width = "auto";
  bodyOf(ta).appendChild(div); // measure in the textarea's own window (P1)
  try {
    div.textContent = "";
    div.appendChild(document.createTextNode(ta.value.slice(0, offset)));
    const marker = document.createElement("span");
    marker.textContent = "​";
    div.appendChild(marker);
    if (!div.offsetHeight) return null; // no layout (tests)
    return marker.offsetLeft;
  } finally {
    div.remove();
  }
}

/** The visual row holding the caret at `offset`, as `top`/`bottom` in the
 *  textarea's border-box coordinates minus its border (the origin of its
 *  scrollable content, before any internal scroll). One mirror build, O(value
 *  length) text layout; null where there is no layout (jsdom), so callers
 *  leave the scroll alone. */
export function textareaCaretRow(ta: HTMLTextAreaElement, offset: number): { top: number; bottom: number } | null {
  if (typeof document === "undefined") return null;
  const at = Math.min(Math.max(0, offset), ta.value.length);
  const div = buildMirror(ta);
  bodyOf(ta).appendChild(div); // measure in the textarea's own window (P1)
  try {
    div.textContent = "M";
    const padTop = parseFloat(div.style.paddingTop) || 0;
    const padBottom = parseFloat(div.style.paddingBottom) || 0;
    const lineHeight = div.clientHeight - padTop - padBottom;
    if (!(lineHeight > 0)) return null; // no layout (tests)
    div.textContent = "";
    div.appendChild(document.createTextNode(ta.value.slice(0, at)));
    const marker = document.createElement("span");
    marker.textContent = ta.value.slice(at, at + 1) || "​";
    div.appendChild(marker);
    div.appendChild(document.createTextNode(ta.value.slice(at + 1)));
    // The marker's offsetTop is measured from the mirror's padding edge and
    // lies inside its line box, so the row index is a rounded quotient.
    const row = Math.max(0, Math.round((marker.offsetTop - padTop) / lineHeight));
    const top = padTop + row * lineHeight;
    return { top, bottom: top + lineHeight };
  } finally {
    div.remove();
  }
}

/** The offset one visual row above (`-1`) or below (`1`) `offset`, nearest in x;
 *  the start or end of the text when there is no such row, as a native Up / Down
 *  does. `points` is `textareaCaretPoints` (one point per offset). */
export function caretRowTarget(points: Array<{ x: number; y: number }>, offset: number, dir: -1 | 1): number {
  const here = points[offset];
  let rowY: number | null = null;
  for (const p of points) {
    if (dir < 0 ? p.y < here.y - 1 && (rowY === null || p.y > rowY) : p.y > here.y + 1 && (rowY === null || p.y < rowY)) rowY = p.y;
  }
  if (rowY === null) return dir < 0 ? 0 : points.length - 1;
  let best = -1;
  points.forEach((p, i) => {
    if (Math.abs(p.y - rowY!) <= 1 && (best < 0 || Math.abs(p.x - here.x) < Math.abs(points[best].x - here.x))) best = i;
  });
  return best;
}

/** Move the caret one visual row, where the browser has no Emacs Ctrl+P / Ctrl+N of its own
 *  (everywhere but macOS). A selection collapses to its start (up) or end (down), as the arrow
 *  keys do. A no-op when layout is unavailable. */
export function moveCaretRow(ta: HTMLTextAreaElement, dir: -1 | 1): void {
  if (ta.selectionStart !== ta.selectionEnd) {
    const to = dir < 0 ? ta.selectionStart : ta.selectionEnd;
    ta.setSelectionRange(to, to);
    return;
  }
  const points = textareaCaretPoints(ta);
  if (!points) return;
  const to = caretRowTarget(points, ta.selectionStart, dir);
  ta.setSelectionRange(to, to);
}

/** The old text box's drag from the press that opened it: from its caret to the offset nearest the pointer, until the
 *  release or until the text box goes (a drag into another block). */
export function textareaDrag(ta: HTMLTextAreaElement, press: MouseEvent): void {
  const doc = ta.ownerDocument, anchor = ta.selectionStart, text = ta.value;
  let points: ReturnType<typeof textareaCaretPoints> | undefined;
  const stop = () => { doc.removeEventListener("mousemove", move, true); doc.removeEventListener("mouseup", stop, true); };
  const move = (ev: MouseEvent) => {
    if (!(ev.buttons & 1) || !ta.isConnected || ta.value !== text) return stop();
    if (points === undefined && Math.abs(ev.clientX - press.clientX) <= 4 && Math.abs(ev.clientY - press.clientY) <= 4) return;
    points ??= textareaCaretPoints(ta);
    if (!points?.length) return;
    const rect = ta.getBoundingClientRect(), x = ev.clientX - rect.left + ta.scrollLeft, y = ev.clientY - rect.top + ta.scrollTop;
    const middle = (parseFloat(getComputedStyle(ta).lineHeight) || 26) / 2;
    // The right visual row first, then the nearest caret stop on it.
    const far = (p: { x: number; y: number }) => Math.abs(p.y + middle - y) * 10_000 + Math.abs(p.x - x);
    const head = points.reduce((best, p, i) => far(p) < far(points![best]) ? i : best, 0);
    ta.setSelectionRange(Math.min(anchor, head), Math.max(anchor, head), head < anchor ? "backward" : "forward");
  };
  doc.addEventListener("mousemove", move, true);
  doc.addEventListener("mouseup", stop, true);
}
