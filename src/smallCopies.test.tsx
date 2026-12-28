// Questions that had a second, narrower answer in the window: one input each, the
// answer the owner gives.
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { parseExternalLink } from "./navigation/deepLinks";
import { classifyUpdaterFailure } from "./update";
import { parseThemeManifest } from "./prefs/themes/manifest";
import { webFileName } from "./names/webFileName";
import { setActiveLocale } from "./i18n";
import { gitSyncResult } from "./gitSync";
import { initParser } from "./text/parse";
import { Sidebar } from "./shell/Sidebar";
import { setGraphMeta } from "./graphSession";
import { backend } from "./interface/backend";
import type { GraphMeta } from "./types";
import type { PageInventoryWire } from "./interface/ipc.gen";
import { refreshPageIndex, resetPageIndex } from "./pageIndex";
import { pageIdentityKey } from "./pageIdentity";
import { humanizeSideLabel } from "./components/DiffRows";
import { sideLabels } from "./render/ConflictResolution";
import { CalendarJump } from "./components/CalendarJump";
import { loadSingle } from "./document/workingSet";
import { doc } from "./document/model";
import { resetStore } from "./document";
import { installFileDrop } from "./filedrop";

const drag = vi.hoisted(() => ({ listener: null as null | ((event: any) => Promise<void>) }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    onDragDropEvent: async (listener: (event: any) => Promise<void>) => {
      drag.listener = listener;
      return () => { drag.listener = null; };
    },
  }),
}));

beforeAll(() => initParser());
afterEach(async () => {
  await setActiveLocale("en"); resetPageIndex(); resetStore(); setGraphMeta(null); vi.restoreAllMocks(); document.body.innerHTML = "";
});

describe("a Tine address in any case of its scheme", () => {
  it.each([
    ["TINE://page/Foo", { kind: "app", route: { route: "page", page: "Foo" } }],
    ["Tine://today", { kind: "app", route: { route: "today" } }],
    ["TINE://block/6512BD43-D9CA-4E3B-9F7A-1A2B3C4D5E6F", { kind: "tine", request: { block: "6512BD43-D9CA-4E3B-9F7A-1A2B3C4D5E6F" } }],
  ])("%s", (text, expected) => { expect(parseExternalLink(text)).toEqual(expected); });
});

describe("a failed download is stage download", () => {
  it.each(["Permission denied (os error 13)", "failed to rename the temporary file", "failed to write the package archive"])("apply: %s", (text) => {
    expect(classifyUpdaterFailure("apply", new Error(text)).stage).toBe("download");
  });
});

describe("a theme colour is a colour of the plugin grammar", () => {
  const theme = (color: string) => ({
    schemaVersion: 1, apiVersion: "0.1", id: "page.tine.probe", name: "Probe", version: "1.0.0", description: "d",
    author: "a", license: "MIT", source: "https://example.com/t", modes: { light: { "--ls-primary-text-color": color } }, screenshots: [],
  });
  const refused = (color: string) => {
    try { parseThemeManifest(theme(color)); return false; } catch (error) {
      expect(String(error)).toMatch(/literal color/);
      return true;
    }
  };
  it.each(["#12345", "rgb(,,)", "rgb(1.2.3)", "rgb(1 2)", ""])("refuses %j", (color) => { expect(refused(color)).toBe(true); });
  it.each(["#1234", "transparent", "rgb( 1, 2, 3 )", "hsl(120deg 50% 50%)"])("takes %j", (color) => {
    expect(parseThemeManifest(theme(color)).modes.light).toEqual({ "--ls-primary-text-color": color });
  });
});

describe("the readable name of an address is that of its path", () => {
  it.each([
    ["https://host/files/report.pdf?sig=a/b#frag", "report.pdf"],
    ["https://host/files/report.pdf?t=1/2", "report.pdf"],
    ["https://host/a%20b.png", "a b.png"],
    ["../assets/pic.png", "pic.png"],
  ])("%s", (url, name) => { expect(webFileName(url)).toBe(name); });
});

describe("dates and times are written in Tine's language, not the browser's", () => {
  it("git sync last result in Chinese", async () => {
    await setActiveLocale("zh-CN");
    const at = 1767225600 + 14 * 3600 + 30 * 60;
    const text = gitSyncResult({ at, code: "pulled", running: false } as never)!;
    expect(text).toContain(new Date(at * 1000).toLocaleTimeString("zh-CN"));
  });
  it("a pull that another program overtook names the file", () => {
    expect(gitSyncResult({ at: 1767225600, code: "pulled", path: "logseq/custom.css", running: false } as never)).toContain("logseq/custom.css");
  });
});

const inventory = (...rows: { name: string; not_namespace?: boolean }[]): PageInventoryWire => ({ entries: rows.map((r) => ({
  key: pageIdentityKey(r.name), name: r.name, is_journal: false, day: null, target: { kind: "existing", id: `pages/${r.name}.md`, others: [] },
  ...(r.not_namespace ? { not_namespace: true } : {}),
})) } as unknown as PageInventoryWire);
async function loadPages(...rows: { name: string; not_namespace?: boolean }[]) {
  resetPageIndex();
  vi.spyOn(backend(), "pageInventory").mockResolvedValue({ rev: "1", answer: inventory(...rows) });
  await refreshPageIndex();
}
function mount() {
  const root = document.body.appendChild(document.createElement("div"));
  return { root, dispose: render(() => <Sidebar />, root) };
}

