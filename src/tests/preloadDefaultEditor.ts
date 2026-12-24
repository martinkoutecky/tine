// Imported by testSetup.render.ts for its effect alone.
// The editor gate uses CM6 only once its chunk has loaded, and draws the old box
// until then, so load it before each test of a file that can mount a block.
import { beforeEach } from "vitest";

beforeEach(async () => {
  // Parser-only tests deliberately supply a minimal wasm mock and must not
  // import the application backend just because this setup runs.
  if (Symbol.for("tine.renderSlotsLoaded") in globalThis && (await import("../editor/cm6Setting")).cm6EditorEnabled()) {
    await (await import("../editor/EditorGate")).preloadCm6Editor();
  }
});
