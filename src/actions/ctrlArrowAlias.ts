import { shortcutKey } from "../base/shortcutKey";
import { editorCommandFor, isPermittedTabGesture, isTabLikeEvent, isWebviewReloadChord } from "./keys";

declare const editorKeyRole: unique symbol;
export type EditorOriginalKey = KeyboardEvent & { [editorKeyRole]: "original" };
export type EditorNavigationKey = KeyboardEvent & { [editorKeyRole]: "navigation" };

/** Resolve the configured binding on the browser chord before aliasing movement, and say what kind of key it
 * is: `tab` (bare allows Shift; modified is the platform's) and `reload`, a webview reload chord. */
export function editorKey(event: KeyboardEvent) {
  const command = editorCommandFor(event);
  return { original: event as EditorOriginalKey,
    navigation: (command ? event : ctrlArrowAlias(event)) as EditorNavigationKey, command, reload: isWebviewReloadChord(event),
    tab: !isTabLikeEvent(event) ? null : isPermittedTabGesture(event) ? "bare" : "modified" };
}

/** Logseq binds Ctrl+P / Ctrl+N beside Up / Down on every platform: the editor,
 * the autocomplete popup and the date picker (og shortcut/config.cljs
 * :editor/up, :editor/down, :auto-complete/prev|next, :date-picker/prev-week|next-week;
 * GH #986). Tine answers "what does Up do" in its Up handlers, so the chord is
 * read as that key here and never gets a second copy of them: a key handler
 * calls `ctrlArrowAlias(e)` once and reads the result as it reads `e`.
 *
 * Exact modifiers only: Ctrl+Shift+P, Cmd+P and AltGr+P (Windows reports Ctrl+Alt)
 * stay what they were. The result is a view of `e`: `preventDefault`,
 * `stopPropagation` and every other member act on the real event. */
export function ctrlArrowAlias(e: KeyboardEvent): KeyboardEvent {
  if (!e.ctrlKey || e.metaKey || e.altKey || e.shiftKey) return e;
  const letter = shortcutKey(e);
  const key = letter === "p" ? "ArrowUp" : letter === "n" ? "ArrowDown" : null;
  if (!key) return e;
  const keyCode = key === "ArrowUp" ? 38 : 40;
  return new Proxy(e, {
    get(target, prop) {
      switch (prop) {
        case "key": case "code": return key;
        case "ctrlKey": return false;
        case "keyCode": case "which": return keyCode;
      }
      const value = Reflect.get(target, prop, target);
      return typeof value === "function" ? value.bind(target) : value;
    },
  });
}