describe("the Namespaces section appears when the graph has a namespace", () => {
  it("a URL-named page is no namespace", async () => {
    setGraphMeta({ enable_journals: true } as GraphMeta);
    await loadPages({ name: "https://example.com/a", not_namespace: true }, { name: "Plain" });
    const { root, dispose } = mount();
    try { expect(root.textContent).not.toContain("Namespaces"); } finally { dispose(); }
  });
  it("control: a real namespace shows the section", async () => {
    setGraphMeta({ enable_journals: true } as GraphMeta);
    await loadPages({ name: "Team/Child" }, { name: "Plain" });
    const { root, dispose } = mount();
    try { expect(root.textContent).toContain("Namespaces"); } finally { dispose(); }
  });
});

describe("a backslash is a letter of a file's name", () => {
  it("the sidebar names the graph as the system does", async () => {
    setGraphMeta({ root: "/home/u/my\\graph", display_root: "/home/u/my\\graph" } as GraphMeta);
    const { root, dispose } = mount();
    try {
      await vi.waitFor(() => expect(root.querySelector(".graph-switch-name")?.textContent).toBe("my\\graph"));
    } finally { dispose(); }
  });

  it("a dropped file keeps its whole name", async () => {
    loadSingle({ name: "Drop", title: "Drop", kind: "page", pre_block: null,
      blocks: [{ id: "drop-host", raw: "host", collapsed: false, children: [] }] });
    const host = document.createElement("div"); host.dataset.blockId = "drop-host";
    Object.defineProperty(document, "elementFromPoint", { configurable: true, value: () => host });
    const names: string[] = [];
    vi.spyOn(backend(), "importAsset").mockImplementation(async (_path, name) => { names.push(name!); return "stored.png"; });
    const uninstall = await installFileDrop();
    try {
      await drag.listener!({ payload: { type: "drop", paths: ["/tmp/a\\b.png"], position: { x: 1, y: 1 } } });
      expect(names).toEqual([expect.stringMatching(/a.b\.png$/)]);
      expect(doc.byId["drop-host"].raw).toBe("host");
    } finally { uninstall(); }
  });
});

describe("a sync copy the core listed is worded by the date in its tag", () => {
  const now = new Date(2026, 11, 25);
  it.each([
    ["sync-conflict-20190201-124559", "Feb 1 2019"],
    ["sync-conflict-20190201-124559-ABCDEFG", "Feb 1 2019"],
    ["SFConflict me 2026-08-01-10-00-00", "Aug 1"],
    ["Alice's conflicted copy 2026-08-01", "Aug 1"],
  ])("%s", (tag, date) => { expect(humanizeSideLabel(tag, now)).toEqual({ text: `Sync copy · ${date}`, title: tag }); });
  // The two-file day (`2026_06_18.md` and a stray) and a merge branch: a date in the name makes no sync copy.
  it.each([
    ["duplicate-journal", "2026-06-18.md"],
    ["duplicate-journal", "20260618.md"],
    ["vcs-markers", "fix-2026-08-01"],
  ])("%s side %s is shown as written", (source, label) => {
    const labels = sideLabels({ source, sides: [{ role: "theirs", label }] } as never);
    expect([labels.theirs, labels.theirsTitle]).toEqual([label, undefined]);
  });
  it("words the side the core listed as a sync copy", () => {
    const tag = "sync-conflict-20190201-124559-ABCDEFG";
    const labels = sideLabels({ source: "sync-copy", sides: [{ role: "theirs", label: tag }] } as never);
    expect([labels.theirs, labels.theirsTitle]).toEqual(["Sync copy · Feb 1 2019", tag]);
  });
});

describe("the calendar names months and days in Tine's language", () => {
  async function header(locale: string) {
    await setActiveLocale(locale);
    vi.spyOn(backend(), "journalContentDays").mockResolvedValue([]);
    const root = document.body.appendChild(document.createElement("div"));
    const dispose = render(() => <CalendarJump />, root);
    try {
      (root.querySelector("button.icon-btn") as HTMLButtonElement).click();
      await Promise.resolve();
      return {
        title: document.querySelector(".dp-title")!.textContent!,
        days: [...document.querySelectorAll(".dp-dowcell")].map((e) => e.textContent!).sort(),
      };
    } finally { dispose(); }
  }
  it("English stays as it was", async () => {
    const { title, days } = await header("en");
    expect(title).toMatch(/^(January|February|March|April|May|June|July|August|September|October|November|December) \d{4}$/);
    expect(days).toEqual(["Fr", "Mo", "Sa", "Su", "Th", "Tu", "We"]);
  });
  it("Chinese", async () => {
    const { title, days } = await header("zh-CN");
    expect(title).toMatch(/^\d{4}年\d{1,2}月$/);
    expect(days).toEqual(["一", "三", "二", "五", "六", "四", "日"].sort());
  });
});
