import { openPdf } from "../navigation";
import { pdfAssetFile } from "../editor/annotation";
import { isQuickShareViewer } from "../publishedBackend";
import { ShareMedia } from "../quickShare/ShareMedia";
import type { SpanDomAttrs } from "./spans";

export function PdfAssetLink(props: { dest: string; tail: string; label?: string; spanAttrs?: SpanDomAttrs }) {
  if (isQuickShareViewer()) return <ShareMedia url={props.dest} label={props.label} />;
  const filename = pdfAssetFile(props.dest);
  const label = props.label || props.dest.split(/[/\\]/).pop() || props.dest;
  return <a class="external-link pdf-link" {...(props.spanAttrs ?? {})} onClick={(e) => {
    e.stopPropagation();
    // Logseq passes the authored URL to inflate-asset. Tine can target a reader page directly.
    const page = Number(/^[^#]*#page=(\d+)$/.exec(props.tail)?.[1]);
    if (Number.isSafeInteger(page) && page > 0) openPdf(filename, label, page);
    else openPdf(filename, label);
  }}>📄 {label}</a>;
}
