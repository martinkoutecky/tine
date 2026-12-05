import { testPageTarget } from "../tests/pageTarget.test.support";
import { afterEach, expect, it, vi } from "vitest";
import { batch, For } from "solid-js";
import { render } from "solid-js/web";
import { backend } from "../backend";
import { ensurePageLoaded, pageByName, resetStore, setPageProperty } from "../document";
import { bumpPageInventoryRev } from "../graphSession";
import * as icons from "../pageIconBatch";
import { PageRef } from "./inline";
import * as pageIndex from "../pageIndex";
import { resolveName } from "../nameIndex";
import { current } from "../navigation";
import { publishNames } from "../tests/namePublication.test.support";
import { NameIndex } from "./wasm/lsdoc_wasm";

afterEach(() => { pageIndex.resetPageIndex(); resetStore(); vi.restoreAllMocks(); document.body.replaceChildren(); });

it.each([false, true])("asks only affected mounted links after a name delta (linked: %s)", async linked => {
  vi.spyOn(backend(), "pageIcons").mockResolvedValue({});
  const body = "- [[Wanted]] and [[Another]]\n";
  const publication = await publishNames({ "pages/Start.md": body }, "Wanted");
  vi.spyOn(backend(), "pageInventory").mockImplementation(async () => publication.inventory());
  pageIndex.installPageIndex();
  bumpPageInventoryRev();
  await vi.waitFor(() => expect(pageIndex.resolvedTarget("Wanted")?.kind).toBe("absent"));
  const row = vi.spyOn(pageIndex, "displayedNameRow");
  const resolve = vi.spyOn(NameIndex.prototype, "resolve");
  const root = document.body.appendChild(document.createElement("div"));
  const linkCount = 200;
  const affected = 17;
  const dispose = render(() => <For each={Array.from({ length: linkCount }, (_, i) => i)}>
    {i => <PageRef name={i < affected ? "Wanted" : "Another"} />}
  </For>, root);
  try {
    expect(root.querySelectorAll("[data-missing-page]")).toHaveLength(linkCount);
    resolve.mockClear();
    row.mockClear();
    const title = linked ? "Wanted" : "Unrelated";
    publication.replace({ "pages/Start.md": `alias:: ${title}\n\n${body}` });
    const inventory = publication.inventory();
    const key = title.toLowerCase();
    const entries = inventory.entries.filter(entry => entry.key === key);
    expect(entries).toHaveLength(1);
    expect(pageIndex.patchPageIndex(BigInt(inventory.rev), { keys: [key], entries })).not.toBeNull();
    expect(resolve).not.toHaveBeenCalled();
    expect(row.mock.calls.map(([name]) => name)).toEqual(linked ? Array(affected).fill("Wanted") : []);
    expect(root.querySelectorAll("[data-missing-page]")).toHaveLength(linkCount - (linked ? affected : 0));
  } finally {
    dispose();
    publication.close();
  }
});

it("updates a mounted alternate-date link after the canonical day's alias owner changes", async () => {
  vi.spyOn(backend(), "pageIcons").mockResolvedValue({});
  const publication = await publishNames({
    "pages/Alpha.md": "alias:: [[Oct 23rd, 2026]]\n\n- Alpha\n",
    "pages/Beta.md": "- Beta\n",
    "pages/Start.md": "- [[Oct 23rd, 2026]]\n",
  }, "2026-10-23");
  vi.spyOn(backend(), "pageInventory").mockImplementation(async () => publication.inventory());
  pageIndex.installPageIndex();
  bumpPageInventoryRev();
  await vi.waitFor(() => expect(pageIndex.displayedNameRow("2026-10-23")?.target.kind).toBe("alias"));
  expect(pageIndex.linkTarget("2026-10-23").name).toBe("Alpha");
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <PageRef name="2026-10-23" />, root);
  try {
    const anchor = root.querySelector<HTMLAnchorElement>("a.page-ref")!;
    expect(anchor.hasAttribute("data-missing-page")).toBe(false);
    publication.replace({ "pages/Alpha.md": "- Alpha\n" });
    expect(resolveName("2026-10-23").kind).toBe("absent");
    bumpPageInventoryRev();
    await vi.waitFor(() => expect(anchor.hasAttribute("data-missing-page")).toBe(true));
    publication.replace({ "pages/Beta.md": "alias:: [[Oct 23rd, 2026]]\n\n- Beta\n" });
    bumpPageInventoryRev();
    await vi.waitFor(() => expect(anchor.hasAttribute("data-missing-page")).toBe(false));
    current().openPageTarget(testPageTarget({ name: "Before", pageKind: "page" }));
    anchor.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
    expect(current().route()).toMatchObject({ kind: "page", name: "Beta", path: "pages/Beta.md" });
  } finally {
    dispose();
    publication.close();
  }
});

it("resolves newly loaded names inside an enclosing reactive batch, including prototype-like names", () => {
  batch(() => {
    for (const name of ["Fresh batch page", "constructor", "__proto__", "toString"]) {
      expect(pageByName(name)).toBeUndefined();
      ensurePageLoaded({ name, title: name, id: `pages/${name}.md`, kind: "page", pre_block: "", format: "md", blocks: [] });
      expect(pageByName(name)?.id).toBe(`pages/${name}.md`);
    }
  });
  resetStore();
  expect(pageByName("constructor")).toBeUndefined();
});

it("loading unrelated sources does not reevaluate retained property-link icons, while the target's live icon still updates", async () => {
  vi.spyOn(backend(), "graphBindingGeneration").mockReturnValue(1);
  vi.spyOn(backend(), "pageIcons").mockResolvedValue({});
  const icon = vi.spyOn(icons, "pageIcon");
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <For each={Array.from({ length: 200 }, (_, i) => i)}>{() => <PageRef name="Property target" />}</For>, root);
  const page = (name: string, pre_block = "") => ({ name, title: name, id: `pages/${name}.md`, kind: "page" as const, pre_block, format: "md" as const, blocks: [] });
  try {
    await Promise.resolve();
    expect(root.querySelectorAll(".page-ref")).toHaveLength(200);
    icon.mockClear();
    for (let i = 0; i < 4; i++) ensurePageLoaded(page(`Unrelated ${i}`));
    expect(icon).not.toHaveBeenCalled();
    ensurePageLoaded(page("Property target", "icon:: AB"));
    expect(root.querySelectorAll(".page-ref-icon")).toHaveLength(200);
    setPageProperty("Property target", "icon", "CD");
    expect(root.querySelector(".page-ref-icon")?.textContent).toBe("CD");
    icon.mockClear();
    ensurePageLoaded(page("Another unrelated source"));
    expect(icon).not.toHaveBeenCalled();
  } finally { dispose(); }
});
