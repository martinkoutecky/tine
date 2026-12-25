import { msg, type Msg } from "../i18n";
import { splitProps, BUILTIN_HIDE, parseBody, labelText } from "../text";
import type { OutlineNode } from "../text";
import type { Inline, TableBlock } from "../text/ast";
import { blockRegions } from "../text/parse";
import { utf8ByteToUtf16Offset } from "../render/spans";
import { blockIsGridView, blockPageReadOnly, deleteRoots, formatForBlock, insertEmptyChildBlock, setBlockProperty, setRaw, withUndoUnit, node as docNode } from "../document";
import { pushToast } from "../toasts";
import { sheetConfigFromRaw } from "./config";

type TableCell = Inline[];

const MAX_PIPE_TABLE_ROWS = 200;
const MAX_PIPE_TABLE_COLS = 30;
let escapedPipeSupport: boolean | null = null;

/** The Markdown tables of a block that can be offered "Turn into a grid". Two tables, or children, are
 *  offered too: the conversion then says why it refuses. */
function tablesToConvert(id: string): TableBlock[] {
  const node = docNode(id);
  if (!node || formatForBlock(id) !== "md" || blockPageReadOnly(id)) return [];
  return parseBody(node.raw, "md").filter((b): b is TableBlock => b.kind === "table" && !!b.span && (b.header !== null || b.rows.length > 0));
}

export function canConvertPipeTableToGrid(id: string): boolean {
  return tablesToConvert(id).length > 0;
}

function rawUtf16SliceFromSourceBytes(raw: string, sourceStart: number, sourceEnd: number): string {
  return raw.slice(utf8ByteToUtf16Offset(raw, sourceStart), utf8ByteToUtf16Offset(raw, sourceEnd));
}

function trimTrailingBlankLines(raw: string): string {
  return raw.replace(/(?:\n[ \t]*)+$/, "");
}

/** The block's text without the table's lines, every other byte where it stood (the parser also counts a
 *  `#+TBLFM:` line as part of its table, so only pipe lines leave). One empty line stands in for the table
 *  where only it kept two parts apart, or before what would otherwise open the block. */
function textWithoutTable(raw: string, table: TableBlock): string {
  const [start, end] = table.span!.map((offset) => utf8ByteToUtf16Offset(raw, offset));
  const above = raw.slice(0, raw.lastIndexOf("\n", start - 1) + 1);
  const below = raw.slice(above.length, end).match(/[^\n]*\n?/g)!.filter((line) => !isPipeLine(line)).join("") + raw.slice(end);
  const gap = /^[ \t]*\S/.test(below) && !/(^|\n)[ \t]*\n$/.test(above) ? "\n" : "";
  return trimTrailingBlankLines(above + gap + below);
}

function isPipeLine(line: string): boolean {
  return line.trimStart().startsWith("|");
}

/** Every row of the table, or null when one of its pipe lines is none of them: the parser reads a line of
 *  only `-`, `+`, `:`, pipes and spaces as a divider and drops it. Only the divider under the header may go. */
function tableRows(raw: string, table: TableBlock): TableCell[][] | null {
  const [start, end] = table.span!.map((offset) => utf8ByteToUtf16Offset(raw, offset));
  const pipeLines = (to: number) => raw.slice(start, to).split("\n").filter(isPipeLine).length;
  const rows = table.header ? [table.header, ...table.rows] : table.rows;
  const lines = pipeLines(end);
  if (lines === rows.length) return rows;
  // One line more is the header's divider only if every body row stands below the second line.
  const dividerUnderHeader = table.header !== null && lines === rows.length + 1 && table.rows.every((row, i) => {
    const span = row.find((cell) => cell[0]?.span)?.[0].span;
    return !span || pipeLines(utf8ByteToUtf16Offset(raw, span[0]) + 1) === i + 3;
  });
  return dividerUnderHeader ? rows : null;
}

function cellRaw(raw: string, cell: TableCell): string {
  if (cell.length === 0) return "";
  if (cell.some((inline) => !inline.span)) return labelText(cell, "bare");
  return rawUtf16SliceFromSourceBytes(raw, cell[0].span![0], cell[cell.length - 1].span![1]);
}

