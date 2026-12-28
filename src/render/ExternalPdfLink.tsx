import { openWrittenLink } from "../navigation";
import type { SpanDomAttrs } from "./spans";

/** A PDF outside the graph, drawn by the host; the click opens Tine's reader. */
export function ExternalPdfLink(props: { dest: string; path: string; label: string; spanAttrs?: SpanDomAttrs }) {
  return <a class="external-link pdf-link" title={props.path} {...(props.spanAttrs ?? {})} onClick={(e) => {
    e.preventDefault(); e.stopPropagation();
    openWrittenLink({ kind: "outsidePdf", dest: props.dest, path: props.path, label: props.label });
  }}>📄 {props.label}</a>;
}
