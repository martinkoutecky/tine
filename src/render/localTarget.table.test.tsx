// The shared local-target table (fixtures/local-target-cases.json), TypeScript
// side. Per row it checks two things: the owner, read through its wasm wrapper,
// gives the recorded answer; and develop's renderer still does what the row
// records (rendered and clicked for real). A row whose owner answer differs
// from the renderer's must say which decision or rule explains the change.
// The Rust side (crates/tine-index/src/local_target_tests.rs) checks the owner,
// the asset collector and export against the same rows.
import { img_args } from "../interface/wasm/lsdoc_wasm.js";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import table from "../../fixtures/local-target-cases.json";
import { InlineText } from "./inline";
import { initParser, parseBlock } from "../text/parse";
import {
  filePathUrl, linkDestination, localTarget, resolveFileTarget,
  type AssetName, type LocalDestination, type LocalRoute, type LocalTarget, type LocalTargetOrigin,
} from "../names";
import type { Inline } from "../text/ast";
import { backend } from "../interface/backend";
import * as panes from "../navigation/panes";
import * as outbound from "../navigation/outboundLink";
import * as assetCache from "../assetCache";
import { setGraphMeta } from "../graphSession";
import type { GraphMeta } from "../types";
import { pageIdentityKey } from "../pageIdentity";
import { iconImage } from "../pageIconImage";
import { rawHtmlPresentation } from "./htmlSanitize";
import { assetMarkdown, isPdfTarget, mediaMime } from "../media";
import { followLinkUnderCaret } from "../actions/followLink";
import * as pages from "../navigation/open";
import { lightbox, setLightbox } from "../ui";

interface Row {
  id: string;
  case: string;
  format: "md" | "org";
  origin: LocalTargetOrigin;
  source: string;
  dest?: string;
  page?: string;
  owner: string;
  today: { renderer: string; collector: string[]; export: string[] };
  change: { renderer: string | null; liveness: string | null; export: string | null };
}
const rows = table.rows as Row[];
const ROOT = table.root;
const RECORD = !!process.env.LOCAL_TARGET_RECORD;

beforeAll(async () => {
  await initParser();
  setGraphMeta({ root: ROOT } as GraphMeta);
});
afterEach(() => {
  vi.restoreAllMocks();
  document.body.replaceChildren();
});

it.each([
  ["![](docs/a%20b.pdf#page=3)", "md", "a b.pdf", "a%20b.pdf"],
  ["[[../assets/part%232.pdf#page=3][Paper]]", "org", "part#2.pdf", "Paper"],
] as const)("opens the requested page of %s", (source, format, name, label) => {
  setGraphMeta(null);
  const open = vi.spyOn(panes, "openPdf").mockReturnValue(null);
  const host = document.createElement("div");
  document.body.append(host);
  const dispose = render(() => <InlineText text={source} format={format} />, host);
  try {
    host.querySelector("a")!.click();
    expect(open).toHaveBeenCalledWith(name, label, 3);
  } finally { dispose(); setGraphMeta({ root: ROOT } as GraphMeta); }
});

it.each(["ico", "apng"] as const)("renders bare web .%s URLs as images and resolves Org .%s page icons as images", (ext) => {
  const host = document.createElement("div");
  document.body.append(host);
  const dispose = render(() => <InlineText text={`https://example.test/icon.${ext}`} format="md" />, host);
  try {
    expect(host.querySelector("img.inline-image")?.getAttribute("src")).toBe(`https://example.test/icon.${ext}`);
    expect(host.querySelector("a.external-link")).toBeNull();
  } finally { dispose(); }
  expect(iconImage(`[[file:../assets/a.${ext}]]`, "pages/P.org")).toEqual({ rel: null });
  expect(iconImage(`[[../assets/a.${ext}]]`, "pages/P.org")).toEqual({ rel: null });
});

type Link = Extract<Inline, { k: "link" }>;
function first(node: unknown, k: string): Record<string, unknown> | null {
  if (!node || typeof node !== "object") return null;
  if ((node as { k?: unknown }).k === k) return node as Record<string, unknown>;
  for (const value of Object.values(node)) {
    const found = first(value, k);
    if (found) return found;
  }
  return null;
}

