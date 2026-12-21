import { expect, it, vi } from "vitest";
import { mountCapture } from "../tests/captureApp";
import { parserReady } from "../text/parse";
import initWasm from "../interface/wasm/lsdoc_wasm.js";
import { WASM_B64 } from "../interface/wasm/lsdoc_wasm_bytes";
import { base64ToBytes } from "../interface/wasmBytes";

vi.mock("../text/parse", async (original) => ({
  ...await original<typeof import("../text/parse")>(),
  initParser: async () => {},
}));
vi.mock("../captureSeed", async (original) => {
  const seed = await original<typeof import("../captureSeed")>();
  return {
    ...seed,
    createCaptureScratchPage: () => {
      const page = seed.createCaptureScratchPage();
      page.blocks.push({
        id: "loaded-numbered", raw: "An item\nlogseq.order-list-type:: number",
        collapsed: false, children: [], own_numbered: true,
        properties: [["logseq.order-list-type", "number"]],
      });
      return page;
    },
  };
});

it("draws the numbered glyph from a loaded Capture row while the parser is pending", async () => {
  // The ordinal formatter shares the Wasm instance but is independent of parsing.
  await initWasm({ module_or_path: base64ToBytes(WASM_B64) });
  expect(parserReady()).toBe(false);
  const root = await mountCapture();
  await vi.waitFor(() => expect(root.querySelector(".bullet-order")?.textContent).toBe("1."));
  expect(parserReady()).toBe(false);
});
