import { PageIcon } from "../../render/PageIcon";
import { t } from "../../i18n";
import { For, Show, createComputed, createMemo, createSignal, type JSX } from "solid-js";
import { ReferenceDisclosure } from "../../components/ReferenceDisclosure";
import { sectionOverride, setSectionOverride } from "../referenceSectionState";
import { pageIdentityKey } from "../../pageIdentity";
import { pageIcon } from "../../pageIconBatch";
import { fromRow, namespaceAncestors, namespaceEntryRow, namespaceEntryTarget, namespaceTree, rowOpening, writtenDestination, type NamespaceNode } from "../../names";
import { linkAuxClick, linkMouseDown, open, whereOf } from "../../navigation";
import { allPageNames, comparePageListNames } from "../../pages";
import { isNamespaceName, isNamespacePage } from "../../pageIndex";
import { isPublishedExport } from "../../publishedBackend";
import { EmojiText } from "../../render/emoji";
import { PageReferenceLabel } from "../../render/PageReferenceLabel";
import { SidebarTitle } from "../../components/SidebarTitle";
import type { PageKind } from "../../types";
import { shouldOpenTextContextMenu } from "../../contextMenuPolicy";

// Namespace hierarchy for a page named `a/b/c`: a clickable breadcrumb of the
// ancestor namespaces (shown above the title) and a list of direct child pages
// (shown below the page). Mirrors OG's hierarchy component.

/** Breadcrumb of ancestor namespaces, e.g. for "a/b/c" → a › b (clickable). */
/** The shared modified-click contract (navigation/index.ts) for a namespace segment:
 *  Shift → right sidebar (GH #63), Ctrl/Cmd or middle → background tab
 *  (GH #283), Alt → other pane (GH #438). `stop` keeps a row's own click
 *  handler from also firing. */
export function nsLink(name: string, after?: () => void, stop = false, kind: PageKind = "page") {
  const opening = () => { const o = rowOpening(name, kind); return fromRow({ name: o.name, pageKind: o.kind }); };
  return {
    "data-ref": pageIdentityKey(name),
    onMouseDown: linkMouseDown,
    onClick: (e: MouseEvent) => {
      if (stop) e.stopPropagation();
      const where = whereOf(e);
      open(opening(), where);
      if (where === "here") after?.();
    },
    onAuxClick: (e: MouseEvent) => linkAuxClick(e, () => open(opening(), "background")),
  };
}

export function NamespaceCrumb(props: { name: string }): JSX.Element {
  // `./x` or a URL is no namespace name (tine_names::identity::ancestors): no crumb.
  const ancestors = () => (isPublishedExport()
    ? (isNamespaceName(props.name) ? props.name.split("/").slice(0, -1).map((_, i, arr) => arr.slice(0, i + 1).join("/")) : [])
    : namespaceAncestors(props.name));
  return (
    <Show when={ancestors().length > 0}>
      <div class="ns-crumb">
        <For each={ancestors()}>
          {(prefix, i) => {
            const label = () => {
              const prev = i() > 0 ? ancestors()[i() - 1] : "";
              return prev ? prefix.slice(prev.length + 1) : prefix;
            };
            const target = () => isPublishedExport() ? { name: prefix, kind: "page" as const } : writtenDestination(prefix);
            return (
              <>
                <span class="ns-crumb-item" {...nsLink(target().name, undefined, false, target().kind)}>
                  {label()}
                </span>
                <span class="ns-crumb-sep">/</span>
              </>
            );
          }}
        </For>
      </div>
    </Show>
  );
}

// --- Sidebar namespace tree -------------------------------------------------

/** The typed page a tree row's actions target: the row's inventory kind, an
 *  absent day by its safe opening spelling (`entityOpening`). Every
 *  namespace view's row menu, favorite and opening read it. */
export function nsNodeTarget(node: NamespaceNode): { name: string; kind: PageKind } {
  return rowOpening(node.full, node.kind ?? "page");
}