/** The parser's own node for the row, as production hands it to the owner. */
function destinationOf(row: Row): { destination: LocalDestination; link: Link | null } {
  if (row.dest !== undefined) return { destination: { text: row.dest }, link: null };
  const blocks = parseBlock(row.source, row.format === "org");
  if (row.origin === "img-macro") {
    const macro = first(blocks, "macro") as { args: string[] } | null;
    // As the renderer does: the picture is the first of the macro's image arguments.
    return { destination: { text: img_args(macro?.args ?? [])[0] ?? "" }, link: null };
  }
  const link = first(blocks, "link") as Link | null;
  if (!link) return { destination: { text: row.source }, link: null };
  return { destination: { url: link.url, full: link.full }, link };
}

export function describeTarget(t: LocalTarget): string {
  const r = t.route;
  const route = r.kind === "page_ref" ? `page:${r.name}`
    : r.kind === "block_ref" ? `block:${r.id}`
    : r.kind === "app_scheme" ? `app:${r.scheme}`
    : r.kind === "fragment" ? `fragment:${r.href}`
    : r.kind === "attachment" ? `attachment:${r.name}`
    : r.kind === "graph_file" ? `graph-file:${r.path}`
    : r.kind === "outside_file" ? `outside-${r.reason}:${r.path}`
    : r.kind === "drive" ? `drive:${r.path}`
    : r.kind === "file_url" ? `file-url:${r.url}`
    : r.kind === "page_relative" ? `page-relative:${r.path}`
    : r.kind.replace("_", "-");
  const pdf = !t.pdf ? "" : t.pdf.kind === "asset_reader" ? ` pdf=asset:${t.pdf.name}`
    : ` pdf=outside${t.pdf.fallback === null ? "" : `>asset:${t.pdf.fallback}`}`;
  return route + pdf;
}

/** The media kind of the owner's file or web URL, from the one Rust MIME
 * table the renderer uses; the link-target owner answers no media kind. */
function mediaOf(t: LocalTarget): "image" | "video" | "audio" | null {
  const r = t.route;
  if (t.pdf) return null;
  const path = r.kind === "attachment" ? r.name
    : r.kind === "graph_file" || r.kind === "outside_file" || r.kind === "drive" || r.kind === "web" ? r.path : "";
  const mime = mediaMime(path);
  return mime.startsWith("image/") ? "image" : mime.startsWith("video/") ? "video" : mime.startsWith("audio/") ? "audio" : null;
}

function resolved(r: LocalRoute): string {
  if (r.kind === "drive") return r.path;
  if (r.kind === "outside_file" || r.kind === "graph_file") return resolveFileTarget(r, ROOT);
  throw new Error(`not a file route: ${r.kind}`);
}

/** Reference projection of a page-relative icon against its physical owner. */
function iconOf(path: string, page: string): string {
  const parts = page.split("/").slice(0, -1);
  for (const part of path.split("/")) {
    if (!part || part === ".") continue;
    if (part === "..") {
      if (!parts.length) return "icon:none";
      parts.pop();
    } else parts.push(part);
  }
  const rel = parts.slice(1).join("/");
  const ext = rel.slice(rel.lastIndexOf(".") + 1).toLowerCase();
  return parts[0] === "assets" && parts.length >= 2 && ["png", "jpg", "jpeg"].includes(ext) ? `icon:${rel}` : "icon:none";
}

/** What develop's renderer would do with the owner's answer (desktop, the
 * table's graph root): the same vocabulary `rendered` observes. */
function projected(row: Row, t: LocalTarget, link: Link | null): string {
  const r = t.route;
  if (row.origin === "page-icon") return r.kind === "page_relative" ? iconOf(r.path, row.page!) : "icon:none";
  if (row.origin === "html-resource") return r.kind === "drive" || r.kind === "outside_file" ? `local-image:${r.path}` : "browser";
  if (r.kind === "page_ref") return `page:${pageIdentityKey(r.name)}`;
  if (r.kind === "refused" || r.kind === "refused_malformed") return "inert";
  const media = mediaOf(t);
  const av = media === "audio" || media === "video";
  // A bare Org reference that the owner reads as a file is OG's image form.
  const imageOnly = row.origin === "img-macro"
    || (link?.url.type === "page_ref" && (["web", "attachment", "graph_file"].includes(r.kind) || media === "image"));
  // An image with no graph asset and no web URL renders nothing.
  if (imageOnly) return r.kind === "attachment" ? `image:${r.name}` : r.kind === "web" ? "image-web" : "none";
  if (t.pdf?.kind === "asset_reader") return `asset-pdf:${t.pdf.name}`;
  if (t.pdf?.kind === "outside_reader") return `outside-pdf:${r.kind === "file_url" ? r.url : filePathUrl(resolved(r))}`;
  if (row.origin === "md-embed") {
    if (r.kind === "attachment") return av ? `media:${r.name}` : `image:${r.name}`;
    if (r.kind === "web") return av ? "media-web" : "image-web";
    if (["graph_file", "outside_file", "drive", "fragment"].includes(r.kind) && !isPdfTarget(t.dest)) return av ? "media:none" : "none";
  }
  if (r.kind === "web" && row.origin === "md-link" && /^https?:\/\//i.test(link!.full.trimStart()) && (av || media === "image")) {
    return av ? "media-web" : "image-web";
  }
  if (r.kind === "attachment") return `attachment:${r.name}`;
  if (r.kind === "graph_file") return `graph-file:${r.path}`;
  if (r.kind === "outside_file" || r.kind === "drive") return `open:${filePathUrl(resolved(r))}`;
  if (r.kind === "file_url") return `open:${r.url}`;
  return `open:${link ? linkDestination(link.url, link.full) : row.dest ?? row.source}`;
}

