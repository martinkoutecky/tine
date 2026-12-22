import { afterEach, expect, it } from "vitest";
// Only the eager PDF door, as the app shell loads it: the viewer module stays lazy.
import "./index";
import { openPdf } from "../navigation";
import { resetPaneLayoutToSingle } from "../navigation/panes";
import { resetTabsToJournals } from "../navigation/router";

afterEach(() => { resetPaneLayoutToSingle(); resetTabsToJournals(); });

it("the first outside PDF of a session keeps its read permission until the lazy viewer takes it", async () => {
  const filename = "file:///tmp/outside.pdf";
  const route = openPdf(filename, "Outside", undefined, undefined, { externalRead: async () => new Uint8Array([1]) })!;
  const { takeExternalPdfSource } = await import("./externalPdfSource");
  expect(takeExternalPdfSource(route.viewId, filename)).toBeTypeOf("function");
});
