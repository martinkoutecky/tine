import { graphConfig } from "../graphSession";

/** GH #793: the level to which references and query results open by default.
 *  A block at this level or deeper that has children starts folded; level 1 is
 *  the displayed hit itself. Any integer counts (zero and below fold every hit
 *  that has children), as in OG; the graph's config reaches here already parsed. */
export function refDefaultOpenBlocksLevel(): number {
  return graphConfig().ref_default_open_blocks_level;
}

/** Whether OG's `block-default-collapsed?` folds a result block shown `depth`
 *  levels below its hit (the hit is depth 0, OG level 1): `level >= N` and it
 *  has children. The block's own `collapsed::` is applied by the caller. */
export function foldsByDefaultInResults(depth: number, hasChildren: boolean): boolean {
  return hasChildren && depth + 1 >= refDefaultOpenBlocksLevel();
}
