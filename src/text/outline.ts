import { fitsUnderDepthCap, pasteOutline, pastedPlainBlocks } from "./parse";
import type { Format } from "./ast";

export interface OutlineNode {
  key?: string;
  format?: Format;
  raw: string;
  children: OutlineNode[];
}

/** Longest outline text parsed (UTF-16 units). A UTF-8 file is never shorter in
 *  bytes, so this cannot refuse anything the 64 MiB file admission accepts. */
export const OUTLINE_MAX_SOURCE_CHARS = 64 * 1024 * 1024;

export { fitsUnderDepthCap, pasteOutline as parseOutline, pastedPlainBlocks };
