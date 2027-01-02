// The four ways to open whatever names a page, alike everywhere (chapter 10): a click opens it here, a middle click or one
// with Ctrl in a tab behind, with Shift in the right side bar, with both in the other split. With Enter the same keys count.
import type { How } from "./frame";

const isMac = /Mac|iPhone|iPad/.test(navigator.platform);

export interface Pressed {
  readonly button?: number;
  readonly ctrlKey: boolean;
  readonly metaKey: boolean;
  readonly shiftKey: boolean;
}

export function howOf(e: Pressed): How {
  const mod = (isMac ? e.metaKey : e.ctrlKey) || e.button === 1;
  if (mod && e.shiftKey) return "split";
  return mod ? "tab" : e.shiftKey ? "panel" : "here";
}
