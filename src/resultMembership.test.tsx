import { flushChangeKeys } from "./changeKeys";
import { afterEach, expect, it, vi } from "vitest";
import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { createMembershipResource, blocksContainEdit } from "./query/resultMembership";
import { startEditing, endEdit } from "./document/editorController";
import { bumpGraphEpoch } from "./graphSession";
import type { BlockDto } from "./types";

const save = vi.hoisted(() => ({ dirty: false, saving: false, pending: false, conflict: false, instance: 0, page: "Source" }));
vi.mock("./document", async () => ({
  ...await import("./document/editorController"), ...await import("./document/queryResultsEpoch"),
  node: () => ({ page: save.page }),
  pageInstanceGeneration: () => save.instance,
  isDirty: () => save.dirty, isSaving: () => save.saving,
  isConflicted: () => save.conflict,
}));
vi.mock("./changeKeys", async (original) => ({ ...await original<typeof import("./changeKeys")>(), pendingDataRevision: () => save.pending }));
const disposals: (() => void)[] = [];
afterEach(() => {
  disposals.splice(0).forEach((dispose) => dispose());
  endEdit("blur");
  Object.assign(save, { dirty: false, saving: false, pending: false, conflict: false, instance: 0, page: "Source" });
  document.body.innerHTML = "";
});
function mount(load: (id: string) => Promise<string[]>, identity = () => "Target") {
  const root = document.createElement("div"); document.body.append(root);
  disposals.push(render(() => {
    const [answer] = createMembershipResource(identity, identity, async id => ({ rev: "0", answer: await load(id) }),
      (rows, id) => rows.includes(id));
    return <div>{answer()?.join(",")}</div>;
  }, root));
  return root;
}
function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((done) => { resolve = done; });
  return { promise, resolve };
}
const turn = () => new Promise((done) => setTimeout(done, 0));

it.each([true, false])("GH #944: a deferred replacement keeps the previous answer (expanded: %s)", async expanded => {
  const { installResultsPendingGate, ResultsTicket } = await import("./document/queryResultsEpoch");
  let publishing = false;
  installResultsPendingGate(() => publishing, "own-work");
  const [revision, setRevision] = createSignal(0);
  const pending = deferred<string[] | undefined>();
  const load = vi.fn<(source: string) => Promise<string[] | undefined>>()
    .mockResolvedValueOnce(["task"]).mockReturnValueOnce(pending.promise).mockResolvedValue([]);
  let answer!: ReturnType<typeof createMembershipResource<string, string[] | undefined>>[0];
  const root = document.createElement("div"); document.body.append(root);
  disposals.push(render(() => {
    [answer] = createMembershipResource(() => `Target:${revision()}`, () => "Target", async input => {
      const answer = await load(input);
      return answer === undefined ? undefined : { rev: "0", answer };
    },
      () => false, () => expanded, true, revision);
    return <div>{answer()?.join(",")}</div>;
  }, root));
  try {
    await turn();
    const original = answer()!;
    expect(root.textContent).toBe("task");
    setRevision(1); await turn();
    // Expanded reads lose adoption permission while publication is pending;
    // collapsed reads can instead be deferred by the subscription's ready().
    publishing = true;
    pending.resolve(expanded ? [] : undefined); await turn();
    expect(root.textContent).toBe("task");
    expect(answer()).toBe(original);
    expect(ResultsTicket.current(original)).toBe(false);
    expect(load).toHaveBeenCalledTimes(2);
    publishing = false;
    setRevision(2);
    await turn();
    expect(root.textContent).toBe("");
    expect(load).toHaveBeenCalledTimes(3);
  } finally { publishing = false; }
});

it("I-20 / GH #659: a read started before editing cannot remove or move the editor", async () => {
  const pending = deferred<string[]>();
  const load = vi.fn().mockResolvedValueOnce(["first", "task", "last"]).mockReturnValueOnce(pending.promise).mockResolvedValue([]);
  const root = mount(load);
  await vi.waitFor(() => expect(root.textContent).toBe("first,task,last"));
  flushChangeKeys(); await turn();
  startEditing("task"); pending.resolve(["last", "first"]); await turn();
  expect(root.textContent).toBe("first,task,last");
  endEdit("blur");
  await vi.waitFor(() => expect(root.textContent).toBe(""));
});

it("GH #659/#660 intentional OG difference: coalesce every open occurrence until the final saved revision", async () => {
  const load = vi.fn().mockResolvedValue(["task", "other"]);
  const main = mount(load); const sidebar = mount(load);
  await vi.waitFor(() => expect(sidebar.textContent).toBe("task,other"));
  startEditing("task"); load.mockResolvedValue(["other"]);
  flushChangeKeys(); flushChangeKeys(); await turn();
  save.dirty = true;
  endEdit("blur"); await turn();
  expect(main.textContent).toBe("task,other"); expect(sidebar.textContent).toBe("task,other");
  save.dirty = false; save.saving = true; flushChangeKeys(); await turn();
  expect(load).toHaveBeenCalledTimes(2);
  save.saving = false; save.pending = true; flushChangeKeys(); await turn();
  expect(load).toHaveBeenCalledTimes(2);
  save.pending = false; flushChangeKeys();
  await vi.waitFor(() => expect(main.textContent).toBe("other"));
  expect(sidebar.textContent).toBe("other"); expect(load).toHaveBeenCalledTimes(4);
});

