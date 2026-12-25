import { loadBrowserCore, type BrowserGraph } from "../interface/browserCore";
import type { PageRead } from "../types";

/** One page file as the core reads it: every text comes back with the keys the core gives its blocks. */
export interface CorePage {
  /** The page as it stands. */
  read(): PageRead;
  /** Another program writes `text` to the file. */
  outside(text: string): PageRead;
  /** Tine saves `page`. */
  save(page: PageRead): PageRead;
  readonly graph: BrowserGraph;
}

let core: Awaited<ReturnType<typeof loadBrowserCore>>;
/** For `beforeAll`: `openCorePage` needs it. */
export async function loadCore(): Promise<void> { core = await loadBrowserCore(); }

/** A graph of `files`, seen through its page at `path`. */
export function openCorePage(path: string, text: string, files: Record<string, string> = {}): CorePage {
  const all = Object.entries({ ...files, [path]: text }), bytes = (text: string) => new Uint8Array(new TextEncoder().encode(text)); // jsdom: of this realm
  const graph = new core.BrowserGraph(all.map(([path]) => path), all.map(([, text]) => bytes(text)), '{"editable":true}');
  const read = (): PageRead => ({ ...JSON.parse(graph.get_page_by_path_json(path)).page, rev: String(graph.version(path)) });
  return {
    graph,
    read,
    outside(text) { graph.replace_files([path], [bytes(text)]); return read(); },
    save(page) {
      const answer = JSON.parse(graph.submit_page_json(path, JSON.stringify(page), graph.version(path)));
      if (!answer.written) throw new Error(JSON.stringify(answer));
      return read();
    },
  };
}

export async function corePage(path: string, text: string, files?: Record<string, string>): Promise<CorePage> {
  await loadCore();
  return openCorePage(path, text, files);
}

export type Tree = readonly [raw: string, children?: readonly Tree[]];
/** The Markdown file of an outline. */
export const outlineFile = (trees: readonly Tree[], indent = ""): string => trees.map(([raw, children = []]) =>
  raw.split("\n").map((line, i) => `${indent}${i ? "  " : "- "}${line}\n`).join("") + outlineFile(children, `${indent}\t`)).join("");
