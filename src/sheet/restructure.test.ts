import { blockNow, pageNow } from "../tests/shownNow.test.support";
import { beforeAll, beforeEach, describe, expect, it } from "vitest";
import { initParser } from "../text/parse";
import { resetStore, undo } from "../document";
import { pageToDto } from "../document/convert";
import { type FeedPage, type Node as StoreNode } from "../document/model";
import { doc, setDoc } from "../document/model";
import { flatten, hierarchify } from "./restructure";
import { setToasts, toasts } from "../toasts";

beforeAll(() => initParser());

beforeEach(() => {
  resetStore();
});

function page(roots: string[]): FeedPage {
  return {
    name: "Sheet",
    kind: "page",
    title: "Sheet",
    preBlock: null,
    roots,
    format: "md",
    readOnly: false,
    guide: false, ...pageNow(),
  };
}

function node(id: string, raw: string, parent: string | null, children: string[] = []): StoreNode {
  return { id, raw, collapsed: false, parent, page: "Sheet", children, ...blockNow() };
}

function loadTable() {
  setDoc({
    byId: {
      table: node("table", "Table\ntine.view:: table", null, ["r1", "r2", "r3"]),
      r1: node("r1", "TODO [#A] First\nowner:: Martin", "table"),
      r2: node("r2", "TODO Second\nowner:: Codex", "table"),
      r3: node("r3", "DONE Third\nowner:: Codex", "table"),
    },
    pages: [page(["table"])],
    feed: ["Sheet"],
    loaded: true,
  });
}

describe("sheet restructure", () => {
  it("hierarchifies by state, flattens back to identity, and each direction undoes as one unit", () => {
    loadTable();
    const before = pageToDto("Sheet");

    expect(hierarchify("table", "state")).toBe(true);
    const groups = doc.byId.table.children;
    expect(groups).toHaveLength(2);
    expect(groups.map((id) => doc.byId[id].raw)).toEqual(["TODO", "DONE"]);
    expect(doc.byId[groups[0]].children).toEqual(["r1", "r2"]);
    expect(doc.byId[groups[1]].children).toEqual(["r3"]);

    undo();
    expect(pageToDto("Sheet")).toEqual(before);

    expect(hierarchify("table", "state")).toBe(true);
    const groupedAgain = pageToDto("Sheet");
    expect(flatten("table")).toBe(true);
    expect(pageToDto("Sheet")).toEqual(before);

    undo();
    expect(pageToDto("Sheet")).toEqual(groupedAgain);
  });

  it("flatten writes a round-tripping group property to rows that lack it", () => {
    setDoc({
      byId: {
        table: node("table", "Table\ntine.view:: table\ntine.group-by:: prop:owner", null, ["g1", "loose"]),
        g1: node("g1", "Martin", "table", ["r1", "r2"]),
        r1: node("r1", "Needs owner", "g1"),
        r2: node("r2", "Already owned\nowner:: Martin", "g1"),
        loose: node("loose", "Loose row", "table"),
      },
      pages: [page(["table"])],
      feed: ["Sheet"],
      loaded: true,
    });
    const before = pageToDto("Sheet");

    expect(flatten("table")).toBe(true);

    expect(doc.byId.table.children).toEqual(["r1", "r2", "loose"]);
    expect(doc.byId.g1).toBeUndefined();
    expect(doc.byId.r1.raw).toBe("Needs owner\nowner:: Martin");
    expect(doc.byId.r2.raw).toBe("Already owned\nowner:: Martin");

    undo();
    expect(pageToDto("Sheet")).toEqual(before);
  });

  it("flatten keeps the group label when a row's existing property disagrees with it", () => {
    setToasts([]);
    setDoc({
      byId: {
        table: node("table", "Table\ntine.view:: table\ntine.group-by:: prop:owner", null, ["g1"]),
        g1: node("g1", "Martin", "table", ["r1", "r2"]),
        r1: node("r1", "Needs owner", "g1"),
        r2: node("r2", "Already owned\nOwner:: Alex", "g1"),
      },
      pages: [page(["table"])],
      feed: ["Sheet"],
      loaded: true,
    });
    const before = pageToDto("Sheet");

    expect(flatten("table")).toBe(true);

    expect(doc.byId.table.children).toEqual(["g1", "r1", "r2"]);
    expect(doc.byId.g1.raw).toBe("Martin");
    expect(doc.byId.g1.children).toEqual([]);
    expect(doc.byId.r1.raw).toBe("Needs owner");
    expect(doc.byId.r2.raw).toBe("Already owned\nOwner:: Alex");
    expect(toasts()).toEqual([]);

    undo();
    expect(pageToDto("Sheet")).toEqual(before);
  });

  it("no-ops cleanly when there is nothing to restructure", () => {
    loadTable();
    const before = pageToDto("Sheet");

    expect(flatten("table")).toBe(false);
    expect(hierarchify("missing", "state")).toBe(false);

    expect(pageToDto("Sheet")).toEqual(before);
  });
});