it("I-20: navigation retires retention and hides the old target during its read", async () => {
  const [identity, setIdentity] = createSignal("Target");
  const pending = deferred<string[]>();
  const load = vi.fn().mockResolvedValueOnce(["task"]).mockReturnValueOnce(pending.promise);
  const root = mount(load, identity);
  await vi.waitFor(() => expect(root.textContent).toBe("task"));
  startEditing("task"); setIdentity("Different"); await turn();
  expect(root.textContent).toBe("");
  pending.resolve(["different"]);
  await vi.waitFor(() => expect(root.textContent).toBe("different"));
});

it("I-20: a late old-graph read cannot enter the new graph", async () => {
  const pending = deferred<string[]>();
  const load = vi.fn().mockReturnValueOnce(pending.promise).mockResolvedValue(["new"]);
  const root = mount(load); bumpGraphEpoch();
  await vi.waitFor(() => expect(root.textContent).toBe("new"));
  pending.resolve(["old"]); await turn();
  expect(root.textContent).toBe("new");
});

it("lists that do not contain the editing block still follow save revisions", async () => {
  const load = vi.fn().mockResolvedValue(["other"]);
  const root = mount(load);
  await vi.waitFor(() => expect(root.textContent).toBe("other"));
  startEditing("task"); load.mockResolvedValue(["updated"]); flushChangeKeys();
  await vi.waitFor(() => expect(root.textContent).toBe("updated"));
});

it("embedded descendant editing retains the containing answer", () => {
  const child: BlockDto = { id: "child", raw: "TODO child", collapsed: false, children: [] };
  expect(blocksContainEdit([{ ...child, id: "root", children: [child] }], "child")).toBe(true);
  expect(blocksContainEdit([{ ...child, id: "root", children: [] }], "child")).toBe(false);
});

it.each([["replacement", true], ["transfer", true], ["replacement", false], ["transfer", false]] as const)(
  "source %s retires a held answer (after local split: %s)", async (change, localSplit) => {
  const { beginResultsChange } = await import("./document/queryResultsEpoch");
  const load = vi.fn(async () => ({ rev: "0", answer: ["task"] }));
  const root = document.createElement("div"); document.body.append(root);
  disposals.push(render(() => {
    const [answer] = createMembershipResource(() => "Target", () => "Target", load,
      (rows, id) => rows.includes(id), () => true, true);
    return <div>{answer()?.join(",")}</div>;
  }, root));
  await vi.waitFor(() => expect(root.textContent).toBe("task"));
  startEditing("task");
  load.mockResolvedValue({ rev: "0", answer: ["replacement"] });
  if (localSplit) { beginResultsChange()(); await turn(); }
  expect(root.textContent).toBe("task");
  expect(load).toHaveBeenCalledTimes(1);
  if (change === "replacement") save.instance++;
  else save.page = "Other";
  beginResultsChange()();
  await vi.waitFor(() => expect(root.textContent).toBe("replacement"));
  expect(load).toHaveBeenCalledTimes(2);
});

it("D-10: a suppressed (collapsed) guarded read is not rerun by structural result epochs", async () => {
  const { beginResultsChange } = await import("./document/queryResultsEpoch");
  const [expanded, setExpanded] = createSignal(false);
  const load = vi.fn(async (_id: string) => ({ rev: "0", answer: ["task"] }));
  const root = document.createElement("div"); document.body.append(root);
  disposals.push(render(() => {
    const [answer] = createMembershipResource(() => "Target", () => "Target", load,
      (rows, id) => rows.includes(id), expanded, true);
    return <div>{answer()?.join(",")}</div>;
  }, root));
  await vi.waitFor(() => expect(root.textContent).toBe("task"));
  for (let i = 0; i < 3; i++) { beginResultsChange()(); await turn(); }
  expect(load).toHaveBeenCalledTimes(1);
  setExpanded(true); await turn();
  beginResultsChange()(); await turn();
  expect(load).toHaveBeenCalledTimes(3);
});

it("GH #907: a precise reader reuses an unrelated epoch but never renews a coalesced stale answer's action ticket", async () => {
  const { beginResultsChange, ResultsTicket } = await import("./document/queryResultsEpoch");
  const [revision, setRevision] = createSignal(0);
  const [due, setDue] = createSignal(0n);
  const load = vi.fn(async () => ({ rev: String(due()), answer: { rows: [{ id: "task", raw: "TODO original" }] } }));
  let answer!: ReturnType<typeof createMembershipResource<string, Awaited<ReturnType<typeof load>>["answer"]>>[0];
  const root = document.createElement("div"); document.body.append(root);
  disposals.push(render(() => {
    [answer] = createMembershipResource(() => "Target", () => "Target", load,
      () => false, () => true, true, revision, { due });
    return <div>{answer()?.rows[0].raw}</div>;
  }, root));
  await turn();
  const original = answer()!;
  expect(ResultsTicket.current(original.rows[0])).toBe(true);
  beginResultsChange()(); await turn();
  expect(load).toHaveBeenCalledTimes(1);
  expect(answer()).toBe(original);
  expect(ResultsTicket.current(original.rows[0])).toBe(true);
  setDue(1n);
  beginResultsChange()(); await turn();
  expect(load).toHaveBeenCalledTimes(1);
  expect(ResultsTicket.current(original.rows[0])).toBe(false);
  setRevision(1); await turn();
  expect(load).toHaveBeenCalledTimes(2);
  expect(ResultsTicket.current(answer()!.rows[0])).toBe(true);
});
