import { namespace_ancestors } from "../render/wasm/lsdoc_wasm.js";
import { pageIdentityKey } from "../pageIdentity";
import { allPageNameKeys, isNamespaceName, isNamespacePage } from "../pageIndex";
import type { PageInventoryEntryWire } from "../ipc.gen";
import type { PageKind } from "../types";
import { namespaceEntryRow, namespaceEntryTarget } from "./inventory";

export interface NamespaceNode {
  seg: string;
  full: string;
  children: NamespaceNode[];
  kind?: PageKind;
}

/** Proper nonempty namespace ancestor prefixes in ascending length order via
 *  `tine_names::namespace_prefixes` and store-owned `isNamespaceName` eligibility. */
export function namespaceAncestors(name: string): string[] {
  if (!name.includes("/") || !isNamespaceName(name)) return [];
  return namespace_ancestors(name, true);
}

/** Build the namespace hierarchy tree over listed inventory names using
 *  `tine_names::identity::ancestors` and `Inventory::row` parent links.
 *  Preserves frozen published export v1 behavior when `legacy` is true. */
export function namespaceTree(
  names: readonly string[],
  opts: {
    readonly legacy: boolean;
    readonly compare: (a: string, b: string) => number;
  },
): NamespaceNode[] {
  const { legacy, compare } = opts;
  const identity = (name: string) => (legacy ? { name, kind: "page" as const } : namespaceEntryTarget(name)!);
  const typedKey = (name: string, kind: PageKind = "page") => `${kind}:${pageIdentityKey(name)}`;
  const nodes = new Map<string, NamespaceNode>();
  const slashed: [NamespaceNode, string[], PageInventoryEntryWire | undefined][] = [];
  const wanted = new Set<string>();

  for (const name of names) {
    if (!name.includes("/")) continue;
    const rawKey = pageIdentityKey(name);
    const target = identity(name);
    const key = typedKey(target.name, target.kind);
    if (nodes.has(key) || !isNamespaceName(name, rawKey) || !isNamespacePage(name, rawKey)) continue;
    const node: NamespaceNode = {
      seg: name,
      full: name,
      children: [],
      ...(target.kind === "journal" ? { kind: target.kind } : {}),
    };
    nodes.set(key, node);
    const segs = name.split("/");
    const row = legacy ? undefined : namespaceEntryRow(name);
    slashed.push([node, segs, row]);
    const parent = legacy ? { name: segs[0], kind: "page" as const } : row?.parent;
    if (parent) wanted.add(typedKey(parent.name, parent.kind));
  }

  const known = allPageNameKeys(names);
  names.forEach((name, at) => {
    if (name.includes("/")) return;
    const rawKey = known?.[at] ?? pageIdentityKey(name);
    if (!wanted.has(`page:${rawKey}`) && !wanted.has(`journal:${rawKey}`)) return;
    const targets = legacy
      ? [identity(name)]
      : [namespaceEntryTarget(name, "page"), namespaceEntryTarget(name, "journal")];
    for (const target of targets) {
      if (!target) continue;
      const key = typedKey(target.name, target.kind);
      if (wanted.has(key) && !nodes.has(key) && isNamespacePage(name, rawKey)) {
        nodes.set(key, {
          seg: name,
          full: name,
          children: [],
          ...(target.kind === "journal" ? { kind: target.kind } : {}),
        });
      }
    }
  });

  const roots: NamespaceNode[] = [];
  const placed = new Set<NamespaceNode>();
  const kept = new Set<NamespaceNode>();
  for (const [node, segs, row] of slashed) {
    let parent: NamespaceNode | undefined;
    let depth = segs.length - 1;
    if (legacy) {
      while (depth > 0 && !segs.slice(0, depth).join("/")) depth--;
      const candidate = nodes.get(typedKey(segs.slice(0, depth).join("/")));
      if (depth > 0 && candidate !== node) parent = candidate;
      if (!parent) {
        for (depth--; depth > 0; depth--) {
          const ancestor = nodes.get(typedKey(segs.slice(0, depth).join("/")));
          if (ancestor && ancestor !== node) {
            parent = ancestor;
            break;
          }
        }
      }
    } else if (row?.parent) {
      parent = nodes.get(typedKey(row.parent.name, row.parent.kind));
    }
    node.seg = parent ? segs.slice(depth).join("/") || segs.slice(depth - 1).join("/") : node.full;
    if (parent) {
      parent.children.push(node);
      if (!placed.has(parent) && !parent.full.includes("/")) {
        placed.add(parent);
        roots.push(parent);
      }
    } else {
      roots.push(node);
      if (row?.namespace_day) kept.add(node);
    }
  }

  const pending = [roots];
  while (pending.length) {
    const level = pending.pop()!;
    for (const node of level.sort((a, b) => compare(a.seg, b.seg))) {
      if (node.children.length) pending.push(node.children);
    }
  }
  return legacy ? roots : roots.filter((node) => node.children.length > 0 || kept.has(node));
}
