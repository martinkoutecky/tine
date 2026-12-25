import { createContext } from "solid-js";
import type { SheetCellCtx } from "../actions";
import type { OutlineScope, PendingEdit } from "../document";
import type { HidePolicy, OutlineNode } from "../text";

export interface SheetKeyCtx {
  id: string; cell: SheetCellCtx; grid: boolean; command: string | null; read(): string; start: number; end: number;
  commit(raw: string): void; softNewline(): void; cancel(): void; hide(): HidePolicy;
  deleteSelection(start: number, end: number): PendingEdit; literal(raw: string): boolean;
  edge(): { move: "left" | "right" | "up" | "down"; col: number } | null;
}

export interface CellHost {
  editsLikeOutline(cell: SheetCellCtx): boolean;
  gridBlocksCommand(id: string, cell: SheetCellCtx, command: string): boolean;
  gridNestedBlock(id: string, cell: SheetCellCtx | null | undefined): boolean;
  gridOutlineScope(cell: SheetCellCtx): OutlineScope;
  runGridOutline<T>(cell: SheetCellCtx | null | undefined, action: () => T): T;
  structuralSheetPasteNode(text: string): OutlineNode | null;
  /** "Turn into a grid" on the block's Markdown table: null where the block is not offered it. */
  tableToGrid(id: string): (() => void) | null;
  enterGridFromOutline(blockId: string, side: "above" | "below", col: number, surface: string, navSurface: string | undefined, commit: () => void): boolean;
  sheetKey(e: KeyboardEvent, ctx: SheetKeyCtx): boolean;
  /** Where the editor text ends for ArrowDown: the end of the caret's line when only property lines follow the
   *  title of a sheet block or cell, else the whole text. */
  downEnd(id: string, cell: SheetCellCtx | null | undefined, text: string, caret: number): number;
}

export interface CommentHost {
  marginNavigation(id: string, scope: OutlineScope | null, surfaceKey: string, fmt: () => "md" | "org"): { viewPrev(): string | null; viewNext(): string | null };
  commentFromEditor(id: string, ref: { value: string; selectionStart: number; selectionEnd: number }, commit: (text: string) => void, surface: string | null, cell?: SheetCellCtx | null): void;
}

export interface SlashCommandSource {
  list(): readonly { readonly pluginId: string; readonly id: string; readonly title: string; readonly insertText?: string }[];
  invoke(pluginId: string, contributionId: string, block: { id: string; raw: string; parentId: string | null; depth: number; format: "md" | "org" }):
    { readonly raw: string; isCurrent(): boolean; run(): Promise<readonly { kind: string; text?: string }[]> } | null;
}

export const EditorCellContext = createContext<SheetCellCtx | null>(null);
const noCellHost: CellHost = {
  editsLikeOutline: () => false, gridBlocksCommand: () => false, gridNestedBlock: () => false,
  gridOutlineScope: () => ({ roots: [] }), runGridOutline: (_cell, action) => action(),
  structuralSheetPasteNode: () => null, tableToGrid: () => null, enterGridFromOutline: () => false, sheetKey: () => false,
  downEnd: (_id, _cell, text) => text.length,
};
let activeCellHost: CellHost = noCellHost, activeCommentHost: CommentHost | null = null, activeSlashCommands: SlashCommandSource | null = null;
export const registerCellHost = (host: CellHost) => { activeCellHost = host; };
export const cellHost = () => activeCellHost;
export const registerCommentHost = (host: CommentHost) => { activeCommentHost = host; };
export const commentHost = () => activeCommentHost;
export const registerSlashCommands = (source: SlashCommandSource) => { activeSlashCommands = source; };
export const slashCommands = () => activeSlashCommands;
