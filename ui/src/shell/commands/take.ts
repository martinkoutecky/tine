import { openTake } from "../take";
import type { Command } from "./command";

/** Take a piece along (chapter 15): blocks, a page, or the results of a query. */
export const take: readonly Command[] = [
  {
    name: "editor/export",
    keys: [],
    run(frame, { column }, _, aim = column.aims.now()) {
      if (!aim.whole || !column.aims.hasStill(aim)) return false;
      openTake(frame, { Blocks: [[aim.whole.page, [...aim.whole.blocks]]] });
      return true;
    },
  },
  {
    name: "page/export",
    keys: [],
    page: (frame, name, _, pageId) => {
      openTake(frame, { Page: { name, page: pageId ?? null } });
      return true;
    },
  },
  {
    name: "query/export",
    keys: [],
    query: (frame, query) => {
      openTake(frame, { Query: query.asked() });
      return true;
    },
  },
];