const ticks = async () => { for (let i = 0; i < 5; i++) await Promise.resolve(); };

/** Render the row with develop's renderer and click it; name what happened. */
async function rendered(row: Row): Promise<string> {
  if (row.origin === "page-icon") return `icon:${iconImage(row.source, row.page!)?.rel ?? "none"}`;
  if (row.origin === "html-resource") {
    const path = rawHtmlPresentation(row.source).localImages.find((image) => image !== null);
    return path ? `local-image:${path}` : "browser";
  }
  const cached = vi.spyOn(assetCache, "acquireCachedAssetBlob").mockReturnValue(undefined);
  vi.spyOn(assetCache, "acquireAssetBlob").mockReturnValue(new Promise(() => {}));
  const stream = vi.spyOn(backend(), "streamAsset").mockResolvedValue("");
  const openAsset = vi.spyOn(backend(), "openAsset").mockResolvedValue(undefined);
  const openGraphFile = vi.spyOn(backend(), "openGraphFile").mockResolvedValue(undefined);
  const openPdf = vi.spyOn(panes, "openPdf").mockReturnValue(null);
  const open = vi.spyOn(outbound, "openOutboundLink").mockResolvedValue(undefined);
  const host = document.createElement("div");
  document.body.append(host);
  const dispose = render(() => <InlineText text={row.source} format={row.format} />, host);
  try {
    await ticks();
    const page = host.querySelector("a.page-ref");
    if (page) return `page:${page.getAttribute("data-ref")}`;
    if (cached.mock.calls.length) return `image:${cached.mock.calls[0][0]}`;
    if (stream.mock.calls.length) return `media:${stream.mock.calls[0][0]}`;
    const media = host.querySelector("video, audio");
    if (media) return /^https?:/.test(media.getAttribute("src") ?? "") ? "media-web" : "media:none";
    const img = host.querySelector("img");
    if (img) return /^https?:/.test(img.getAttribute("src") ?? "") ? "image-web" : "image:none";
    const refused = host.querySelector("span.unsafe-link");
    if (refused) return "inert";
    const anchor = host.querySelector("a");
    if (!anchor) return "none";
    anchor.click();
    await ticks();
    if (openAsset.mock.calls.length) return `attachment:${openAsset.mock.calls[0][0]}`;
    if (openGraphFile.mock.calls.length) return `graph-file:${openGraphFile.mock.calls[0][0]}`;
    if (openPdf.mock.calls.length) {
      const [file, , , , options] = openPdf.mock.calls[0];
      return `${options?.externalRead ? "outside-pdf" : "asset-pdf"}:${file}`;
    }
    if (open.mock.calls.length) return `open:${open.mock.calls[0][0]}`;
    return "inert";
  } finally { dispose(); }
}