const treeOfNames = new WeakMap<readonly string[], NamespaceNode[]>();

/** The namespace tree for a name list, built once per list object via the
 *  names owner (`namespaceTree`). The shared inventory (`allPageNames()`) hands
 *  out the same array until the graph's page set changes, so the sidebar tree
 *  and the full Namespaces view share one build. Callers must not mutate it. */
export function namespaceTreeFor(names: readonly string[]): NamespaceNode[] {
  let tree = treeOfNames.get(names);
  if (!tree) {
    tree = namespaceTree(names, isPublishedExport());
    treeOfNames.set(names, tree);
  }
  return tree;
}

function NamespaceNodeView(props: {
  node: NamespaceNode;
  depth: number;
  onPageContextMenu?: (e: MouseEvent, name: string, kind: PageKind) => void;
  onActiveNavigationComplete?: () => void;
}): JSX.Element {
  const [open, setOpen] = createSignal(props.depth < 1);
  const has = () => props.node.children.length > 0;
  return (
    <div class="ns-node">
      <div class="ns-node-row" style={{ "padding-left": `${props.depth * 12}px` }}>
        <Show when={has()} fallback={<span class="ns-node-spacer" />}>
          <ReferenceDisclosure class="ns-node-toggle" collapsed={!open()} onClick={() => setOpen(!open())} />
        </Show>
        <span
          class="ns-node-label"
          {...nsLink(props.node.full, props.onActiveNavigationComplete, false, props.node.kind)}
          onContextMenu={(e) => {
            if (!shouldOpenTextContextMenu(e.target)) return;
            const target = nsNodeTarget(props.node);
            props.onPageContextMenu?.(e, target.name, target.kind);
          }}
        >
          <SidebarTitle text={props.node.seg} fullTitle={props.node.full} />
        </span>
      </div>
      <Show when={has() && open()}>
        <For each={props.node.children}>
          {(c) => (
            <NamespaceNodeView
              node={c}
              depth={props.depth + 1}
              onPageContextMenu={props.onPageContextMenu}
              onActiveNavigationComplete={props.onActiveNavigationComplete}
            />
          )}
        </For>
      </Show>
    </div>
  );
}

/** A collapsible tree of all namespaces in the graph, for the left sidebar. */
export function NamespaceTree(props: {
  onPageContextMenu?: (e: MouseEvent, name: string, kind: PageKind) => void;
  onActiveNavigationComplete?: () => void;
} = {}): JSX.Element {
  // Pure CPU derivation off the shared page-name inventory (src/pageIndex.ts,
  // one page_inventory for every consumer), not its own whole-graph fetch.
  const tree = createMemo(() => namespaceTreeFor(allPageNames()));
  return (
    <Show when={tree().length > 0}>
      <div class="ns-tree">
        <For each={tree()}>
          {(n) => <NamespaceNodeView node={n} depth={0} onPageContextMenu={props.onPageContextMenu} onActiveNavigationComplete={props.onActiveNavigationComplete} />}
        </For>
      </div>
    </Show>
  );
}

// --- {{namespace X}} macro --------------------------------------------------

/** Preorder rows without recursion, even for deeply imported names. Cost O(nodes). */
export function namespaceRows(nodes: NamespaceNode[]): { node: NamespaceNode; depth: number }[] {
  const rows: { node: NamespaceNode; depth: number }[] = [];
  const pending = nodes.map(node => ({ node, depth: 0 })).reverse();
  while (pending.length) {
    const row = pending.pop()!;
    rows.push(row);
    for (let i = row.node.children.length - 1; i >= 0; i--) {
      pending.push({ node: row.node.children[i], depth: row.depth + 1 });
    }
  }
  return rows;
}

