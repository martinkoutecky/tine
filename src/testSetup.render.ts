import { beforeAll, beforeEach } from "vitest";
import { delegateEvents, DelegatedEvents } from "solid-js/web";
import "./testSetup.range";

// A test that does not name an editor runs on the product default, CM6. One that
// needs the old text box names it with useEditorKind("textarea").
// The editor gate uses CM6 only once its chunk has loaded, and draws the old box
// until then, so load it before each test of a file that can mount a block.
beforeAll(async () => {
  // Only install feature commands / render slots in tests that loaded their registries
  // (avoids pulling unrelated feature modules into isolated component tests).
  const needsCommands = Symbol.for("tine.commandRegistryLoaded") in globalThis;
  const needsSlots = Symbol.for("tine.renderSlotsLoaded") in globalThis;
  if (!needsCommands && !needsSlots) return;
  const wasm = await import("./interface/wasm/lsdoc_wasm.js");
  if (!("page_identity_key" in wasm)) return;
  const doc = await import("./document");
  if ("mergeWithPrev" in doc && "onDocumentChange" in doc
    && "installHistoryRouteContextAdapter" in doc && "registerSelectedRootsProvider" in doc) {
    if (needsCommands) await import("./shell/installFeatureCommands");
    if (needsSlots) await import("./shell/installRenderSlots");
  }
});
beforeEach(async () => {
  // Same condition as above: parser-only tests must not import the backend here.
  if (Symbol.for("tine.renderSlotsLoaded") in globalThis && (await import("./editor/cm6Setting")).cm6EditorEnabled()) {
    await (await import("./editor/EditorGate")).preloadCm6Editor();
  }
  delegateEvents([...DelegatedEvents], document);
  // jsdom does not implement this browser method. Install the same no-op
  // boundary before every test because focused viewer tests may replace and
  // remove it while cleaning up their own spies.
  if (typeof HTMLElement.prototype.scrollIntoView !== "function") {
    HTMLElement.prototype.scrollIntoView = () => {};
  }
});
