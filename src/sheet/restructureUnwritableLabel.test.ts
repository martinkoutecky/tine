import { blockNow, pageNow } from "../tests/shownNow.test.support";
import { beforeAll, beforeEach, expect, it } from "vitest";
import { initParser } from "../text/parse";
import { resetStore } from "../document";
import { type FeedPage, type Node as StoreNode } from "../document/model";
import { doc, setDoc } from "../document/model";
import { flatten } from "./restructure";

beforeAll(() => initParser());
beforeEach(() => resetStore());

const page = (format: "md" | "org"): FeedPage => ({ name: "Sheet", kind: "page", title: "Sheet", preBlock: null, roots: ["table"], format, readOnly: false, guide: false, ...pageNow() });
const node = (id: string, raw: string, parent: string | null, children: string[] = []): StoreNode => ({ id, raw, collapsed: false, parent, page: "Sheet", children, ...blockNow() });

for (const key of ["Due Date", "bad:key"]) for (const format of ["md", "org"] as const) {
  it(`flatten transfers a writable group label and keeps a refused one (${format}, ${key})`, () => {
    const table = format === "md"
      ? `Table\ntine.view:: table\ntine.fields:: ${key}=text\ntine.group-by:: prop:${key}`
      : `Table\n:PROPERTIES:\n:tine.view: table\n:tine.fields: ${key}=text\n:tine.group-by: prop:${key}\n:END:`;
    setDoc({ byId: {
      table: node("table", table, null, ["g1"]),
      g1: node("g1", "Friday", "table", ["r1"]),
      r1: node("r1", "Needs date", "g1"),
    }, pages: [page(format)], feed: ["Sheet"], loaded: true });
    expect(flatten("table")).toBe(key === "Due Date");
    if (key === "Due Date") {
      expect(doc.byId.g1).toBeUndefined();
      expect(doc.byId.r1.raw).toBe(format === "md"
        ? "Needs date\ndue-date:: Friday"
        : "Needs date\n:PROPERTIES:\n:due-date: Friday\n:END:");
      expect(doc.byId.r1.parent).toBe("table");
    } else {
      expect(doc.byId.g1?.raw).toBe("Friday");
      expect(doc.byId.r1.raw).toBe("Needs date");
      expect(doc.byId.r1.parent).toBe("g1");
    }
  });
}

it("writes the group label into a row whose drawer closer has text after it", () => {
  const table = "Table\n:PROPERTIES:\n:tine.view: table\n:tine.fields: Due Date=text\n:tine.group-by: prop:Due Date\n:END:";
  const raw = "Row\n:PROPERTIES:\n:kept: original\n:END: trailing";
  setDoc({ byId: {
    table: node("table", table, null, ["g1"]),
    g1: node("g1", "Friday", "table", ["r1"]),
    r1: node("r1", raw, "g1"),
  }, pages: [page("org")], feed: ["Sheet"], loaded: true });
  expect(flatten("table")).toBe(true);
  expect(doc.byId.g1).toBeUndefined();
  expect(doc.byId.r1.raw).toBe("Row\n:PROPERTIES:\n:kept: original\n:due-date: Friday\n:END: trailing");
  expect(doc.byId.r1.parent).toBe("table");
});
