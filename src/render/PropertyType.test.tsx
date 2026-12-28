import { pageNow } from "../tests/shownNow.test.support";
import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { PropertyType } from "../query/PropertyType";
import { readPageProperty, resetStore } from "../document";
import { setDoc } from "../document/model";
import type { RegistryRow } from "../query/queryIr";

afterEach(() => { resetStore(); document.body.replaceChildren(); });

describe("property type declaration", () => {
  it("labels observation and writes the declared type on the normalized key page", async () => {
    setDoc({ byId: {}, pages: [{ name: "due-date", kind: "page", title: "due-date", preBlock: null,
      roots: [], format: "md", readOnly: false, guide: false, ...pageNow() }], feed: [], loaded: true });
    const row: RegistryRow = { normalized_name: "due-date", observed_type: "text", cardinality: "one",
      count_blocks: 3, count_pages: 0, histogram: [], top_values: [], mismatch_count: 1 };
    const refresh = vi.fn();
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PropertyType propertyKey="due date" rows={() => [row]}
      onDeclarationWritten={refresh} />, host);
    try {
      expect(document.body.textContent).toContain("text (observed)");
      host.querySelector<HTMLButtonElement>("button")!.click();
      const date = [...document.querySelectorAll<HTMLButtonElement>("button")]
        .find((button) => button.textContent === "date");
      date!.click();
      await vi.waitFor(() => expect(readPageProperty("due-date", "tine.type")).toBe("date"));
      expect(refresh).toHaveBeenCalledOnce();
    } finally { dispose(); }
  });
});
