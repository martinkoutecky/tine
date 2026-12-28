import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { UnsavedRecovery } from "./UnsavedRecovery";
import { AllGraphs } from "./AllGraphs";
import { RootRecoveryNotice } from "./RootRecoveryNotice";
import { backend } from "../interface/backend";
import type { ElsewhereTexts } from "../interface/ipc.gen";
import { rootRecoveryOffers, setGraphsElsewhere, setRootRecoveryOffers } from "../rootRecoveryState";
import type { GraphMeta } from "../types";
import { graphTransitioning, setGraphMeta } from "../graphSession";
import { closeUnsavedRecovery, openUnsavedRecovery } from "../unsavedRecovery";

vi.mock("../document", async (original) => ({
  ...await original<typeof import("../document")>(),
  readUnsavedReport: async () => ({ complete: true, entries: [], loadedPages: [] }),
  flushAll: async () => true, bindHost: async () => {}, tryFreezeGraphRewrite: () => () => {},
}));

const ORG = "* TODO typed\n:PROPERTIES:\n:END:\n";
const gone: ElsewhereTexts = {
  graph: { id: "a-0123456789abcdef", folder: "/drive/notes", name: "notes", missing: true },
  files: ["t1", "t2"],
  texts: [
    { page: "pages/Fresh.org", place: null, text: ORG, unreadable: null, earlier: false },
    { page: null, place: { kind: "capture", title: "Plan" }, text: "call them", unreadable: null, earlier: false },
    { page: null, place: null, text: null, unreadable: "/app/drafts-v2/a/x", earlier: false },
  ],
};
let kept: ElsewhereTexts[] = [];
const api = backend();
const before = { list: api.keptElsewhere, read: api.readKeptElsewhere, drop: api.throwAwayKeptElsewhere, recover: api.recoverOrphanDrafts };
const read = vi.fn(async () => kept);
const drop = vi.fn(async (_id: string, _files: string[]) => { kept = []; return true; });
let dispose: (() => void) | undefined;

beforeEach(() => {
  kept = [gone];
  api.keptElsewhere = async () => kept.map(({ graph }) => graph);
  api.readKeptElsewhere = read;
  api.throwAwayKeptElsewhere = drop;
});
afterEach(() => {
  closeUnsavedRecovery(); dispose?.(); dispose = undefined; document.body.innerHTML = "";
  Object.assign(api, { keptElsewhere: before.list, readKeptElsewhere: before.read, throwAwayKeptElsewhere: before.drop, recoverOrphanDrafts: before.recover });
  setGraphMeta(null); setRootRecoveryOffers([]); setGraphsElsewhere([]); vi.restoreAllMocks(); read.mockClear(); drop.mockClear();
});

const mount = (view: () => ReturnType<typeof UnsavedRecovery>) => {
  const root = document.createElement("div"); document.body.append(root);
  dispose = render(view, root);
  return root;
};
const buttons = () => [...document.querySelectorAll("button")];
const press = (label: string) => buttons().find((button) => button.textContent === label)!.click();
const panel = () => document.querySelector(".unsaved-recovery-panel")?.textContent ?? "";

it("lists the texts of a graph that is not here, whole, to copy and never to open, reading them once", async () => {
  const write = vi.fn(async (_: string) => {});
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: write } });
  mount(() => <UnsavedRecovery />);
  openUnsavedRecovery();
  await vi.waitFor(() => expect(panel()).toContain("notes — /drive/notes"));
  expect(document.querySelector(".unsaved-elsewhere pre")!.textContent).toBe(ORG);
  expect(panel()).toContain("Quick Capture “Plan”");
  expect(panel()).toContain("Tine can't read this file: /app/drafts-v2/a/x");
  expect(panel()).not.toContain("Open page");
  expect(panel()).not.toContain("Keep as page");
  expect(panel()).not.toContain("Retry saving");
  press("Copy draft");
  await vi.waitFor(() => expect(write).toHaveBeenCalledWith(ORG));
  await new Promise((done) => setTimeout(done, 1200));
  expect(read).toHaveBeenCalledTimes(1);
  expect(drop).not.toHaveBeenCalled();
});

