import { openPdf } from "../navigation";
import type { AssetName } from "../localTarget";
import type { SpanDomAttrs } from "./spans";

export function PdfAssetLink(props: { name: AssetName; fallback: string; page?: number; label?: string; spanAttrs?: SpanDomAttrs }) {
  const label = props.label || props.fallback;
  return <a class="external-link pdf-link" {...(props.spanAttrs ?? {})} onClick={(e) => {
    e.stopPropagation();
    if (props.page) openPdf(props.name, label, props.page);
    else openPdf(props.name, label);
  }}>📄 {label}</a>;
}
