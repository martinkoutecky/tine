import { For, Show, createMemo, type JSX } from "solid-js";
import type { Format } from "../text/ast";
import { PropertyKey } from "./PropertyKey";
import { PagePropertyValue } from "./PagePropertyValue";
import { isRenderHiddenProp, propertyKeyNorm } from "./block";
import { graphConfig } from "../graphSession";
import { isCommentBlock, isCommentPresentationKey } from "../text";
import { node as docNode, threadRootOf } from "../document";

// OG block.cljs property-cp/properties-cp: a linked key and one row per key.
// Duplicate values collapse in file order (last wins), as extract-properties.
export function PropertyRows(props: {
  entries: [string, string][]; format: Format; blockId?: string; macroExpansion?: boolean;
}): JSX.Element {
  const visible = createMemo(() => {
    // Margin comments (vision §3.7): `author` is the block's author chip and a
    // comment's quote keys are its header, so neither shows as a row.
    const comment = props.blockId !== undefined
      && (isCommentBlock(props.entries, (docNode(props.blockId)?.parent ?? null) !== null)
        || props.entries.some(([key]) => ["tine.date", "tine.resolved"].includes(propertyKeyNorm(key))) && threadRootOf(props.blockId, props.format) !== null);
    return [...new Map(props.entries.map(([key, value]) =>
      [propertyKeyNorm(key), value] as const))].filter(([key]) =>
      !isRenderHiddenProp(key, graphConfig().block_hidden_properties)
      && (props.blockId === undefined || !isCommentPresentationKey(key, comment)));
  });
  return <Show when={visible().length > 0}>
    <span class="block-properties">
      <For each={visible()}>{([key, value]) => <span class="prop block-property" data-property={key}>
        <span class="prop-key block-property-key"><PropertyKey name={key} blockId={props.blockId} /></span>{": "}
        <span class="prop-value block-property-val"><PagePropertyValue propertyKey={key} value={value} format={props.format} blockId={props.blockId} macroExpansion={props.macroExpansion} /></span>
      </span>}</For>
    </span>
  </Show>;
}
