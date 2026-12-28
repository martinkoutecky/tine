import { blockNow, pageNow } from "../tests/shownNow.test.support";
import { backend } from "../interface/backend";
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { Block } from "./BlockView";
import { initParser } from "../text/parse";

import { setDoc } from "../document/model";
import { loadSingle } from "../document/workingSet";
import { setGraphMeta } from "../graphSession";
import { resetStore } from "../document";
import { doc } from "../document/model";
import { resetTabsToJournals } from "../navigation/router";
import { current } from "../navigation";
beforeAll(initParser);
afterEach(() => { resetStore(); setGraphMeta(null); resetTabsToJournals(); document.body.replaceChildren(); vi.restoreAllMocks(); });
const raw = "what-is-this:: property before block content 1\nwhat-is-this:: property before block content 2\nclass:: test before\nblock properties test\nwhat-is-this:: property after block content 1\nwhat-is-this:: property after block content 2\nclass:: test after";
it("renders OG property rows and key navigation without changing raw content", async () => {
  setDoc({ loaded: true, feed: [], pages: [{ name: "Property parity", title: "Property parity", kind: "page", preBlock: null,
    roots: ["property-parity"], format: "md", readOnly: false, guide: false, ...pageNow() }],
    byId: { "property-parity": { id: "property-parity", raw, parent: null, page: "Property parity", children: [], collapsed: false, ...blockNow() } } });
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => <Block id="property-parity" />, host);
  try {
    const rows = host.querySelectorAll(".block-properties .prop");
    expect(rows).toHaveLength(2);
    expect(rows[0].textContent).toContain("property after block content 2");
    expect(rows[1].textContent).toContain("test after");
    const link = rows[0].querySelector<HTMLAnchorElement>(".page-ref")!;
    expect(link).not.toBeNull();
    const read = vi.spyOn(backend(), "getPage").mockResolvedValue(null);
    const propose = vi.spyOn(backend(), "writtenProposal").mockResolvedValue(["what-is-this", "pages/what-is-this.md", null]);
    link.click();
    await expect.poll(() => current().route()).toMatchObject({ kind: "page", name: "what-is-this" });
    expect(read).toHaveBeenCalledWith("what-is-this");
    expect(propose).toHaveBeenCalledWith("what-is-this");
    expect(doc.byId["property-parity"].raw).toBe(raw);
  } finally { dispose(); }
});

it.each([
  ["md", "body\nstatus:: last", "last"],
  ["org", "body\n:PROPERTIES:\n:status: first\n:status: last\n:END:", "last"],
] as const)("loaded %s properties use the same linked rows (including a sole trailing group)", (format, raw, expected) => {
  loadSingle({ name: "Loaded properties", title: "Loaded properties", kind: "page", format, pre_block: null,
    blocks: [{ id: "loaded-property", has_id: false, properties: [["status", expected]], raw, children: [], collapsed: false }] });
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => <Block id="loaded-property" />, host);
  try {
    expect(host.querySelectorAll(".prop")).toHaveLength(1);
    expect(host.querySelector(".prop-key .page-ref")?.textContent).toBe("status");
    expect(host.querySelector(".prop-value")?.textContent).toBe(expected);
    expect(doc.byId["loaded-property"].raw).toBe(raw);
  } finally { dispose(); }
});

it("an edited native property-free block gains property rows without retaining its load-time negative", () => {
  loadSingle({ name: "Draft properties", title: "Draft properties", kind: "page", pre_block: null,
    blocks: [{ id: "draft-property", has_id: false, raw: "No properties", children: [], collapsed: false }] });
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => <Block id="draft-property" />, host);
  try {
    expect(host.querySelector(".prop")).toBeNull();
    setDoc("byId", "draft-property", "raw", "No properties\nstatus:: added");
    expect(host.querySelector(".prop-key .page-ref")?.textContent).toBe("status");
    expect(host.querySelector(".prop-value")?.textContent).toBe("added");
  } finally { dispose(); }
});
