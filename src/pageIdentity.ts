import { page_identity_key } from "./interface/wasm/lsdoc_wasm.js";

declare const keyBrand: unique symbol;
/** What a written name means, whatever its case, Unicode form or slashes. Only {@link pageIdentityKey} makes one. */
export type PageKey = string & { readonly [keyBrand]: true };

/** Native tine_names::page_key via synchronous WASM: Rust Unicode trim, contextual
 * lowercase, one boundary slash per side, then NFC. O(name bytes), no IPC.
 * The parser must be initialized before calling; display names stay intact. */
export const pageIdentityKey = page_identity_key as (name: string) => PageKey;
