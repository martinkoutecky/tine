import { readFileSync } from "node:fs";
import { expect, it } from "vitest";

const guide = (page: string) => readFileSync(`crates/tine-ops/src/guide/templates/${page}.md`, "utf8");

it("the Guide explains the journal title fallback and where to see it", () => {
  const journals = guide("journals-tasks-scheduling");
  expect(journals).toContain("needs a year that can show four digits (`y` or `yyyy`), a month, and a day of the month");
  expect(journals).toContain("read the original day back from sample titles");
  expect(journals).toContain("Tine shows `MMM do, yyyy` titles and a notice");
  expect(journals).toContain("A `yyyy` field requires four digits in links, typed dates, filenames and page titles");
  expect(journals).toContain('Settings → **Journals** explains the fallback beside **Journal date format**');
  expect(journals).toContain("Use **Go to date** to reopen the dated journal.");
  expect(journals).toContain("With the default formats, `journals/26-11-02.md` opens as an undated journal.");
});

it("the Guide explains whole-subtree selection and the keyboard's first selection step (GH #941)", () => {
  const tips = guide("tips");
  for (const detail of ["A selected block includes **its whole subtree**", "Copying a parent always includes its children", "selects that block with its children", "Further presses extend by sibling subtrees", "drag across blocks", "the selection stays within that outline"]) expect(tips).toContain(detail);
});

it("the Guide explains usable journals during graph loading and the later referenced-day merge", () => {
  const journals = guide("journals-tasks-scheduling");
  for (const detail of ["today's journal and nearby saved days appear while the graph is still loading", "Days mentioned only by other blocks join", "keeping your place and any open editor"]) expect(journals).toContain(detail);
});

it("the Guide explains the page copy submenu, the block menu's top-level copy rows and reference click zoom", () => {
  const references = guide("pages-links-references-search");
  for (const detail of ["Page menus keep reference, embed and link copying under **Copy as ▸**", "A block's menu lists **Copy block ref**, **Copy block embed** and **Copy link** directly", "**Click a block reference to zoom in**", "including on another page"]) expect(references).toContain(detail);
  expect(references).toContain("Page and block menus use the same text size and font, including submenu choices.");
});

it("the Guide describes Soft's middle-range light and dark choices", () => {
  const appearance = guide("customize-look");
  for (const detail of ["**Soft**", "medium-brightness palette", "warm gray in light mode", "lifted slate gray in dark mode", "warm highlights"]) expect(appearance).toContain(detail);
});

it("the Guide retains source-safe Alt dragging and Search selection guidance", () => {
  const queries = guide("queries");
  for (const detail of ["same Alt gesture works on an ordinary outline bullet", "only after the source's ID has been saved", "**Select results** again or **Done**", "Selection actions stay above the result rows"]) expect(queries).toContain(detail);
});

it("the Guide explains how versioned Betas reach the Beta updater", () => {
  const recovery = guide("troubleshooting-recovery");
  for (const detail of ["tine.page/updates/beta/latest.json", "`vX.Y.Z-beta.N`", "older Betas"]) expect(recovery).toContain(detail);
});
