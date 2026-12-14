import { pageTarget } from "../routeTypes";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../backend";
import { renameOrMergePage } from "../graph";
import { resetStore } from "../document";
import { RenameAliasDialog } from "../render/RenameAliasDialog";
import type { AliasDialogOffer } from "../types";

// D-20261115-HELP: the alias dialog shows what Tine knows and offers only the
// requests the model allows, each with what it changes; the user's click is
// the request. Driven through the rename path the title and menu use.

let dispose: () => void;
beforeEach(() => { dispose = render(() => <RenameAliasDialog />, document.body); });
afterEach(() => { dispose(); document.body.innerHTML = ""; resetStore(); vi.restoreAllMocks(); });
const dialog = () => document.querySelector(".tine-rename-alias-dialog");

const offer = (over: Partial<AliasDialogOffer> = {}): AliasDialogOffer => ({
  kind: "alias",
  reason: { kind: "aliasHeld", alias: "ML", page: "Machine Learning", path: "pages/Machine Learning.md" },
  message: "",
  opens: { name: "Machine Learning", path: "pages/Machine Learning.md", journal: false, aliases: ["AI", "ML"] },
  component: [{ name: "Machine Learning", path: "pages/Machine Learning.md", journal: false, aliases: ["AI", "ML"] }],
  source: { name: "ML notes", path: "pages/ML notes.md", journal: false, aliases: ["Notes"] },
  merges: [{ into: "pages/Machine Learning.md", name: "Machine Learning", journal: false, tags: { survivor: "x", source: "y", united: "x, y" },
    effect: { pages: ["Machine Learning", "ML notes", "q"], pageCount: 3, retargeted: [{ name: "Notes", before: "ML notes", after: "Machine Learning", pages: ["r"], pageCount: 1 }] } }],
  mergesRefused: [],
  own: {
    edits: [{ page: "Machine Learning", path: "pages/Machine Learning.md", journal: false, key: "alias", before: "AI, ML", after: "AI" }],
    effect: { pages: ["Machine Learning", "ML notes"], pageCount: 2, retargeted: [{ name: "ML", before: "Machine Learning", after: "ML", pages: ["q"], pageCount: 1 }] },
  },
  ownRefused: null,
  ...over,
});

it("shows the component, what the name opens now, and each request's effect", async () => {
  vi.spyOn(backend(), "renameOffer").mockResolvedValue(offer());
  const rename = vi.spyOn(backend(), "renamePage");
  const done = renameOrMergePage("ML notes", "ML");
  await vi.waitFor(() => expect(dialog()).not.toBeNull());
  const text = dialog()!.textContent!;
  expect(text).toContain("“ML” already opens “Machine Learning”");
  const owner = dialog()!.querySelector('[data-component-page="Machine Learning"]')!.textContent!;
  expect(owner).toContain("alias:: AI, ML");
  expect(owner).toContain("opens “ML” now");
  expect(dialog()!.querySelector('[data-component-page="ML notes"]')!.textContent).toContain("the page you are renaming");
  expect(text).toContain("Merge “ML notes” into “Machine Learning”");
  expect(text).toContain("The tags of both pages are united first: tags:: x, y");
  expect(text).toContain("Changes 3 pages: Machine Learning, ML notes, q");
  expect(text).toContain("Links to “Notes” open “Machine Learning” instead of “ML notes”, their text unchanged, in 1 page: r");
  expect(text).toContain("Use the name “ML” for this page");
  expect(text).toContain("alias:: AI, ML becomes alias:: AI");
  expect(text).toContain("Links to “ML” open “ML” instead of “Machine Learning”, their text unchanged, in 1 page: q");
  (dialog()!.querySelector("[data-choice-cancel]") as HTMLButtonElement).click();
  expect(await done).toBe("cancelled");
  expect(dialog()).toBeNull();
  expect(rename).not.toHaveBeenCalled();
});

it("a refused request is not offered: the dialog says why and shows the request that is allowed", async () => {
  vi.spyOn(backend(), "renameOffer").mockResolvedValue(offer({
    own: null,
    ownRefused: { kind: "plan", reason: { kind: "capture", name: "ML notes/x", image: "ML/x", page: "ML/x" } },
  }));
  const done = renameOrMergePage("ML notes", "ML");
  await vi.waitFor(() => expect(dialog()).not.toBeNull());
  expect(dialog()!.querySelector('[data-choice="own"]')).toBeNull();
  expect(dialog()!.textContent).toContain("Using “ML” for this page is not possible: Couldn't rename: “ML notes/x” would become “ML/x”");
  expect(dialog()!.querySelector('[data-choice="merge"]')).not.toBeNull();
  document.querySelector(".tine-rename-alias-overlay")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
  expect(await done).toBe("cancelled");
});

