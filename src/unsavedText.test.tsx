// Text a page refuses is unsaved work: everything that ends an editor's life asks about it
// (`untakenTexts`), and it stays listed until a join takes it or the user gives the copy up.
import { maybeEditorIn, type EditorDriver } from "./tests/editorDriver";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { safeClose } from "./App";
import { Block } from "./render/BlockView";
import { backend } from "./interface/backend";
import { installDiskHost } from "./diskHost.test.support";
import { bindTestHost } from "./document/host/wiring.test.support";
import { editingId, startEditing } from "./document/editorController";
import { loadSingle, resetStore } from "./document/workingSet";
import { flushAll, flushAllUnsettled, readUnsavedReport } from "./document/host/wiring";
import { reloadTine, setUpdateExitGuard } from "./update";
import { dismissToast, setToasts, toasts } from "./toasts";
import type { PageRead } from "./types";

const U = "6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f";
const swallow = (e: Event) => e.preventDefault();
beforeEach(() => window.addEventListener("error", swallow));
afterEach(() => { window.removeEventListener("error", swallow); safeClose.reset(); setToasts([]); resetStore(); vi.restoreAllMocks(); document.body.innerHTML = ""; });

async function open(raw: string, format: "md" | "org") {
  vi.spyOn(backend(), "graphBindingGeneration").mockReturnValue(11);
  let file: PageRead = { id: `pages/P.${format}`, name: "P", kind: "page", title: "P", format, pre_block: null, rev: "r0",
    blocks: [{ id: "t", raw, collapsed: false, children: [] }, { id: "n", raw: "next", collapsed: false, children: [] }] } as PageRead;
  let n = 0;
  const host = await bindTestHost();
  loadSingle(structuredClone(file));
  installDiskHost(host, { read: () => structuredClone(file), write: (_k, dto) => { file = { ...structuredClone(dto), id: file.id, rev: `w${++n}` } as PageRead; return `w${n}`; } });
  const root = document.createElement("div"); document.body.append(root);
  startEditing("t", 0);
  const dispose = render(() => <><Block id="t" /><Block id="n" /></>, root);
  const ed = maybeEditorIn(root) as EditorDriver;
  ed.focus();
  return { ed, dispose, disk: () => file.blocks[0].raw };
}
function typeText(ed: EditorDriver, from: number, text: string) {
  let at = from;
  for (const ch of text) {
    ed.select(at, at);
    try { ed.type(ch); } catch { /* the refusal is thrown to the event door */ }
    at++;
  }
}

const RAW = `Claim\nid:: ${U}`;
// A second `id::` line typed by hand: the page never takes it.
const NOTE = "\nid:: smith";
const refuse = async () => { const e = await open(RAW, "md"); typeText(e.ed, 5, NOTE); return { ...e, typed: e.ed.value() }; };

it("a close asks, names the page, and keeps the editor with its text on Go back", async () => {
  const { ed, dispose, typed } = await refuse();
  const confirm = vi.spyOn(backend(), "confirm").mockResolvedValue(false);
  try {
    expect(await safeClose.prepare()).toBe("rejected");
    expect(confirm.mock.calls[0][0]).toContain("P — Not saved");
    expect(editingId()).toBe("t");
    expect(ed.value()).toBe(typed);
    const { entries } = await readUnsavedReport();
    expect(entries.map(e => [e.name, e.state, e.path, e.page?.blocks.map(b => b.raw)])).toEqual([["P", "Not saved", "pages/P.md", [typed]]]);
  } finally { dispose(); }
});

it("a graph switch is refused and names the file", async () => {
  const { dispose } = await refuse();
  try { expect(await flushAllUnsettled(true)).toEqual({ kind: "stuck", files: ["pages/P.md"] }); } finally { dispose(); }
});

it("a reload asks as a close does", async () => {
  const { dispose } = await refuse();
  const confirm = vi.spyOn(backend(), "confirm").mockResolvedValue(false);
  setUpdateExitGuard(safeClose);
  try { await reloadTine(); expect(confirm).toHaveBeenCalledOnce(); } finally { dispose(); }
});

it("text whose surface closed still counts until its copy is dismissed", async () => {
  const { dispose, typed } = await refuse();
  dispose();
  const kept = toasts().filter(t => t.copyText === typed);
  expect(kept).toHaveLength(1);
  expect(await flushAll()).toBe(false);
  dismissToast(kept[0].id);
  expect(await flushAll()).toBe(true);
  expect((await readUnsavedReport()).entries).toEqual([]);
});

it("text the page takes after a refusal is no longer unsaved", async () => {
  const { ed, dispose, disk } = await refuse();
  const confirm = vi.spyOn(backend(), "confirm").mockResolvedValue(false);
  try {
    ed.input("Claim\nplain");
    expect(await safeClose.prepare()).toBe("accepted");
    expect(confirm).not.toHaveBeenCalled();
    expect(disk()).toBe(`Claim\nplain\nid:: ${U}`);
  } finally { dispose(); }
});
