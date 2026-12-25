import type { JSX } from "solid-js";
import { outboundAnchorAttrs } from "./ExternalLink";
import { openWrittenLink } from "../navigation";
import type { WrittenLink } from "../names";
import type { SpanDomAttrs } from "./spans";

/** A graph-authored file path (GH #457), opened by `openWrittenLink`; its title is the
 * full path. Cost: one native command per click. */
export function RelativeFileLink(props: {
  link: Extract<WrittenLink, { kind: "file" }>;
  spanAttrs?: SpanDomAttrs;
  children: JSX.Element;
}): JSX.Element {
  return (
    <a
      class="external-link file-link"
      title={props.link.path}
      {...(props.spanAttrs ?? {})}
      {...outboundAnchorAttrs(props.link.dest, props.link.decision, () => openWrittenLink(props.link))}
    >
      {props.children}
    </a>
  );
}
