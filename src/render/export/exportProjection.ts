// Export-only projection. The existing Rust-backed discriminator owns comment
// identity; carry thread membership down the already-required O(blocks) walk.
// No I/O, document edits, ancestor scans or per-edit work.
import { COMMENT_QUOTE_KEY, isCommentBlock, isCommentPresentationKey, authorOf, commentDateOf } from "../../comments/comments";
import { blockRegions, editBlock } from "../../text/parse";
import { t } from "../../i18n/index";
import type { ExportNode, MaxDepth } from "./exportText";

/** Project a fixed selection and its serializer limit. Group labels take one
 * extra level. Index candidates once, on the first finite grouped depth. */
export function exportDepthProjection(nodes: ExportNode[], grouped = false) {
  let candidates: ExportNode[][] | undefined;
  return (level: MaxDepth = "all") => {
    if (!grouped || level === "all") return { nodes, maxDepth: level };
    const groups = candidates ??= nodes.map(group => referenceExportCandidates(group.children));
    return {
      nodes: nodes.map((group, i) => ({ ...group, children: referenceExportAtDepth(groups[i], level) })),
      maxDepth: level + 1,
    };
  };
}

/** Ordered candidates for a reference group's depth cutoff. O(source subtree). */
export function referenceExportCandidates(roots: ExportNode[]): ExportNode[] {
  const candidates: ExportNode[] = [];
  const visit = (node: ExportNode) => {
    if (node.checked) candidates.push(node);
    node.children.forEach(visit);
  };
  for (const root of roots) {
    candidates.push(root);
    root.children.forEach(visit);
  }
  return candidates;
}

/** Retain the visible subtrees and promote any checked row they did not reach.
 * O(visible nodes + candidates), with no walk below the cutoff. */
export function referenceExportAtDepth(candidates: ExportNode[], depth: number): ExportNode[] {
  const included = new Set<ExportNode>();
  const take = (node: ExportNode, remaining: number): ExportNode => {
    if (node.checked) included.add(node);
    const children = remaining > 1 ? node.children.map(child => take(child, remaining - 1)) : [];
    return { ...node, children };
  };
  const roots: ExportNode[] = [];
  for (const node of candidates) {
    if (!included.has(node)) roots.push(take(node, depth));
  }
  return roots;
}

export function projectExportNodes(nodes: ExportNode[], includeComments = true, inComment = false): ExportNode[] {
  const walk = (forest: ExportNode[], parent: boolean, thread: boolean): ExportNode[] => forest.flatMap(node => {
    const properties = blockRegions(node.raw, node.format ?? "md").properties.filter(p => p.primary).map(p => [p.key, p.value] as const);
    const sourceComment = isCommentBlock(properties, true);
    const comment = thread || node.comment !== undefined || ((node.hasParent ?? parent) && sourceComment);
    if (comment && !includeComments) return [];
    return [{ ...node,
      // A detached reply has membership but no source carrier. Reuse the
      // whole-parent quote so expansion/copy keeps it marked without DTO bits.
      raw: comment && !thread && !sourceComment
        ? editBlock(node.raw, node.format ?? "md", { kind: "property", key: COMMENT_QUOTE_KEY, value: "" }) : node.raw,
      ...(comment ? { comment: { author: authorOf(properties), date: commentDateOf(properties) } } : {}),
      children: walk(node.children, true, comment),
    }];
  });
  return walk(nodes, false, inComment);
}

export function exportCommentLabel(node: ExportNode): string {
  return node.comment ? [t("export-comment"), node.comment.author, node.comment.date].filter(Boolean).join(" · ") : "";
}

/** Source keeps the parser-owned comment properties even with Remove properties,
 * so a Markdown/Org export still reads back as a comment thread. */
export function exportSourceRaw(node: ExportNode, removeProperties: boolean): string {
  if (!removeProperties) return node.raw;
  const format = node.format ?? "md";
  let raw = editBlock(node.raw, format, { kind: "visible" });
  if (node.comment) for (const p of blockRegions(node.raw, format).properties) {
    if (p.primary && isCommentPresentationKey(p.key, true)) raw = editBlock(raw, format, { kind: "property", key: p.key, value: p.value });
  }
  return raw;
}
