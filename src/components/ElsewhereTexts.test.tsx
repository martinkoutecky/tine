import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { UnsavedRecovery } from "./UnsavedRecovery";
import { AllGraphs } from "./AllGraphs";
import { RootRecoveryNotice } from "./RootRecoveryNotice";
import { backend } from "../interface/backend";
import type { ElsewhereTexts } from "../interface/ipc.gen";
import { setGraphsElsewhere, setRootRecoveryOffers } from "../rootRecoveryState";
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
  graph: { id: "a-0123456789abcdef", folder: "/drive/notes", name: "notes", missing: true, remind: true },
  texts: [
    { page: "pages/Fresh.org", place: null, text: ORG, unreadable: null, earlier: false },
    { page: null, place: { kind: "capture", title: "Plan" }, text: "call them", unreadable: null, earlier: false },
    { page: null, place: null, text: null, unreadable: "/app/drafts-v2/a/x", earlier: false },
  ],
};
let kept: ElsewhereTexts[] = [];
const api = backend();
const before = { list: api.keptElsewhere, read: api.readKeptElsewhere, remind: api.remindOfKeptElsewhere, offers: api.orphanDrafts, recover: api.recoverOrphanDrafts };
const read = vi.fn(async () => kept);
const remind = vi.fn(async (_id: string, _on: boolean) => {});
let dispose: (() => void) | undefined;

beforeEach(() => {
  kept = [gone];
  api.keptElsewhere = async () => kept.map(({ graph }) => graph);
  api.readKeptElsewhere = read;
  api.remindOfKeptElsewhere = remind;
  setGraphMeta({ root: "/work" } as GraphMeta);
});
afterEach(() => {
  closeUnsavedRecovery(); dispose?.(); dispose = undefined; document.body.innerHTML = "";
  Object.assign(api, { keptElsewhere: before.list, readKeptElsewhere: before.read, remindOfKeptElsewhere: before.remind, orphanDrafts: before.offers, recoverOrphanDrafts: before.recover });
  setGraphMeta(null); setRootRecoveryOffers([]); setGraphsElsewhere([]); vi.restoreAllMocks(); read.mockClear(); remind.mockClear();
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
  expect(panel()).toContain("Tine can't read this file or folder: /app/drafts-v2/a/x");
  expect(panel()).not.toContain("Open page");
  expect(panel()).not.toContain("Keep as page");
  expect(panel()).not.toContain("Retry saving");
  expect(panel()).not.toContain("Throw away");
  press("Copy draft");
  await vi.waitFor(() => expect(write).toHaveBeenCalledWith(ORG));
  await new Promise((done) => setTimeout(done, 1200));
  expect(read).toHaveBeenCalledTimes(1);
});

const other = { id: "b-0123456789abcdef", old_root: "/old/b" };
const offer = { id: gone.graph.id, old_root: "/drive/notes" };
const box = () => document.querySelector<HTMLInputElement>('.unsaved-elsewhere input[type="checkbox"]');
const notices = () => [...document.querySelectorAll(".root-recovery-notice span")].map((notice) => notice.textContent);

it("ends the reminder of one graph at once, keeps its texts listed, and brings the reminder back", async () => {
  setRootRecoveryOffers([offer, other]);
  mount(() => <><RootRecoveryNotice /><UnsavedRecovery /></>);
  openUnsavedRecovery();
  await vi.waitFor(() => expect(box()?.checked).toBe(true));
  expect(panel()).toContain("Remind me about these texts when Tine starts");
  box()!.click();
  await vi.waitFor(() => expect(notices()).toHaveLength(1));
  expect(notices()[0]).toContain("/old/b");
  expect(remind).toHaveBeenLastCalledWith(gone.graph.id, false);
  expect(panel()).toContain("call them");
  await vi.waitFor(() => expect(box()!.disabled).toBe(false));
  box()!.click();
  await vi.waitFor(() => expect(notices()).toHaveLength(2));
  expect(remind).toHaveBeenLastCalledWith(gone.graph.id, true);
});

it("keeps the reminder, and says why, when it could not be written down", async () => {
  remind.mockRejectedValueOnce("disk full");
  setRootRecoveryOffers([offer]);
  mount(() => <><RootRecoveryNotice /><UnsavedRecovery /></>);
  openUnsavedRecovery();
  await vi.waitFor(() => expect(box()).not.toBeNull());
  box()!.click();
  await vi.waitFor(() => expect(panel()).toContain("disk full"));
  expect(box()!.checked).toBe(true);
  expect(notices()).toHaveLength(1);
});

it("shows a reminder that is off, and none where no notice offers the texts", async () => {
  kept = [{ ...gone, graph: { ...gone.graph, remind: false } }];
  mount(() => <UnsavedRecovery />);
  openUnsavedRecovery();
  await vi.waitFor(() => expect(box()?.checked).toBe(false));
  closeUnsavedRecovery();
  kept = [{ ...gone, graph: { ...gone.graph, remind: null } }];
  openUnsavedRecovery();
  await vi.waitFor(() => expect(panel()).toContain("call them"));
  expect(box()).toBeNull();
});

it("ends a notice that another window ended, and brings none back, when the user returns", async () => {
  api.orphanDrafts = async () => [other, { id: "c-0123456789abcdef", old_root: "/put/aside" }];
  setRootRecoveryOffers([offer, other]);
  mount(() => <RootRecoveryNotice />);
  expect(notices()).toHaveLength(2);
  window.dispatchEvent(new Event("focus"));
  await vi.waitFor(() => expect(notices()).toHaveLength(1));
  expect(notices()[0]).toContain("/old/b");
});

it("shows no error and asks nothing while no graph is open", async () => {
  setGraphMeta(null);
  read.mockRejectedValueOnce("no graph is open");
  mount(() => <UnsavedRecovery />);
  openUnsavedRecovery();
  await vi.waitFor(() => expect(panel()).toContain("No pending page drafts"));
  expect(panel()).not.toContain("Could not get at");
  read.mockReset(); read.mockImplementation(async () => kept);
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
  setRootRecoveryOffers([{ id: gone.graph.id, old_root: "/drive/notes" }]);
  mount(() => <><RootRecoveryNotice /><AllGraphs /></>);
  await vi.waitFor(() => expect(line()).not.toBeNull());
  press("Recover into this graph");
  await vi.waitFor(() => expect(graphTransitioning()).toBe(false));
  await vi.waitFor(() => expect(line()).toBeNull());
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
  kept = [{ ...gone, graph: { ...gone.graph, folder: null, name: null, remind: null } }];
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
