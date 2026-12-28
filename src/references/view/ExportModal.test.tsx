import { blockNow, pageNow } from "../../tests/shownNow.test.support";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { ExportModal } from "./ExportModal";
import { backend } from "../../interface/backend";
import { initParser } from "../../text/parse";
import { resetStore } from "../../document";
import { type Node as StoreNode } from "../../document/model";
import { setDoc } from "../../document/model";
import { closeExportModal, openExportModal, openExportNodesModal } from "../../ui";
import { clearTransientLayersForTest } from "../../actions/transientLayers";
import { setToasts, toasts } from "../../toasts";
import { setGraphMeta } from "../../graphSession";
import { MACRO_EXPANSION_LIMIT_LABEL } from "../../text/expansionBudget";

beforeAll(async () => {
  await initParser();
});

describe("ExportModal content choice (GH #352)", () => {
  const node = (id: string, raw: string, parent: string | null, page = "P", children: string[] = []): StoreNode => ({
    id, raw, collapsed: false, parent, page, children, ...blockNow(),
  });

  beforeEach(() => {
    localStorage.clear();
    setDoc({
      byId: {
        root: node("root", "Root [[Page]] **bold**\nproperty:: hidden", null, "P", ["child"]),
        child: node("child", "Child ==highlight==", "root", "P"),
        org: node("org", "*bold* /it/ text", null, "O"),
      },
      pages: [
        { name: "P", kind: "page", title: "P", preBlock: null, roots: ["root"], format: "md", readOnly: false, guide: false, ...pageNow() },
        { name: "O", kind: "page", title: "O", preBlock: null, roots: ["org"], format: "org", readOnly: false, guide: false, ...pageNow() },
      ],
      feed: ["P", "O"],
      loaded: true,
    });
  });

  afterEach(() => {
    setGraphMeta(null);
    closeExportModal();
    clearTransientLayersForTest();
    resetStore();
    document.body.innerHTML = "";
  });

  it.each([
    ["9:03", "9:03"], ["1:02:03", "1:02:03"], ["75", "1:15"], ["0", "0:00"],
    ["no-time", ""], ["9:60", ""],
  ])("exports the rendered timestamp %s as its label", async (arg, label) => {
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <ExportModal />, root);
    try {
      openExportNodesModal([{ raw: `before {{youtube-timestamp ${arg}}} after`, format: "md", children: [] }], 1);
      await vi.waitFor(() => expect(document.querySelector<HTMLTextAreaElement>(".export-preview")?.value.trim()).toBe(`- before ${label} after`));
    } finally { dispose(); }
  });

  it("classifies built-in macros and literal fallbacks through builtin_macro", async () => {
    setGraphMeta({ macros: { video: "X-$1", Video: "Y-$1", "zotero-imported-file": "X-$1", zotero: "X-$1", custom: "X-$1" } } as never);
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <ExportModal />, root);
    try {
      openExportNodesModal([
        {
          raw: "{{video [[u]]}} | {{Video v}} | {{img [[x]]}} | {{cloze a \\\\ b}} | {{zotero-imported-file a}} | {{zotero f}} | {{custom c}}",
          format: "md",
          children: [],
        },
      ], 1);
      await vi.waitFor(() =>
        expect(document.querySelector<HTMLTextAreaElement>(".export-preview")?.value.trim())
          .toBe("- u | Y-v | x | a | a | X-f | X-c"),
      );
    } finally { dispose(); }
  });

  it("keeps an embed and the same words with a capital apart", async () => {
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <ExportModal />, root);
    const read = vi.spyOn(backend(), "getPage").mockResolvedValue({
      name: "Source", kind: "page", blocks: [{ raw: "inside", children: [] }],
    } as never);
    try {
      openExportNodesModal([{ raw: "{{embed [[Source]]}}\n{{Embed [[Source]]}}", format: "md", children: [] }], 1);
      await vi.waitFor(() => {
        const out = document.querySelector<HTMLTextAreaElement>(".export-preview")?.value;
        expect(out).toContain("inside");
        expect(out).toContain("{{Embed [[Source]]}}");
        expect(out).not.toContain("{{embed [[Source]]}}");
      });
    } finally { read.mockRestore(); dispose(); }
  });

  it("refuses a cumulative macro expansion before allocating its last substitution (L7s8-02)", async () => {
    const arg = "x".repeat(100);
    const last = "$1".repeat(1400) + "LAST";
    setGraphMeta({ macros: { outer: `{{a ${arg}}} {{b ${arg}}}`, a: "$1".repeat(1400), b: last } } as never);
    const replace = String.prototype.replace;
    let materialized = false;
    const spy = vi.spyOn(String.prototype, "replace").mockImplementation(function (this: string, ...args: any[]) {
      if (String(this) === last) materialized = true;
      return Reflect.apply(replace, this, args);
    } as typeof replace);
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <ExportModal />, root);
    try {
      openExportNodesModal([{ raw: "{{outer}}", format: "md", children: [] }], 1);
      for (let i = 0; i < 24; i++) await Promise.resolve();
      expect(document.querySelector<HTMLTextAreaElement>(".export-preview")?.value).toContain(MACRO_EXPANSION_LIMIT_LABEL);
      expect(materialized).toBe(false);
    } finally { dispose(); spy.mockRestore(); }
  });

  it("offers an explicit preserve-Markdown choice next to the cleaned plain-text one", async () => {
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <ExportModal />, root);

    openExportModal(["root"]);
    await Promise.resolve();

    const buttons = () => [...document.querySelectorAll<HTMLButtonElement>("button")];
    const byText = (label: string) => buttons().find((button) => button.textContent?.trim() === label);
    const preview = () => document.querySelector<HTMLTextAreaElement>(".export-preview")!.value;

    // The GH #352 gap was discoverability: the choice existed but only under
    // internal mode names. Both choices must name the outcome the user gets.
    expect(byText("Plain text")).toBeDefined();
    const preserve = byText("Markdown");
    expect(preserve).toBeDefined();

    // Default remains the cleaned/plain-text choice: markers flattened away.
    expect(preview()).toContain("bold");
    expect(preview()).not.toContain("**");

    // The preserve choice keeps the representative source syntax byte-exact,
    // on the block entry point here and (shared modal) the page entry point.
    preserve!.click();
    await Promise.resolve();
    expect(preview()).toContain("**bold**");
    expect(preview()).toContain("[[Page]]");
    expect(preview()).toContain("property:: hidden");
    expect(preview()).toContain("==highlight==");

    dispose();
  });

  it("names the preserved syntax after the page's own format (Org pages)", async () => {
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <ExportModal />, root);

    openExportModal(["org"]);
    await Promise.resolve();

    const buttons = () => [...document.querySelectorAll<HTMLButtonElement>("button")];
    const preserve = buttons().find((button) => button.textContent?.trim() === "Org");
    expect(preserve).toBeDefined();

    preserve!.click();
    await Promise.resolve();
    const preview = document.querySelector<HTMLTextAreaElement>(".export-preview")!.value;
    expect(preview).toContain("*bold* /it/ text");

    dispose();
  });
});

