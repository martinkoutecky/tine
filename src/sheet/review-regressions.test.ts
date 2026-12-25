// Regression locks for the Phase-6 adversarial review findings (Jul 2026):
// read-only gating at the insertOutlineAfter choke point and the aggregate
// footer, and one-undo atomicity for the empty-journal append path.
import { blockNow, pageNow } from "../tests/shownNow.test.support";
import { beforeAll, beforeEach, expect, it, vi } from "vitest";
import { backend } from "../interface/backend";
import { initParser } from "../text/parse";
import { appendToTodayJournal, ensurePageLoaded, insertOutlineAfter, resetStore, undo } from "../document";
import { pageToDto } from "../document/convert";
import { type FeedPage, type Node } from "../document/model";
import { doc, setDoc } from "../document/model";
import { journalTitle, localDayKey } from "../journal";
import { setColumnAggregate } from "./mutations";
import { bindTestHost } from "../document/host/wiring.test.support";
import { openAsLoaded } from "../components/hostConflict.test.support";

beforeAll(async () => {
  await initParser();
});
beforeEach(() => {
  resetStore();
});

function page(name: string, kind: "page" | "journal", roots: string[], readOnly = false): FeedPage {
  return { name, kind, title: name, preBlock: null, roots, format: "md", readOnly, guide: false, ...pageNow() };
}
function node(id: string, raw: string, pageName: string, parent: string | null = null, children: string[] = []): Node {
  return { id, raw, collapsed: false, parent, page: pageName, children, ...blockNow() };
}

it("insertOutlineAfter refuses read-only pages (file-drop choke point)", () => {
  setDoc({
    byId: { anchor: node("anchor", "Anchor", "Sheet") },
    pages: [page("Sheet", "page", ["anchor"], true)],
    feed: ["Sheet"],
    loaded: true,
  });
  const before = pageToDto("Sheet");

  insertOutlineAfter("anchor", [{ raw: "Dropped", children: [] }]);

  expect(pageToDto("Sheet")).toEqual(before);
});

it("setColumnAggregate refuses read-only owners (footer bypassed the gridPage gate)", () => {
  setDoc({
    byId: { table: node("table", "Table\ntine.view:: table", "Sheet") },
    pages: [page("Sheet", "page", ["table"], true)],
    feed: ["Sheet"],
    loaded: true,
  });
  const before = doc.byId.table.raw;

  setColumnAggregate("table", "prop:estimate", "sum");

  expect(doc.byId.table.raw).toBe(before);
});

it("appending to an empty today journal undoes in one step (anchor/insert/delete = one unit)", async () => {
  const today = journalTitle(new Date());
  const day = localDayKey();
  const dto = { name: today, title: today, kind: "journal" as const, id: "journals/today.md", day, pre_block: null, rev: "read", blocks: [] };
  const read = vi.spyOn(backend(), "journalDay").mockResolvedValue({ source: null, page: dto, journal: { day, proposed: false, unreadable: null } });
  expect(ensurePageLoaded(dto)).toBeNull();
  setDoc("loaded", true);
  // The append lands through the page host, which read the (empty) day shown.
  const open = openAsLoaded(await bindTestHost());
  try {
    const before = pageToDto(today);

    expect(await appendToTodayJournal("#Tag ")).toBe(true);
    undo();

    expect(pageToDto(today)).toEqual(before);
  } finally {
    open.mockRestore();
    read.mockRestore();
  }
});
