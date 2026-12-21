import { afterEach, expect, it, vi } from "vitest";
import { backend } from "./interface/backend";
import { captureBinding, invalidateBinding } from "./binding";
import { bumpGraphEpoch, graphEpoch, graphMeta, setGraphMeta } from "./graphSession";
import { applyGraphConfigChange, changeJournalTitleFormat } from "./graph";
import { setToasts, toasts } from "./toasts";
import type { JournalTitleSetting } from "./interface/ipc.gen";

afterEach(() => { setGraphMeta(null); setToasts([]); vi.restoreAllMocks(); });

it("does not publish an old graph's journal migration completion into the new graph", async () => {
  const loaded = await backend().loadGraph("");
  if (loaded.kind === "focused_existing") throw new Error("no graph metadata");
  setGraphMeta({ ...loaded.meta, root: "/old", journal_page_title_format: "Old" });
  let finish!: (setting: JournalTitleSetting) => void;
  vi.spyOn(backend(), "setJournalTitleFormat").mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
  const pending = changeJournalTitleFormat("Changed");
  expect(graphMeta()?.journal_page_title_format).toBe("Old");
  setGraphMeta({ ...loaded.meta, root: "/new", journal_page_title_format: "New", journal_config_diagnostics: ["new graph note"] });
  const before = graphEpoch();
  finish({ journal_page_title_format: "Changed", journal_title_format_refusal: null, journal_config_diagnostics: ["old graph note"] });
  await pending;
  expect(graphEpoch()).toBe(before);
  expect(graphMeta()?.journal_config_diagnostics).toEqual(["new graph note"]);
});

it("does not roll back a newer same-value journal format request", async () => {
  const loaded = await backend().loadGraph("");
  if (loaded.kind === "focused_existing") throw new Error("no graph metadata");
  setGraphMeta({ ...loaded.meta, root: "/graph", journal_page_title_format: "F" });
  let fail!: (reason: Error) => void;
  vi.spyOn(backend(), "setJournalTitleFormat")
    .mockImplementationOnce(() => new Promise((_, reject) => { fail = reject; }))
    .mockImplementation(async (format) => ({
      journal_page_title_format: format, journal_title_format_refusal: null, journal_config_diagnostics: [],
    }));
  const oldest = changeJournalTitleFormat("X");
  await changeJournalTitleFormat("F");
  await changeJournalTitleFormat("X");
  fail(new Error("old write failed"));
  await oldest;
  expect(graphMeta()?.journal_page_title_format).toBe("X");
  expect(toasts()).toContainEqual(expect.objectContaining({
    kind: "error", message: expect.stringContaining("old write failed"),
  }));
});

it("keeps a config publication received while the journal format reply is pending", async () => {
  const loaded = await backend().loadGraph("");
  if (loaded.kind !== "loaded") throw new Error("expected a loaded graph");
  setGraphMeta(loaded.meta);
  let finish!: (setting: JournalTitleSetting) => void;
  vi.spyOn(backend(), "setJournalTitleFormat").mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
  const pending = changeJournalTitleFormat("yyyy-MM-dd");
  applyGraphConfigChange({
    binding_generation: captureBinding().backendGeneration,
    meta: { ...loaded.meta, journal_page_title_format: "dd.MM.yyyy" },
  });
  finish({
    journal_page_title_format: "yyyy-MM-dd", journal_title_format_refusal: null, journal_config_diagnostics: [],
  });
  await pending;
  expect(graphMeta()?.journal_page_title_format).toBe("dd.MM.yyyy");
});

it("does not roll back a journal format request after graph A is reopened", async () => {
  const loaded = await backend().loadGraph("");
  if (loaded.kind === "focused_existing") throw new Error("no graph metadata");
  setGraphMeta({ ...loaded.meta, root: "/graph-a", journal_page_title_format: "F" });
  let fail!: (reason: Error) => void;
  vi.spyOn(backend(), "setJournalTitleFormat").mockImplementationOnce(() => new Promise((_, reject) => { fail = reject; }));
  const pending = changeJournalTitleFormat("X");
  invalidateBinding();
  setGraphMeta({ ...loaded.meta, root: "/graph-b", journal_page_title_format: "B" });
  bumpGraphEpoch();
  setGraphMeta({ ...loaded.meta, root: "/graph-a", journal_page_title_format: "X" });
  bumpGraphEpoch();
  fail(new Error("old graph write failed"));
  await pending;
  expect(graphMeta()?.journal_page_title_format).toBe("X");
  expect(toasts()).toContainEqual(expect.objectContaining({
    kind: "error", message: expect.stringContaining("old graph write failed"),
  }));
});
