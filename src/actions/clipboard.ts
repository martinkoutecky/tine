// Clipboard OS transport and native copy/cut invalidation. The private block
// payload slot lives in src/document/clipboardSlot.ts below actions.

import { backend } from "../interface";
import { clearClipboardPayload, publishClipboardPayload, rollbackClipboardPayload, type ClipboardPayloadData } from "../document/clipboardSlot";
import { graphMeta } from "../graphSession";
import { onEachWindow } from "../windowRealm";

/** Native round trips observed by stage B normalize line endings and one final LF. */
export function normalizeClipboardText(text: string): string {
  const lf = text.replace(/\r\n/g, "\n");
  return lf.endsWith("\n") ? lf.slice(0, -1) : lf;
}

const esc = (s: string): string =>
  s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

/** Convert a tab-indented Logseq outline into nested list HTML. */
export function outlineToHtml(md: string): string {
  const items: { depth: number; html: string }[] = [];
  for (const raw of md.split("\n")) {
    const m = /^(\t*)- ?(.*)$/.exec(raw);
    if (m) items.push({ depth: m[1].length, html: esc(m[2]) });
    else if (items.length && raw.trim()) {
      // A receiver collapses ordinary spaces, and these may be code.
      // The serializer's own indentation is the block's tabs plus two spaces.
      const item = items[items.length - 1];
      const body = raw.slice(/^\t*/.exec(raw)![0].length).replace(/^ {1,2}/, "");
      const indent = /^[\t ]*/.exec(body)![0];
      item.html += "<br>" + indent.replace(/\t/g, "    ").replace(/ /g, "&nbsp;") + esc(body.slice(indent.length));
    }
  }
  if (!items.length) return "";
  let out = "";
  const stack: number[] = [];
  for (const it of items) {
    while (stack.length && stack[stack.length - 1] > it.depth) {
      out += "</li></ul>";
      stack.pop();
    }
    if (stack.length && stack[stack.length - 1] === it.depth) out += "</li>";
    else {
      out += "<ul>";
      stack.push(it.depth);
    }
    out += "<li>" + it.html;
  }
  while (stack.length) {
    out += "</li></ul>";
    stack.pop();
  }
  return out;
}

/** Ordinary text write: replacing the public clipboard invalidates private data. */
export function writeClipboardText(text: string): Promise<void> {
  clearClipboardPayload();
  return backend().writeText(text);
}

/**
 * Strict text write for UI that reports clipboard rejection to the user.
 * This preserves ImproveTab's former navigator transport semantics while still
 * synchronously invalidating private block data at the shared facade boundary.
 */
export function writeClipboardTextStrict(text: string): Promise<void> {
  clearClipboardPayload();
  return navigator.clipboard.writeText(text);
}

/** Read the clipboard's plain text on demand (a command, not a paste event).
 *  Desktop reads through the clipboard plugin; the web falls back to the async
 *  Clipboard API. Rejects when neither can read; callers report that. */
export async function readClipboardText(): Promise<string> {
  try {
    const { readText } = await import("@tauri-apps/plugin-clipboard-manager");
    return (await readText()) ?? "";
  } catch {
    return navigator.clipboard.readText();
  }
}

/** Ordinary rich write: replacing the public clipboard invalidates private data. */
export function writeClipboardRich(text: string, html: string): Promise<void> {
  clearClipboardPayload();
  return backend().writeRich(text, html);
}

/** Ordinary image write: replacing the public clipboard invalidates private data. */
export function writeClipboardImage(bytes: Uint8Array): Promise<void> {
  clearClipboardPayload();
  return backend().copyImageToClipboard(bytes);
}

/** File copy owns the public clipboard just like ordinary image copy. */
export function writeClipboardAssetFile(name: string): Promise<boolean> {
  clearClipboardPayload();
  return backend().copyAssetFileToClipboard(name);
}

/** Put an ordinary outline on the clipboard without recording a block payload. */
export function copyRich(text: string, html: string): Promise<void> {
  return writeClipboardRich(text, html);
}

/**
 * Dedicated block copy/cut ordering boundary: clear old private state, start the
 * external write, then publish the fresh generation before returning. The write
 * uses the transport directly so it cannot clear the slot it just created.
 * A rejected transport write clears that generation's private slot and
 * rejects to the caller, which must keep the source block and report failure.
 */
export function copyBlockOutline(
  op: "copy" | "cut",
  text: string,
  payload: ClipboardPayloadData | null,
): Promise<void> {
  clearClipboardPayload();
  const write = backend().writeRich(text, outlineToHtml(text));
  const pendingGeneration = payload
    ? publishClipboardPayload(op, graphMeta()?.root ?? "", text, payload)
    : undefined;
  return write.catch((error) => {
    // A rejected external write must not leave a private cut grant behind.
    // A newer clipboard action owns its own generation and must survive.
    if (pendingGeneration !== undefined) rollbackClipboardPayload(pendingGeneration);
    throw error;
  });
}

// Browser-native copy/cut paths (notably selected textarea text) have no JS
// writer to route through the facade. Block-selection shortcuts prevent their
// native event, so this only clears clipboard content that really replaced it.
if (typeof document !== "undefined") {
  onEachWindow((win) => {
    win.document.addEventListener("copy", clearClipboardPayload, true);
    win.document.addEventListener("cut", clearClipboardPayload, true);
    return () => {
      win.document.removeEventListener("copy", clearClipboardPayload, true);
      win.document.removeEventListener("cut", clearClipboardPayload, true);
    };
  });
}
