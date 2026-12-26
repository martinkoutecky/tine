import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "./interface/backend";
import { initParser } from "./text/parse";
import { ensurePageLoaded, isConflicted, loadedPage, readUnsavedReport, resetStore, setRaw } from "./document";
import { bindTestHost, mailPage } from "./document/host/wiring.test.support";
import { endEdit, startEditing } from "./document/editorController";
import { UnsavedRecovery } from "./components/UnsavedRecovery";
import { closeUnsavedRecovery, openUnsavedRecovery } from "./unsavedRecovery";
import { current } from "./navigation";
import * as toasts from "./toasts";
import type { PageDto as HostPageDto } from "./interface/ipc.gen";
import type { PageDto } from "./types";

// "Copy draft" copies the draft. The host names a page whose draft it holds; this window has that draft only for a
// page it opened there or typed in. A page it merely read shows the file, and the panel says no draft is here.
const page = (name: string, kind: "page" | "journal", raw: string) => ({ id: `${kind}s/${name}.md`, name, title: name, kind, pre_block: null, rev: "r1",
  blocks: [{ id: `${name}-1`, raw, collapsed: false, children: [] }] }) as PageDto & { id: string };
const unsaved = (...paths: string[]) => vi.spyOn(backend(), "pageUnsaved")
  .mockResolvedValue(paths.map(path => ({ key: path, path, version: 1, recovered: true, conflict: true, failing: false, page: null })));
let dispose: (() => void) | undefined;
beforeAll(() => initParser());
beforeEach(async () => { await bindTestHost(); });
afterEach(() => { endEdit("graph-switch"); closeUnsavedRecovery(); dispose?.(); vi.restoreAllMocks(); resetStore(); document.body.replaceChildren(); });

it.each(["page", "journal"] as const)("a %s this window only read is named without a draft, and still opens", async (kind) => {
  ensurePageLoaded(page("Read", kind, "text of the file"));
  unsaved(`${kind}s/Read.md`);
  openUnsavedRecovery();
  const root = document.body.appendChild(document.createElement("div"));
  dispose = render(() => <UnsavedRecovery />, root);
  await vi.waitFor(() => expect(document.querySelector("h3")?.textContent).toBe("Read — Conflict"));
  expect(document.body.textContent).toContain("No page draft is available in this window");
  expect(document.body.textContent).not.toContain("text of the file");
  expect([...document.querySelectorAll("button")].map(b => b.textContent)).not.toContain("Copy draft");
  document.querySelector<HTMLButtonElement>(".unsaved-recovery-entry button")!.click();
  expect(current().route()).toMatchObject({ kind: "page", name: "Read", pageKind: kind });
});

it("a page typed in here keeps its draft in the list, also after its editor closed", async () => {
  ensurePageLoaded(page("Typed", "page", "text of the file"));
  startEditing(loadedPage("Typed")!.roots[0], 0);
  setRaw(loadedPage("Typed")!.roots[0], "typed draft");
  unsaved("pages/Typed.md");
  const drafts = async () => (await readUnsavedReport()).entries.map(({ page: draft }) => draft?.blocks[0].raw);
  expect(await drafts()).toEqual(["typed draft"]);
  endEdit("blur");
  expect(await drafts()).toEqual(["typed draft"]);
});

it.each([true, false])("a text whose page has no file is named, and is kept as that page or thrown away (keep: %s)", async (keep) => {
  const path = "pages/New.md", dto = page("New", "page", "first text") as PageDto & HostPageDto;
  const list = vi.spyOn(backend(), "pageUnsaved").mockResolvedValue([{ key: path, path, version: 4, recovered: true, conflict: true, failing: false, page: dto }]);
  const host = await bindTestHost();
  const discard = vi.spyOn(backend(), "pageDiscard").mockImplementation(async (session, id) => {
    list.mockResolvedValue([]);
    setTimeout(() => host.deliver({ session, key: path, answer: { id, version: 5, took: keep, outcome: { kind: "applied" } }, page: mailPage(5, keep ? dto : null) }), 0);
    return null;
  });
  const confirm = vi.spyOn(backend(), "confirm").mockResolvedValueOnce(false).mockResolvedValue(true);
  openUnsavedRecovery();
  const root = document.body.appendChild(document.createElement("div"));
  dispose = render(() => <UnsavedRecovery />, root);
  await vi.waitFor(() => expect(document.querySelector("h3")?.textContent).toBe("New — Has no file"));
  expect(document.querySelector("pre")?.textContent).toBe("- first text");
  const button = (label: string) => [...document.querySelectorAll<HTMLButtonElement>(".unsaved-recovery-entry button")].find((b) => b.textContent === label)!;
  if (keep) button("Keep as page").click();
  else {
    // Declined once: nothing is given up.
    button("Throw away").click();
    await vi.waitFor(() => { expect(confirm).toHaveBeenCalledOnce(); expect(button("Throw away").disabled).toBe(false); });
    expect(discard).not.toHaveBeenCalled();
    button("Throw away").click();
  }
  await vi.waitFor(() => expect(document.querySelector("h3")).toBeNull());
  expect(discard.mock.calls.map((call) => call.slice(2))).toEqual([[path, 4, keep]]);
});

