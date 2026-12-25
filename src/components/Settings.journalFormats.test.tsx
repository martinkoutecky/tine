import { flushChangeKeys } from "../changeKeys";
import { afterEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { Settings } from "../settings/Settings";
import { closeSettings, openSettings } from "../ui";
import { bumpGraphEpoch, graphMeta, setGraphMeta } from "../graphSession";
import { applyChangeSummary } from "../changeSummary";
import { applyConfigDerivedState } from "../graph";
import { backend } from "../interface/backend";
import { applyTemplateVars } from "../editor/templateVars";
import { mockBackend } from "../backends/mock";
import { setToasts, toasts } from "../toasts";
import { type GraphMeta } from "../types";
import golden from "../../tests/fixtures/og-journal-formats.json";

afterEach(() => { closeSettings(); setGraphMeta(null); vi.restoreAllMocks(); vi.useRealTimers(); document.body.innerHTML = ""; });

it.each([
  ["MM-dd", "[[Nov 2nd, 2026]]"],
  ["yyyy-MM", "[[Nov 2nd, 2026]]"],
  ["yyyy-MM-dd", "[[2026-11-02]]"],
])("inserts template journal links with the effective title for %s", async (format, link) => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 10, 2, 12));
  const graph = mockBackend({ files: {
    "logseq/config.edn": `{:journal/page-title-format "${format}"}`,
  } });
  const loaded = await graph.loadGraph("");
  if (loaded.kind !== "loaded") throw new Error("expected a loaded graph");
  try {
    applyConfigDerivedState(loaded.meta, null);
    expect(applyTemplateVars("<% today %>")).toBe(link);
  } finally { setToasts([]); }
});

it.each([
  [':journal/page-title-format "MM-dd"', "has no year"],
  [':journal/page-title-format "yy-MM-dd"', "has only a two-digit year"],
  [':date-formatter "dd.MM.yy"', "has only a two-digit year"],
  [':journal/page-title-format "yyyy-MM"', "is missing a month or a day of the month"],
  [':journal/page-title-format "yyyy"', "is missing a month or a day of the month"],
  [':journal/page-title-format "yyyy-Md"', "its titles do not name one day"],
  [':date-formatter "yyyyMdd"', "its titles do not name one day"],
])("shows the fallback reason once for %s beside the journal title picker", async (source, reason) => {
  const graph = mockBackend({ files: {
    "logseq/config.edn": `{${source}}`,
  } });
  const loaded = await graph.loadGraph("");
  if (loaded.kind !== "loaded") throw new Error("expected a loaded graph");
  setToasts([]);
  applyConfigDerivedState(loaded.meta, null);
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <Settings />, root);
  try {
    openSettings("journals");
    const text = `${reason}. Tine is using MMM do, yyyy.`;
    const warning = () => toasts().filter((toast) => toast.message.includes(text));
    const status = () => [...document.querySelectorAll('[role="status"]')].filter((node) => node.textContent?.includes(text));
    await vi.waitFor(() => expect(status()).toHaveLength(1));
    const select = status()[0].closest(".settings-field")?.querySelector("select");
    expect(select?.value).toBe("MMM do, yyyy");
    expect(warning()).toHaveLength(1);
    applyConfigDerivedState({ ...loaded.meta }, graphMeta());
    expect(warning()).toHaveLength(1);
    applyConfigDerivedState({
      ...loaded.meta, journal_page_title_format: "yyyy-MM-dd", journal_title_format_refusal: null,
    }, graphMeta());
    expect(status()).toHaveLength(0);
    expect(warning()).toHaveLength(0);
  } finally { dispose(); setToasts([]); }
});

