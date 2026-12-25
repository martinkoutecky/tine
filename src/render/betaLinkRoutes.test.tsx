import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import { graphMeta, setGraphMeta } from "../graphSession";
import { initLocalFileSettings } from "../prefs/localFileSettings";
import * as panes from "../navigation/panes";
import * as navigation from "../navigation";
import { AstBody } from "./body";
import { InlineText } from "./inline";
import { initParser } from "../text/parse";

beforeAll(initParser);
afterEach(() => {
  vi.restoreAllMocks();
  document.body.replaceChildren();
  setGraphMeta(null);
});

it.each([
  ["md", "[open](./assets/)", "asset", ""],
  ["md", "[open](../assets/manual.txt)", "asset", "manual.txt"],
  ["md", "[open](assets/nested/a%2520b.txt)", "asset", "nested/a%20b.txt"],
  ["md", "[open](assets/nested/a%20b.txt)", "asset", "nested/a b.txt"],
  // The shared decoder keeps a malformed escape literal and decodes each valid escape once.
  ["md", "[open](assets/one%20bad%zz.txt)", "asset", "one bad%zz.txt"],
  ["org", "[[assets/one%20bad%zz.txt][open]]", "asset", "one bad%zz.txt"],
  ["md", "[open](ASSETS/a.txt)", "asset", "a.txt"],
  ["md", "[open](assets/nested/a%20b.pdf)", "pdf", "nested/a b.pdf"],
  ["md", "![open](../assets/nested/a%2520b.pdf)", "pdf", "nested/a%20b.pdf"],
  ["md", "[open](loose.pdf)", "pdf", "loose.pdf"],
  ["md", "[open](docs/a%20b.txt)", "graph", "docs/a b.txt"],
  ["md", "[open](docs/old/../a.pdf)", "graph", "docs/a.pdf"],
  ["md", "[open](../docs/a%20b.txt)", "external", "file:///home/test/docs/a%20b.txt"],
  ["md", "![open](../docs/a%20b.pdf)", "external-pdf", "file:///home/test/docs/a%20b.pdf"],
  ["md", "[open](#a.b)", "external", "#a.b"],
  ["md", "[open](*Heading)", "external", "*Heading"],
  ["org", "[[../assets/manual.txt][open]]", "asset", "manual.txt"],
  ["org", "[[docs/a%20b.txt][open]]", "graph", "docs/a b.txt"],
  ["org", "[[../docs/a%20b.pdf][open]]", "external-pdf", "file:///home/test/docs/a%20b.pdf"],
  ["md", "[open](C:%2Fnotes.txt)", "external", "file:///C:/notes.txt"],
  ["md", "[open](C:%2fnotes.txt)", "external", "file:///C:/notes.txt"],
  ["md", "[open](c:%2Fnotes.txt)", "external", "file:///c:/notes.txt"],
  ["md", "[open](c:%2fnotes.txt)", "external", "file:///c:/notes.txt"],
  ["md", "[open](C:%2Fdir/notes.pdf)", "external", "file:///C:/dir/notes.pdf"],
  ["md", "[open](C:%2fdir/notes.pdf)", "external", "file:///C:/dir/notes.pdf"],
  ["md", "[open](c:%2Fdir/notes.pdf)", "external", "file:///c:/dir/notes.pdf"],
  ["md", "[open](c:%2fdir/notes.pdf)", "external", "file:///c:/dir/notes.pdf"],
  ["md", "[open](C:/folder)", "page", "C:/folder"],
  ["md", "[open](C:\\folder)", "page", "C:\\folder"],
  ["md", "[open](C:/assets/folder)", "page", "C:/assets/folder"],
  ["md", "![open](C:/folder)", "page", "C:/folder"],
  ["md", "![open](C:\\folder)", "page", "C:\\folder"],
  ["md", "![open](C:/assets/folder)", "page", "C:/assets/folder"],
  ["md", "[open](C://folder)", "external", "file:///C://folder"],
  ["org", "[[C:/folder][open]]", "external", "file:///C:///folder"],
  ["org", "[[C:\\folder][open]]", "external", "file:///C:///folder"],
  ["org", "[[C:%2Fdir/notes.pdf][open]]", "external-pdf", "file:///C:///dir/notes.pdf"],
  ["md", "[open](C:%5Cnotes.txt)", "graph", "C:\\notes.txt"],
  ["md", "[open](c:%5cnotes.txt)", "graph", "c:\\notes.txt"],
  ["md", "[open](C:%2Fnotes.pdf)", "external", "C:%2Fnotes.pdf"],
  ["md", "[open](c:%2fnotes.pdf)", "external", "c:%2fnotes.pdf"],
  ["md", "[open](C:/assets/note.txt)", "external", "file:///C:/assets/note.txt"],
  ["md", "[open](c:\\assets\\note.txt)", "external", "file:///c:/assets/note.txt"],
  ["md", "[open](C:%2Fassets%2Fnote.txt)", "external", "file:///C:/assets/note.txt"],
  ["org", "[[C:/assets/note.txt][open]]", "external", "file:///C:///assets/note.txt"],
  // An Org bare rooted drive link stays a page link, as on develop (review 44203e93b F1).
  ["org", "[[C:/pics/a.png]]", "page", "C:/pics/a.png"],
] as const)("opens the expected %s route for %s", (format, source, route, target) => {
  setGraphMeta({ ...graphMeta()!, root: "/home/test/graph" });
  const asset = vi.spyOn(backend(), "openAsset").mockResolvedValue(undefined);
  const graph = vi.spyOn(backend(), "openGraphFile").mockResolvedValue(undefined);
  const external = vi.spyOn(backend(), "openExternal").mockResolvedValue(undefined);
  const pdf = vi.spyOn(panes, "openPdf").mockReturnValue(null);
  const page = vi.spyOn(navigation, "open").mockImplementation(() => {});
  const host = document.createElement("div");
  document.body.append(host);
  const dispose = render(() => <InlineText text={source} format={format} />, host);
  try {
    host.querySelector<HTMLAnchorElement>("a")!.click();
    const opens = [
      ...asset.mock.calls.map(([path]) => ["asset", path]),
      ...graph.mock.calls.map(([path]) => ["graph", path]),
      ...external.mock.calls.map(([path]) => ["external", path]),
      ...pdf.mock.calls.map(([path, , , , options]) => [options?.externalRead ? "external-pdf" : "pdf", path]),
      ...page.mock.calls.map(([target]) => ["page", typeof target === "string" ? target : "name" in target ? target.name : target.kind]),
    ];
    expect(opens).toEqual([[route, target]]);
  } finally { dispose(); }
});