// The answer is for the listed file, not for the page this window has under that name.
it.each(["Keep as page", "Throw away"])("of two files with one name, %s is for the one without a file, and each shows its own text", async (label) => {
  const org = { ...page("X", "page", "theirs"), id: "pages/X.org" } as PageDto & HostPageDto & { id: string };
  const mine = { ...org, blocks: [{ id: "X-1", raw: "text of the org file", collapsed: false, children: [] }] } as unknown as typeof org;
  const waiting = page("X", "page", "first text") as PageDto & HostPageDto;
  const common = { recovered: true, conflict: true, failing: false };
  vi.spyOn(backend(), "pageUnsaved").mockResolvedValue([
    { key: "pages/X.md", path: "pages/X.md", version: 3, page: waiting, ...common },
    { key: "pages/X.org", path: "pages/X.org", version: 7, page: null, ...common }]);
  const host = await bindTestHost();
  vi.spyOn(backend(), "pageOpen").mockImplementation(async (session, id) => {
    setTimeout(() => host.deliver({ session, key: "pages/X.org", answer: { id, version: 7, took: false, outcome: { kind: "applied" } },
      page: mailPage(7, mine, { conflict: true, risk: true, disk: { kind: "file", rev: "theirs" } }) }), 0);
    return { key: "pages/X.org", path: "pages/X.org", baselineEntry: false };
  });
  const submit = vi.spyOn(backend(), "pageSubmit"), discard = vi.spyOn(backend(), "pageDiscard");
  vi.spyOn(backend(), "confirm").mockResolvedValue(true);
  ensurePageLoaded(org);
  startEditing(loadedPage("X")!.roots[0], 0);
  await vi.waitFor(() => expect(isConflicted("X")).toBe(true));
  endEdit("blur");
  openUnsavedRecovery();
  dispose = render(() => <UnsavedRecovery />, document.body.appendChild(document.createElement("div")));
  await vi.waitFor(() => expect([...document.querySelectorAll("h3")].map((h) => h.textContent)).toEqual(["X — Has no file", "X — Conflict"]));
  expect([...document.querySelectorAll("pre")].map((pre) => pre.textContent)).toEqual(["- first text", "- text of the org file"]);
  [...document.querySelectorAll<HTMLButtonElement>(".unsaved-recovery-entry button")].find((b) => b.textContent === label)!.click();
  await vi.waitFor(() => expect(submit.mock.calls.length + discard.mock.calls.length).toBe(1));
  expect(discard.mock.calls[0]?.slice(2)).toEqual(["pages/X.md", 3, label === "Keep as page"]);
});

it("an answer that no longer fits what the list shows changes nothing, and the list shows how it is now", async () => {
  const path = "pages/New.md";
  const listed = (raw: string, version: number) => ({ key: path, path, version, recovered: true, conflict: true, failing: false, page: page("New", "page", raw) as PageDto & HostPageDto });
  const list = vi.spyOn(backend(), "pageUnsaved").mockResolvedValue([listed("first text", 4)]);
  const host = await bindTestHost(), toast = vi.spyOn(toasts, "pushToast");
  // Another file has the name: refused at once, and said.
  const discard = vi.spyOn(backend(), "pageDiscard").mockResolvedValueOnce({ reason: "twin", existing: "pages/New.org" });
  discard.mockImplementation(async (session, id) => {
    list.mockResolvedValue([listed("newer text", 5)]);
    setTimeout(() => host.deliver({ session, key: path, answer: { id, version: 5, took: false, outcome: { kind: "refused", reason: "stale" } }, page: null }), 0);
    return null;
  });
  openUnsavedRecovery();
  dispose = render(() => <UnsavedRecovery />, document.body.appendChild(document.createElement("div")));
  await vi.waitFor(() => expect(document.querySelector("pre")?.textContent).toBe("- first text"));
  const keep = () => [...document.querySelectorAll<HTMLButtonElement>(".unsaved-recovery-entry button")].find((b) => b.textContent === "Keep as page")!;
  keep().click();
  await vi.waitFor(() => { expect(toast).toHaveBeenCalledOnce(); expect(keep().disabled).toBe(false); });
  expect(JSON.stringify(toast.mock.calls[0][0])).toContain("New.org");
  expect(document.querySelector("pre")?.textContent).toBe("- first text");
  keep().click();
  await vi.waitFor(() => expect(document.querySelector("pre")?.textContent).toBe("- newer text"));
  expect(discard).toHaveBeenCalledTimes(2);
});
