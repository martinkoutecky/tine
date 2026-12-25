import { afterEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import type { GraphMeta } from "../types";
import { backend } from "../interface/backend";
import { setGraphMeta, setGraphTransitioning, graphTransitioning } from "../graphSession";
import { setToasts, toasts } from "../toasts";
import { setRootRecoveryOffers } from "../rootRecoveryState";

const host = vi.hoisted(() => ({ bind:vi.fn(async () => {}),thaw:vi.fn() }));
vi.mock("../document", async importOriginal => ({
  ...await importOriginal<typeof import("../document")>(),
  flushAll:vi.fn(async () => true),
  bindHost:host.bind,
  tryFreezeGraphRewrite:() => host.thaw,
}));
// A stopped session cannot be flushed by graph switching. Imported conflicts
// must be shown without trying to save them as a prerequisite to rebinding.
vi.mock("../graph", () => ({ loadGraphPath:vi.fn(async () => ({kind:"aborted"})) }));
import { loadGraphPath } from "../graph";
import { RootRecoveryNotice } from "./RootRecoveryNotice";

afterEach(() => {
  setGraphMeta(null); setRootRecoveryOffers([]); setGraphTransitioning(false);
  setToasts([]); document.body.innerHTML=""; vi.restoreAllMocks();
});

it.each([false,true])("rebinds the relaunched host and distinguishes an unwitnessed move (%s)",async uncertain => {
  host.bind.mockClear(); host.thaw.mockClear();
  const api=backend(), recover=api.recoverOrphanDrafts, discover=api.orphanDrafts;
  api.recoverOrphanDrafts=vi.fn(async () => ({error:uncertain ? "draft-recovery-moved-durability-unwitnessed: sync failed" : null,reloaded:uncertain ? {session:2,nextId:1} : null}));
  api.orphanDrafts=vi.fn(async () => []);
  setGraphMeta({root:"/new/notes"} as GraphMeta);
  setRootRecoveryOffers([{id:"old-0123456789abcdef",old_root:"/old/notes",same_graph:false}]);
  const root=document.createElement("div"); document.body.append(root);
  const dispose=render(() => <RootRecoveryNotice/>,root);
  try {
    root.querySelector("button")!.click();
    await vi.waitFor(() => expect(graphTransitioning()).toBe(false));
    expect(host.bind).toHaveBeenCalledOnce();
    expect(host.bind).toHaveBeenCalledWith({refreshLoaded:true});
    expect(root.textContent).toBe("");
    if (uncertain) {
      expect(toasts().some(toast => toast.message.includes("moved into this graph") && toast.message.includes("durability"))).toBe(true);
      expect(toasts().some(toast => toast.message.includes("Could not recover"))).toBe(false);
    } else expect(toasts().filter(toast => toast.kind === "error")).toEqual([]);
    expect(host.thaw).toHaveBeenCalledOnce();
  } finally { dispose(); api.recoverOrphanDrafts=recover; api.orphanDrafts=discover; }
});

it("offers a graph found again by its id its old things, and opens it as that graph on the way of any switch",async () => {
  host.bind.mockClear(); host.thaw.mockClear();
  const api=backend(), recover=api.recoverOrphanDrafts;
  api.recoverOrphanDrafts=vi.fn(async () => ({error:null,reloaded:null}));
  const reload=vi.fn();
  let typing="held",transition=false;
  vi.mocked(loadGraphPath).mockImplementationOnce(async () => {
    typing=host.thaw.mock.calls.length ? "free" : "held"; transition=graphTransitioning();
    return {kind:"loaded",root:"/disk/notes"};
  });
  vi.stubGlobal("location",{ ...window.location,reload });
  setGraphMeta({root:"/disk/notes"} as GraphMeta);
  setRootRecoveryOffers([{id:"old-0123456789abcdef",old_root:"/drive/notes",same_graph:true}]);
  const root=document.createElement("div"); document.body.append(root);
  const dispose=render(() => <RootRecoveryNotice/>,root);
  try {
    expect(root.textContent).toContain("of this graph from when it was at /drive/notes");
    const use=root.querySelector("button")!;
    expect(use.textContent).toBe("Use them here");
    use.click();
    await vi.waitFor(() => expect(graphTransitioning()).toBe(false));
    expect(api.recoverOrphanDrafts).toHaveBeenCalledOnce();
    expect(loadGraphPath).toHaveBeenCalledExactlyOnceWith("/disk/notes",{transitionHeld:true});
    expect([typing,transition],"the switch holds typing itself").toEqual(["free",true]);
    expect(reload,"the window goes on, with a recording that runs in it").not.toHaveBeenCalled();
    expect(host.bind,"the switch binds").not.toHaveBeenCalled();
  } finally { dispose(); api.recoverOrphanDrafts=recover; vi.unstubAllGlobals(); }
});