export function convertPipeTableToGrid(id: string): boolean {
  const tables = tablesToConvert(id);
  const node = docNode(id);
  if (!tables.length || !node) return false;
  if (node.children.length > 0) {
    pushToast(msg("sheet-can-t-convert-to-grid-children-would-collide-with-grid-rows"), "error");
    return false;
  }
  if (tables.length > 1) {
    pushToast(msg("sheet-grid-two-tables"), "error");
    return false;
  }

  const [table] = tables;
  const rows = tableRows(node.raw, table);
  if (!rows) {
    pushToast(msg("sheet-grid-table-row-lost"), "error");
    return false;
  }
  const left = textWithoutTable(node.raw, table);
  // The parser reads a task or heading mark after an empty first line too.
  const marks = (raw: string) => JSON.stringify(blockRegions(raw, "md").header);
  if (marks(left) !== marks(node.raw)) {
    pushToast(msg("sheet-grid-text-would-be-title"), "error");
    return false;
  }
  // A view line further down is filled where it stands, and the way back reads text above it as the title's.
  const view = blockRegions(node.raw, "md").properties.find((p) => p.primary && p.key === "tine.view")?.line[0] ?? 0;
  const between = new TextDecoder().decode(new TextEncoder().encode(node.raw).subarray(table.span![0], view));
  if (between.split("\n").some((line) => line.trim() && !isPipeLine(line))) {
    pushToast(msg("sheet-grid-text-below-title"), "error");
    return false;
  }
  const hasHeader = table.header !== null;
  const page = node.page;
  const converted = withUndoUnit("sheet:pipe-table-to-grid", [page], () => {
    const raw = docNode(id)?.raw ?? "";
    setRaw(id, left, { timetracking: false });
    setBlockProperty(id, "tine.view", "grid");
    setBlockProperty(id, "tine.header", hasHeader ? "true" : null);
    for (const row of rows) {
      const rowId = insertEmptyChildBlock(id, docNode(id)?.children.length ?? 0);
      if (!rowId) throw new Error("failed to create grid row");
      for (const cell of row) {
        const cellId = insertEmptyChildBlock(rowId, docNode(rowId)?.children.length ?? 0);
        if (!cellId) throw new Error("failed to create grid cell");
        setRaw(cellId, cellRaw(raw, cell), { timetracking: false });
      }
    }
    return true;
  }) ?? false;
  if (converted && table.aligns.some((align) => align !== null)) pushToast(msg("sheet-grid-alignment-dropped"), "info");
  return converted;
}

export function escapedPipeCellsRoundTrip(): boolean {
  if (escapedPipeSupport !== null) return escapedPipeSupport;
  const table = parseBody("T\n| a\\|b | c |\n| --- | --- |\n| x | y |", "md").find(
    (b): b is TableBlock => b.kind === "table",
  );
  escapedPipeSupport = !!table && table.header?.length === 2 && labelText(table.header[0], "bare") === "a|b";
  return escapedPipeSupport;
}

function tableCellText(raw: string): string | null {
  if (!raw.includes("|")) return raw;
  if (!escapedPipeCellsRoundTrip()) return null;
  return raw.replace(/\|/g, "\\|");
}

function pipeRow(cells: readonly string[]): string | null {
  const out: string[] = [];
  for (const cell of cells) {
    const text = tableCellText(cell);
    if (text === null) return null;
    out.push(text);
  }
  return `| ${out.join(" | ")} |`;
}

function pipeTable(rows: readonly (readonly string[])[], header: boolean): string | null {
  const lines = rows.map(pipeRow);
  if (header) lines.splice(1, 0, pipeRow(rows[0].map(() => "---")));
  return lines.includes(null) ? null : lines.join("\n");
}

const TINE_SHEET_PROPS = ["tine.view", "tine.header", "tine.col-widths", "tine.col-aggregates", "tine.fields", "tine.group-by"];

/** Drop the sheet config properties, keeping every other line of the host
 *  verbatim (a rebuild-from-facets approach would silently lose body lines). */
function stripTineSheetProps(id: string): void {
  for (const key of TINE_SHEET_PROPS) setBlockProperty(id, key, null);
}

function appendTableToHead(id: string, table: string): void {
  const head = trimTrailingBlankLines(docNode(id)?.raw ?? "");
  setRaw(id, head ? `${head}\n${table}` : table, { timetracking: false });
}

/** A grid does not record where a table stood, and the way back puts it last. Text that followed a table
 *  stands below the `tine.view` line (turning into a grid puts the properties above it), and nothing tells
 *  it from text that stood before one, so any text there counts; after an empty first line, which a table
 *  that opened the block leaves, any text at all. Dates, drawers and `key::` properties do not count;
 *  a `#+TBLFM:` line does (no primary property). */
function hasTextBelowViewLine(raw: string): boolean {
  const { properties, planning, drawers } = blockRegions(raw, "md");
  const bytes = new TextEncoder().encode(raw);
  const metadata = [
    ...properties.filter((p) => p.primary).map((p) => p.line),
    ...planning.map((p) => p.line),
    ...drawers.map((d) => d.range),
  ];
  for (const [from, to] of metadata) bytes.fill(32, from, to);
  const view = /^[ \t]*\n/.test(raw) ? 0 : properties.find((p) => p.primary && p.key === "tine.view")?.line[0] ?? 0;
  return new TextDecoder().decode(bytes.subarray(view)).trim() !== "";
}

