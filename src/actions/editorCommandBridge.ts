import { createSignal, type Accessor } from "solid-js";
import type { SheetCellCtx } from "./cellSelection";

export type MobileEditorCommandId =
  | "editor/outdent"
  | "editor/indent"
  | "editor/move-block-up"
  | "editor/move-block-down"
  | "editor/soft-newline"
  | "editor/cycle-todo"
  | "editor/upload-asset"
  | "editor/capture-photo"
  | "editor/voice-memo"
  | "editor/open-date-picker"
  | "editor/insert-page-ref"
  | "editor/insert-block-ref"
  | "editor/open-slash-menu"
  | "editor/paste-as-link"
  | "editor/paste-plain"
  | "editor/select-embedding-block";

export interface FocusedEditorCommandBridge {
  blockId: string;
  cell?: SheetCellCtx;
  dispatch(command: MobileEditorCommandId): boolean;
  blur(): void;
  /** The editor's text and its non-collapsed selection, or null. */
  textSelection?(): { text: string; start: number; end: number } | null;
  /** A pointer selection anchored at the caret: the result moves its other end to the text nearest a viewport point. */
  textDrag?(): (clientX: number, clientY: number) => void;
  /** Live text and caret only while this occurrence has native focus. */
  textCaret?(): { text: string; caret: number } | null;
  /** Replace a mounted editor's buffer, only inside the requesting surface. */
  replaceText?(text: string, container: HTMLElement): boolean;
}

const [focusedEditorBridge, setFocusedEditorBridge] =
  createSignal<FocusedEditorCommandBridge | null>(null);

export const focusedEditorCommandBridge: Accessor<FocusedEditorCommandBridge | null> =
  focusedEditorBridge;

export function registerFocusedEditorCommandBridge(
  bridge: FocusedEditorCommandBridge
): () => void {
  setFocusedEditorBridge(bridge);
  return () => {
    setFocusedEditorBridge((cur) => cur === bridge ? null : cur);
  };
}

export function dispatchFocusedEditorCommand(command: MobileEditorCommandId): boolean {
  return focusedEditorBridge()?.dispatch(command) ?? false;
}

export function blurFocusedEditor(): boolean {
  const bridge = focusedEditorBridge();
  if (!bridge) return false;
  bridge.blur();
  return true;
}
