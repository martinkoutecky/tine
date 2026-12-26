import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "./interface/backend";
import { initParser } from "./text/parse";
import { ensurePageLoaded, loadedPage, readUnsavedReport, resetStore, setRaw } from "./document";
import { bindTestHost, mailPage } from "./document/host/wiring.test.support";
import { endEdit, startEditing } from "./document/editorController";
import { UnsavedRecovery } from "./components/UnsavedRecovery";
import { closeUnsavedRecovery, openUnsavedRecovery } from "./unsavedRecovery";
import { current } from "./navigation";
import type { PageDto as HostPageDto } from "./interface/ipc.gen";
import type { PageDto } from "./types";

// "Copy draft" copies the draft. The host names a page whose draft it holds; this window has that draft only for a
// page it opened there or typed in. A page it merely read shows the file, and the panel says no draft is here.
const page = (name: string, kind: "page" | "journal", raw: string) => ({ id: `${kind}s/${name}.md`, name, title: name, kind, pre_block: null, rev: "r1",
  blocks: [{ id: `${name}-1`, raw, collapsed: false, children: [] }] }) as PageDto & { id: string };
const unsaved = (...paths: string[]) => vi.spyOn(backend(), "pageUnsaved")
  .mockResolvedValue(paths.map(path => ({ key: path, path, recovered: true, conflict: true, failing: false, page: null })));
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
  const list = vi.spyOn(backend(), "pageUnsaved").mockResolvedValue([{ key: path, path, recovered: true, conflict: true, failing: false, page: dto }]);
  const host = await bindTestHost();
  vi.spyOn(backend(), "pageOpen").mockImplementation(async (session, id) => {
    setTimeout(() => host.deliver({ session, key: path, answer: { id, version: 4, took: false, outcome: { kind: "applied" } },
      page: mailPage(4, dto, { conflict: true, risk: true, disk: { kind: "no-file" } }) }), 0);
    return { key: path, path, baselineEntry: false };
  });
  const answer = async (session: number, id: number, text: PageDto | null) => {
    list.mockResolvedValue([]);
    setTimeout(() => host.deliver({ session, key: path, answer: { id, version: 5, took: keep, outcome: { kind: "applied" } }, page: mailPage(5, text) }), 0);
    return null;
  };
  const submit = vi.spyOn(backend(), "pageSubmit").mockImplementation((session, id) => answer(session, id, dto));
  const discard = vi.spyOn(backend(), "pageDiscard").mockImplementation((session, id) => answer(session, id, null));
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
  expect([submit.mock.calls.length, discard.mock.calls.length]).toEqual(keep ? [1, 0] : [0, 1]);
  if (keep) expect(submit.mock.calls[0][3].blocks[0].raw).toBe("first text");
});
