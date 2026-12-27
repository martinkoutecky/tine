// One edited buffer owns its parsed facts. Keep the visible projection and
// facets together until raw/format changes; never seed a fabricated render AST.
// O(block bytes), one visible-buffer parse when extending an accepted drawer.
// Other mutations, other surfaces and rendering after edit exit read raw normally.
import { type BlockIdentityFacts } from "../text/parse";
import { facetsOf, type Facets, editorHidePolicy, joinSession, splitProps, type HidePolicy, type PropFormat } from "../text";
import { own_numbered } from "../interface/wasm/lsdoc_wasm.js";
import { existingBlockId } from "./edits/identity";

/** Project retained Org rows in their editor order, using the text owner's list rule. */
function withRetainedProperties(facts: Facets, retained: [string, string][], ownCount: number): Facets {
  if (!retained.length) return facts;
  const properties = [...facts.properties.slice(0, ownCount), ...retained, ...facts.properties.slice(ownCount)];
  return { ...facts, properties, ownNumbered: own_numbered(JSON.stringify(properties)) };
}

export function propertyEditorSession() {
  let edited: { raw: string; format: PropFormat; hide: HidePolicy; hiddenFacts: [string, string][]; parts: ReturnType<typeof splitProps>; facets: Facets; identity: BlockIdentityFacts } | undefined;
  let state: { raw: string; format: PropFormat; hide: HidePolicy; replaced: boolean; assigning: boolean } | undefined;
  return {
    begin() { edited = undefined; state = undefined; },
    identity(raw: string, format: PropFormat): BlockIdentityFacts {
      return edited?.raw === raw && edited.format === format ? edited.identity
        : { raw, format, value: existingBlockId(raw, format) };
    },
    facets(raw: string, format: PropFormat): Facets {
      return edited?.raw === raw && edited.format === format ? edited.facets : facetsOf(raw, format);
    },
    split(raw: string, hide: HidePolicy, format: PropFormat) {
      hide = editorHidePolicy(hide);
      if (state && (state.raw !== raw || state.format !== format || state.hide !== hide)) state = undefined;
      if (edited?.raw === raw && edited.format === format && edited.hide === hide) return edited.parts;
      edited = undefined;
      return splitProps(raw, hide, format);
    },
    join(visible: string, hidden: string, previous: string, hide: HidePolicy, format: PropFormat, coded?: string) {
      hide = editorHidePolicy(hide);
      const same = state?.raw === previous && state.format === format && state.hide === hide;
      const retained = edited?.raw === previous && edited.format === format && edited.hide === hide ? edited.hiddenFacts : undefined;
      const joined = joinSession(visible, hidden, format, previous, hide, same && state!.replaced, same && state!.assigning, retained, coded);
      const { raw, replaced, assigning, id } = joined;
      state = replaced || assigning ? { raw, format, hide, replaced, assigning } : undefined;
      edited = undefined;
      if ("buffer" in joined) {
        const { parts, hiddenFacts, count } = joined.buffer;
        edited = { raw, format, hide, parts, hiddenFacts,
          identity: { raw, format, value: id === undefined ? existingBlockId(raw, format) : id },
          facets: format === "org" ? withRetainedProperties(facetsOf(visible, format), hiddenFacts, count) : facetsOf(raw, format) };
      }
      return raw;
    },
  };
}
