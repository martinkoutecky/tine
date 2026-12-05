// F9 (D-20261028-UILP; OG container.cljs `home-nav`): `:feature/enable-journals? false`
// swaps the sidebar's Journals entry for the configured home page.
import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { Sidebar } from "./Sidebar";
import { NamespaceCrumb } from "./Namespace";
import { setGraphMeta } from "../graphSession";
import { current } from "../navigation";
import { tabRoute } from "../navigation/router";
import { backend } from "../backend";
import type { GraphMeta, PageInventory } from "../types";
import { refreshPageIndex, resetPageIndex } from "../pageIndex";
import { pageIdentityKey } from "../pageIdentity";
import { setJournalFormats } from "../journal";
import { filePage } from "../routeTypes";
import { seedFavorites } from "../ui";
import { publishNames } from "../tests/namePublication.test.support";

const inventory = (...names: string[]): PageInventory => ({ rev: "1", entries: names.map((name) => ({
  key: pageIdentityKey(name), name, is_journal: false, day: null, target: { kind: "existing", id: `pages/${name}.md`, others: [] },
})) } as unknown as PageInventory);
async function loadPages(...names: string[]) {
  resetPageIndex();
  vi.spyOn(backend(), "pageInventory").mockResolvedValue(inventory(...names));
  await refreshPageIndex();
}

const meta = (patch: Partial<GraphMeta>) => setGraphMeta({ ...patch } as GraphMeta);
function mount(): { root: HTMLElement; dispose: () => void } {
  const root = document.body.appendChild(document.createElement("div"));
  return { root, dispose: render(() => <Sidebar />, root) };
}
const navTitles = (root: HTMLElement) => [...root.querySelectorAll<HTMLElement>(".nav-contents > .nav-item")].map((el) => el.textContent?.trim());

afterEach(() => {
  resetPageIndex();
  setJournalFormats("", "");
  seedFavorites([], null);
  setGraphMeta(null);
  vi.restoreAllMocks();
  document.body.innerHTML = "";
});

it.each([
  { format: "MMM do, yyyy", title: "Nov 9th, 2026", path: "journals/2026_11_09.md", collision: true },
  { format: "yyyy_dd_MM", title: "2026_09_11", path: "journals/2026_09_11.md", collision: true },
  { format: "yyyy-MM", title: "2026-11", path: "journals/2026_11_09.md", collision: false },
])("opens a held $format journal through Favorites and namespace breadcrumbs", async ({ format, title, path, collision }) => {
  setJournalFormats(format, "yyyy_MM_dd");
  const publication = await publishNames({
    "logseq/config.edn": `{:journal/page-title-format "${format}" :journal/file-name-format "yyyy_MM_dd"}`,
    "journals/2026_11_09.md": "- November\n",
    "journals/2026_09_11.md": "- September\n",
    ...(collision ? { "pages/Collision.md": `title:: ${title}/\n\n- Ordinary page\n` } : {}),
    "pages/Child.md": `title:: ${title}/Child\n\n- Child page\n`,
  }, title);
  vi.spyOn(backend(), "pageInventory").mockImplementation(async () => publication.inventory());
  await refreshPageIndex();
  seedFavorites([title], null);
  const root = document.body.appendChild(document.createElement("div"));
  const dispose = render(() => <><Sidebar /><NamespaceCrumb name={`${title}/Child`} /></>, root);
  try {
    current().openPageTarget(filePage(title, "journal", "journals/2026_11_09.md"), { inPlace: true });
    expect(root.querySelector("#sidebar-favorites-list .nav-page")?.classList.contains("active")).toBe(true);
    for (const selector of ["#sidebar-favorites-list .nav-page", ".ns-crumb-item"]) {
      current().openRoute({ kind: "journals" }, { inPlace: true });
      root.querySelector<HTMLElement>(selector)!.click();
      expect(current().route()).toMatchObject({ kind: "page", pageKind: "journal", path });
    }
  } finally {
    dispose();
    publication.close();
  }
});

