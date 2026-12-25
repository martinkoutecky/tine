import { activatePageInstance } from "./instance";
import { doc, loadedPage, writeWholePages } from "./model";

let replaced = 0;
const nowUnder = new Map<string, string>();
/** The node that stands where the block of `id` was before the last `replacedOutside`. */
export const nodeNow = (id: string) => doc.byId[nowUnder.get(id) ?? id];

/** A test that wrote other nodes under old keys stands for a page read from outside whose blocks were replaced: give
 * them the new keys the core gives such blocks, and the page its new instance. */
export function replacedOutside(name = "Source"): void {
  nowUnder.clear();
  const mark = `:${++replaced}`, page = loadedPage(name);
  if (page) writeWholePages([name], (state) => {
    const rekey = (id: string, parent: string | null): string => {
      const { [id]: node } = state.byId, now = id + mark;
      if (!node) return id;
      delete state.byId[id];
      nowUnder.set(id.replace(/(:\d+)+$/, ""), now);
      state.byId[now] = { ...node, id: now, parent, children: node.children.map(child => rekey(child, now)) };
      return now;
    };
    const shown = state.pages.find(page => page.name === name)!;
    shown.roots = shown.roots.map(root => rekey(root, null));
  });
  activatePageInstance(name);
}
