import { beforeEach, expect, it, vi } from "vitest";
import { backend } from "./interface/backend";
import { applyOwnerPageRename, followRename } from "./document/graphRewrite";
import { refreshAfterRename } from "./graph";
import { followFileInViews } from "./navigation";
import { paneRouter, resetPaneLayoutToSingle } from "./navigation/panes";
import type { PaneSnapshot } from "./navigation/router";
import { applyParsedSession, buildPersistedSession, parsePersistedSession, type PersistedSession } from "./navigation/session";
import { applySidebarSession, recentPages, rightSidebar, setRecentPages, type SidebarItem } from "./ui";
import { setToasts, toasts } from "./toasts";
import { initializeWorkspaces, resetWorkspacesForTest, switchWorkspace, workspaces } from "./workspaces";

// A remembered page follows a rename wherever the session keeps it: the open workspace, the ones that are not open,
// and the panes a narrow start keeps without showing them.
const viewport = vi.hoisted(() => ({ singlePane: false }));
vi.mock("./navigation/viewportClass", async (real) => ({
  ...(await real<typeof import("./navigation/viewportClass")>()), isSinglePaneShell: () => viewport.singlePane,
}));

const snapshot = (...names: string[]): PaneSnapshot => ({
  tabs: [{ history: names.map((name) => ({ kind: "page" as const, name, pageKind: "page" as const })), pos: names.length - 1, pinned: false }],
  activeIndex: 0,
});
/** One card of every kind. A new kind does not compile until it is filled in here. */
const cards = (name: string): { [K in SidebarItem["kind"]]: Extract<SidebarItem, { kind: K }> } => ({
  page: { kind: "page", name, pageKind: "page", collapsed: true },
  block: { kind: "block", uuid: "b1", page: `${name}/Kid`, pageKind: "page", blockPos: [0] },
  query: { kind: "query", scope: "page", page: name, pageKind: "page", author: "Someone", collapsed: false },
});
/** Every field of a saved session, each that can name a page naming `name`. A new field does not compile until it is
 * filled in here. */
const session = (name: string): Required<PersistedSession> => ({
  ...snapshot(name, `${name}/Kid`), scrolls: [12], workspaceId: "away",
  leftSidebar: true, rightSidebar: true, favoritesSectionExpanded: false, recentSectionExpanded: true, focusedPaneId: "side",
  rightSidebarItems: Object.values(cards(name)),
  recentPages: [{ name, kind: "page", path: `pages/${name}.md` }, { name: "Else", kind: "page" }],
  layout: { kind: "split", dir: "row", ratio: 0.5, children: [
    { kind: "pane", paneId: "main", ...snapshot(name) }, { kind: "pane", paneId: "side", ...snapshot("Else", `${name}/Kid`) },
  ] },
  windows: [{ layout: { kind: "pane", paneId: "w1", ...snapshot(name) }, focusedPaneId: "w1", geometry: { x: 1, y: 2, width: 3, height: 4 } }],
});
const renamed = (from: string, to: string) => followRename([
  { from, to, path: `pages/${from}.md` }, { from: `${from}/Kid`, to: `${to}/Kid`, path: `pages/${from}___Kid.md` },
]);
const plain = (name: string): PersistedSession => snapshot(name);
const newer = { id: "newer", name: "From a newer Tine", blob: { futureShape: { kind: "page", name: "Old", pageKind: "page" } } };

async function load(away: PersistedSession, ...more: unknown[]) {
  vi.spyOn(backend(), "saveSession").mockResolvedValue();
  vi.spyOn(backend(), "loadWorkspaces").mockResolvedValue(JSON.stringify({ version: 1, activeId: "here", workspaces: [
    { id: "here", name: "", blob: buildPersistedSession() }, { id: "away", name: "Away", blob: away }, ...more,
  ] }));
  const save = vi.spyOn(backend(), "saveWorkspaces").mockResolvedValue("durable");
  await initializeWorkspaces();
  return { save, written: (id: string) => JSON.parse(save.mock.lastCall![0]).workspaces.find((w: { id: string }) => w.id === id) };
}

beforeEach(() => {
  viewport.singlePane = false;
  setRecentPages([]);
  setToasts([]);
  applySidebarSession({ rightSidebar: false, rightSidebarItems: [] });
  resetPaneLayoutToSingle(snapshot("Here"));
  resetWorkspacesForTest();
  vi.restoreAllMocks();
});

it("a workspace that is not open names the new page in every field, and the page below it", async () => {
  const { save, written } = await load(session("Old"));
  refreshAfterRename(renamed("Old", "New"));
  await vi.waitFor(() => expect(save).toHaveBeenCalledOnce());
  const { path: _moved, ...recent } = session("New").recentPages[0];
  expect(written("away").blob).toEqual({ ...session("New"), recentPages: [recent, session("New").recentPages[1]] });
  expect(JSON.stringify(written("away"))).not.toContain("Old");
  await switchWorkspace("away");
  expect(paneRouter("main").route()).toMatchObject({ kind: "page", name: "New" });
  expect(recentPages()[0]).toMatchObject({ name: "New" });
  expect(rightSidebar()).toMatchObject([{ kind: "page", name: "New" }, { kind: "block", page: "New/Kid" }, { kind: "query", page: "New" }]);
});

