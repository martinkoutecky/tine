import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { InlineText } from "./inline";
import * as policy from "../names/link";
import * as wasm from "../interface/wasm/lsdoc_wasm.js";
import { initParser } from "../text/parse";
import { backend } from "../interface/backend";
import * as panes from "../navigation/panes";
import { resetStore } from "../document";
import { loadSingle } from "../document/workingSet";
import { PageView } from "./Page";
import { RightSidebar } from "../shell/RightSidebar";
import { AstBody } from "./body";
import { applySidebarSession } from "../ui";
import { graphMeta, setGraphMeta } from "../graphSession";
import { setToasts, toasts } from "../toasts";
import { filePathUrl, localTarget, resolveFileTarget, type LocalFileRoute } from "../names";
import { fileUrlTitle } from "./ExternalLink";

beforeAll(initParser);
afterEach(() => {
  vi.restoreAllMocks(); document.body.replaceChildren(); resetStore();
  setToasts([]); setGraphMeta(null); applySidebarSession({ rightSidebar: false, rightSidebarItems: [] });
});
// tine#985: the file: call carries its purpose and the click's generation.
const fileCall = () => ({ purpose: "link", bindingGeneration: backend().graphBindingGeneration(), show: undefined });

function clickLink(raw: string, format: "md" | "org" = "md") {
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => <InlineText text={raw} format={format} />, host);
  const link = host.querySelector<HTMLAnchorElement>("a")!;
  expect(link).not.toBeNull(); link.click(); dispose(); return link;
}

