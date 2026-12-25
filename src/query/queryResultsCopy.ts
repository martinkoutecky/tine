import { exportNodesFor, loadedPage, pageOpening, noticeChangedResults, resolveResultRow } from "../document";
import { splitPagePreamble } from "../text";
import { resultRow, samePreBlockResult } from "./queryResultIdentity";
import { backend } from "../interface";
import { graphOwner, readOwned, type Owner } from "../owned";
import { pushToast } from "../toasts";
import { msg, t } from "../i18n";
import { openExportNodesModal } from "../ui";
import { blockDtosToExportNodes } from "../references";
import type { ExportNode } from "../render/export";
import type { BlockDto, PageEntry, RefGroup } from "../types";
import { projectExportNodes } from "../render/export";


function loadedSourcePage(group: RefGroup) {
  const page = loadedPage(group.page);
  return page?.kind === group.kind && (!group.path || page.id === group.path) ? page : undefined;
}

/** The source pages of one copy, each read once however many result groups name it. */
function sourcePages(owner: Owner) {
  const pages = new Map<string, Awaited<ReturnType<typeof readSourcePage>>>();
  return async (group: RefGroup) => {
    const key = JSON.stringify([group.path ?? null, group.kind, group.page]);
    if (!pages.has(key)) pages.set(key, await readSourcePage(group, owner));
    return pages.get(key)!;
  };
}

async function readSourcePage(group: RefGroup, owner: Owner) {
  const result = await readOwned(owner, group.path ? backend().getPageByPath(group.path) : backend().getPage(group.page, group.kind));
  if (result.kind === "stale") return null;
  const page = result.value;
  if (!page || page.name !== group.page || page.kind !== group.kind || (group.path && page.id !== group.path)) {
    throw new Error("source unavailable");
  }
  return page;
}

/** Open the page outline exporter for selected reference trees. Loaded roots
 * use the ordinary page selection. Read each cold source page at most once
 * without mounting it, then convert only the selected subtrees. Returns false
 * if a source or the chooser has gone away. */
export async function openReferenceResultsCopy(groups: RefGroup[], current: Owner): Promise<boolean> {
  const owner = graphOwner(current);
  const sourcePage = sourcePages(owner);
  const forest: ExportNode[] = [];
  let count = 0;
  try {
    for (const group of groups) {
      if (!owner()) return false;
      const loaded = loadedSourcePage(group);
      const outline = group.blocks.filter(block => !block.page_property && !block.page_preamble);
      const headers = group.blocks.filter(block => block.page_property || block.page_preamble);
      const source = loaded ? null : await sourcePage(group);
      if (!loaded && !source) return false;
      const format = loaded?.format ?? source?.format ?? "md";
      const children = blockDtosToExportNodes(headers, format);
      if (loaded) {
        const ids = outline.map(block => {
          const id = resolveResultRow(resultRow(group, block), "block")?.id;
          if (!id) throw new Error("reference moved");
          return id;
        });
        children.push(...exportNodesFor([...new Set(ids)], true));
      } else if (source) {
        const roots = outline.map(block => {
          const row = resolveResultRow(resultRow(group, block), "block", source);
          if (!row) throw new Error("reference moved");
          return row;
        });
        const references = new Map(roots.map((root, index) => [root.id, outline[index]]));
        for (const root of exportNodesFor.roots(roots)) {
          const reference = references.get(root.id)!;
          children.push(...blockDtosToExportNodes([root], format, !!reference.breadcrumb?.length, references));
        }
      }
      count += group.blocks.length;
      forest.push({ raw: group.page, format, children });
    }
    if (!owner()) return false;
    openExportNodesModal(forest, count, true);
    return true;
  } catch {
    if (owner()) pushToast(msg("references-export-source-changed"), "error");
    return false;
  }
}

/** Read selected source pages once each, sequentially. Selection is frozen at
 * invocation and graph ownership covers every await and modal opening. The
 * manager's GH #387 format: page/date titles wrap the result trees, which go
 * through the same Copy / export as dialog as outline selections. */
export async function openQueryResultsCopy(groups: RefGroup[], pages: Pick<PageEntry, "name">[] = []): Promise<void> {
  const owner = graphOwner();
  const forest: ExportNode[] = pages.map(page => ({ raw: page.name, children: [] }));
  let changed = 0;
  let count = pages.length;
  const validators: (() => boolean)[] = [];
  const sourcePage = sourcePages(owner);
  const projections = new Map<string, Map<string, ExportNode>>();
  try {
    for (const group of groups) {
      if (!owner()) return;
      const loaded = loadedSourcePage(group);
      const cold = loaded ? undefined : await sourcePage(group);
      if (cold === null) return;
      const format = (loaded ?? cold)?.format ?? "md";
      const coldOpening = cold && splitPagePreamble(cold.pre_block, format);
      const isHeader = (block: BlockDto) => block.page_property || block.page_preamble;
      const find = (block: BlockDto) => !isHeader(block) ? cold ? resolveResultRow(resultRow(group, block), "block", cold) : resolveResultRow(resultRow(group, block), "block")
        : samePreBlockResult(block, coldOpening ?? pageOpening(loaded!), format) ? block : null;
      const headers: BlockDto[] = [], rows: BlockDto[] = [];
      for (const block of group.blocks) {
        validators.push(() => !!find(block));
        const source = find(block);
        if (!source) changed++;
        else (isHeader(block) ? headers : rows).push(source as BlockDto);
      }
      count += headers.length + rows.length;
      let byId = cold && projections.get(cold.id);
      if (cold && !byId) {
        projections.set(cold.id, byId = new Map());
        const index = (nodes: ExportNode[]) => { for (const node of nodes) { if (node.id) byId!.set(node.id, node); index(node.children); } };
        index(projectExportNodes(blockDtosToExportNodes(cold.blocks, format)));
      }
      const children = [...blockDtosToExportNodes(headers, format), ...(byId
        ? exportNodesFor.roots(rows).map(block => byId!.get(block.id) ?? blockDtosToExportNodes([block], format)[0])
        : exportNodesFor(rows.map(row => row.id)))];
      if (children.length) forest.push({ raw: group.page, format, children });
    }
    if (owner()) {
      changed = Math.max(changed, validators.filter(validate => !validate()).length);
      noticeChangedResults(changed);
      if (!changed && forest.length) openExportNodesModal(forest, count);
    }
  } catch {
    if (owner()) pushToast(t("query-calm-copy-failed"), "error");
  }
}