it("a rename on the command line reaches them too", async () => {
  const { save, written } = await load(session("Old"));
  await applyOwnerPageRename({ old: "Old", name: "New", path: "pages/Old.md", kind: "page", binding_generation: 1, report: {
    outcome: "renamed", home_page: null, skipped_conflicted_referrers: [], site_exceptions: [], touched: [{ path: "pages/Old.md", moved: true }],
    renamed: [{ from: "Old", to: "New", path: "pages/Old.md" }, { from: "Old/Kid", to: "New/Kid", path: "pages/Old___Kid.md" }] } });
  await vi.waitFor(() => expect(save).toHaveBeenCalledOnce());
  expect(JSON.stringify(written("away"))).not.toContain("Old");
});

it("A renamed to A/B is followed once, and an entry of another file with that name stays", async () => {
  const other = { kind: "page" as const, name: "A", pageKind: "page" as const, path: "pages/other/A.md" };
  const { save, written } = await load({ ...plain("A"), tabs: [...plain("A").tabs, { history: [other], pos: 0, pinned: false }] });
  refreshAfterRename(renamed("A", "A/B"));
  await vi.waitFor(() => expect(save).toHaveBeenCalledOnce());
  expect(written("away").blob.tabs.map((tab: { history: unknown[] }) => tab.history[0])).toEqual([{ kind: "page", name: "A/B", pageKind: "page" }, other]);
});

it("no workspace names the page: nothing is written; an entry of a newer Tine never changes", async () => {
  const { save, written } = await load(session("Else"), newer);
  refreshAfterRename(renamed("Old", "New"));
  await new Promise((done) => setTimeout(done));
  expect(save).not.toHaveBeenCalled();
  refreshAfterRename(renamed("Else", "New"));
  await vi.waitFor(() => expect(save).toHaveBeenCalledOnce());
  expect(written("newer")).toEqual(newer);
});

it("after a merge, a workspace that is not open lists the page once", async () => {
  const both = ["Old", "New"];
  const { save } = await load({ ...plain("Here"), recentPages: both.map((name) => ({ name, kind: "page" as const })),
    rightSidebarItems: both.map((name) => ({ kind: "page" as const, name, pageKind: "page" as const, ...(name === "New" ? { path: "pages/New.md" } : {}) })) });
  refreshAfterRename(followRename([{ from: "Old", to: "New", path: "pages/Old.md" }]));
  await vi.waitFor(() => expect(save).toHaveBeenCalledOnce());
  await switchWorkspace("away");
  expect(recentPages().map((item) => item.name)).toEqual(["New"]);
  expect(rightSidebar()).toHaveLength(1);
});

it("workspaces that cannot be saved: one message, and the open tabs have followed", async () => {
  resetPaneLayoutToSingle(snapshot("Old"));
  const { save } = await load(plain("Old"));
  save.mockRejectedValue(new Error("disk full"));
  refreshAfterRename(renamed("Old", "New"));
  await vi.waitFor(() => expect(toasts()).toHaveLength(1));
  expect(toasts()[0].message).toContain("disk full");
  expect(paneRouter("main").route()).toMatchObject({ name: "New" });
});

it.each(["before the registry is written", "while it is written", "after the switch"])("a rename %s ends with the new name shown and saved", async (when) => {
  resetPaneLayoutToSingle(snapshot("Old"));
  const { save, written } = await load(plain("Old"));
  let finish = () => {};
  save.mockImplementationOnce(() => new Promise((resolve) => { finish = () => resolve("durable"); }));
  const switched = switchWorkspace("away");
  if (when.startsWith("before")) refreshAfterRename(renamed("Old", "Old/New"));
  await vi.waitFor(() => expect(save).toHaveBeenCalled());
  if (when.startsWith("while")) refreshAfterRename(renamed("Old", "Old/New"));
  finish();
  await switched;
  if (when.startsWith("after")) refreshAfterRename(renamed("Old", "Old/New"));
  expect(paneRouter("main").route()).toMatchObject({ name: "Old/New" });
  await vi.waitFor(() => expect(["here", "away"].map((id) => written(id).blob.tabs[0].history[0].name)).toEqual(["Old/New", "Old/New"]));
  expect(workspaces().map((w) => w.blob.tabs[0].history[0])).toMatchObject([{ name: "Old/New" }, { name: "Old/New" }]);
});

it("the panes and windows a narrow start keeps without showing them follow", () => {
  viewport.singlePane = true;
  applyParsedSession(parsePersistedSession(JSON.stringify(session("Old")))!);
  expect(JSON.stringify(buildPersistedSession())).toContain("Old");
  refreshAfterRename(renamed("Old", "New"));
  const saved = buildPersistedSession();
  expect(JSON.stringify(saved)).not.toContain("Old");
  expect(saved.windows).toHaveLength(1);
});

it("they also follow a file that the window finds under a new page name", () => {
  viewport.singlePane = true;
  const at = (name: string) => ({ name, pageKind: "page" as const, path: "pages/Old.md" });
  const kept: PaneSnapshot = { tabs: [{ history: [{ kind: "page", ...at("Old") }], pos: 0, pinned: false }], activeIndex: 0 };
  applyParsedSession(parsePersistedSession(JSON.stringify({ ...plain("Here"), layout: { kind: "split", dir: "row", ratio: 0.5, children: [
    { kind: "pane", paneId: "main", ...snapshot("Here") }, { kind: "pane", paneId: "side", ...kept },
  ] } }))!);
  followFileInViews(at("Old"), at("New"));
  expect(buildPersistedSession().layout).toMatchObject({ children: [{}, { tabs: [{ history: [at("New")] }] }] });
});
