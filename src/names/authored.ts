import type { Accessor } from "solid-js";
import { dto_authored_id } from "../render/wasm/lsdoc_wasm.js";
import type { BlockDto, PageKind } from "../types";

declare const boundPageBrand: unique symbol;
declare const exactAuthoredIdBrand: unique symbol;

export type ExactAuthoredId = string & { readonly [exactAuthoredIdBrand]: true };

export type LiveClaims =
  | { readonly kind: "zero" }
  | { readonly kind: "one"; readonly block: string }
  | { readonly kind: "many" };

const ZERO_CLAIMS: LiveClaims = Object.freeze({ kind: "zero" });

export interface LivePagePostings {
  /** Read live exact claims for `id` on this bound page instance, subscribing
   *  the caller to exact-spelling and structural changes (including misses).
   *  Returns `undefined` when the binding is stale or retired. */
  read(id: ExactAuthoredId): LiveClaims | undefined;
}

export interface BoundPage {
  readonly [boundPageBrand]: true;
  readonly page: string;
  readonly pageKind: PageKind;
  readonly path?: string;
  readonly isCurrent: () => boolean;
  readonly postings: LivePagePostings;
}

export interface AuthoredIds {
  readonly primary: string | null;
  readonly external: string;
}

/** Narrow constructor for an exact authored-ID lookup key (no case folding or trimming). */
export function exactAuthoredId(raw: string): ExactAuthoredId {
  return raw as ExactAuthoredId;
}

/** Bind a loaded page instance's live exact-claim postings behind the opaque `BoundPage` type. */
export function bindLivePage(descriptor: {
  readonly page: string;
  readonly pageKind: PageKind;
  readonly path?: string;
  readonly isCurrent: () => boolean;
  readonly postings: LivePagePostings;
}): BoundPage {
  return descriptor as BoundPage;
}

/** Reactive live exact-claim lookup scoped to a bound loaded page instance (B1).
 *  Rejects stale bindings after reload, eviction, retirement or graph switch. */
export function exactClaims(page: BoundPage, id: ExactAuthoredId): Accessor<LiveClaims> {
  return () => {
    if (!page.isCurrent()) return ZERO_CLAIMS;
    return page.postings.read(id) ?? ZERO_CLAIMS;
  };
}

/** First trimmed non-empty authored `id` property of a block DTO, via `tine_text::authored`. */
export function authoredOfProperties(
  properties: readonly (readonly [string, string])[] | undefined,
): string | null {
  if (!properties || properties.length === 0) return null;
  const flat: string[] = [];
  for (const [k, v] of properties) {
    flat.push(k, v);
  }
  return dto_authored_id(flat) ?? null;
}

/** Project a block DTO's authored ID and external reference ID (`names.authored`). */
export function authored(block: Pick<BlockDto, "id" | "properties">): AuthoredIds {
  const primary = authoredOfProperties(block.properties);
  return {
    primary,
    external: primary ?? block.id,
  };
}
