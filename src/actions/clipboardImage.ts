import { ASSET_INGRESS_MAX_BYTES, ASSET_INGRESS_MAX_MIB } from "../render/wasm/lsdoc_wasm_bytes";

export const CLIPBOARD_BYTE_LIMIT_ERROR = `image exceeds ${ASSET_INGRESS_MAX_MIB} MiB clipboard limit`;
export const CLIPBOARD_IMAGE_MAX_PIXELS = 32 * 1024 * 1024;

// A content provider can report zero or no length. Admit a bounded read in that
// case; actual bytes must still be checked before the audited asset save.
export function clipboardSizeAllowed(size: number | null | undefined): boolean {
  return size == null || size <= ASSET_INGRESS_MAX_BYTES;
}
