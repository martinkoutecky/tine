import { beforeAll, beforeEach, expect, it } from "vitest";
import { initParser } from "../render/parse";
import { resetStore } from "../document";
import { type FeedPage, type Node as StoreNode } from "../document/model";
import { doc, setDoc } from "../document/model";
import { flatten } from "./restructure";

beforeAll(() => initParser());
beforeEach(() => resetStore());

const page = (format: "md" | "org"): FeedPage => ({ name: "Sheet", kind: "page", title: "Sheet", preBlock: null, roots: ["table"], format, readOnly: false, guide: false });
const node = (id: string, raw: string, parent: string | null, children: string[] = []): StoreNode => ({ id, raw, collapsed: false, parent, page: "Sheet", children });

// A group label that cannot be written to its rows as a property stays in the outline.
for (const key of ["Due Date", "bad:key"]) for (const format of ["md", "org"] as const) {
  it(`flatten keeps a group label it cannot write (${format}, ${key})`, () => {
    const table = format === "md"
      ? `Table\ntine.view:: table\ntine.fields:: ${key}=text\ntine.group-by:: prop:${key}`
      : `Table\n:PROPERTIES:\n:tine.view: table\n:tine.fields: ${key}=text\n:tine.group-by: prop:${key}\n:END:`;
    setDoc({ byId: {
      table: node("table", table, null, ["g1"]),
      g1: node("g1", "Friday", "table", ["r1"]),
      r1: node("r1", "Needs date", "g1"),
    }, pages: [page(format)], feed: ["Sheet"], loaded: true });
    flatten("table");
    expect(doc.byId.g1?.raw).toBe("Friday");
    expect(doc.byId.r1.raw).toBe("Needs date");
  });
}