it("with neither request allowed, the dialog says why for both and asks for another name", async () => {
  vi.spyOn(backend(), "renameOffer").mockResolvedValue(offer({
    merges: [], mergesRefused: [{ name: "Machine Learning", path: "pages/Machine Learning.md", reason: { kind: "conflictMarkers", file: "pages/ML notes.md" } }],
    own: null, ownRefused: { kind: "aliasLine", page: "Machine Learning", path: "pages/Machine Learning.md" },
  }));
  const done = renameOrMergePage("ML notes", "ML");
  await vi.waitFor(() => expect(dialog()).not.toBeNull());
  expect(dialog()!.querySelectorAll("[data-choice]")).toHaveLength(0);
  const text = dialog()!.textContent!;
  expect(text).toContain("Merging into “Machine Learning” is not possible: Couldn't rename: pages/ML notes.md has unresolved conflict markers");
  expect(text).toContain("the alias line of “Machine Learning” holds more than the aliases, or repeats");
  expect(text).toContain("Pick another name instead.");
  (dialog()!.querySelector("[data-choice-cancel]") as HTMLButtonElement).click();
  expect(await done).toBe("cancelled");
});

it("clicking a request is the decision: the merge runs with no second question", async () => {
  vi.spyOn(backend(), "renameOffer").mockResolvedValue(offer({ merges: [{ ...offer().merges[0], tags: null }] }));
  const confirm = vi.spyOn(backend(), "confirm");
  const rename = vi.spyOn(backend(), "renamePage").mockResolvedValue({ home_page: null, skipped_conflicted_referrers: [], site_exceptions: [], outcome: "merged", renamed: [{ from: "ML notes", to: "Machine Learning", path: "pages/ML notes.md" }], touched: [] });
  const done = renameOrMergePage("ML notes", "ML", pageTarget({ name: "ML notes", pageKind: "page", path: "pages/ML notes.md" }));
  await vi.waitFor(() => expect(dialog()).not.toBeNull());
  (dialog()!.querySelector('[data-choice="merge"]') as HTMLButtonElement).click();
  expect(await done).toBe("merged");
  expect(confirm).not.toHaveBeenCalled();
  expect(rename).toHaveBeenCalledWith("ML notes", "Machine Learning", "rename-page", "pages/ML notes.md", "pages/Machine Learning.md", [], undefined, []);
});

it("offers the merge into every component page, and a refused one says why", async () => {
  const second = { name: "Stats", path: "pages/Stats.md", journal: false, aliases: ["ML"] };
  vi.spyOn(backend(), "renameOffer").mockResolvedValue(offer({
    component: [...offer().component, second, { name: "Org Page", path: "pages/Org Page.org", journal: false, aliases: ["Stats"] }],
    merges: [offer().merges[0], { into: "pages/Stats.md", name: "Stats", journal: false, tags: null, effect: { pages: ["ML notes", "Stats"], pageCount: 2, retargeted: [] } }],
    mergesRefused: [{ name: "Org Page", path: "pages/Org Page.org", reason: { kind: "conflictMarkers", file: "pages/ML notes.md" } }],
  }));
  const rename = vi.spyOn(backend(), "renamePage").mockResolvedValue({ home_page: null, skipped_conflicted_referrers: [], site_exceptions: [], outcome: "merged", renamed: [{ from: "ML notes", to: "Stats", path: "pages/ML notes.md" }], touched: [] });
  const done = renameOrMergePage("ML notes", "ML", pageTarget({ name: "ML notes", pageKind: "page", path: "pages/ML notes.md" }));
  await vi.waitFor(() => expect(dialog()).not.toBeNull());
  expect(dialog()!.querySelector('[data-component-page="Org Page"]')).not.toBeNull();
  expect(dialog()!.querySelectorAll('[data-choice="merge"]')).toHaveLength(2);
  expect(dialog()!.textContent).toContain("Merging into “Org Page” is not possible: Couldn't rename: pages/ML notes.md has unresolved conflict markers");
  (dialog()!.querySelector('[data-choice="merge"][data-merge-into="pages/Stats.md"]') as HTMLButtonElement).click();
  expect(await done).toBe("merged");
  expect(rename).toHaveBeenCalledWith("ML notes", "Stats", "rename-page", "pages/ML notes.md", "pages/Stats.md", [], undefined, []);
});
