import type { LiteralContainer } from "../text";

/** End of editable UTF-16 payload in a closed parser fence, in constant time. */
export function codeBodyEnd(text: string, fence: LiteralContainer): number {
  // The final newline before the closer is wrapper structure, not editable
  // payload. Keeping it in `body` made every one-character live commit project
  // a new trailing newline back into the controlled textarea, so the next
  // character landed on a fresh line. Preserve that exact byte in `close`
  // instead; explicit payload newlines remain in `body`.
  const separatorSize = text.slice(fence.closeStart - 2, fence.closeStart) === "\r\n" ? 2 : 1;
  return Math.max(fence.openEnd, fence.closeStart - separatorSize);
}