/** Whether the block's first line followed by `table` is read as a table of exactly the matrix's rows and cells. */
function readsBack(raw: string, table: string, matrix: readonly (readonly string[])[]): boolean {
  const candidate = `${raw.split("\n")[0]}\n${table}`;
  const read = parseBody(candidate, "md").find((b): b is TableBlock => b.kind === "table" && !!b.span);
  const rows = read && tableRows(candidate, read);
  return !!rows && rows.length === matrix.length && rows.every((row, i) => row.length === matrix[i].length);
}

interface GridTableData {
  rows: string[];
  matrix: string[][];
  header: boolean;
  page: string;
}

function gridTableData(id: string): { ok: true; data: GridTableData } | { ok: false; reason: Msg } {
  const node = docNode(id);
  if (!node || !blockIsGridView(id) || formatForBlock(id) !== "md") {
    return { ok: false, reason: msg("sheet-grid-requires-markdown") };
  }
  if (blockPageReadOnly(id)) return { ok: false, reason: msg("sheet-grid-read-only") };
  if (hasTextBelowViewLine(node.raw)) return { ok: false, reason: msg("sheet-grid-text-below-title") };
  // Admit by the row count before copying or visiting any row (I-22): the work
  // below is then bounded by the 200x30 cap, whatever the grid's size.
  const tooLarge = { ok: false as const, reason: msg("sheet-grid-too-large") };
  if (node.children.length > MAX_PIPE_TABLE_ROWS) return tooLarge;
  const rows = [...node.children];
  let colCount = 0;
  for (const rowId of rows) colCount = Math.max(colCount, docNode(rowId)?.children.length ?? 0);
  if (colCount > MAX_PIPE_TABLE_COLS) return tooLarge;
  if (rows.length === 0 || colCount === 0) {
    return { ok: false, reason: msg("sheet-grid-empty") };
  }

  const matrix: string[][] = [];
  for (const rowId of rows) {
    const row = docNode(rowId);
    if (!row || row.page !== node.page) return { ok: false, reason: msg("sheet-grid-row-missing") };
    const rowSplit = splitProps(row.raw, BUILTIN_HIDE);
    if (rowSplit.hidden) return { ok: false, reason: msg("sheet-grid-row-properties") };
    if (rowSplit.visible !== "") return { ok: false, reason: msg("sheet-grid-row-content") };
    if (row.children.length === 0) {
      return { ok: false, reason: msg("sheet-grid-row-empty") };
    }

    const out: string[] = [];
    for (const cellId of row.children) {
      const cell = docNode(cellId);
      if (!cell || cell.page !== node.page) return { ok: false, reason: msg("sheet-grid-cell-missing") };
      const cellSplit = splitProps(cell.raw, BUILTIN_HIDE);
      if (cellSplit.hidden) return { ok: false, reason: msg("sheet-grid-cell-properties") };
      if (cell.children.length > 0) return { ok: false, reason: msg("sheet-grid-cell-children") };
      if (cell.raw.includes("\n")) return { ok: false, reason: msg("sheet-grid-cell-multiline") };
      if (cell.raw.includes("|") && !escapedPipeCellsRoundTrip()) {
        return { ok: false, reason: msg("sheet-grid-cell-pipe") };
      }
      out.push(cell.raw);
    }
    matrix.push(out);
  }

  return {
    ok: true,
    data: {
      rows,
      matrix,
      header: sheetConfigFromRaw(node.raw, formatForBlock(id)).header,
      page: node.page,
    },
  };
}

export function convertGridToPipeTable(id: string): boolean {
  const checked = gridTableData(id);
  if (!checked.ok) {
    pushToast(msg(checked.reason.id), "error");
    return false;
  }
  const { matrix, header, page, rows } = checked.data;
  const table = pipeTable(matrix, header);
  if (table === null) {
    pushToast(msg("sheet-can-t-convert-this-parser-does-not-round-trip-inside-table-cells"), "error");
    return false;
  }
  if (!readsBack(docNode(id)!.raw, table, matrix)) {
    pushToast(msg("sheet-grid-table-not-read-back"), "error");
    return false;
  }

  return withUndoUnit("sheet:grid-to-pipe-table", [page], () => {
    // Delete the rows where they stand before mutating the host block so a held
    // editor inside any row refuses atomically with zero writes.
    if (rows.length && !deleteRoots(rows)) return false;
    stripTineSheetProps(id);
    appendTableToHead(id, table);
    if (docNode(id)?.children.length) throw new Error("failed to delete grid rows");
    return true;
  }) ?? false;
}

export function delimitedCellCount(matrix: readonly (readonly string[])[]): number {
  return matrix.reduce((sum, row) => sum + row.length, 0);
}

export function matrixGridNode(title: string, matrix: readonly (readonly string[])[]): OutlineNode {
  return {
    raw: `${title || "Dropped table"}\ntine.view:: grid\ntine.header:: true`,
    children: matrix.map((row) => ({
      raw: "",
      children: row.map((cell) => ({ raw: cell, children: [] })),
    })),
  };
}