describe("journals switched off", () => {
  it.each([
    ["MMM do, yyyy", "Nov 9th, 2026", "Nov 9th, 2026", "journals/2026_11_09.md"],
    ["yyyy_dd_MM", "2026_09_11", "2026_11_09", "journals/2026_09_11.md"],
  ])("keeps Home available when an ordinary title folds to a %s journal spelling", async (format, name, title, path) => {
    setJournalFormats(format, "yyyy_MM_dd");
    const publication = await publishNames({
      "logseq/config.edn": `{:journal/page-title-format "${format}" :journal/file-name-format "yyyy_MM_dd"}`,
      "journals/2026_11_09.md": "- November\n",
      "journals/2026_09_11.md": "- September\n",
      "pages/Collision.md": `title:: ${name}/\n\n- Ordinary page\n`,
    }, name);
    meta({ enable_journals: false, default_home: name });
    vi.spyOn(backend(), "pageInventory").mockImplementation(async () => publication.inventory());
    vi.spyOn(backend(), "getPageByPath").mockImplementation(async (id) => id === path
      ? { id, name: title, kind: "journal", title, pre_block: null, blocks: [], rev: "r", format: "md" } as never
      : null);
    await refreshPageIndex();
    const router = current();
    router.openPageTarget(filePage(name, "journal", "journals/2026_11_09.md"), { inPlace: true });
    const { root, dispose } = mount();
    try {
      expect(root.querySelector(".home-nav.active")?.textContent?.trim()).toBe(name);
      router.openRoute({ kind: "journals" }, { inPlace: true });
      const home = root.querySelector<HTMLElement>(".home-nav")!;
      home.click();
      await vi.waitFor(() => expect(router.route()).toMatchObject({ kind: "page", path }));

      router.openRoute({ kind: "journals" }, { inPlace: true });
      home.dispatchEvent(new MouseEvent("auxclick", { bubbles: true, button: 1 }));
      expect(tabRoute(router.tabs().at(-1)!)).toMatchObject({ kind: "page", path });
    } finally {
      dispose();
      publication.close();
    }
  });

  it("keeps Journals when the graph has journals on, whether or not it names a home page", () => {
    meta({ enable_journals: true, default_home: "Directory" });
    const { root, dispose } = mount();
    try { expect(navTitles(root)[0]).toBe("Journals"); expect(root.querySelector(".home-nav")).toBeNull(); } finally { dispose(); }
  });
  it("shows the home page instead of Journals, and opens it", async () => {
    meta({ enable_journals: false, default_home: "Directory" });
    await loadPages("Directory");
    vi.spyOn(backend(), "getPage").mockResolvedValue({ id: "h", name: "Directory", kind: "page", title: "Directory", pre_block: null, blocks: [], rev: "r", format: "md" } as never);
    current().openRoute({ kind: "journals" });
    const { root, dispose } = mount();
    try {
      expect(navTitles(root)[0]).toBe("Directory");
      expect(navTitles(root)).not.toContain("Journals");
      root.querySelector<HTMLElement>(".home-nav")!.click();
      await vi.waitFor(() => expect(current().route()).toMatchObject({ kind: "page", name: "Directory" }));
    } finally { dispose(); }
  });
  it("keeps Journals when the configured home page does not exist (OG get-default-home-if-valid)", async () => {
    meta({ enable_journals: false, default_home: "Missing" });
    await loadPages("Other");
    const { root, dispose } = mount();
    try { expect(navTitles(root)[0]).toBe("Journals"); } finally { dispose(); }
  });
  it("leaves Journals reachable when journals are off but no home page is configured (OG)", () => {
    meta({ enable_journals: false, default_home: null });
    const { root, dispose } = mount();
    try { expect(navTitles(root)[0]).toBe("Journals"); } finally { dispose(); }
  });
});
