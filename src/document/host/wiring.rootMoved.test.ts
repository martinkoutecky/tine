import { afterEach, expect, it, vi } from "vitest";
import { createComputed, createRoot } from "solid-js";
import { resetStore, setRaw } from "../index";
import { backend } from "../../interface/backend";
import { startEditing } from "../editorController";
import { loadRoutedPage } from "../workingSet";
import { bindTestHost } from "./wiring.test.support";
import { setToasts, toasts } from "../../toasts";

/** Settles when a toast matching `wanted` is shown; the test timeout catches one that never is. */
const toast = (wanted: (t: ReturnType<typeof toasts>[number]) => boolean) => new Promise<void>(resolve => createRoot(dispose =>
  createComputed(() => { if (toasts().some(wanted)) { resolve(); queueMicrotask(dispose); } })));

afterEach(() => { resetStore(); setToasts([]); vi.restoreAllMocks(); });
it("a detached-root save shows the sticky kept-edits and reopen instruction",async () => {
  resetStore(); setToasts([]);
  loadRoutedPage({ name:"P",kind:"page",title:"P",id:"pages/P.md",rev:"r",pre_block:null,blocks:[{ id:"p",raw:"before",collapsed:false,children:[] }] });
  const host = await bindTestHost();
  const pageSubmit = backend().pageSubmit.bind(backend());
  const submit = vi.spyOn(backend(),"pageSubmit");
  const submitted = new Promise<void>(resolve => submit.mockImplementation((...args) => { resolve(); return pageSubmit(...args); }));
  setRaw("p","after",{ timetracking:false });
  startEditing("p");
  await submitted;
  expect(submit).toHaveBeenCalledOnce();
  host.notice("pages/P.md",{ saveError:true,operation:"GraphRootMoved" });
  await toast(t=> !!t.sticky && t.message.includes("moved, replaced or disconnected") && t.message.includes("kept on this device") && t.message.includes("reopen"));
  host.notice("pages/P.md",{ saveError:true,operation:"GraphRootMoved",draftError:true });
  await toast(t=>t.message.includes("recovery copy could not be written"));
  expect(toasts().some(t=>t.message.includes("Close this window"))).toBe(false);
});
