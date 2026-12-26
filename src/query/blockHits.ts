import { sourceFormatForPage } from "../document";
import { authoredBlockExcerpt } from "../render/block";
import type { QueryHit, RefGroup } from "../types";

/** Evidence-free DSL hits in source order. Only workspace rows carry a path.
 * Resolve once per group, project once per block, no intermediate row arrays. */
export function dslBlockHits(groups: RefGroup[], face: "macro" | "workspace", hits: QueryHit[] = []): QueryHit[] {
  for (let i = 0, count = groups.length; i < count; i++) {
    if (!(i in groups)) continue;
    const { page, kind, path, format, blocks, readAt } = groups[i];
    const source = sourceFormatForPage(page, kind, path, format);
    for (let j = 0, size = blocks.length; j < size; j++) {
      if (!(j in blocks)) continue;
      const block = blocks[j];
      const display_text = authoredBlockExcerpt(block.raw, source);
      hits.push(face === "workspace"
        ? { entity: "block", page, kind, path, readAt, block, display_text, evidence: [] }
        : { entity: "block", page, kind, readAt, block, display_text, evidence: [] });
    }
  }
  return hits;
}
