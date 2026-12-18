// One edited buffer owns its parsed facts. Keep the visible projection and
// facets together until raw/format changes; never seed a fabricated render AST.
// O(block bytes), one visible-buffer parse when extending an accepted drawer.
// Other mutations, other surfaces and rendering after edit exit read raw normally.
import { blockRegions, type BlockIdentityFacts } from "../render/parse";
import { facetsOf, type Facets } from "../render/facets";
import { own_numbered } from "../render/wasm/lsdoc_wasm.js";
import { existingBlockId } from "../document";
import { editorHidePolicy, hides, joinSession, splitProps, type HidePolicy, type PropFormat } from "../text";

/** Project retained Org rows in their editor order, using the text owner's list rule. */
function withRetainedProperties(facts: Facets, retained: [string, string][], ownCount: number): Facets {
  if (!retained.length) return facts;
  const properties = [...facts.properties.slice(0, ownCount), ...retained, ...facts.properties.slice(ownCount)];
  return { ...facts, properties, ownNumbered: own_numbered(JSON.stringify(properties)) };
}

export function propertyEditorSession() {
  let edited: { raw: string; format: PropFormat; hide: HidePolicy; hiddenFacts: [string, string][]; parts: ReturnType<typeof splitProps>; facets: Facets; identity: BlockIdentityFacts } | undefined;
  let replaced: { raw: string; format: PropFormat; hide: HidePolicy } | undefined;
  return {
    begin() { edited = undefined; replaced = undefined; },
    identity(raw: string, format: PropFormat): BlockIdentityFacts {
      return edited?.raw === raw && edited.format === format ? edited.identity
        : { raw, format, value: existingBlockId(raw, format) };
    },
    facets(raw: string, format: PropFormat): Facets {
      return edited?.raw === raw && edited.format === format ? edited.facets : facetsOf(raw, format);
    },
    split(raw: string, hide: HidePolicy, format: PropFormat) {
      hide = editorHidePolicy(hide);
      if (replaced && (replaced.raw !== raw || replaced.format !== format || replaced.hide !== hide)) replaced = undefined;
      if (edited?.raw === raw && edited.format === format && edited.hide === hide) return edited.parts;
      edited = undefined;
      return splitProps(raw, hide, format);
    },
    join(visible: string, hidden: string, previous: string, hide: HidePolicy, format: PropFormat) {
      hide = editorHidePolicy(hide);
      const was = replaced?.raw === previous && replaced.format === format && replaced.hide === hide;
      const [raw, now, typedDrawer] = joinSession(visible, hidden, format, previous, hide, was);
      replaced = now ? { raw, format, hide } : undefined;
      const own = visible.includes(format === "org" ? ":" : "::")
        ? blockRegions(visible, format).properties.filter((p) => p.primary) : [];
      const previousHidden = () => {
        if (edited?.raw === previous && edited.format === format && edited.hide === hide) return edited.hiddenFacts;
        const prior = blockRegions(previous, format).properties.filter((p) => p.primary).map((p): [string, string] => [p.key, p.value]);
        return prior.filter(([key]) => hides(hide, key, prior));
      };
      // joinSession reattaches these accepted hidden facts to the parsed visible
      // primary properties. Supply that complete context without a second parse
      // of the rejoined Org buffer on every keystroke.
      const properties = own.length ? [...own.map((p): [string, string] => [p.key, p.value]), ...previousHidden()] : [];
      const typedHidden = own.some((p) => hides(hide, p.key, properties));
      const regrouped = !typedHidden && !typedDrawer && format === "md" && hidden !== "" && own.length > 0
        && splitProps(raw, hide, format).visible !== visible;
      if (typedHidden || typedDrawer || regrouped) {
        // A property or drawer typed by hand stays in this active buffer until
        // exit. Reentry uses the ordinary split and hides it.
        // Saving may also gather later Markdown properties into the first group
        // OG reads. Keep that saved layout out of the live text and caret, as OG
        // does in handler/editor.cljs::wrap-parse-block / editor-on-change!.
        const retained = previousHidden();
        const facts = facetsOf(visible, format);
        edited = { raw, format, hide, hiddenFacts: retained, parts: { visible, hidden },
          identity: { raw, format, value: existingBlockId(raw, format) },
          facets: format === "org" ? withRetainedProperties(facts, retained, own.length) : facetsOf(raw, format) };
      } else if (format === "org" && hidden && own.length) {
        const retained = previousHidden();
        const priorIdentity = this.identity(previous, format).value;
        const facts = facetsOf(visible, format);
        const hiddenFacts = own.filter((p) => hides(hide, p.key, properties)).map((p): [string, string] => [p.key, p.value]);
        const parts = splitProps(visible, hide, format);
        edited = { raw, format, hide, hiddenFacts: [...hiddenFacts, ...retained], identity: { raw, format, value: blockRegions(visible, format).id?.value ?? priorIdentity },
          parts: { visible: parts.visible, hidden: [parts.hidden, hidden].filter(Boolean).join("\n") },
          facets: withRetainedProperties(facts, retained, own.length) };
      } else edited = undefined;
      return raw;
    },
  };
}