/** Follow the row's link with the caret in it; name what happened as `rendered` does. */
async function followed(row: Row): Promise<string> {
  const openPage = vi.spyOn(pages, "open").mockImplementation(() => {});
  const image = vi.spyOn(assetCache, "acquireAssetBlob").mockReturnValue(new Promise(() => {}));
  const openAsset = vi.spyOn(backend(), "openAsset").mockResolvedValue(undefined);
  const openGraphFile = vi.spyOn(backend(), "openGraphFile").mockResolvedValue(undefined);
  const openPdf = vi.spyOn(panes, "openPdf").mockReturnValue(null);
  const open = vi.spyOn(outbound, "openOutboundLink").mockResolvedValue(undefined);
  setLightbox(null);
  const found = followLinkUnderCaret({ read: () => ({ text: row.source, caret: 1, format: row.format }) });
  await ticks();
  if (!found) return "nothing";
  if (openPage.mock.calls.length) return `page:${pageIdentityKey((openPage.mock.calls[0][0] as unknown as { name: string }).name)}`;
  if (image.mock.calls.length) return `image:${image.mock.calls[0][0]}`;
  if (lightbox()) return "image-web";
  if (openAsset.mock.calls.length) return `attachment:${openAsset.mock.calls[0][0]}`;
  if (openGraphFile.mock.calls.length) return `graph-file:${openGraphFile.mock.calls[0][0]}`;
  if (openPdf.mock.calls.length) {
    const [file, , , , options] = openPdf.mock.calls[0];
    return `${options?.externalRead ? "outside-pdf" : "asset-pdf"}:${file}`;
  }
  return open.mock.calls.length ? `open:${open.mock.calls[0][0]}` : "silent";
}

/** What the key does where the click's answer is a player or nothing: a player has its
 * own controls, so the key opens its file; a dead form is not a link to follow. */
function keyAnswer(row: Row, click: string, dest: string): string[] {
  // The one difference kept: Logseq's Org page form `[[file:Page.org]]` is a page
  // reference to the key, rename and backlinks (UI-CM-ORG-FILE-LINK-LEGACY-FORMAT).
  if (row.id === "org-page-file") return ["page:other"];
  if (click.startsWith("media:") && click !== "media:none") return [click.replace("media:", "attachment:")];
  if (click.startsWith("media")) return [`open:${dest}`];
  if (!dest.trim()) return ["nothing"];
  if (click === "none" || click === "image:none") return ["nothing"];
  if (click === "inert") return ["nothing", `open:${dest}`]; // the opener refuses it aloud
  return [click];
}

it("reads back every name an attachment writer writes", () => {
  for (const name of ["a.pdf", "a b.png", "100%.png", "a%20b.png", "a%2520b.pdf", "a(1).txt", "笔记.png"]) {
    for (const format of ["md", "org"] as const) {
      const source = assetMarkdown(name, { format, label: "x" });
      const link = first(parseBlock(source, format === "org"), "link") as Link | null;
      const url = link!.url;
      const origin = format === "md" ? (link!.image ? "md-embed" : "md-link") : url.type === "page_ref" ? "org-bare" : "org-link";
      const { route } = localTarget({ url, full: link!.full }, origin);
      expect(route, source).toEqual({ kind: "attachment", name });
    }
  }
});

describe("the local-target table (one owner, every answerer pinned)", () => {
  it("covers every origin", () => {
    expect(new Set(rows.map((row) => row.origin))).toEqual(new Set(["md-link", "md-embed", "org-link", "org-bare", "img-macro", "html-resource", "page-icon"]));
  });

  it("is pure and cheap: the whole table through the wasm owner", () => {
    const inputs = rows.map(destinationOf);
    const started = performance.now();
    for (let i = 0; i < 100; i++) rows.forEach((row, n) => localTarget(inputs[n].destination, row.origin));
    const perTable = (performance.now() - started) / 100;
    console.info(`local target: ${rows.length} rows in ${perTable.toFixed(3)} ms per table`);
  });

  for (const row of rows) {
    it(`${row.id}: ${row.source}`, async () => {
      const { destination, link } = destinationOf(row);
      const owner = localTarget(destination, row.origin);
      const today = await rendered(row);
      const projection = projected(row, owner, link);
      if (RECORD) {
        console.log(`REC ${JSON.stringify({ id: row.id, owner: describeTarget(owner), renderer: today, projected: projection })}`);
        return;
      }
      expect(describeTarget(owner), "the owner's answer").toBe(row.owner);
      expect(today, "develop's renderer").toBe(row.today.renderer);
      expect(projection !== today, `owner and renderer differ (${projection} vs ${today}); change: ${row.change.renderer}`)
        .toBe(row.change.renderer !== null);
      if (row.origin === "page-icon" || row.origin === "html-resource" || row.origin === "img-macro") return;
      vi.restoreAllMocks();
      expect(keyAnswer(row, today, owner.dest), "the follow-link key opens what the click opens").toContain(await followed(row));
    });
  }
});

