import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { onCleanup } from "solid-js";
import { render } from "solid-js/web";
import { AstBody } from "./body";
import { initParser } from "../text/parse";
import { QuoteHighlightContext } from "../comments/quoteHighlight";
import * as page from "./PageReferenceLabel";
import * as label from "../text/inlineLabel";
import * as plain from "./plainText";
import { renderInlines } from "./inline";
import { setGraphMeta } from "../graphSession";

beforeAll(async () => { await initParser(); });
afterEach(() => {
  vi.restoreAllMocks();
  setGraphMeta(null);
});

it.each(["[needle](Page)", "[needle]([[Page]])", "[**needle**](Page)", "[needle😀א](Page)"])(
  "constructs and releases a single quoted alias for %s", raw => {
    const host = document.createElement("section");
    const mounts = vi.spyOn(page, "PageReferenceLabel");
    const leaves = vi.spyOn(plain, "renderPlain");
    const flat = vi.spyOn(label, "inlineLabel");
    const stop = render(() => <AstBody raw={raw} format="md" />, host);
    try {
      expect(mounts).toHaveBeenCalledTimes(1);
      expect(leaves).toHaveBeenCalledTimes(1);
      expect(flat).not.toHaveBeenCalled();
    } finally { stop(); }

    const start = raw.indexOf("needle");
    const cleanup = vi.fn();
    const drew = vi.fn(() => { onCleanup(cleanup); });
    const dispose = render(() =>
      <QuoteHighlightContext.Provider value={{ blockId: "h", ranges: () => [[start, start + 6, "q"]], drew }}>
        <AstBody raw={raw} blockId="h" format="md" />
      </QuoteHighlightContext.Provider>, host);
    try {
      expect(host.textContent).toContain("needle");
      expect(drew).toHaveBeenCalledExactlyOnceWith("q");
      expect(cleanup).not.toHaveBeenCalled();
    } finally { dispose(); }
    expect(cleanup).toHaveBeenCalledTimes(1);
  },
);

it("keeps the rich page child alive across changes to its macro", () => {
  const host = document.createElement("section");
  const mounts = vi.spyOn(page, "PageReferenceLabel");
  setGraphMeta({ macros: { inner: "yes" } } as never);
  const dispose = render(() => renderInlines([{
    k: "link", full: "[{{inner}}](Page)", url: { type: "page_ref", v: "Page" },
    label: [{ k: "macro", name: "inner", args: [] }],
  }]), host);
  try {
    expect(host.textContent).toBe("[[yes]]");
    setGraphMeta({ macros: { inner: "## Two\n\nrest" } } as never);
    expect(host.querySelector('[data-foreign-source="macro"]')?.textContent).toContain("rest");
    setGraphMeta({ macros: { inner: "**back**" } } as never);
    expect(host.textContent).toBe("[[back]]");
    expect(host.querySelector("[data-foreign-source]")).toBeNull();
    expect(mounts).toHaveBeenCalledTimes(1);
  } finally { dispose(); }
});

it.each([
  ["![**needle**](https://a.com/a.pdf)", 0, 1],
  ["![needle](./a.mp4)", 0, 0],
  ["![needle](./a.mp3)", 0, 0],
  ["![needle](https://a.com/a.mp4)", 1, 0],
  ["![needle](../assets/image.png)", 1, 0],
  ["[**needle**](a.pdf)", 1, 0],
  ["[needle](((missing)))", 1, 1],
] as const)("only flattens a consumed label for %s", (raw, walks, renders) => {
  const flat = vi.spyOn(label, "inlineLabel");
  const leaves = vi.spyOn(plain, "renderPlain");
  const host = document.createElement("section");
  const dispose = render(() => <AstBody raw={raw} format="md" />, host);
  try {
    expect(flat.mock.calls.filter(([, mode]) => mode === "drawn")).toHaveLength(walks);
    expect(leaves).toHaveBeenCalledTimes(renders);
  } finally { dispose(); }
});
