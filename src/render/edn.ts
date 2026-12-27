// I-4/I-12: the native EDN reader supplies authored structure.
// These clients never discover delimiters or edit spans in JavaScript.
import { journalFormats } from "../journal";
import { query_edn_json } from "../interface/wasm/lsdoc_wasm.js";
import { QueryPrintRefusedError } from "../interface";

function call<T>(source: string, operation: string, value = ""): T {
  return JSON.parse(query_edn_json(source, operation, value)) as T;
}
export interface EdnOptions { title: string | null; collapsed: boolean; table: boolean }
interface EdnForm { span: { start: number; end: number }; kind: string; children: EdnForm[] }
/** A form as written, with its direct entries (a map's keys and values in turn). `string`: what a string entry says. */
export interface EdnItem { kind: string; text: string; readonly string: string }
function readItems(source: string, operation: "read" | "image_meta"): { kind: string; items: EdnItem[] } | null {
  const form = call<EdnForm | null>(source, operation);
  if (!form) return null;
  const bytes = new TextEncoder().encode(source), decoder = new TextDecoder();
  return { kind: form.kind, items: form.children.map(({ kind, span }) => {
    const text = decoder.decode(bytes.subarray(span.start, span.end));
    return { kind, text, get string() { return unquoteEdnString(text); } };
  }) };
}
export const readEdn = (source: string) => readItems(source, "read");
export const readImageMeta = (source: string) => readItems(source, "image_meta");
export function readEdnOptions(source: string): EdnOptions | null { return call(source, "options"); }
export function editEdnTitle(source: string, title: string): string {
  const edited = call<string | null>(source, "title", title);
  if (edited === null) throw new QueryPrintRefusedError("syntax", {
    kind: "syntax", message: "Unreadable EDN options; the query was not changed.",
  });
  return edited;
}
/** Escaped inner text, preserving the existing helper's public convention. */
export function quoteEdnString(source: string): string { return call<string>(source, "quote").slice(1, -1); }
function unquoteEdnString(quoted: string): string {
  const text = call<string | null>(quoted, "unquote");
  if (text === null) throw new QueryPrintRefusedError("syntax", { kind: "syntax", message: "Unreadable EDN string." });
  return text;
}
export function splitTrailingMap(source: string): { form: string; opts: string } {
  const { file, title } = journalFormats();
  const [form, opts] = call<[string, string]>(source, "split", `${file}\0${title}`);
  return { form, opts };
}
