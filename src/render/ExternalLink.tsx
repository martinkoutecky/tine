import type { JSX } from "solid-js";
import { openOutboundLink } from "../navigation";
import { DEFERRED_HREF, anchorDecision, anchorKeepsHref, type AnchorDecision } from "../names";

/** Display file: URL paths with the same WHATWG parsing used by the native
 * gate. The original URL still goes to that gate, including remote hosts. */
export function fileUrlTitle(dest: string): string | undefined {
  if (!/^file:/i.test(dest)) return undefined;
  try {
    const url = new URL(dest);
    const path = decodeURIComponent(url.pathname);
    return url.hostname ? `//${url.hostname}${path}` : path.replace(/^\/([a-z]:\/)/i, "$1");
  } catch { return dest; }
}

/** The readable name of the file a web address ends in; one that does not decode stays as written. */
export function webFileName(url: string): string {
  const name = url.slice(url.lastIndexOf("/") + 1);
  try { return decodeURIComponent(name); } catch { return name; }
}

/**
 * An outbound link in graph-authored content (master b61bb9d25303, I-22).
 * The scheme controls the href. Activation goes through `openOutboundLink`.
 */
export function ExternalLink(props: { dest: string; class?: string; children: JSX.Element }): JSX.Element {
  return (
    <a
      class={props.class ?? "external-link"}
      target="_blank"
      rel="noreferrer"
      {...outboundAnchorAttrs(props.dest, anchorDecision(props.dest), () => void openOutboundLink(props.dest))}
    >
      {props.children}
    </a>
  );
}

/** Anchor attributes for a graph-authored link. Deferred links have keyboard
 * activation through the same route as a click. Refused anchors stay inert. */
export function outboundAnchorAttrs(
  dest: string,
  decision: AnchorDecision,
  activate: () => void,
): JSX.AnchorHTMLAttributes<HTMLAnchorElement> {
  const run = (event: Event) => {
    event.preventDefault();
    event.stopPropagation();
    activate();
  };
  if (anchorKeepsHref(decision)) return { href: dest, onClick: run };
  if (decision === "drop") return {};
  return {
    role: "link", tabindex: 0, onClick: run,
    onKeyDown: (event) => { if (event.key === "Enter") run(event); },
  };
}

/** Delegate click and Enter from sanitized raw HTML and Hiccup to consent. */
export function activateDeferredAnchor(event: MouseEvent | KeyboardEvent): void {
  if ("key" in event && event.key !== "Enter") return;
  const node = event.target as Node | null;
  const element = node?.nodeType === 1 ? (node as Element) : node?.parentElement;
  const dest = element?.closest(`a[${DEFERRED_HREF}]`)?.getAttribute(DEFERRED_HREF);
  if (!dest) return;
  event.preventDefault();
  event.stopPropagation();
  void openOutboundLink(dest);
}
