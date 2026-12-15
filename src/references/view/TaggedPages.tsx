import { t } from "../../i18n";
import { For, Show, createEffect, createSignal, type JSX } from "solid-js";
import { backend } from "../../backend";
import { answerCurrent, changed, floor, tick, type Stamp } from "../../changeKeys";
import type { QueryResult } from "../../query";
import { referenceKey } from "../referenceKeys";
import { graphOwner, latestOwner, readOwned } from "../../owned";
import { isPublishedExport } from "../../publishedBackend";
import { readOr } from "../../resourceRead";
import { PageRef } from "../../render";
import { ResourceFailure } from "../../components/ResourceFailure";
import { ReferenceDisclosure } from "../../components/ReferenceDisclosure";
import { createCollapsedRevision } from "../../actions";
import { StaleReferenceCount } from "./StaleReferenceCount";
import { sectionOverride, setSectionOverride } from "../referenceSectionState";
import { createGraphResource } from "../../graphResource";
import { comparePageListNames } from "../../pages";

/** OG page.cljs tagged-pages: list pages whose page tags contain this name or,
 * unlike OG (GH #715), any name in its alias group, the same group Linked
 * References use; a page tagging itself so is listed too, as in OG. The backend owns membership
 * (`tagged_pages`: normalization, Org, aliases); `(page-tags …)` queries stay
 * literal. Cost: one page scan per relevant tag change, O(pages), plus O(matches log
 * matches) display sorting. Read failures render a retry; stale graph reads are
 * discarded. Published exports have no live query engine and omit the section. */
export function TaggedPages(props: { name: string }): JSX.Element {
  const owners = {};
  const [collapsed, setCollapsed] = createSignal(sectionOverride("tagged", props.name) ?? false);
  createEffect(() => setCollapsed(sectionOverride("tagged", props.name) ?? false));
  const key = () => referenceKey("tags", props.name);
  const freshness = createCollapsedRevision(() => changed(key()), collapsed, () => props.name);
  const [answer, { refetch }] = createGraphResource<{ key: string; at: Stamp; answer: Extract<QueryResult, { anchor: "page" }> } | undefined, string>(
    () => isPublishedExport() ? null : freshness.revision(),
    async (_, { value }) => {
      const startTick = tick();
      if (value?.key === key() && answerCurrent(value.at, floor([key()]))) return value;
      const owner = latestOwner(owners, "tagged-pages", graphOwner());
      const result = await readOwned(owner, backend().taggedPages(props.name));
      if (result.kind === "stale") return undefined;
      const { rev, answer: found } = result.value;
      const diagnostic = found.diagnostics?.find(item => !item.disabled);
      if (diagnostic) throw new Error(diagnostic.message);
      if (found.anchor !== "page") throw new Error("Expected tagged pages");
      return { key: key(), at: { rev: BigInt(rev), tick: startTick }, answer: { ...found, pages: [...found.pages].sort((a, b) => comparePageListNames(a.name, b.name)) } };
    },
  );
  const shown = () => readOr(answer, undefined, "tagged pages");
  const rows = () => shown()?.answer;
  return <>
    <ResourceFailure of={answer} what="tagged pages" onRetry={() => void refetch()} />
    <Show when={rows()?.pages.length}>
      <section class="tagged-pages linked-references">
        <button type="button" class="references-header" aria-expanded={!collapsed()} onClick={() => {
          const value = !collapsed();
          setSectionOverride("tagged", props.name, value);
          setCollapsed(value);
        }}>
          <ReferenceDisclosure collapsed={collapsed()} />{t("tagged-pages-heading", { name: props.name })}
          <span class="references-count"> {rows()?.pages.length}</span><StaleReferenceCount stale={freshness.stale(shown()?.at, floor([key()]))} />
        </button>
        <Show when={!collapsed()}>
          <ul><For each={rows()?.pages}>{page => <li><PageRef origin="selected" name={page.name} alias={page.name} /></li>}</For></ul>
          <Show when={rows()?.exceeded}><div role="status">{t("tagged-pages-some-tagged-pages-are-omitted-because-the-query")}</div></Show>
        </Show>
      </section>
    </Show>
  </>;
}