function NsMacroNode(props: { node: NamespaceNode; depth: number }): JSX.Element {
  return (
    <div class="ns-macro-node">
      <div class="ns-macro-row" style={{ "padding-left": `${props.depth * 18}px` }}>
        <span class="ns-bullet" />
        <Show when={pageIcon(props.node.full)}>
          <span class="page-icon">
            <PageIcon value={pageIcon(props.node.full)} name={props.node.full} />
          </span>
        </Show>
        <a class="page-ref" {...nsLink(props.node.full, undefined, true, props.node.kind)}>
          <EmojiText text={props.node.seg} />
        </a>
      </div>
    </div>
  );
}

/** The node of namespace `root` in the tree of `names` (the inventory's names;
 *  see `buildNamespaceTree`), or null when the list does not hold `root` or
 *  nothing lies below it. Cost O(names x depth). */
export function namespaceNode(names: readonly string[], root: string): NamespaceNode | null {
  const target = isPublishedExport() ? { name: root, kind: "page" } : namespaceEntryTarget(root);
  const key = pageIdentityKey(target?.name ?? root);
  const kind = target?.kind ?? "page";
  const pending = [...namespaceTreeFor(names)];
  while (pending.length) {
    const node = pending.pop()!;
    if (pageIdentityKey(node.full) === key && (node.kind ?? "page") === kind) return node.children.length ? node : null;
    pending.push(...node.children);
  }
  return null;
}

/** `{{namespace X}}` — the full nested descendant tree of namespace `X`, each
 *  page showing its `icon::` (like OG's namespace macro). */
export function NamespaceMacro(props: { root: string }): JSX.Element {
  // The descendant tree is a pure CPU derivation off the shared page-name
  // inventory (src/pages.ts). Icons use the shared reactive batched lookup,
  // including unsaved loaded-page edits and publications for unloaded pages.
  const treeData = createMemo(() => {
    const node = namespaceNode(allPageNames(), props.root);
    return { tree: node ? [node] : [] };
  });
  const iconOf = pageIcon;
  return (
    <Show
      when={treeData().tree.length > 0}
      fallback={<span class="macro">{`{{namespace ${props.root}}}`}</span>}
    >
      {/* OG renders a bold "Namespace " label + the root page link as a header
         (components/block.cljs `namespace-hierarchy`), then the descendant tree
         below it — so render the root's children, not the root, as the tree. */}
      <For each={treeData().tree}>
        {(root) => (
          <div class="ns-macro">
            <div class="ns-macro-head">
              <span class="ns-macro-label">{t("namespace-macro-label")}</span>
              <Show when={iconOf(root.full)}>
                <span class="page-icon">
                  <PageIcon value={iconOf(root.full)!} name={root.full} />
                </span>
              </Show>
              <a class="page-ref" {...nsLink(root.full, undefined, true, root.kind)}>
                <EmojiText text={root.full} />
              </a>
            </div>
            <div class="ns-macro-tree">
              <For each={namespaceRows(root.children)}>
                {(row) => <NsMacroNode node={row.node} depth={row.depth} />}
              </For>
            </div>
          </div>
        )}
      </For>
    </Show>
  );
}

/** Breadcrumb rows for OG's "Hierarchy" section of page `name`: one row per
 *  listed name below it (the inventory lists every namespace parent, so an
 *  intermediate level with no file of its own has its row, as in OG, where
 *  `a/b/c` makes page entities for `a/b` and `a` and `get-namespace-pages`
 *  returns each), as that name's segments, ordered by the full name. Nothing is synthesized
 *  from a descendant's spelling. A namespaced leaf with nothing below it gets
 *  one row: its own parent path, the segments of its own name (as
 *  `NamespaceCrumb` shows them; declared: a split of the page's own name, not a
 *  page set). Only namespace names count (`isNamespaceName`, the store's
 *  answer): `./x` lies below no page `.` and has no row of its own, as in
 *  Logseq (`hierarchy.cljs` asks `namespace-page?`). O(names), and no key call
 *  per name for an `allPageNames()` list. */
