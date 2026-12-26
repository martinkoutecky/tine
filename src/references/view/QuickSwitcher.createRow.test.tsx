import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { QuickSwitcher } from "./QuickSwitcher";
import { closeSwitcher, openSwitcher } from "../../ui";
import { backend } from "../../interface/backend";
import { resetStore } from "../../document";
import { bindTestHost } from "../../document/host/wiring.test.support";
import * as nameIndex from "../../nameIndex";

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