it.each(["raw HTML", "Hiccup"] as const)("keeps Beta's opt-in local image reads for %s", async (kind) => {
  const stem = kind === "Hiccup" ? "hiccup-preview" : "html-preview";
  const sources = [
    `file:///tmp/${stem}.png`,
    `C:/${stem}.png`,
    `FILE:///tmp/${stem}.png`,
    `C:%2F${stem}.png`,
  ];
  const source = kind === "Hiccup"
    ? `[:div ${sources.map(src => `[:img {:src "${src}"}]`).join(" ")}]`
    : `<div>${sources.map(src => `<img src="${src}"/>`).join("")}</div>`;
  const preference = vi.spyOn(backend(), "getAppBool").mockResolvedValue(false);
  const read = vi.spyOn(backend(), "readLocalImage").mockResolvedValue(new Uint8Array());
  await initLocalFileSettings();
  const host = document.createElement("div");
  document.body.append(host);
  const dispose = render(() => <AstBody raw={source} />, host);
  try {
    expect(host.querySelectorAll("img")).toHaveLength(sources.length);
    expect(read).not.toHaveBeenCalled();
    preference.mockResolvedValue(true);
    await initLocalFileSettings();
    await vi.waitFor(() => expect(read.mock.calls).toEqual([
      [`/tmp/${stem}.png`],
      [`C:/${stem}.png`],
    ]));
  } finally {
    dispose();
    preference.mockResolvedValue(false);
    await initLocalFileSettings();
  }
});

it.each([
  ["md", "[open](C:assets/note.txt)", "open"],
  ["md", "[open](C:docs/note.txt)", "open"],
  ["md", "<C:docs/note.txt>", "C:docs/note.txt"],
  ["org", "[[C:docs/note.txt][open]]", "open"],
  ["org", "[[file:C:docs]]", "file:C:docs"],
] as const)("refuses ambiguous drive link %s %s as inert text (D-20261218-DRL)", (format, source, text) => {
  setGraphMeta({ ...graphMeta()!, root: "/home/test/graph" });
  const asset = vi.spyOn(backend(), "openAsset").mockResolvedValue(undefined);
  const graph = vi.spyOn(backend(), "openGraphFile").mockResolvedValue(undefined);
  const external = vi.spyOn(backend(), "openExternal").mockResolvedValue(undefined);
  const pdf = vi.spyOn(panes, "openPdf").mockReturnValue(null);
  const page = vi.spyOn(navigation, "open").mockImplementation(() => {});
  const host = document.body.appendChild(document.createElement("div"));
  const dispose = render(() => <InlineText text={source} format={format} />, host);
  try {
    expect(host.querySelector("a")).toBeNull();
    expect(host.textContent).toBe(text);
    host.querySelector<HTMLElement>("span.unsafe-link")?.click();
    expect([asset, graph, external, pdf, page].flatMap(s => s.mock.calls as unknown[])).toEqual([]);
  } finally { dispose(); }
});

it.each(["java", "vbs", "da"])("keeps a refused scheme inert when a control byte splits it (%s…)", (head) => {
  const name = { java: "javascript", vbs: "vbscript", da: "data" }[head]!;
  const asset = vi.spyOn(backend(), "openAsset").mockResolvedValue(undefined);
  const external = vi.spyOn(backend(), "openExternal").mockResolvedValue(undefined);
  const host = document.body.appendChild(document.createElement("div"));
  const dest = `${head}\u0001${name.slice(head.length)}:assets/manual.txt`;
  const dispose = render(() => <InlineText text={`[open](${dest})`} format="md" />, host);
  try {
    const anchor = host.querySelector("a");
    expect(anchor?.hasAttribute("href") ?? false).toBe(false);
    anchor?.click();
    expect([...asset.mock.calls, ...external.mock.calls]).toEqual([]);
  } finally { dispose(); }
});