describe("file links resolve from the graph folder (GH #457)", () => {
  it.each([
    ["file:a.pdf", null],
    ["file:docs%2Fa.pdf", null],
    ["file:docs%5Ca.pdf", null],
    ["file:/a.pdf", null],
    ["file:\\a.pdf", null],
    ["file:docs/a.pdf", "docs/a.pdf"],
    ["file:docs\\a.pdf", "docs/a.pdf"],
    ["file:a.txt", "a.txt"],
  ] as const)("selects the final opener for authored %s", (dest, path) => {
    setGraphMeta({ ...graphMeta()!, root: "/home/g" });
    const graph = vi.spyOn(backend(), "openGraphFile").mockResolvedValue(undefined);
    const external = vi.spyOn(backend(), "openExternal").mockResolvedValue(undefined);
    const link = clickLink("[x](" + dest + ")");
    expect(link.getAttribute("href")).toBeNull();
    expect(link.getAttribute("data-tine-href")).toBeNull();
    expect(graph.mock.calls).toEqual(path ? [[path, backend().graphBindingGeneration(), "link"]] : []);
    expect(external.mock.calls).toEqual(path ? [] : [[dest, undefined, fileCall()]]);
  });

  it.each(["md", "org"] as const)("asks the single link owner once before %s reader selection", format => {
    const bound = wasm.link_scheme_prefix_bytes();
    const target = vi.spyOn(policy, "localTarget");
    const reader = vi.spyOn(panes, "openPdf").mockReturnValue(null);
    const external = vi.spyOn(backend(), "openExternal").mockResolvedValue(undefined);
    for (const tail of ["a.pdf", "a.txt", "a.pdf?q", "%zz.pdf", "%00.pdf", "a".repeat(bound) + ".txt"]) {
      const dest = "file://host/" + tail;
      vi.clearAllMocks();
      const link = clickLink(format === "md" ? "![x](" + dest + ")" : "[[" + dest + "][x]]", format);
      expect(target).toHaveBeenCalledTimes(1);
      if (tail === "a.pdf") {
        expect(link.title).toBe("//host/a.pdf");
        expect(reader.mock.calls.map(args => args[0])).toEqual([dest]);
        expect(external).not.toHaveBeenCalled();
      } else {
        expect(reader).not.toHaveBeenCalled();
        expect(external).toHaveBeenCalledExactlyOnceWith(dest, undefined, fileCall());
      }
    }
  });

  for (const [raw, opened, format] of [
    ["[report](files/report.odt)", "files/report.odt", "md"],
    ["[here](notes.txt)", "notes.txt", "md"],
    ["[sub](./sub/notes.txt)", "sub/notes.txt", "md"],
    ["[back](files/old/../a.txt)", "files/a.txt", "md"],
    ["[[file:files/a.txt][org]]", "files/a.txt", "org"],
    ["[paper](docs/paper.pdf)", "docs/paper.pdf", "md"],
  ] as const) {
    it(`opens ${raw} inside the graph`, () => {
      const open = vi.spyOn(backend(), "openGraphFile").mockResolvedValue(undefined);
      const external = vi.spyOn(backend(), "openExternal").mockResolvedValue(undefined);
      clickLink(raw, format);
      expect(open).toHaveBeenCalledExactlyOnceWith(opened, backend().graphBindingGeneration(), "link");
      expect(external).not.toHaveBeenCalled();
    });
  }

  for (const [raw, path, format] of [
    ["[report](../files/report.odt)", "/home/user/files/report.odt", "md"],
    ["[deep](../../files/a.txt)", "/home/files/a.txt", "md"],
    ["[deep](../../../files/a.txt)", "/files/a.txt", "md"],
    ["[spaced](<../files/my file.txt>)", "/home/user/files/my file.txt", "md"],
    ["[escaped](../files/a%20b.txt)", "/home/user/files/a b.txt", "md"],
    // GH #457: Logseq (mldoc) accepts plain spaces in a link destination.
    ["[plain](../files/my report.pdf)", "/home/user/files/my report.pdf", "md"],
    ["[windows](..\\files\\a.txt)", "/home/user/files/a.txt", "md"],
    ["[scheme](file:../files/a.txt)", "/home/user/files/a.txt", "md"],
    ["[[file:../files/a.txt][org]]", "/home/user/files/a.txt", "org"],
    ["[abs](/home/me/report.odt)", "/home/me/report.odt", "md"],
    ["[drive](D:\\Users\\me\\report.odt)", "D:/Users/me/report.odt", "md"],
    ["[abs](/home/me/paper.pdf)", "/home/me/paper.pdf", "md"],
    // An embedded `![..](../x.pdf)` opens the read-only reader (externalPdfLink.test.tsx); a plain link stays here.
    ["[paper](../files/paper.pdf)", "/home/user/files/paper.pdf", "md"],
    ["[script](../scripts/run.sh)", "/home/user/scripts/run.sh", "md"],
  ] as const) {
    it(`opens ${raw} outside the graph with the file: posture`, () => {
      setGraphMeta({ ...graphMeta()!, root: "/home/user/graph" });
      const open = vi.spyOn(backend(), "openGraphFile").mockResolvedValue(undefined);
      const external = vi.spyOn(backend(), "openExternal").mockResolvedValue(undefined);
      const reader = vi.spyOn(panes, "openPdf").mockReturnValue(null);
      const link = clickLink(raw, format);
      expect(link.hasAttribute("data-broken-file-link")).toBe(false);
      expect(link.title).toBe(path);
      expect(external).toHaveBeenCalledExactlyOnceWith(filePathUrl(path), undefined, fileCall());
      expect(open).not.toHaveBeenCalled(); expect(reader).not.toHaveBeenCalled();
    });
  }

  it("reports a refused outside open", async () => {
    setGraphMeta({ ...graphMeta()!, root: "/graph" });
    vi.spyOn(backend(), "openExternal").mockRejectedValue("opening local files is available on desktop only");
    clickLink("[file](../gone.txt)");
    await vi.waitFor(() => expect(toasts()[0]?.message).toContain("desktop only"));
  });

  it("keeps the assets route", () => {
    const asset = vi.spyOn(backend(), "openAsset").mockResolvedValue(undefined);
    const external = vi.spyOn(backend(), "openExternal").mockResolvedValue(undefined);
    clickLink("[asset](../assets/a.txt)");
    expect(asset).toHaveBeenCalledExactlyOnceWith("a.txt", backend().graphBindingGeneration());
    expect(external).not.toHaveBeenCalled();
  });

  for (const id of ["pages/Plan.md", "journals/2026_10_14.md", "pages/projects/Plan.md"]) {
    it(`uses the graph root rather than ${id}'s directory`, () => {
      setGraphMeta({ ...graphMeta()!, root: "/home/user/graph" });
      loadSingle({ id, name: "Plan", title: "Plan", kind: id.startsWith("journals/") ? "journal" : "page", pre_block: null,
        blocks: [{ id: "rel-link-block", raw: "[file](../files/a.txt)", collapsed: false, children: [] }] });
      const external = vi.spyOn(backend(), "openExternal").mockResolvedValue(undefined);
      clickLink("[file](../files/a.txt)");
      expect(external).toHaveBeenCalledExactlyOnceWith("file:///home/user/files/a.txt", undefined, fileCall());
    });
  }

  for (const surface of ["page", "sidebar", "embed"] as const) {
    it(`opens outside links from ${surface}`, async () => {
      setGraphMeta({ ...graphMeta()!, root: "/home/user/graph" });
      const external = vi.spyOn(backend(), "openExternal").mockResolvedValue(undefined);
      const page = { id: "pages/Plan.md", name: "Plan", title: "Plan", kind: "page" as const, pre_block: null,
        blocks: [{ id: "rel-link-block", raw: "[report](../files/report.odt)", collapsed: false, children: [] }] };
      loadSingle(page);
      vi.spyOn(backend(), "getPage").mockResolvedValue(page);
      vi.spyOn(backend(), "getPageByPath").mockResolvedValue(page);
      vi.spyOn(backend(), "getBacklinks").mockResolvedValue({ rev: "0", answer: [] });
      vi.spyOn(backend(), "getUnlinkedRefs").mockResolvedValue({ rev: "0", answer: [] });
      vi.spyOn(backend(), "getBlockRefCounts").mockResolvedValue({ rev: "0", answer: {} });
      panes.resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "page", name: "Plan", pageKind: "page" }], pos: 0, pinned: false }], activeIndex: 0 });
      applySidebarSession({ rightSidebar: true, rightSidebarItems: [{ kind: "page", name: "Plan", pageKind: "page" }] });
      const host = document.createElement("div"); document.body.append(host);
      const dispose = render(() => surface === "page" ? <PageView /> : surface === "sidebar" ? <RightSidebar /> : <AstBody raw="{{embed [[Plan]]}}" />, host);
      try {
        const link = await vi.waitFor(() => { const link = host.querySelector<HTMLAnchorElement>("a.file-link"); expect(link).not.toBeNull(); return link!; });
        link.click(); expect(external).toHaveBeenCalledExactlyOnceWith("file:///home/user/files/report.odt", undefined, fileCall());
      } finally { dispose(); }
    });
  }
});