export function namespaceHierarchyRows(allNames: readonly string[], name: string): string[][] {
  const breadcrumbs = (below: string[]) => below.sort(comparePageListNames).map((n) => n.split("/"));
  if (isPublishedExport()) {
    const prefix = `${pageIdentityKey(name)}/`;
    const below = allNames.filter((n) => pageIdentityKey(n).startsWith(prefix) && isNamespaceName(n));
    return below.length ? breadcrumbs(below) : isNamespaceName(name) ? [name.split("/").slice(0, -1)] : [];
  }
  if (!isNamespacePage(name)) return [];
  const target = namespaceEntryTarget(name);
  const key = pageIdentityKey(target?.name ?? name);
  const pending = namespaceTreeFor(allNames).map((node) => ({ node, parent: null as NamespaceNode | null }));
  while (pending.length) {
    const { node, parent } = pending.pop()!;
    if (pageIdentityKey(node.full) === key && (node.kind ?? "page") === target?.kind) {
      const below = namespaceRows(node.children).map((row) => row.node.full);
      return below.length ? breadcrumbs(below) : parent ? [parent.full.split("/")] : [];
    }
    for (const child of node.children) pending.push({ node: child, parent: node });
  }
  return [];
}

/** OG's automatic "Hierarchy" section (components/hierarchy.cljs `structures`):
 *  rendered below any non-journal page that participates in a namespace, as a
 *  bulleted list of breadcrumb paths — one per namespace level (see
 *  `namespaceHierarchyRows`). Each segment links to its cumulative path. */
export function NamespaceHierarchy(props: { name: string }): JSX.Element {
  // Was a createResource keyed on the page NAME → it re-pulled the WHOLE page list
  // over IPC on every navigation (this renders below every non-journal page). Now a
  // pure CPU scan over the shared page-name inventory (src/pages.ts): recomputes
  // on nav, but with zero IPC and no whole-graph deserialize per nav.
  const rows = createMemo(() => namespaceHierarchyRows(allPageNames(), props.name));
  const [collapsed, setCollapsed] = createSignal(false);
  createComputed(() => setCollapsed(sectionOverride("hierarchy", props.name) ?? false));
  const toggle = () => {
    const next = !collapsed();
    setSectionOverride("hierarchy", props.name, next);
    setCollapsed(next);
  };
  return (
    <Show when={rows().length > 0}>
      <div class="page-hierarchy">
        <button type="button" class="references-header hierarchy-toggle" aria-expanded={!collapsed()} onClick={toggle}>
          <ReferenceDisclosure collapsed={collapsed()} />
          {t("namespace-hierarchy")}
        </button>
        <Show when={!collapsed()}>
        <ul class="ns-hierarchy">
          <For each={rows()}>
            {(segs) => (
              <li class="ns-hier-row">
                <span class="ns-bullet" />
                <span class="ns-hier-path">
                  <For each={segs}>
                    {(seg, i) => {
                      const full = () => segs.slice(0, i() + 1).join("/");
                      // A prefix opens what its link opens; the last segment is
                      // the row's own page (the page's tree parent, else itself).
                      const target = () => {
                        if (isPublishedExport()) return { name: full(), kind: "page" as const };
                        if (i() < segs.length - 1) return writtenDestination(full());
                        const parent = namespaceEntryRow(props.name)?.parent;
                        return parent?.name === full() ? parent : namespaceEntryTarget(full())!;
                      };
                      return (
                        <>
                          <Show when={i() > 0}>
                            <span class="ns-hier-sep">/</span>
                          </Show>
                          <a
                            class="page-ref"
                            {...nsLink(target().name, undefined, true, target().kind)}
                          >
                            <PageReferenceLabel>{seg}</PageReferenceLabel>
                          </a>
                        </>
                      );
                    }}
                  </For>
                </span>
              </li>
            )}
          </For>
        </ul>
        </Show>
      </div>
    </Show>
  );
}