it("flatten retains grouping rows that carry authored continuation bytes", () => {
  setDoc({ byId: {
    table: node("table", "Table\ntine.view:: table", null, ["g"]),
    g: node("g", "TODO\nKEEP THIS NOTE\nowner:: me", "table", ["r"]),
    r: node("r", "TODO Task", "g"),
  }, pages: [page(["table"])], feed: ["Sheet"], loaded: true });
  const before = pageToDto("Sheet");
  expect(flatten("table")).toBe(true);
  expect(doc.byId.g?.raw).toBe("TODO\nKEEP THIS NOTE\nowner:: me");
  expect(doc.byId.table.children).toEqual(["g", "r"]);
  expect(doc.byId.g.children).toEqual([]);
  undo();
  expect(pageToDto("Sheet")).toEqual(before);
});


it.each([" TODO ", "Arbitrary label", "TODO\n", "TODO\ncollapsed:: true"])(
  "flatten preserves group bytes beyond a represented field: %s", (raw) => {
    setDoc({ byId: {
      table: node("table", "Table\ntine.view:: table", null, ["g"]),
      g: node("g", raw, "table", ["r"]), r: node("r", "Task", "g"),
    }, pages: [page(["table"])], feed: ["Sheet"], loaded: true });
    const projected = pageToDto("Sheet")!.blocks[0].children[0].raw;
    expect(flatten("table")).toBe(true);
    expect(doc.byId.g.raw).toBe(raw);
    expect(doc.byId.g.children).toEqual([]);
    expect(pageToDto("Sheet")!.blocks[0].children[0].raw).toBe(projected);
  },
);

describe("flatten carries a group's state to its rows as a value", () => {
  const load = (label: string, raw: string) => setDoc({ byId: {
    table: node("table", "Table\ntine.view:: table\ntine.group-by:: state", null, ["g"]), g: node("g", label, "table", ["r"]), r: node("r", raw, "g"),
  }, pages: [page(["table"])], feed: ["Sheet"], loaded: true });
  it("DONE on a row whose date repeats does not move the date", () => {
    load("DONE", "row\nSCHEDULED: <2026-12-24 Thu +1w>");
    expect(flatten("table")).toBe(true);
    expect(doc.byId.r.raw).toBe("DONE row\nSCHEDULED: <2026-12-24 Thu +1w>");
  });
  it.each(["state TODO", "priority A"])("a row that is code cannot take it, so the group stays and the user is told: %s", (field) => {
    const [name, label] = field.split(" ");
    setToasts([]);
    load(label, "```js\nx\n```");
    setDoc("byId", "table", "raw", `Table\ntine.view:: table\ntine.group-by:: ${name}`);
    expect(flatten("table")).toBe(false);
    expect([doc.byId.g.raw, doc.byId.r.raw, doc.byId.r.parent]).toEqual([label, "```js\nx\n```", "g"]);
    expect(toasts()).toHaveLength(1);
  });
});
