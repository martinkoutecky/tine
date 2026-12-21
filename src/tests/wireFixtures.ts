import type { BlockDto as WireBlock } from "../interface/ipc.gen";
import type { BlockDto } from "../types";

/** Finish an authored fixture with the fields the Rust block reader always emits. */
export function wireBlockFixture(block: BlockDto): WireBlock {
  return { ...block, breadcrumb: block.breadcrumb ?? [], children: block.children.map(wireBlockFixture) };
}
