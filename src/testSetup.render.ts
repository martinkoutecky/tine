import { beforeAll, beforeEach } from "vitest";
import { delegateEvents, DelegatedEvents } from "solid-js/web";
import "./testSetup.range";
import "./tests/preloadDefaultEditor";

// A test that does not name an editor runs on the product default, CM6. One that
// needs the old text box names it with useEditorKind("textarea").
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
  delegateEvents([...DelegatedEvents], document);
  // jsdom does not implement this browser method. Install the same no-op
  // boundary before every test because focused viewer tests may replace and
  // remove it while cleaning up their own spies.
  if (typeof HTMLElement.prototype.scrollIntoView !== "function") {
    HTMLElement.prototype.scrollIntoView = () => {};
  }
});
