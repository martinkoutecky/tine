import { fromRow } from "../names";
import { flushChangeKeys } from "../changeKeys";
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { TaggedPages } from "../references/view/TaggedPages";
import { RightSidebar } from "../shell/RightSidebar";
import { applySidebarSession } from "../ui";
import { PageView } from "../render/Page";
import { backend } from "../interface/backend";
import { initParser } from "../text/parse";
import { loadSingle } from "../document/workingSet";
import { resetStore } from "../document";
import { mainPaneRouter, resetTabsToJournals } from "../navigation/router";
import type { QueryResult } from "../query/queryIr";
import { resetReferenceSectionState } from "../references/referenceSectionState";
import { createSignal } from "solid-js";
import { current } from "../navigation";
import { bumpGraphEpoch } from "../graphSession";
vi.mock("../references/view/LinkedReferences", () => ({ LinkedReferences: () => <div class="linked-references">Linked References</div> }));
vi.mock("../references/view/UnlinkedReferences", () => ({ UnlinkedReferences: () => <div>Unlinked References</div> }));
beforeAll(initParser);
afterEach(() => { resetReferenceSectionState(); applySidebarSession({ rightSidebar: false, rightSidebarItems: [] }); resetStore(); resetTabsToJournals(); vi.restoreAllMocks(); document.body.replaceChildren(); });
const result = (names: string[]): QueryResult => ({ anchor: "page", pages: names.map(name => ({ name, kind: "page", path: `pages/${name}.md`, properties: [] })), total: names.length, exceeded: false, diagnostics: [], report: { supported: true, ran: [], ignored: [] } });
it("GH #739: a tagged-page fold survives remount and page changes, and resets with the graph", async () => {
  vi.spyOn(backend(), "taggedPages").mockResolvedValue({ rev: "0", answer: result(["Tagged page"]) });
  const host = document.createElement("div"); document.body.append(host);
  const [name, setName] = createSignal("Research");
  let dispose = render(() => <TaggedPages name={name()} />, host);
  try {
    await vi.waitFor(() => expect(host.querySelector(".tagged-pages li")).not.toBeNull());
    host.querySelector<HTMLButtonElement>(".tagged-pages button")!.click();
    dispose();
    dispose = render(() => <TaggedPages name={name()} />, host);
    await vi.waitFor(() => expect(host.querySelector(".tagged-pages button")?.getAttribute("aria-expanded")).toBe("false"));
    expect(host.querySelector(".references-count")?.textContent?.trim()).toBe("1");
    setName("Other");
    await vi.waitFor(() => expect(host.querySelector(".tagged-pages button")?.getAttribute("aria-expanded")).toBe("true"));
    setName("Research");
    await vi.waitFor(() => expect(host.querySelector(".tagged-pages button")?.getAttribute("aria-expanded")).toBe("false"));
    dispose(); resetReferenceSectionState();
    dispose = render(() => <TaggedPages name="Research" />, host);
    await vi.waitFor(() => expect(host.querySelector(".tagged-pages button")?.getAttribute("aria-expanded")).toBe("true"));
  } finally { dispose(); }
});
it("routed tag page lists tagged pages before references, navigates, and refreshes membership", async () => {
  const dto = { id: "pages/Research.md", name: "Research", title: "Research", kind: "page" as const, pre_block: null, blocks: [] };
  vi.spyOn(backend(), "getPage").mockImplementation(async name => ({ ...dto, name, title: name, id: `pages/${name}.md` }));
  vi.spyOn(backend(), "getPageByPath").mockImplementation(async path => ({ ...dto, name: path.includes("Updated") ? "Updated" : "Research", id: path }));
  loadSingle(dto);
  vi.spyOn(backend(), "parseQuery").mockImplementation(async () => ({ query: { anchor: "block", filter: { kind: "and", items: [] }, source: { kind: "builder" } }, view: {} }));
  vi.spyOn(backend(), "queryRun").mockImplementation(async () => ({ rev: "0", answer: { anchor: "block", groups: [], total: 0, exceeded: false, diagnostics: [], report: { supported: true, ran: [], ignored: [] } } }));
  let names = ["Zulu", "Alpha"];
  const run = vi.spyOn(backend(), "taggedPages").mockImplementation(async () => ({ rev: "0", answer: result(names) }));
  mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page" }));
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => <PageView />, host);
  try {
    await vi.waitFor(() => expect(host.querySelector(".tagged-pages")?.textContent).toContain('Pages tagged with "Research"'));
    expect([...host.querySelectorAll(".tagged-pages li")].map(row => row.textContent)).toEqual(["Alpha", "Zulu"]);
    const section = host.querySelector(".tagged-pages")!;
    expect(section.compareDocumentPosition(host.querySelector(".linked-references:not(.tagged-pages)")!) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    names = ["Updated"]; flushChangeKeys();
    await vi.waitFor(() => expect(section.textContent).toContain("Updated"));
    expect(section.textContent).not.toContain("Alpha");
    (section.querySelector("a.page-ref") as HTMLElement).click();
    expect(current().route()).toMatchObject({ kind: "page", name: "Updated" });
    expect(run).toHaveBeenCalledWith("Research");
  } finally { dispose(); }
});