describe("file path classification and encoding", () => {
  const fileRoute = (dest: string): LocalFileRoute | null => {
    const r = localTarget({ text: dest }, "md-link").route;
    return r.kind === "graph_file" || r.kind === "outside_file" || r.kind === "drive" ? r : null;
  };
  it("keeps schemes, file URLs, anchors and page destinations on their existing routes", () => {
    for (const dest of ["https://x/a.txt", "zotero://x", "tel:+42", "#anchor.x", "*heading.x", "Some Page", "files/report", "file:///tmp/a%20b.txt", "file://D:\\test.txt", "C:docs/note.txt"]) expect(fileRoute(dest), dest).toBeNull();
  });
  for (const [dest, expected] of [
    ["file:../a.txt", { kind: "outside_file", reason: "escapes", path: "../a.txt" }],
    ["/abs/a.txt", { kind: "outside_file", reason: "absolute", path: "/abs/a.txt" }],
    ["/home/me/notes", { kind: "outside_file", reason: "absolute", path: "/home/me/notes" }],
    ["C:\\a.txt", { kind: "drive", path: "C:/a.txt" }],
    ["D:/a%20b.txt", { kind: "drive", path: "D:/a b.txt" }],
    ["..\\..\\a.txt", { kind: "outside_file", reason: "escapes", path: "../../a.txt" }],
  ] as const) it(`classifies ${dest}`, () => expect(fileRoute(dest)).toEqual(expected));

  it("preserves parent traversal at several depths", () => {
    expect(fileRoute("../../a.txt")).toEqual({ kind: "outside_file", reason: "escapes", path: "../../a.txt" });
    expect(fileRoute("files/../../a.txt")).toEqual({ kind: "outside_file", reason: "escapes", path: "../a.txt" });
    expect(resolveFileTarget(fileRoute("../../a.txt")!, "D:\\notes\\graph")).toBe("D:/a.txt");
    expect(filePathUrl("D:/a b#%.txt")).toBe("file:///D:/a%20b%23%25.txt");
    expect(filePathUrl("/home/me/a?b.txt")).toBe("file:///home/me/a%3Fb.txt");
  });

  for (const [dest, path] of [
    ["file:///home/me/a%20b.txt", "/home/me/a b.txt"],
    ["file://D:\\test.txt", "D:/test.txt"],
    ["file:///D:/notes/a%20b.txt", "D:/notes/a b.txt"],
  ]) it(`shows and opens the existing file URL ${dest}`, () => {
    expect(fileUrlTitle(dest)).toBe(path);
    const external = vi.spyOn(backend(), "openExternal").mockResolvedValue(undefined);
    const link = clickLink(`[file](<${dest}>)`);
    expect(link.title).toBe(path);
    expect(link.hasAttribute("data-broken-file-link")).toBe(false);
    expect(external).toHaveBeenCalledExactlyOnceWith(dest, undefined, fileCall());
  });
});
