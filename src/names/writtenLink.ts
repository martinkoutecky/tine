import { isQuickShareViewer } from "../interface";
import { mime_from_path } from "../interface/wasm/lsdoc_wasm";
import { graphMeta } from "../graphSession";
import { isMobilePlatform } from "../nativeChrome";
import { isPdfTarget } from "../media";
import type { Format, LinkInline } from "../text/ast";
import {
  filePathUrl, isSchemeLess, localTarget, mediaSource, resolveFileTarget, webUrlPrefix,
  type AnchorDecision, type AssetName, type LocalFileRoute, type MediaSource,
} from "./link";

/** What acting on a written link does: a click on its rendered form and the
 * follow-link key both do exactly this. `label` is the PDF's own when the link has none.
 * A file's `path` is the full one and `url` opens it when it is outside the graph, both
 * for the graph folder at the moment they are read. */
export type WrittenLink =
  | { kind: "page"; name: string }
  | { kind: "block"; id: string }
  | { kind: "refused"; dest: string }
  | { kind: "share"; dest: string }
  | { kind: "outsidePdf"; dest: string; path: string; label: string }
  | { kind: "pdf"; name: AssetName; page?: number; label: string }
  | { kind: "media"; dest: string; source: MediaSource; media: "video" | "audio"; file: string }
  | { kind: "image"; source: MediaSource }
  | { kind: "asset"; dest: string; decision: AnchorDecision; name: AssetName }
  | { kind: "file"; dest: string; decision: AnchorDecision; target: LocalFileRoute; readonly path: string; readonly url: string | null }
  | { kind: "url"; dest: string; decision: AnchorDecision };

/** The one reading of an accepted link: the link owner's answer, as this window
 * can act on it (the outside-PDF reader is desktop only). O(destination bytes), no I/O. */
export function writtenLink(s: LinkInline, format: Format | undefined): WrittenLink {
  const { url } = s;
  if (url.type === "block_ref") return { kind: "block", id: url.v };
  if (url.type === "page_ref" && format !== "org") return { kind: "page", name: url.v };
  const orgBare = url.type === "page_ref";
  const origin = orgBare ? "org-bare" : format === "org" ? "org-link" : s.image ? "md-embed" : "md-link";
  const desktopPdf = (s.image || format === "org") && !isMobilePlatform && !isQuickShareViewer();
  const root = desktopPdf ? (graphMeta()?.root ?? "") : "";
  const { dest, decision, route, pdf } = localTarget({ url, full: s.full }, origin, root);
  if (route.kind === "page_ref") return { kind: "page", name: route.name };
  if (orgBare && route.kind === "drive") return { kind: "page", name: url.v };
  if (route.kind === "refused_malformed") return { kind: "refused", dest };
  const relative = isSchemeLess(decision), web = decision === "web";
  const source = mediaSource(route);
  if (orgBare && (relative || web)) return { kind: "image", source };
  const file = route.kind === "graph_file" || route.kind === "outside_file" || route.kind === "drive" ? route : null;
  if (isQuickShareViewer() && (source?.asset !== undefined || file !== null)) return { kind: "share", dest };
  if (desktopPdf && pdf?.kind === "outside_reader" && pdf.path) {
    const { path } = pdf;
    return { kind: "outsidePdf", dest: route.kind === "file_url" ? dest : filePathUrl(path), path, label: path.split("/").pop()! };
  }
  if (pdf && (pdf.kind === "asset_reader" || (pdf.fallback !== null && s.image))) {
    const name = pdf.kind === "asset_reader" ? pdf.name : pdf.fallback!;
    return { kind: "pdf", name, page: pdf.page, label: pdf.label ?? "" };
  }
  // Logseq auto-embeds bare web URLs, leaving labelled links alone.
  if ((s.image && (relative || web)) || (web && webUrlPrefix(s.full.trimStart()))) {
    const path = source?.asset ?? ("path" in route ? route.path : "");
    const mime = mime_from_path(path);
    if (mime.startsWith("video/") || mime.startsWith("audio/"))
      return { kind: "media", dest, source, media: mime.startsWith("video/") ? "video" : "audio", file: path.split("/").pop()! };
    if (mime.startsWith("image/") || (s.image && !isPdfTarget(path || dest))) return { kind: "image", source };
  }
  if (source?.asset !== undefined) return { kind: "asset", dest, decision, name: source.asset };
  if (!file) return { kind: "url", dest, decision };
  return {
    kind: "file", dest, decision, target: file,
    get path() { return resolveFileTarget(file, graphMeta()?.root ?? ""); },
    get url() { return file.kind === "graph_file" ? null : filePathUrl(this.path); },
  };
}
