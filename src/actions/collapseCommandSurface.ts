import { onCleanup } from "solid-js";
import { clearOnBindingInvalidated } from "../binding";
import { graphEpoch } from "../graphSession";
import { hasSelection, selectionScope } from "./selection";
import { blockHasFoldableBody, graphRewriteFrozen, node } from "../document";
import { copiesIn, folded, restoreResultFold, resultFolds as chosenFolds, setFolds, viewRoot, type FoldCopy, type FoldView } from "./fold";

/** Mounted secondary block occurrences expose the same fold view to global
 * one-level commands as to their bullet arrows. Registrations die with the row. */
interface Target {
  id: string;
  active: () => boolean;
  surface: FoldView;
  /** The top block of a zoom or a sidebar card: `surface` folds this row alone, the rows under it are the file's. */
  root?: boolean;
  /** The host this row stands for (a whole-block embed's root, D-20261030-EMB). */
  host?: () => { id: string; scope: unknown } | null;
}
const targets = new Set<Target>();
clearOnBindingInvalidated(() => targets.clear());

export function registerCollapseCommandSurface(target: Target): () => void {
  targets.add(target);
  return () => { targets.delete(target); };
}

/** A mounted row as a fold command sees it. */
export type CommandRow = Readonly<Pick<Target, "id" | "surface" | "root">>;

/** The mounted row a fold command on `id` acts through. A selected whole-block
 * embed host folds through its one visible row, the embed root. */
export function collapseCommandRow(id: string): CommandRow | undefined {
  for (const target of targets) {
    if (target.id === id && target.active()) return target;
    const host = target.host?.();
    if (host?.id === id && hasSelection() && selectionScope() === host.scope) return target;
  }
  return undefined;
}

/** A mounted row is the command target while a selection lives in its outline
 * scope, otherwise while it is being edited. Returns the row, for its block menu, where it has folds of its own. */
export function bindCollapseCommandSurface(id: () => string, surface: FoldView | null | undefined, scope: unknown, editing: () => boolean, host?: Target["host"]): CommandRow | undefined {
  const root = surface ? viewRoot(surface) : undefined;
  if (!surface || (root !== undefined && root !== id())) return undefined;
  const target = {
    get id() { return id(); },
    active: () => hasSelection() ? !!scope && selectionScope() === scope : editing(),
    surface,
    root: root !== undefined,
    host,
  };
  onCleanup(registerCollapseCommandSurface(target));
  return target;
}

/** A mounted query-result group, registered under the query block that owns it. A query block's
 * body is its RESULT rows (they are not outline children of the host), so the one-level fold
 * commands read them here and fold them through the group's own local surface (GH #792). */
export interface QueryResultFold {
  hostId: () => string | undefined;
  /** The group's live result roots, in display order. */
  roots: () => string[];
  surface: FoldView;
  list?: QueryResultList;
  /** The answer's blocks that have a live row here, wherever their trail puts them. */
  hits: () => string[];
  /** Drop the folds of the rows `keep` does not name. */
  forget: (keep: (id: string) => boolean) => void;
}
const resultFolds = new Set<QueryResultFold>();
clearOnBindingInvalidated(() => resultFolds.clear());

export function registerQueryResultFold(group: QueryResultFold): () => void {
  resultFolds.add(group);
  return () => { resultFolds.delete(group); };
}

/** The mounted result groups of query block `of`, or of one list. O(registered groups), once per command. */
export function queryResultFolds(of: string | QueryResultList): QueryResultFold[] {
  return [...resultFolds].filter((group) => (typeof of === "string" ? group.hostId() : group.list) === of);
}

/** The drawn results that have children, and with `tree` every foldable row under a drawn result. */
function drawnRows(group: QueryResultFold, tree: boolean): FoldCopy[] {
  const copyOf = copiesIn(group.surface), hits = group.hits();
  if (!tree) return hits.filter((id) => node(id).children.length > 0).map((id) => copyOf(id));
  const seen = new Set<string>();
  while (hits.length) {
    const id = hits.pop()!;
    if (seen.has(id) || !node(id)) continue;
    seen.add(id);
    hits.push(...node(id).children);
  }
  return [...seen].filter(blockHasFoldableBody).map((id) => copyOf(id));
}

/** One query's result list, registered under its query block (GH #1004). The drawn rows have their folds in their group's
 *  view; the list knows what the rows not drawn yet will take, each at its first read once it is live. */
export class QueryResultList {
  /** The last command that folded the results: `rows` is the fold of a result with children, `all` says that everything
   *  under the results is open, `readOnly` that rows of read-only pages follow it too (Collapse all, Expand all). */
  fold: { rows: boolean; all: boolean; readOnly: boolean } | undefined;
  /** The folds the user chose for rows of an earlier view of this list. */
  readonly kept: Map<string, boolean>;

