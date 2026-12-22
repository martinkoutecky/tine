import { createMemo, For, Show, useContext, type JSX } from "solid-js";
import type { Format } from "../text/ast";
import { propertyKeyNorm, propertyValueFace } from "./block";
import { graphConfig } from "../graphSession";
import { EmbedProperty } from "./EmbedMacro";
import { InlineText, PageRef } from "./inline";
import { QueryLocationContext, queryBlockLocation, queryPageLocation } from "./queryLocation";

/** OG's linkable properties (alias/tags and every `:property/separated-by-commas`
 * key) display their parsed reference set, each comma item a page link.
 * Tokenization and plain-member extraction are shared with native property
 * atomization; the stored text stays untouched. Other properties retain their
 * inline text. */
export function PagePropertyValue(props: {
  propertyKey: string;
  value: string;
  format: Format;
  blockId?: string;
  page?: { kind?: string; name?: string };
  macroExpansion?: boolean;
}): JSX.Element {
  const parent = useContext(QueryLocationContext);
  const location = () => {
    const host = parent ?? (props.blockId ? queryBlockLocation(props.blockId)
      : props.page ? queryPageLocation(props.page.kind, props.page.name) : undefined);
    return host && `${host}/property/${JSON.stringify(propertyKeyNorm(props.propertyKey))}`;
  };
  const face = createMemo(() => propertyValueFace(props.propertyKey, props.value, props.format, graphConfig().linkable_property_keys));
  const names = () => { const f = face(); return typeof f === "string" ? [] : f; };
  return (
    <Show when={names().length > 0}
      fallback={<Show when={face() === "inline"} fallback={props.value}>
        <QueryLocationContext.Provider value={location()}>
          <EmbedProperty.Provider value={props}>
            <InlineText text={props.value} format={props.format} blockId={props.blockId} macroExpansion={props.macroExpansion} />
          </EmbedProperty.Provider>
        </QueryLocationContext.Provider>
      </Show>}>
      <For each={names()}>
        {(name, index) => <>{index() > 0 ? ", " : ""}<PageRef origin="written" name={name} alias={name} blockId={props.blockId} /></>}
      </For>
    </Show>
  );
}
