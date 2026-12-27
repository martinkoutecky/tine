import { emptyPage } from "./document";
import type { BlockDto, PageDto } from "./types";

export const CAPTURE_SCRATCH_NAME = "·capture·";

/** A block of the capture's outline. */
export interface CaptureBlock { raw: string; children: CaptureBlock[] }

/**
 * Build the isolated one-block page used by Quick Capture. Its root must have a
 * real id: editor activation intentionally treats an empty id as "no block".
 * With `text`, the page holds the outline that `text` is.
 */
export function createCaptureScratchPage(blockId: string = crypto.randomUUID(), text?: string): PageDto {
  if (!blockId.trim()) throw new Error("Quick Capture scratch block id must not be empty");
  const block = ({ raw, children }: CaptureBlock, id: string = crypto.randomUUID()): BlockDto => ({ id, raw, collapsed: false, children: children.map((child) => block(child)) });
  const blocks = captureOutline(text ?? "- ").map((one, at) => block(one, at ? undefined : blockId));
  return { ...emptyPage(CAPTURE_SCRATCH_NAME, "page"), blocks, rev: null };
}

// A kept capture as text, and back: the way a page's file spells an outline, and exact both ways, so that what is
// read is what was typed. (The reader of pages opens a block at a line "- x" inside another, and the one for
// pasted text at more than that.) A block opens with its level in tabs and "- "; its other lines have two spaces
// there, so no line of a block can be taken for an opening.

/** The outline as the text that `captureOutline` reads. O(text). */
export function captureText(blocks: readonly CaptureBlock[], level = 0): string {
  const tabs = "\t".repeat(level);
  return blocks.map(({ raw, children }) => {
    const own = raw.split("\n").map((line, at) => at === 0 ? `${tabs}- ${line}` : line && `${tabs}  ${line}`).join("\n");
    return children.length ? `${own}\n${captureText(children, level + 1)}` : own;
  }).join("\n");
}

/** The outline that `text` is. A line of no known form belongs to the block above it. O(text). */
export function captureOutline(text: string): CaptureBlock[] {
  type Reading = { lines: string[]; children: Reading[] };
  const roots: Reading[] = [], open: Reading[] = [];
  for (const line of text.split("\n")) {
    const tabs = line.length - line.replace(/^\t+/, "").length, rest = line.slice(tabs);
    if (rest === "-" || rest.startsWith("- ") || !open.length) {
      const opens = rest === "-" || rest.startsWith("- ");
      const block: Reading = { lines: [opens ? rest.slice(2) : line], children: [] };
      open.length = Math.min(tabs, open.length);
      (open.at(-1)?.children ?? roots).push(block);
      open.push(block);
      continue;
    }
    const block = open[open.length - 1], indent = "\t".repeat(open.length - 1) + "  ";
    block.lines.push(line.startsWith(indent) ? line.slice(indent.length) : line);
  }
  const read = ({ lines, children }: Reading): CaptureBlock => ({ raw: lines.join("\n"), children: children.map(read) });
  return roots.map(read);
}