  /** `hits`: the keys of the answer's blocks. */
  constructor(private readonly hits: () => string[], last?: Pick<QueryResultList, "fold" | "kept">) {
    this.fold = last?.fold;
    this.kept = new Map(last?.kept);
  }

  /** A command folded or opened the drawn results; `undefined`: those not drawn yet have their default again. */
  pressed(rows: boolean | undefined): void {
    if (rows !== undefined && this.kept.size) for (const id of this.hits()) this.kept.delete(id);
    this.fold = rows === undefined ? undefined : { rows, all: !!this.fold?.all, readOnly: !!this.fold?.readOnly };
  }

  /** A group closes: remember what the user chose in it. */
  keep(view: FoldView): void {
    for (const [id, value] of chosenFolds(view)) this.kept.set(id, value);
  }

  /** The rows `ids` are drawn in `view`: they take over what was kept for them. */
  take(view: FoldView, ids: Iterable<string>): void {
    if (this.kept.size) for (const id of ids) {
      const value = this.kept.get(id);
      if (value !== undefined) restoreResultFold(view, id, value);
      this.kept.delete(id);
    }
  }

  /** Which of Collapse all and Expand all would change what the list shows. Whether a result not drawn yet has children is
   *  not known, so it counts until a command has said how it will be drawn. O(blocks under the drawn results). */
  offered(): { collapse: boolean; expand: boolean } {
    const groups = queryResultFolds(this), drawn = new Set(groups.flatMap((group) => group.hits()));
    const rest = this.hits().filter((id) => !drawn.has(id)), chosen = new Map(this.kept);
    for (const group of groups) if (!group.hits().length) for (const [id, value] of chosenFolds(group.surface)) chosen.set(id, value);
    return {
      collapse: groups.some((group) => drawnRows(group, false).some((copy) => !folded(copy)))
        || rest.some((id) => (chosen.get(id) ?? this.fold?.rows) !== true),
      expand: groups.some((group) => drawnRows(group, true).some((copy) => folded(copy)))
        || (rest.length > 0 && (!this.fold?.all || this.fold.rows || [...chosen.values()].includes(true))),
    };
  }

  /** Collapse all and Expand all fold the rows as their arrows do, in this view: the drawn ones here, the others when they
   *  are drawn. No page is read or written. Collapse folds the results; Expand opens them and all under them. */
  foldAll(collapsed: boolean): void {
    if (graphRewriteFrozen()) return;
    const groups = queryResultFolds(this), answer = new Set(this.hits());
    for (const group of groups) {
      const drawn = new Set(group.hits());
      // Under a drawn result the arrows' folds are changed below; under one that is not, Expand all can only drop them.
      group.forget((id) => drawn.has(id) || (!answer.has(id) && (collapsed || drawn.size > 0)));
    }
    setFolds(groups.flatMap((group) => drawnRows(group, !collapsed)), collapsed, "query:fold-results");
    if (collapsed) for (const id of answer) this.kept.delete(id);
    else this.kept.clear();
    this.fold = { rows: collapsed, all: !collapsed || !!this.fold?.all, readOnly: true };
  }
}
const resultLists = new Map<string, Set<QueryResultList>>();
/** What a closed list knew, by the key of its query: for this session, and only of queries whose results were folded. */
const closedLists = new Map<string, Pick<QueryResultList, "fold" | "kept">>();
clearOnBindingInvalidated(() => {
  for (const lists of resultLists.values()) for (const list of lists) { list.fold = undefined; list.kept.clear(); }
  resultLists.clear();
  closedLists.clear();
});

/** The result list of the query `key`, as its last view left it. Ends with the owner; call it before its groups mount. */
export function createQueryResultList(key: () => string, hits: () => string[]): QueryResultList {
  const epoch = graphEpoch(), at = () => `${epoch}\0${key()}`, last = closedLists.get(at());
  const list = new QueryResultList(hits, last);
  const text = () => JSON.stringify([list.fold, [...list.kept].sort()]), before = text();
  onCleanup(() => {
    // A second view of the query that folded nothing leaves what the other one saved.
    if (text() === before) return;
    if (list.fold || list.kept.size) closedLists.set(at(), { fold: list.fold, kept: list.kept });
    else closedLists.delete(at());
  });
  return list;
}

export function registerQueryResultList(hostId: string, list: QueryResultList): () => void {
  let lists = resultLists.get(hostId);
  if (!lists) resultLists.set(hostId, lists = new Set());
  lists.add(list);
  return () => {
    const current = resultLists.get(hostId);
    if (!current?.delete(list) || current.size) return;
    resultLists.delete(hostId);
  };
}

/** The open result lists of query block `hostId`: one map lookup. */
export function queryResultLists(hostId: string): ReadonlySet<QueryResultList> | undefined {
  return resultLists.get(hostId);
}