it("sidebar page uses the same tagged-page section, folds, and omits an empty result", async () => {
  const dto = { id: "pages/Research.md", name: "Research", kind: "page" as const, title: "Research", pre_block: null, blocks: [] };
  loadSingle(dto);
  vi.spyOn(backend(), "getPage").mockResolvedValue(dto);
  const run = vi.spyOn(backend(), "taggedPages").mockResolvedValue({ rev: "0", answer: result(["Tagged page"]) });
  applySidebarSession({ rightSidebar: true, rightSidebarItems: [{ kind: "page", name: "Research", pageKind: "page" }] });
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => <RightSidebar />, host);
  try {
    await vi.waitFor(() => expect(host.querySelector(".tagged-pages li")?.textContent).toBe("Tagged page"));
    const fold = host.querySelector<HTMLButtonElement>(".tagged-pages button")!;
    fold.click(); expect(host.querySelector(".tagged-pages li")).toBeNull();
    expect(fold.getAttribute("aria-expanded")).toBe("false");
    fold.click(); expect(host.querySelector(".tagged-pages li")).not.toBeNull();
    run.mockResolvedValue({ rev: "0", answer: result([]) }); flushChangeKeys();
    await vi.waitFor(() => expect(host.querySelector(".tagged-pages")).toBeNull());
  } finally { dispose(); }
});
it("a failed tag query displays a retry instead of claiming no tagged pages", async () => {
  vi.spyOn(backend(), "taggedPages").mockRejectedValueOnce(new Error("read failed"))
    .mockResolvedValue({ rev: "0", answer: result(["Recovered page"]) });
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => <TaggedPages name="Research" />, host);
  try {
    await vi.waitFor(() => expect(host.textContent).toContain("Couldn’t load tagged pages."));
    document.querySelector<HTMLButtonElement>(".resource-failure-retry")!.click();
    await vi.waitFor(() => expect(host.querySelector(".tagged-pages li")?.textContent).toBe("Recovered page"));
  } finally { dispose(); }
});
it("GH #715: the section shows the alias-group rows tagged_pages answers, not the literal (page-tags) query", async () => {
  const parse = vi.spyOn(backend(), "parseQuery");
  const tagged = vi.spyOn(backend(), "taggedPages").mockImplementation(async name => ({ rev: "0", answer: result(name === "My Important Page" ? ["page_X", "page_Y"] : []) }));
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => <TaggedPages name="My Important Page" />, host);
  try {
    await vi.waitFor(() => expect([...host.querySelectorAll(".tagged-pages li")].map(row => row.textContent)).toEqual(["page_X", "page_Y"]));
    expect(tagged).toHaveBeenCalledWith("My Important Page");
    expect(parse).not.toHaveBeenCalled();
  } finally { dispose(); }
});
it("GH #715: a page tagged with its own alias lists itself, as Logseq lists a self-tagged page", async () => {
  const tagged = vi.spyOn(backend(), "taggedPages").mockResolvedValue({ rev: "0", answer: result(["Selfie", "Other"]) });
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => <TaggedPages name="Selfie" />, host);
  try {
    await vi.waitFor(() => expect([...host.querySelectorAll(".tagged-pages li")].map(row => row.textContent)).toEqual(["Other", "Selfie"]));
    expect(tagged).toHaveBeenCalledWith("Selfie");
  } finally { dispose(); }
});
it("a graph epoch change re-asks Pages tagged with", async () => {
  let names = ["Old title"];
  const run = vi.spyOn(backend(), "taggedPages").mockImplementation(async () => ({ rev: "5", answer: result(names) }));
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => <TaggedPages name="Research" />, host);
  try {
    await vi.waitFor(() => expect(host.querySelector(".tagged-pages li")?.textContent).toBe("Old title"));
    names = ["New title"];
    bumpGraphEpoch();
    await vi.waitFor(() => expect(host.querySelector(".tagged-pages li")?.textContent).toBe("New title"), { timeout: 2000 });
    expect(run).toHaveBeenCalledTimes(2);
  } finally { dispose(); }
});