it("GX4: the sections-page note follows marker changes, full and gaps while unrelated saves do not locate again", async () => {
  bumpGraphEpoch(); let rev = 0;
  const publish = (props: Record<string, string[]> = {}, full = false) => {
    applyChangeSummary({ rev: String(++rev), full, pages: [], blocks: [], linksTo: [], props, inventoryChanged: false });
    flushChangeKeys(true);
  };
  publish();
  const read = vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: { anchor: "page", pages: [], diagnostics: [], report: { ran: [], ignored: [], supported: true }, total: 0, exceeded: false } });
  setGraphMeta({ root: "/fixture", journal_config_diagnostics: [] } as unknown as GraphMeta);
  const root = document.createElement("div"); document.body.append(root);
  const dispose = render(() => <Settings />, root);
  try {
    openSettings("journals");
    await vi.waitFor(() => expect(read).toHaveBeenCalled()); read.mockClear();
    publish({ unrelated: ["icon"] }); await new Promise(resolve => setTimeout(resolve, 0));
    expect(read).not.toHaveBeenCalled();
    for (const reason of ["marker", "full", "gap"]) {
      if (reason === "gap") rev += 2;
      publish(reason === "marker" ? { sections: ["tine/journal-sections"] } : {}, reason === "full");
      await vi.waitFor(() => expect(read).toHaveBeenCalled()); read.mockClear();
    }
  } finally { dispose(); }
});

it("shows backend journal pattern notes by the format picker and follows fresh config snapshots", async () => {
  const notes = [
    ":journal/page-title-format uses unsupported week numbers ww",
    ":journal/file-name-format keeps quoted text 'w'",
  ];
  setGraphMeta({ root: "/fixture", journal_page_title_format: "yyyy-ww", journal_config_diagnostics: notes } as GraphMeta);
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <Settings />, root);
  try {
    openSettings("journals");
    await new Promise(resolve => setTimeout(resolve, 0));
    const statuses = () => [...document.querySelectorAll('[role="status"]')].map(n => n.textContent);
    for (const note of notes) expect(statuses().some(text => text?.includes(note))).toBe(true);
    const field = document.querySelector(".config-diagnostic")!.closest(".settings-field");
    expect(field?.querySelector("select")).toBeTruthy();
    applyConfigDerivedState({ ...graphMeta()!, journal_page_title_format: "yyyy-MM-dd", journal_config_diagnostics: [notes[1]] }, graphMeta());
    await new Promise(resolve => setTimeout(resolve, 0));
    expect(statuses().some(text => text?.includes(notes[0]))).toBe(false);
    expect(statuses().some(text => text?.includes(notes[1]))).toBe(true);
    applyConfigDerivedState({ ...graphMeta()!, journal_config_diagnostics: [] }, graphMeta());
    await new Promise(resolve => setTimeout(resolve, 0));
    expect(document.querySelector(".config-diagnostic")).toBeNull();
  } finally { dispose(); }
});

it("offers the OG built-ins with the current custom format first and writes a selected pattern", async () => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2024, 0, 5));
  const saved = vi.spyOn(backend(), "setJournalTitleFormat").mockResolvedValue({
    journal_page_title_format: "E, yyyy/MM/dd", journal_title_format_refusal: null, journal_config_diagnostics: [],
  });
  setGraphMeta({ root: "/fixture", journal_page_title_format: "EE, yyyy-MM-dd", journal_config_diagnostics: ["old pattern note"] } as GraphMeta);
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <Settings />, root);
  openSettings("journals");
  await new Promise(resolve => setTimeout(resolve, 0));
  const select = [...document.querySelectorAll<HTMLSelectElement>("select")].find(s => s.value === "EE, yyyy-MM-dd")!;
  expect(select).toBeDefined();
  expect([...select.options].map(o => o.value)).toEqual(["EE, yyyy-MM-dd", ...golden.formats.map(f => f.pattern)]);
  for (const { pattern, title } of golden.formats) {
    expect([...select.options].find(o => o.value === pattern)?.text).toContain(title);
  }
  select.value = "E, yyyy/MM/dd";
  select.dispatchEvent(new Event("change", { bubbles: true }));
  await new Promise(resolve => setTimeout(resolve, 0));
  expect(saved).toHaveBeenCalledWith("E, yyyy/MM/dd", ["rename-page"]);
  expect(select.value).toBe("E, yyyy/MM/dd");
  expect(document.body.textContent).not.toContain("old pattern note");
  expect([...select.options].map(o => o.value)).toEqual(["E, yyyy/MM/dd", ...golden.formats.map(f => f.pattern).filter(p => p !== "E, yyyy/MM/dd")]);
  dispose();
});
