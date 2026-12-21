import { isBlockRefSyntax } from "../../blockIdentity";
import { isPasteableUrl, wrapLink, type Edit } from "../../text";

/** GH #448, "Paste as link": the edit that makes the clipboard text a link. A
 *  URL (http(s)/mailto) or a block ref `((uuid))` wraps a non-empty selection as
 *  `[selection](target)` (Org: `[[target][selection]]`), so a block ref becomes
 *  `[selection](((uuid)))`; with no selection the target is inserted bare.
 *  Returns null when the clipboard holds neither, so the caller can say so. */
export function pasteAsLinkEdit(
  text: string,
  start: number,
  end: number,
  clipboard: string,
  format: "md" | "org",
): Edit | null {
  const target = clipboard.trim();
  if (!isPasteableUrl(target) && !isBlockRefSyntax(target)) return null;
  if (start !== end) return wrapLink(text, start, end, target, format);
  const next = text.slice(0, start) + target + text.slice(end);
  const caret = start + target.length;
  return { text: next, start: caret, end: caret };
}
