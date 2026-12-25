import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "./interface/backend";
import { initParser } from "./text/parse";
import { ensurePageLoaded, loadedPage, readUnsavedReport, resetStore, setRaw } from "./document";
import { bindTestHost } from "./document/host/wiring.test.support";
import { endEdit, startEditing } from "./document/editorController";
import { UnsavedRecovery } from "./components/UnsavedRecovery";
import { closeUnsavedRecovery, openUnsavedRecovery } from "./unsavedRecovery";
import { current } from "./navigation";
import type { PageDto } from "./types";

// "Copy draft" copies the draft. The host names a page whose draft it holds; this window has that draft only for a
// page it opened there or typed in. A page it merely read shows the file, and the panel says no draft is here.
const page = (name: string, kind: "page" | "journal", raw: string) => ({ id: `${kind}s/${name}.md`, name, title: name, kind, pre_block: null, rev: "r1",
  blocks: [{ id: `${name}-1`, raw, collapsed: false, children: [] }] }) as PageDto & { id: string };
const unsaved = (...paths: string[]) => vi.spyOn(backend(), "pageUnsaved")
  .mockResolvedValue(paths.map(path => ({ key: path, path, recovered: true, conflict: true, failing: false })));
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
