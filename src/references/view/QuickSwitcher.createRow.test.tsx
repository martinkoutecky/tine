import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { QuickSwitcher } from "./QuickSwitcher";
import { closeSwitcher, openSwitcher } from "../../ui";
import { backend } from "../../interface/backend";
import { resetStore } from "../../document";
import { bindTestHost } from "../../document/host/wiring.test.support";
import * as nameIndex from "../../nameIndex";
import { current as currentRouter } from "../../navigation";

// The Create row is offered unless the names' owner says a page or an alias has the name. The owner's
// answer is fixed here because the question is what the switcher does with it (that the owner knows a day
// written as a date: browserCore.test.ts).
afterEach(() => { vi.restoreAllMocks(); closeSwitcher(); resetStore(); document.body.innerHTML = ""; });

const rowsOf = () => [...document.querySelectorAll<HTMLElement>('.switcher-row[role="option"]')].map((row) => row.textContent ?? "");

describe("quick switcher Create row once the search has answered", () => {
  it.each([
    ["the day exists under its title, search found no exact hit", "2026-12-25"],
    ["an existing page written in another case", "bench hub"],
    ["an alias of a page", "nickname"],
  ])("offers no Create when the names' owner says the name is taken: %s", async (label, typed) => {
    await bindTestHost();
    vi.spyOn(nameIndex, "createNamedResolution").mockReturnValue(() => label.startsWith("an alias")
      ? { kind: "alias", owners: ["pages/X.md"], destination: null, day: null }
      : { kind: "existing", id: "pages/X.md", others: [], destination: null, day: null });
    vi.spyOn(backend(), "runGraphSearch").mockResolvedValue({ rev: "0", answer: {
      hits: [], diagnostics: [], explanation: { branches: [] }, has_more: { pages: false, blocks: false }, cancelled: false,
    } });
    const root = document.createElement("div");
    document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    try {
      openSwitcher();
      const input = document.querySelector<HTMLInputElement>(".switcher-input")!;
      input.value = typed;
      input.dispatchEvent(new InputEvent("input", { bubbles: true }));
      await new Promise((resolve) => setTimeout(resolve, 600));
      expect(rowsOf().some((text) => text.includes("Create page:"))).toBe(false);
    } finally { dispose(); }
  });
  it.each(["absent", "unknown"] as const)("offers Create while the owner says %s", async (kind) => {
    await bindTestHost();
    vi.spyOn(nameIndex, "createNamedResolution").mockReturnValue(() => ({ kind } as never));
    vi.spyOn(backend(), "runGraphSearch").mockResolvedValue({ rev: "0", answer: {
      hits: [], diagnostics: [], explanation: { branches: [] }, has_more: { pages: false, blocks: false }, cancelled: false,
    } });
    const root = document.createElement("div");
    document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    try {
      openSwitcher();
      const input = document.querySelector<HTMLInputElement>(".switcher-input")!;
      input.value = "brand new";
      input.dispatchEvent(new InputEvent("input", { bubbles: true }));
      await new Promise((resolve) => setTimeout(resolve, 600));
      expect(rowsOf().some((text) => text.includes("Create page: brand new"))).toBe(true);
    } finally { dispose(); }
  });
});

const day = { path: "journals/2026_12_25.md", title: "Dec 25th, 2026", kind: "journal" as const, day: 20261225 };
const hub = { path: "pages/Research Hub.md", title: "Research Hub", kind: "page" as const, day: null };
const pageHit = (destination: typeof hub) => ({
  entity: "page" as const, page: { name: destination.title, kind: destination.kind, path: destination.path, date_key: null },
  score: 0, match_class: "exact" as const, is_comment: false, display_text: destination.title, evidence: [],
});

/** Type `typed` with the owner answering `answer` and the search finding `hits` (never answering when absent). */
async function typeWith(typed: string, answer: object, hits?: ReturnType<typeof pageHit>[], mode?: "pages") {
  await bindTestHost();
  vi.spyOn(nameIndex, "createNamedResolution").mockReturnValue(() => answer as never);
  vi.spyOn(backend(), "runGraphSearch").mockImplementation(() => hits ? Promise.resolve({ rev: "0", answer: {
    hits, diagnostics: [], explanation: { branches: [] }, has_more: { pages: false, blocks: false }, cancelled: false,
  } }) : new Promise(() => {}));
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <QuickSwitcher />, root);
  openSwitcher(mode ? { mode } : undefined);
  const input = document.querySelector<HTMLInputElement>(".switcher-input")!;
  input.value = typed;
  input.dispatchEvent(new InputEvent("input", { bubbles: true }));
  await new Promise((resolve) => setTimeout(resolve, 300));
  return { dispose, input };
}
const pageRows = () => rowsOf().filter((text) => !text.includes("Create page:") && /^(Page|Journal)/i.test(text));

describe("quick switcher offers the page the names' owner names", () => {
  it.each([
    ["a day typed as a date, before the search answers", "2026-12-25", day, undefined],
    ["a day typed as a date, search finds nothing", "2026-12-25", day, []],
    ["an alias the search does not find", "nickname", hub, []],
  ] as const)("offers one row and Enter opens it: %s", async (label, typed, destination, hits) => {
    const answer = label.startsWith("an alias")
      ? { kind: "alias", owners: [destination.path], destination, day: null }
      : { kind: "existing", id: destination.path, others: [], destination, day: destination.day };
    const { dispose, input } = await typeWith(typed, answer, hits as [] | undefined);
    try {
      expect(pageRows()).toHaveLength(1);
      expect(pageRows()[0]).toContain(destination.title);
      expect(rowsOf().some((text) => text.includes("Create page:"))).toBe(false);
      input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
      expect(currentRouter().route()).toMatchObject({ kind: "page", name: destination.title, path: destination.path });
    } finally { dispose(); }
  });
  it("offers it in the page picker too", async () => {
    const { dispose } = await typeWith("2026-12-25", { kind: "existing", id: day.path, others: [], destination: day, day: day.day }, [], "pages");
    try { expect(pageRows()).toHaveLength(1); } finally { dispose(); }
  });
  it("lists a page the search found once", async () => {
    const { dispose } = await typeWith("research hub",
      { kind: "existing", id: hub.path, others: [], destination: hub, day: null }, [pageHit(hub)]);
    try {
      expect(pageRows()).toHaveLength(1);
      expect(rowsOf().some((text) => text.includes("Create page:"))).toBe(false);
    } finally { dispose(); }
  });
  it("adds no row for an alias of several pages", async () => {
    const { dispose } = await typeWith("nickname",
      { kind: "alias", owners: [hub.path, "pages/Other.md"], destination: hub, day: null }, []);
    try {
      expect(pageRows()).toHaveLength(0);
      expect(rowsOf().some((text) => text.includes("Create page:"))).toBe(false);
    } finally { dispose(); }
  });
});
