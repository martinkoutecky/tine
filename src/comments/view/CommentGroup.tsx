import { createContext, createUniqueId, For, Show, useContext, type JSX } from "solid-js";
import { Block, SurfaceContext } from "../../render";
import { CommentQuoteHeader } from "./CommentParts";
import { blockWritable, formatForBlock, node } from "../../document";
import { ownSelectionSurface, bindOutlineSelection, createOutlineOwner, OutlineBlankOwner } from "../../actions";
import { anchorQuote, quoteSelectorOf } from "../comments";
import { facetsOf } from "../../render/facets";
import { appendThreadForPassage } from "../commentActions";
import { t } from "../../i18n";
import { passageKey } from "../commentGroups";
import { blockNodeBinding } from "../../editor/nodeBinding";

export const CommentGroupContext = createContext<() => readonly string[]>();
export function quoteInGroup(id: string): () => boolean {
  const group = useContext(CommentGroupContext);
  return () => !!group && group().length > 1 && group().includes(id);
}

/** Each root retains its own message actions, reply composer and future resolve
 * action slot. Only the passage header and outer card are shared. */
export function CommentGroup(props: { ids: readonly string[]; render?: (id: string) => JSX.Element }): JSX.Element {
  const surface = useContext(SurfaceContext);
  const selectionSurface = `comment-group:${createUniqueId()}`;
  const scope = { get roots() { return props.ids; } };
  const owner = createOutlineOwner({ surface: selectionSurface, scope });
  ownSelectionSurface(selectionSurface, undefined, surface);
  const first = () => props.ids[0];
  const firstNode = blockNodeBinding(first).node;
  const selector = () => quoteSelectorOf(facetsOf(firstNode().raw, formatForBlock(first())).properties);
  const resolved = () => {
    const parent = node(firstNode().parent!);
    const quote = selector();
    return !!parent && !!quote && passageKey(anchorQuote(parent.raw, quote, formatForBlock(first()))) !== null;
  };
  return <div class="comment-group" data-comment-group={first()}
    ref={el => bindOutlineSelection(el, owner)}>
    <Show when={props.ids.length > 1}><CommentQuoteHeader parentId={firstNode().parent} selector={selector()} /></Show>
    <CommentGroupContext.Provider value={() => props.ids}>
      <OutlineBlankOwner.Provider value={owner}>
        <For each={scope.roots}>{id => props.render ? props.render(id) : <Block id={id} />}</For>
      </OutlineBlankOwner.Provider>
    </CommentGroupContext.Provider>
    <Show when={blockWritable(first()) && resolved()}>
      {/* Keep blur from collapsing the empty composer and moving this button during its press. */}
      <button type="button" class="comment-new-thread" onMouseDown={e => { e.preventDefault(); e.stopPropagation(); }} onClick={e => { e.stopPropagation(); appendThreadForPassage(first(), surface); }}>{t("comment-new-thread")}</button>
    </Show>
  </div>;
}
