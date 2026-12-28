import { EditorView, type Rect } from "@codemirror/view";
import { nearestScrollableY } from "./scrollAnchor";
import { registerCaretRowSource, revealCaretRect } from "./caretReveal";
import { requestFrame } from "../windowRealm";
import { pressIsDown } from "./cm6Press";

/** CM focus already uses preventScroll. Route its scroll requests through the same pane/notice/pin policy as the
 * textarea; layout changes above the caret are the reader's place's (navigation/readingPlace). */
export function cm6CaretReveal(view: EditorView) {
  const editor = view.contentDOM;
  // A short page can become a scrolling page; other hosts retain CM's native scrolling.
  const pane = nearestScrollableY(editor) ?? editor.closest<HTMLElement>(".main-content, .right-sidebar");
  let settling = view.hasFocus && pane !== null;
  const caret = () => view.hasFocus && editor.isConnected ? view.coordsAtPos(view.state.selection.main.head) : null;
  const show = (rect: Rect | null) => {
    if (!rect || rect.bottom <= rect.top || pressIsDown(view.state)) return;
    revealCaretRect(editor, pane, rect);
    const scroll = view.scrollDOM;
    if (scroll.scrollWidth > scroll.clientWidth) {
      const box = scroll.getBoundingClientRect();
      if (rect.left < box.left + 24) scroll.scrollLeft -= box.left + 24 - rect.left;
      else if (rect.right > box.right - 24) scroll.scrollLeft += rect.right - box.right + 24;
    }
  };
  const reveal = () => { settling = false; show(caret()); };
  const stopWatch = requestFrame(editor, reveal);
  // The keyboard-time follow (MobileKeyboardToolbar, GH #783) places the caret from this row, as for the textarea.
  const unregisterRow = registerCaretRowSource(editor, () => {
    if (!view.hasFocus || !editor.isConnected) return null;
    return view.coordsAtPos(view.state.selection.main.head);
  });
  const gestures = ["wheel", "touchstart", "pointerdown", "keydown"] as const;
  // A second press in the editor's first frame has said where the reader looks.
  const userInput = (event: Event) => { settling = false; if (event.type === "pointerdown") stopWatch(); };
  for (const type of gestures) pane?.addEventListener(type, userInput, { passive: true, capture: true });
  const cancel = () => {
    stopWatch();
    unregisterRow();
    for (const type of gestures) pane?.removeEventListener(type, userInput, true);
  };
  return { cancel, extension: EditorView.scrollHandler.of(() => {
    if (!pane) return false;
    // The first reveal waits one frame for CM's own measurement; subsequent typing reveals immediately.
    // CM calls this while it writes a measurement, when layout reads throw:
    // read the caret in its next measure cycle instead.
    if (!settling) view.requestMeasure({ key: show, read: caret, write: show });
    return true;
  }) };
}