describe("AssetName is made only by the owner's wrapper", () => {
  it("rejects a plain string at compile time", () => {
    // @ts-expect-error a string is not an AssetName: only localTarget makes one.
    const name: AssetName = "photo.png";
    expect(name).toBe("photo.png");
  });
});

it.each(["a%20b.pdf", "a b.pdf", "%61.pdf", "a.pdf"])("keeps the raw label %s without a graph root", label => {
  setGraphMeta(null);
  const open = vi.spyOn(panes, "openPdf").mockReturnValue(null);
  const host = document.createElement("div");
  document.body.append(host);
  const dispose = render(() => <InlineText text={`![](docs/${label})`} format="md" />, host);
  try {
    host.querySelector("a")!.click();
    expect(open).toHaveBeenCalledWith(decodeURIComponent(label), label);
  } finally { dispose(); setGraphMeta({ root: ROOT } as GraphMeta); }
});

it("loads the full web token of a sized image macro", () => {
  const host = document.createElement("div");
  document.body.append(host);
  const dispose = render(() => <InlineText text="{{img https://example.com/a.png?x=1 100 80}}" />, host);
  try { expect(host.querySelector("img")?.src).toBe("https://example.com/a.png?x=1"); }
  finally { dispose(); }
});

describe("Local asset names keep # and ? except a final positive PDF page", () => {
  function checkPdf(name: string, tail: string, page: number | undefined, embed: boolean) {
    const file = decodeURIComponent(name);
    const dest = "../assets/" + name + tail;
    const open = vi.spyOn(panes, "openPdf").mockReturnValue(null);
    const host = document.createElement("div");
    document.body.append(host);
    const dispose = render(() => <InlineText text={`${embed ? "!" : ""}[Paper](${dest})`} format="md" />, host);
    try {
      host.querySelector("a")!.click();
      expect(open).toHaveBeenCalledOnce();
      expect(open.mock.calls[0][0]).toBe(file);
      expect(open.mock.calls[0][1]).toBe("Paper");
      expect(open.mock.calls[0][2]).toBe(page);
      expect(localTarget({ text: dest }, embed ? "md-embed" : "md-link").pdf).toEqual({ kind: "asset_reader", name: file, label: name, page });
    } finally { dispose(); }
  }

  for (const delimiter of ["#", "?"]) {
    for (const stem of ["part", "part.pdf", "part#one"]) {
      const file = stem + delimiter + "2.PDF";
      for (const tail of ["", "#page=2"]) {
        it("follows the annotation link to " + file + tail, () => {
          checkPdf(file, tail, tail ? 2 : undefined, false);
        });
      }
    }
  }
  for (const stem of ["doc", "part%232", "part#2", "part.pdf?2"]) {
    it("opens " + stem + ".pdf at the requested page", () => checkPdf(stem + ".pdf", "#page=2", 2, true));
    it.each(["?x=1", "?x=1#page=2", "#page=0", "#page=2x", "?next=/a.jpg", "#page=4294967296", "#page=+1"])(
      "keeps literal text in " + stem + ".pdf%s", async tail => {
        const source = `![Paper](../assets/${stem}.pdf${tail})`;
        const name = decodeURIComponent(stem) + ".pdf" + (tail === "?x=1#page=2" ? "?x=1" : tail);
        expect(await rendered({ ...rows[0], source, format: "md", origin: "md-embed" })).toBe("image:" + name);
      });
  }
  it("uses the basename for an unlabelled bare PDF and keeps its page", () => {
    const open = vi.spyOn(panes, "openPdf").mockReturnValue(null);
    const host = document.createElement("div");
    document.body.append(host);
    const dispose = render(() => <InlineText text="![](doc.pdf#page=2)" format="md" />, host);
    try {
      const link = host.querySelector("a")!;
      expect(link.textContent).toContain("doc.pdf");
      expect(link.textContent).not.toContain("#page");
      link.click();
      expect(open).toHaveBeenCalledWith("doc.pdf", "doc.pdf", 2);
    } finally { dispose(); }
  });

  it.each(["#page=2", "?x=1", "?x=1#page=2"])("opens a non-PDF file with %s", async tail => {
    const source = `[File](../assets/part%232.txt${tail})`;
    expect(await rendered({ ...rows[0], source, format: "md", origin: "md-link" })).toBe("attachment:part#2.txt" + (tail.startsWith("?") ? "?x=1" : ""));
  });
});
