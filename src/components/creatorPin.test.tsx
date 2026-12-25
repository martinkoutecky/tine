import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import { CreatePageRefusal, flushPage, loadedPage, resetStore, setRaw } from "../document";
import { loadSingle } from "../document/workingSet";
import { closeSwitcher, openSwitcher } from "../ui";
import type { PageDto, PageRead } from "../types";
import { QuickSwitcher } from "../references/view/QuickSwitcher";
import { materializeQueryWorkspace } from "../query/QueryWorkspace";
import { setToasts, toasts } from "../toasts";
import { STALE_VERSION } from "../document/host/protocol";
import { bindTestHost } from "../document/host/wiring.test.support";
import { bindFileHost } from "./fileHost.test.support";

afterEach(() => {
  closeSwitcher();
  resetStore();
  setToasts([]);
  vi.restoreAllMocks();
  document.body.innerHTML = "";
});

describe("creators that save outside the document engine", () => {
  it("does not call a local workspace refusal a disk conflict", async () => {
    const input = { title: "Saved query", sourceKind: "dsl" as const, source: "(todo TODO)", presentation: "list" as const, routeId: "query-pin" };
    const deps = {
      serializeDsl: async (source: string) => ({ query: `{{query ${source}}}`, properties: [] }),
      resolvePage: async () => ({ kind: "absent" as const, id: "pages/Saved query.md" }),
      createPage: async () => { throw new CreatePageRefusal("page-dirty"); },
      runGraphSearch: async () => ({ rev: "0", answer: { hits: [], diagnostics: [], explanation: { branches: [{ description: "ok", children: [] }] }, has_more: { pages: false, blocks: false }, cancelled: false } }),
    };
    const result = await materializeQueryWorkspace(input, deps);
    expect(result.ok).toBe(false);
    if (!result.ok) expect(result.kind).toBe("error");
  });

  it("does not show a create error when the graph switches during a QuickSwitcher save", async () => {
    setToasts([]);
    await bindTestHost();
    vi.spyOn(backend(), "runGraphSearch").mockResolvedValue({ rev: "0", answer: { hits: [], diagnostics: [], explanation: { branches: [] }, has_more: { pages: false, blocks: false }, cancelled: false } });
    // The old graph's Create request is refused after the switch.
    let finish!: () => void;
    const save = vi.spyOn(backend(), "createWrittenPage").mockImplementation(() =>
      new Promise((_resolve, reject) => { finish = () => reject(new Error("Graph binding changed")); }));
    const root = document.createElement("div"); document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    openSwitcher();
    const input = document.querySelector<HTMLInputElement>(".switcher-input")!;
    input.value = "Switching";
    input.dispatchEvent(new InputEvent("input", { bubbles: true }));
    await vi.waitFor(() => expect(document.body.textContent).toContain("Create page: Switching"));
    const create = [...document.querySelectorAll<HTMLElement>('.switcher-row[role="option"]')]
      .find((row) => row.textContent?.includes("Create page:"))!;
    create.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true }));
    await vi.waitFor(() => expect(save).toHaveBeenCalledTimes(1));
    resetStore();
    finish();
    await vi.waitFor(() => expect(toasts().some((toast) => toast.message.includes("graph changed"))).toBe(true));
    expect(toasts().filter((toast) => toast.kind === "error")).toEqual([]);
    dispose();
  });

  it("QuickSwitcher creates an empty page file; the next loaded edit saves on its created version", async () => {
    resetStore();
    const path = "pages/Created through switcher.md";
    const fh = await bindFileHost(() => "edited-rev");
    const performCreate = backend().createWrittenPage.bind(backend());
    const createFile = vi.spyOn(backend(), "createWrittenPage").mockImplementation(async (name) => {
      const page = await performCreate(name);
      // The preview read has no disk revision. Give the file host the
      // baseline that a native read of the created bytes would have.
      fh.files.set(page.id, { dto: page, rev: "created-rev" });
      return page;
    });
    vi.spyOn(backend(), "runGraphSearch").mockResolvedValue({ rev: "0", answer: { hits: [], diagnostics: [], explanation: { branches: [] }, has_more: { pages: false, blocks: false }, cancelled: false } });
    const root = document.createElement("div"); document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    try {
      openSwitcher();
      const input = document.querySelector<HTMLInputElement>(".switcher-input")!;
      input.value = "Created through switcher";
      input.dispatchEvent(new InputEvent("input", { bubbles: true }));
      await vi.waitFor(() => expect(document.body.textContent).toContain("Create page: Created through switcher"));
      const create = [...document.querySelectorAll<HTMLElement>('.switcher-row[role="option"]')]
        .find((row) => row.textContent?.includes("Create page:"))!;
      create.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true }));
      await vi.waitFor(() => expect(fh.files.has(path)).toBe(true));
      expect(createFile).toHaveBeenCalledWith("Created through switcher");
      expect(fh.submit).not.toHaveBeenCalled();
      const file = fh.files.get(path)!;
      const loaded: PageRead = { ...file.dto, id: path, rev: file.rev };
      expect(loaded.blocks.map((b) => b.raw)).toEqual([""]);
      loadSingle(loaded);
      setRaw(loadedPage(loaded.name)!.roots[0], "first content");
      await vi.waitFor(() => expect(fh.versions.has(path)).toBe(true));
      const createdVersion = fh.versions.get(path)!;
      expect(await flushPage(loaded.name)).toBe(true);
      expect(fh.submit.mock.calls.at(-1)?.[4]).toBe(createdVersion);
      expect(fh.files.get(path)!.dto.blocks.map((b) => b.raw)).toEqual(["first content"]);
    } finally { dispose(); }
  });

  it("QueryWorkspace materializes one query block; a later loaded edit uses the materialized revision", async () => {
    resetStore();
    const path = "pages/Saved query.md";
    const fh = await bindFileHost(() => "query-edited-rev");
    const createPage = vi.fn(async (page: PageDto) => {
      fh.files.set(path, { dto: structuredClone(page), rev: "query-created-rev" });
      return "query-created-rev";
    });
    const result = await materializeQueryWorkspace({
      title: "Saved query", sourceKind: "dsl", source: "(todo TODO)", presentation: "list", routeId: "query-pin",
    }, {
      serializeDsl: async (source) => ({ query: `{{query ${source}}}`, properties: [] }),
      resolvePage: async () => ({ kind: "absent", id: path }),
      createPage,
      runGraphSearch: async () => ({ rev: "0", answer: { hits: [], diagnostics: [], explanation: { branches: [{ description: "ok", children: [] }] }, has_more: { pages: false, blocks: false }, cancelled: false } }),
    });
    expect(result.ok).toBe(true);
    expect(fh.files.get(path)!.dto.blocks.map((b) => b.raw)).toEqual(["{{query (todo TODO)}}"]);
    const loaded: PageRead = { ...fh.files.get(path)!.dto, id: path, rev: fh.files.get(path)!.rev };
    loadSingle(loaded);
    setRaw(loadedPage(loaded.name)!.roots[0], "{{query (todo NOW)}}");
    // The edit opens the materialized file; the host mails the version it is at.
    await vi.waitFor(() => expect(fh.versions.has(path)).toBe(true));
    const opened = fh.versions.get(path)!;
    expect(await flushPage(loaded.name)).toBe(true);
    // Authored on the materialized file's revision, so the Open granted its
    // version: an ordinary save, not a stale (conflicting) one.
    const last = fh.submit.mock.calls.at(-1)!;
    expect(last[4]).not.toBe(STALE_VERSION);
    expect(last[4]).toBe(opened);
    expect(last[3].blocks.map((b) => b.raw)).toEqual(["{{query (todo NOW)}}"]);
    expect(fh.files.get(path)!.rev).toBe("query-edited-rev");
  });
});
