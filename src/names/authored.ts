import type { Accessor } from "solid-js";
import { dto_authored_id } from "../interface/wasm/lsdoc_wasm.js";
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
  readonly postings: LivePagePostings;
}

export interface AuthoredIds {
  readonly primary: string | null;
  readonly external: string;
}

export const exactAuthoredId = (raw: string): ExactAuthoredId => raw as ExactAuthoredId;
export const bindLivePage = (descriptor: Omit<BoundPage, typeof boundPageBrand>): BoundPage => descriptor as BoundPage;
export const exactClaims = (page: BoundPage, id: ExactAuthoredId): Accessor<LiveClaims> =>
  () => page.postings.read(id) ?? ZERO_CLAIMS;

/** First trimmed non-empty authored `id` property of a block DTO, via `tine_text::authored`. */
export const authoredOfProperties = (properties: readonly (readonly [string, string])[] | undefined): string | null =>
  properties?.length ? dto_authored_id(properties.flat()) ?? null : null;

/** Project a block DTO's authored ID and external reference ID (`names.authored`). */
export function authored(block: Pick<BlockDto, "id" | "properties">): AuthoredIds {
  const primary = authoredOfProperties(block.properties);
  return { primary, external: primary ?? block.id };
}
