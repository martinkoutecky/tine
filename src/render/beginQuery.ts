import type { Block as AstBlock, Format } from "../text/ast";
import { parseBody } from "../text";
import { query_edn_json } from "../interface/wasm/lsdoc_wasm.js";
import { BEGIN_QUERY_CLOSER, BEGIN_QUERY_OPENER } from "../interface/wasm/lsdoc_wasm_bytes";
import { queryListOptions, type QueryListOptions } from "./queryListOptions";

// The BEGIN_QUERY recognizer, free of components so non-rendering callers (the find-in-page host
// inventory) can ask it without loading the renderer; query/BeginQuery.tsx renders its answer.
export type BeginQueryMatch =
  | { kind: "supported"; query: string; title?: string; keeps_block_children?: boolean; listOptions?: QueryListOptions }
  | { kind: "unsupported"; reason: string };

/** The authored payload of a whole terminated BEGIN_QUERY container. */
export function wholeBeginQueryPayload(raw: string): string | null {
  // Reject other blocks before copying the source across the Wasm boundary.
  if (!raw.startsWith("#+") && raw[0] !== " " && raw[0] !== "\t") return null;
  if (raw.trimStart().slice(0, BEGIN_QUERY_OPENER.length).toUpperCase() !== BEGIN_QUERY_OPENER) return null;
  if (raw.trimEnd().slice(-BEGIN_QUERY_CLOSER.length).toUpperCase() !== BEGIN_QUERY_CLOSER) return null;
  const edges = JSON.parse(query_edn_json(raw, "begin_query_payload", "")) as [number, number] | null;
  return edges === null ? null : raw.slice(edges[0], raw.length - edges[1]);
}

/** Match only a parser-confirmed, terminated custom/query that owns the whole block.
 * OG dispatches this exact markup node to its custom-query component rather than
 * recursively painting the payload (og/src/main/frontend/components/block.cljs:3278-3284).
 * The payload is sliced from authored raw text; AST text is never used to rebuild EDN. */
export function inspectBeginQuery(
  raw: string,
  format: Format,
  parsed?: AstBlock[],
): BeginQueryMatch | null {
  const payload = wholeBeginQueryPayload(raw);
  if (payload === null) return null;
  const blocks = parsed ?? parseBody(raw, format);
  const body = blocks.filter((block, index) => {
    if (index === 0 && (block.kind === "bullet" || block.kind === "heading")) return false;
    return true;
  });
  if (body.length !== 1 || body[0].kind !== "custom" || body[0].name.toLowerCase() !== "query") {
    return { kind: "unsupported", reason: "container was not recognized as a query" };
  }
  const match = JSON.parse(query_edn_json(payload, "begin_query", "")) as BeginQueryMatch;
  const options = queryListOptions(payload);
  return match.kind === "supported" && Object.keys(options).length ? { ...match, listOptions: options } : match;
}
