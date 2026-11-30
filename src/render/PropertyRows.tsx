import { For, Show, createMemo, type JSX } from "solid-js";
import type { Format } from "./ast";
import { PropertyKey } from "./PropertyKey";
import { PagePropertyValue } from "../components/PagePropertyValue";
import { isRenderHiddenProp, propertyKeyNorm } from "./block";
import { graphMeta } from "../graphSession";
import { isCommentBlock, isCommentPresentationKey } from "../comments";
import { node as docNode, threadRootOf } from "../document";

// OG block.cljs property-cp/properties-cp: a linked key and one row per key.
// Duplicate values collapse in file order (last wins), as extract-properties.
// Margin comments (vision §3.7): `author` is the block's author chip and a
// comment's quote keys are its header, so neither shows as a row.
export function visiblePropertyRows(entries: [string, string][], blockId: string | undefined, format: Format): (readonly [string, string])[] {
  const comment = blockId !== undefined
    && (isCommentBlock(entries, (docNode(blockId)?.parent ?? null) !== null)
      || entries.some(([key]) => ["tine.date", "tine.resolved"].includes(propertyKeyNorm(key))) && threadRootOf(blockId, format) !== null);
  return [...new Map(entries.map(([key, value]) =>
    [propertyKeyNorm(key), value] as const))].filter(([key]) =>
    !isRenderHiddenProp(key, graphMeta()?.block_hidden_properties ?? [])
    && (blockId === undefined || !isCommentPresentationKey(key, comment)));
}

export function PropertyRows(props: {
  entries: [string, string][]; format: Format; blockId?: string; macroExpansion?: boolean;
}): JSX.Element {
  const visible = createMemo(() => visiblePropertyRows(props.entries, props.blockId, props.format));
  return <Show when={visible().length > 0}>
    <span class="block-properties">
      <For each={visible()}>{([key, value]) => <span class="prop block-property">
        <span class="prop-key block-property-key"><PropertyKey name={key} blockId={props.blockId} /></span>{": "}
        <span class="prop-value block-property-val"><PagePropertyValue propertyKey={key} value={value} format={props.format} blockId={props.blockId} macroExpansion={props.macroExpansion} /></span>
      </span>}</For>
    </span>
  </Show>;
}
