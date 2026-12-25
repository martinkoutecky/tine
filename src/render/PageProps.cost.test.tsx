import { blockNow, pageNow } from "../tests/shownNow.test.support";
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { resetStore } from "../document";
import { setDoc } from "../document/model";
import { initParser } from "../text/parse";
import { closePageProps, openBlockProps, openPageProps } from "../ui";
import { PageProps } from "./PageProps";

const reads = vi.hoisted(() => ({ opening: 0, sent: 0 }));
vi.mock("../interface/wasm/lsdoc_wasm.js", async (importOriginal) => {
  const actual = await importOriginal<Record<string, unknown>>();
  return Object.fromEntries(Object.entries(actual).map(([name, fn]) => [name, typeof fn !== "function" || name === "default" || /^[A-Z]/.test(name) ? fn
    : (...args: unknown[]) => { for (const arg of args) if (typeof arg === "string") reads.sent += arg.length; return fn(...args); }]));
});
vi.mock("../document", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../document")>();
  return { ...actual, pageOpening: (...args: Parameters<typeof actual.pageOpening>) => { reads.opening++; return actual.pageOpening(...args); } };
});

beforeAll(async () => { await initParser(); });
afterEach(() => { closePageProps(); resetStore(); document.body.innerHTML = ""; });

// Review 716a8eb3b (PC-1/PC-4/PC-5): the panel reads the page header once per
// change of the page's source, not once per custom key nor per keystroke.
it("reads a page's header once, whatever its key count and typing", () => {
  const keys = Array.from({ length: 24 }, (_, i) => `custom${i}:: v${i}`);
  setDoc({
    loaded: true, feed: ["P"], byId: {},
    pages: [{ name: "P", kind: "page", title: "P", preBlock: `${keys.join("\n")}\n\nlater:: x\n`, roots: [], format: "md", readOnly: false, guide: false, ...pageNow() }],
  });
  const host = document.createElement("div");
  document.body.appendChild(host);
  const dispose = render(() => <PageProps />, host);
  reads.opening = 0;
  openPageProps("P", 100, 100);
  expect(document.querySelectorAll(".pp-field").length).toBeGreaterThan(24);
  const opened = reads.opening;
  expect(opened).toBeLessThanOrEqual(1);
  const input = document.querySelector<HTMLInputElement>(".pp-add-key")!;
  for (const typed of ["n", "ne", "new", "new-", "new-k"]) {
    input.value = typed;
    input.dispatchEvent(new Event("input", { bubbles: true }));
  }
  expect(reads.opening).toBe(opened);
  dispose();
});

// Each row asks the core whether its key is managed; no ask may carry the other properties.
it("sends the core text linear in the properties, opening and at the first typed letter", () => {
  const sent = (n: number) => {
    const raw = ["block", ...Array.from({ length: n }, (_, i) => `custom${i}:: v${i}`)].join("\n");
    setDoc({
      loaded: true, feed: ["P"], byId: { b: { id: "b", raw, collapsed: false, parent: null, page: "P", children: [], ...blockNow() } },
      pages: [{ name: "P", kind: "page", title: "P", preBlock: null, roots: ["b"], format: "md", readOnly: false, guide: false, ...pageNow() }],
    });
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PageProps />, host);
    reads.sent = 0;
    openBlockProps("b", 100, 100);
    const opened = reads.sent;
    const input = [...document.querySelectorAll<HTMLInputElement>(".pp-field .pp-input")].find((el) => el.value === "v7")!;
    input.value = "v7x";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    const typed = reads.sent - opened;
    closePageProps(); dispose(); resetStore();
    return { opened: opened / raw.length, typed: typed / raw.length };
  };
  const few = sent(50), many = sent(400);
  expect(few.typed).toBeGreaterThan(0);
  expect(many.opened).toBeLessThan(2 * few.opened);
  expect(many.typed).toBeLessThan(2 * few.typed);
});
