import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";

vi.mock("../inputCapability", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../inputCapability")>()),
  touchPrimary: () => true,
}));

import { backend } from "../interface/backend";
import { resetStore } from "../document";
import { AstBody } from "./body";
import { PageRef } from "./inline";
import { initParser } from "../text/parse";

beforeAll(async () => initParser());

afterEach(() => {
  resetStore();
  vi.restoreAllMocks();
  document.body.replaceChildren();
});

function nativeContextMenuRemainsAvailable(element: Element): void {
  let bubbled = 0;
  const parent = element.parentElement!;
  parent.addEventListener("contextmenu", () => { bubbled += 1; });
  const event = new MouseEvent("contextmenu", { bubbles: true, cancelable: true });
  expect(element.dispatchEvent(event)).toBe(true);
  expect(event.defaultPrevented).toBe(false);
  expect(bubbled).toBe(1);
}

describe("Android text-selection contextmenu policy (GH #162)", () => {
  it("does not let a nested inline page reference bypass native selection", () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PageRef origin="written" name="Target page" />, host);
    try {
      nativeContextMenuRemainsAvailable(host.querySelector(".page-ref")!);
    } finally {
      dispose();
    }
  });

  it("does not let a resolved inline block reference bypass native selection", async () => {
    const id = "16200000-0000-4000-8000-000000000001";
    vi.spyOn(backend(), "resolveBlocks").mockResolvedValue([{
      page: "Target page",
      kind: "page",
      blocks: [{ id, raw: `Selectable target\nid:: ${id}`, collapsed: false, children: [] }],
    }]);
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <AstBody raw={`See ((${id}))`} />, host);
    try {
      await vi.waitFor(() => expect(host.querySelector(".block-ref")?.textContent).toBe("Selectable target"));
      nativeContextMenuRemainsAvailable(host.querySelector(".block-ref")!);
    } finally {
      dispose();
    }
  });
});
