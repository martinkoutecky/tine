import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import type { Backend } from "./backend";

// Compiled by tsc, never called: L-1 must reject an omitted cap at the TS door.
function readAssetTypeContract(api: Backend) {
  // @ts-expect-error L-1: every asset read requires the caller's explicit cap.
  void api.readAsset("image.png");
}
void readAssetTypeContract;

const source = (path: string) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");
const RULE = "L-1: read_asset must require a caller cap and never reach Store::read(None). " +
  "Internal unbounded store reads are not an IPC asset-read policy.";

describe("read_asset size boundary (L-1)", () => {
  it("requires the IPC cap and forwards it to the sole feature asset read", () => {
    const commands = source("src-tauri/src/commands.rs");
  const command = commands.match(/pub\(crate\) (?:async )?fn read_asset\([\s\S]*?\n\}/)?.[0];
    expect(command, RULE).toMatch(/max_bytes:\s*u64\b/);
    expect(command, RULE).toContain("tine_ops::assets::read_asset(&slot.store, &name, max_bytes)");
    expect(command, RULE).not.toMatch(/\.read\(/);
    expect(commands.match(/tine_ops::assets::read_asset\(/g), RULE).toHaveLength(1);
  });

  it("wraps the required feature cap in Some at the optional store door", () => {
    const assets = source("crates/tine-ops/src/assets.rs");
    const read = assets.match(/pub fn read_asset\([\s\S]*?\n\}/)?.[0];
    expect(read, RULE).toMatch(/max_bytes:\s*u64\b/);
    expect(read, RULE).toContain(".read(&id, Some(max_bytes))");
    expect(read?.match(/\.read\(/g), RULE).toHaveLength(1);
  });

  it("requires and forwards the cap in generated and browser asset reads", () => {
    const ipc = source("src/ipc.gen.ts");
    expect(ipc, RULE).toContain("read_asset: { args: { name: string; maxBytes: number }; result: ArrayBuffer };");
    expect(ipc, RULE).toContain(
      'async readAsset(name: IpcPayload<"read_asset">["name"], maxBytes: IpcPayload<"read_asset">["maxBytes"]): Promise<Uint8Array> ' +
      '{ return new Uint8Array(await this.call("read_asset", { name, maxBytes })); }',
    );
    for (const path of ["src/backendInterface.ts", "src/backend.ts"]) {
      expect(source(path), RULE).not.toMatch(/\breadAsset\s*\(/);
    }
    for (const [path, check] of [
      ["src/mock.ts", "byteLength > maxBytes"],
      ["src/publishedBackend.ts", "readBounded(response, maxBytes,"],
    ]) {
      const methods = source(path).match(/async readAsset\(name, maxBytes\) \{[\s\S]*?\n    \},/g);
      expect(methods, RULE).toHaveLength(1);
      expect(methods?.[0], RULE).toContain(check);
    }
  });
});