describe("ExportModal formats", () => {
  const node = (id: string, raw: string, parent: string | null, children: string[]): StoreNode => ({
    id, raw, collapsed: false, parent, page: "P", children, ...blockNow(),
  });

  beforeEach(() => {
    localStorage.clear();
    setDoc({
      byId: {
        root: node("root", "Root [[Page]] **bold**\nproperty:: hidden", null, ["child"]),
        child: node("child", "Child", "root", []),
      },
      pages: [{ name: "P", kind: "page", title: "P", preBlock: null, roots: ["root"], format: "md", readOnly: false, guide: false, ...pageNow() }],
      feed: ["P"],
      loaded: true,
    });
  });

  afterEach(() => {
    closeExportModal();
    clearTransientLayersForTest();
    resetStore();
    document.body.innerHTML = "";
    vi.restoreAllMocks();
    setToasts([]);
  });

  it("shows Text/OPML/HTML without PNG, scopes options, and copies the selected payload", async () => {
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <ExportModal />, root);
    const writeText = vi.spyOn(backend(), "writeText").mockResolvedValue(undefined);

    openExportModal(["root"]);
    await Promise.resolve();

    const buttons = () => [...document.querySelectorAll<HTMLButtonElement>("button")];
    const byText = (label: string) => buttons().find((button) => button.textContent?.trim() === label);
    expect(byText("Text")).toBeDefined();
    expect(byText("OPML")).toBeDefined();
    expect(byText("HTML")).toBeDefined();
    expect(byText("PNG")).toBeUndefined();
    expect(document.body.textContent).toContain("Indent");
    expect(document.body.textContent).toContain("Remove properties");
    expect(document.body.textContent).toContain("Newline after block");

    byText("OPML")!.click();
    await Promise.resolve();
    expect(document.body.textContent).not.toContain("Indent");
    expect(document.body.textContent).not.toContain("Remove properties");
    expect(document.body.textContent).not.toContain("Newline after block");
    expect(document.body.textContent).toContain("[[links]] → text");
    expect(document.body.textContent).toContain("Remove emphasis");
    expect(document.body.textContent).toContain("Remove #tags");
    expect(document.body.textContent).toContain("Level ≤");

    const preview = document.querySelector<HTMLTextAreaElement>(".export-preview")!.value;
    expect(preview).toContain("<opml");
    expect(preview).not.toContain("property");
    await vi.waitFor(() => expect(byText("Copy")).toBeDefined());
    byText("Copy")!.click();
    expect(writeText).toHaveBeenCalledWith(preview);
    await Promise.resolve();

    openExportModal(["root"]);
    await Promise.resolve();
    byText("HTML")!.click();
    await Promise.resolve();
    expect(document.body.textContent).not.toContain("Indent");
    expect(document.body.textContent).not.toContain("Remove properties");
    expect(document.body.textContent).not.toContain("Newline after block");
    const htmlPreview = document.querySelector<HTMLTextAreaElement>(".export-preview")!.value;
    expect(htmlPreview).toContain("<ul>");
    expect(htmlPreview).toContain("<strong>bold</strong>");
    expect(htmlPreview).not.toContain("property");
    await vi.waitFor(() => expect(byText("Copy")).toBeDefined());
    byText("Copy")!.click();
    expect(writeText).toHaveBeenLastCalledWith(htmlPreview);
    dispose();
  });

  it("waits for the clipboard before reporting Copy success", async () => {
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <ExportModal />, root);
    let reject!: (error: Error) => void;
    vi.spyOn(backend(), "writeText").mockReturnValue(new Promise<void>((_, fail) => { reject = fail; }));
    openExportModal(["root"]);
    await Promise.resolve();
    const byText = (label: string) => [...document.querySelectorAll<HTMLButtonElement>("button")]
      .find((button) => button.textContent?.trim() === label);
    byText("OPML")!.click();
    await Promise.resolve();
    await vi.waitFor(() => expect(byText("Copy")).toBeDefined());
    byText("Copy")!.click();
    expect(toasts().some((toast) => toast.message === "Copied to clipboard")).toBe(false);
    reject(new Error("clipboard denied"));
    await vi.waitFor(() => expect(toasts().some((toast) => toast.kind === "error")).toBe(true));
    dispose();
  });
});
