import { createMemo, ErrorBoundary, type JSX } from "solid-js";
import { formatForBlock, node } from "../document";
import type { Format } from "../text/ast";
import { crumbLineLabel } from "./block";
import { InlineText } from "./inline";

type Props = { id: string; raw?: string; recoverInlineFailure?: boolean }
  | { text: string; format?: Format | null };

/** Draw a loaded ancestor or a result's preloaded crumb. Reads one block body. */
export function AncestorCrumb(props: Props): JSX.Element {
  const source = createMemo(() => {
    if ("text" in props) return { text: props.text, format: props.format };
    const format = formatForBlock(props.id);
    return { text: crumbLineLabel(props.raw ?? node(props.id)?.raw ?? "", format), format };
  });
  const draw = () => <InlineText text={source().text} format={source().format} />;
  return "recoverInlineFailure" in props && props.recoverInlineFailure
    ? <ErrorBoundary fallback={error => <span title={String(error)}>{source().text}</span>}>{draw()}</ErrorBoundary>
    : draw();
}
