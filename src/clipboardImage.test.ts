import { describe, expect, it } from "vitest";
import { clipboardSizeAllowed } from "./clipboardImage";
import { ASSET_INGRESS_MAX_BYTES } from "./render/wasm/lsdoc_wasm_bytes";

describe("clipboard size admission (GH #654)", () => {
  it.each([undefined, null, 0, -1, 12, ASSET_INGRESS_MAX_BYTES])("allows unknown or bounded size %s for a bounded read", (size) => {
    expect(clipboardSizeAllowed(size)).toBe(true);
  });
  it("refuses a known oversized image before reading", () => {
    expect(clipboardSizeAllowed(ASSET_INGRESS_MAX_BYTES + 1)).toBe(false);
  });

  it.each([-1, 0, 1])("checks generated clipboard bytes at 64 MiB %+d", (delta) => {
    const bytes = new Uint8Array(64 * 1024 * 1024 + delta);
    expect(clipboardSizeAllowed(bytes.byteLength)).toBe(delta <= 0);
  });
});
