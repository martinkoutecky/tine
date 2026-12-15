import { selectBlock } from "../../actions";
import type { OutlineScope } from "../../document";

/** D-20261030-EMB: where a block sits is per page; what it says is shared. A
 *  whole-block `{{embed ((uuid))}}` shows one bullet: the source root's row, at
 *  the host's position (0.8). That row's position belongs to the host on this
 *  page, so drag, indent/outdent, selection (and through it Delete) and the
 *  bullet's menu act on the host; its text and children stay the source's. */
export interface RowHost { id: string; scope: OutlineScope | null; surface?: string }

export class RowPosition {
  readonly #id: string;
  private constructor(id: string, readonly scope: OutlineScope | null, readonly surface?: string) { this.#id = id; }
  get id() { return this.#id; }

  static create(host: ((id: string) => RowHost | null) | undefined, id: string, scope: OutlineScope | null, surface?: string) {
    const row = host?.(id);
    if (row) ({ id, scope, surface } = row);
    return new RowPosition(id, scope, surface);
  }
}
export const rowPosition = RowPosition.create;

export function selectAtPosition(p: RowPosition, pick = selectBlock) {
  pick(p.id, p.scope, p.surface);
}

// Pointer hit tests (drop target, selection drags) find rows by DOM element.
const rows = new WeakMap<Element, () => RowHost | null>();
export function bindRowHost(row: Element, host: () => RowHost | null): void {
  rows.set(row, host);
}
/** The host a rendered `.ls-block` row stands for, or null for an ordinary row. */
export function rowHostOf(row: Element | null | undefined): RowHost | null {
  return (row && rows.get(row)?.()) ?? null;
}

// Every rendered row's own position: its host for a whole-block embed's root row,
// else the block in the outline scope it is rendered in (a page or block embed's
// rows sit in the embed's scope, not the page's).
const positions = new WeakMap<Element, () => RowPosition>();
export function bindRowPosition(row: Element, position: () => RowPosition): void {
  positions.set(row, position);
}
/** Where a rendered `.ls-block` row sits, or null for an element that is no bound row. */
export function rowPositionOf(row: Element | null | undefined): RowPosition | null {
  return (row && positions.get(row)?.()) ?? null;
}
