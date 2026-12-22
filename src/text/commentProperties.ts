import { comment_quote } from "../interface/wasm/lsdoc_wasm.js";
import { propertiesByIdentity, propertyKeyIdentities } from "./propertyKey";
import { facetsOf } from "./facets";
import type { Format } from "./ast";
import { BUILTIN_HIDE, SHEET_CELL_HIDE, type HidePolicy } from "./properties";

export const COMMENT_QUOTE_KEY = "tine.quote";
export const COMMENT_QUOTE_PREFIX_KEY = "tine.quote-prefix";
export const COMMENT_QUOTE_SUFFIX_KEY = "tine.quote-suffix";
export const AUTHOR_KEY = "tine.author";
export const COMMENT_RESOLVED_KEY = "tine.resolved";
export const COMMENT_DATE_KEY = "tine.date";

/** What a comment quotes. `quote === ""` means the whole parent block. */
export interface QuoteSelector {
  quote: string;
  prefix: string | null;
  suffix: string | null;
}

function propertyValue(properties: readonly (readonly [string, string])[], key: string, trim = true): string | null {
  const value = propertiesByIdentity(properties).get(key)?.[1] ?? null;
  return trim && value !== null ? value.trim() : value;
}

/** The selector a block's properties carry, or null when it has no `tine.quote::`. */
export function quoteSelectorOf(properties: readonly (readonly [string, string])[]): QuoteSelector | null {
  const quote = comment_quote(JSON.stringify(properties));
  if (quote == null) return null;
  return {
    quote: quote.trim(),
    prefix: propertyValue(properties, COMMENT_QUOTE_PREFIX_KEY),
    suffix: propertyValue(properties, COMMENT_QUOTE_SUFFIX_KEY),
  };
}

/** The block's `tine.author::`, or null for the graph owner (absent or empty). */
export function authorOf(properties: readonly (readonly [string, string])[]): string | null {
  return storedAuthorOf(properties)?.trim() || null;
}

/** Stored author facet value for CSS attribution, including empty values; O(properties). */
export function storedAuthorOf(properties: readonly (readonly [string, string])[]): string | null {
  return propertyValue(properties, AUTHOR_KEY, false);
}

export function commentDateOf(properties: readonly (readonly [string, string])[]): string | null {
  const value = propertyValue(properties, COMMENT_DATE_KEY);
  if (!value || !/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}Z$/.test(value)) return null;
  const date = new Date(value);
  return Number.isFinite(date.valueOf()) && date.toISOString().slice(0, 16) + "Z" === value ? value : null;
}

/** A block is a comment iff it has a `tine.quote::` property and a parent block. */
export function isCommentBlock(properties: readonly (readonly [string, string])[], hasParentBlock: boolean): boolean {
  return hasParentBlock && quoteSelectorOf(properties) !== null;
}

/** Keys shown as the comment header or author chip instead of property rows. */
export function isCommentPresentationKey(key: string, comment: boolean): boolean {
  const [k] = propertyKeyIdentities([key]);
  if (k === AUTHOR_KEY) return true;
  return comment && (k === COMMENT_QUOTE_KEY || k === COMMENT_QUOTE_PREFIX_KEY || k === COMMENT_QUOTE_SUFFIX_KEY
    || k === COMMENT_RESOLVED_KEY || k === COMMENT_DATE_KEY);
}

interface CommentNode { raw: string; parent: string | null }
type Props = readonly (readonly [string, string])[];

/** The editor and save projection share one policy for roots and all replies.
 * The kernel's sheet-cell policy hides built-ins and every accepted tine.* row.
 * Editors capture this on entry so handwritten properties can finish before
 * reentry hides them; serialization asks against the current document tree. */
export function commentEditorHide(node: CommentNode, properties: Props, format: Format,
  readNode: (id: string) => CommentNode | undefined): HidePolicy {
  if (node.parent !== null && quoteSelectorOf(properties) !== null) return SHEET_CELL_HIDE;
  for (let id = node.parent; id !== null;) {
    const ancestor = readNode(id);
    if (!ancestor) break;
    if (ancestor.parent !== null && quoteSelectorOf(facetsOf(ancestor.raw, format).properties) !== null) return SHEET_CELL_HIDE;
    id = ancestor.parent;
  }
  return BUILTIN_HIDE;
}