it("asks before throwing away, naming the texts, and then ends that graph's notice only", async () => {
  const confirm = vi.spyOn(api, "confirm").mockResolvedValueOnce(false).mockResolvedValue(true);
  setRootRecoveryOffers([{ id: gone.graph.id, old_root: "/drive/notes" }, { id: "b-0123456789abcdef", old_root: "/old/b" }]);
  mount(() => <UnsavedRecovery />);
  openUnsavedRecovery();
  await vi.waitFor(() => expect(panel()).toContain("/drive/notes"));
  press("Throw away");
  await vi.waitFor(() => expect(confirm).toHaveBeenCalledTimes(1));
  expect(confirm.mock.calls[0][0]).toContain("pages/Fresh.org, Quick Capture “Plan”, /app/drafts-v2/a/x");
  expect(drop).not.toHaveBeenCalled();
  press("Throw away");
  await vi.waitFor(() => expect(panel()).not.toContain("/drive/notes"));
  expect(drop).toHaveBeenCalledWith(gone.graph.id, ["t1", "t2"]);
  expect(rootRecoveryOffers()?.map((offer) => offer.id)).toEqual(["b-0123456789abcdef"]);
});

it("says so when nothing was removed because the folder is back", async () => {
  vi.spyOn(api, "confirm").mockResolvedValue(true);
  drop.mockImplementationOnce(async () => { kept = []; throw "kept-elsewhere-back"; });
  mount(() => <UnsavedRecovery />);
  openUnsavedRecovery();
  await vi.waitFor(() => expect(panel()).toContain("/drive/notes"));
  press("Throw away");
  await vi.waitFor(() => expect(panel()).toContain("Nothing was removed."));
});

it("leads from All graphs to the texts with one line, and shows none without them", async () => {
  const root = mount(() => <><AllGraphs /><UnsavedRecovery /></>);
  await vi.waitFor(() => expect(root.querySelector("[data-missing-texts]")?.textContent)
    .toBe("Unsaved texts of graphs that are not here (1)"));
  expect(read).not.toHaveBeenCalled();
  (root.querySelector("[data-missing-texts]") as HTMLButtonElement).click();
  await vi.waitFor(() => expect(panel()).toContain("/drive/notes"));
});

const line = () => document.querySelector("[data-missing-texts]");

it("ends the line on All graphs when the texts were recovered into this graph", async () => {
  api.recoverOrphanDrafts = async () => { kept = []; return { error: null, reloaded: null }; };
  setGraphMeta({ root: "/work" } as GraphMeta);
  setRootRecoveryOffers([{ id: gone.graph.id, old_root: "/drive/notes" }]);
  mount(() => <><RootRecoveryNotice /><AllGraphs /></>);
  await vi.waitFor(() => expect(line()).not.toBeNull());
  press("Recover into this graph");
  await vi.waitFor(() => expect(graphTransitioning()).toBe(false));
  await vi.waitFor(() => expect(line()).toBeNull());
});

it("ends the line and the notice when the list was closed before the removal ended", async () => {
  vi.spyOn(api, "confirm").mockResolvedValue(true);
  let end!: () => void;
  drop.mockImplementationOnce(() => new Promise((done) => { end = () => { kept = []; done(true); }; }));
  setRootRecoveryOffers([{ id: gone.graph.id, old_root: "/drive/notes" }]);
  mount(() => <><AllGraphs /><UnsavedRecovery /></>);
  openUnsavedRecovery();
  await vi.waitFor(() => expect(panel()).toContain("/drive/notes"));
  await vi.waitFor(() => expect(line()).not.toBeNull());
  press("Throw away");
  await vi.waitFor(() => expect(drop).toHaveBeenCalled());
  closeUnsavedRecovery();
  end();
  await vi.waitFor(() => expect(line()).toBeNull());
  expect(rootRecoveryOffers()).toEqual([]);
});

it("asks again when the user comes back to the window, and reads no text", async () => {
  mount(() => <AllGraphs />);
  await vi.waitFor(() => expect(line()).not.toBeNull());
  kept = [];
  window.dispatchEvent(new Event("focus"));
  await vi.waitFor(() => expect(line()).toBeNull());
  expect(read).not.toHaveBeenCalled();
});

it("says what to do about a graph without a known folder", async () => {
  kept = [{ ...gone, graph: { ...gone.graph, folder: null, name: null } }];
  mount(() => <UnsavedRecovery />);
  openUnsavedRecovery();
  await vi.waitFor(() => expect(panel()).toContain("If you still have the folder, open it"));
});

it("lets the notice's texts be looked at before they are moved", async () => {
  setRootRecoveryOffers([{ id: gone.graph.id, old_root: "/drive/notes" }]);
  mount(() => <><RootRecoveryNotice /><UnsavedRecovery /></>);
  press("Look at the texts");
  await vi.waitFor(() => expect(document.querySelector(".unsaved-elsewhere pre")?.textContent).toBe(ORG));
});
