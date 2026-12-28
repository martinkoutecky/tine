// The notice for blocks that another program changed and the user too, over the rendered page.
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import { initParser } from "../text/parse";
import { resetStore } from "../document";
import { doc } from "../document/model";
import { loadSingle } from "../document/workingSet";
import { editingId, endEdit, startEditing } from "../document/editorController";
import type { PageDto, PageRead } from "../types";
import { PageView } from "../render/Page";
import { mainPaneRouter, resetTabsToJournals } from "../navigation/router";
import { bindTestHost } from "../document/host/wiring.test.support";
import { openAsLoaded } from "../components/hostConflict.test.support";
import { Toasts } from "../components/Toasts";
import { setToasts } from "../toasts";
import { fromRow } from "../names";
import { bothVersions } from "../modeHooks";
import "./bothVersions";

beforeAll(async () => { await initParser(); });
let dispose = () => {};
afterEach(() => {
  dispose(); vi.restoreAllMocks(); setToasts([]);
  endEdit("blur"); resetStore(); document.body.innerHTML = ""; resetTabsToJournals();
});
const raws = ["other", "call Ann **today**", "call Ann tonight", "rent", "rent due"];

async function page() {
  const dto: PageDto = { name: "Day", kind: "page", title: "Day", pre_block: null, format: "md",
    blocks: raws.map((raw, i) => ({ id: `b${i}`, raw, collapsed: false, children: [] })) };
  loadSingle(structuredClone(dto));
  vi.spyOn(backend(), "getPage").mockResolvedValue(dto as PageRead);
  vi.spyOn(backend(), "resolvePage").mockResolvedValue({ kind: "absent", id: "pages/Day.md" });
  openAsLoaded(await bindTestHost());
  mainPaneRouter.openPageTarget(fromRow({ name: "Day", pageKind: "page" }), { inPlace: true });
  const root = document.createElement("div");
  document.body.appendChild(root);
  dispose = render(() => <><PageView /><Toasts /></>, root);
  await vi.waitFor(() => expect(root.querySelector('[data-block-id="b0"]')).not.toBeNull());
  return root;
}
const notices = (root: Element) => [...root.querySelectorAll('[role="status"] .toast')];
const button = (root: Element, named: string) => root.querySelector<HTMLButtonElement>(`.toast .${named}`)!;

it("names the block that stands twice, leads to it, and stays until it is closed", async () => {
  const root = await page();
  startEditing("b0", 2);
  await vi.waitFor(() => expect(document.activeElement?.closest('[data-block-id="b0"]')).not.toBeNull());
  const focused = document.activeElement;
  bothVersions!("Day", ["b1"]);
  expect(notices(root)).toHaveLength(1);
  expect(notices(root)[0].querySelector(".toast-msg")!.textContent).toBe("Another program changed “call Ann today” too.");
  // It takes neither the focus nor the open block.
  expect([document.activeElement, editingId()]).toEqual([focused, "b0"]);

  // A button of the page: a click, a tap and Enter all press it.
  expect(button(root, "toast-action").tagName).toBe("BUTTON");
  button(root, "toast-action").click();
  await vi.waitFor(() => expect(editingId()).toBe("b1"));
  expect(notices(root)).toHaveLength(1);

  button(root, "toast-close").click();
  expect(notices(root)).toHaveLength(0);
  expect(raws.map((_, i) => doc.byId[`b${i}`].raw)).toEqual(raws);
});

it("one notice for a page, the newest in place of the last, leads to each of its blocks in turn", async () => {
  const root = await page();
  bothVersions!("Day", ["b0"]);
  bothVersions!("Day", ["b1", "b3"]);
  expect(notices(root)).toHaveLength(1);
  expect(notices(root)[0].textContent).toContain("Another program changed 2 blocks that you changed too.");
  for (const id of ["b1", "b3", "b1"]) {
    button(root, "toast-action").click();
    await vi.waitFor(() => expect(editingId()).toBe(id));
  }
});
