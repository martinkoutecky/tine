// The pages visited last (chapter 07), also those that have no file and are only linked to. One leaves the list when its file is
// deleted, by whomever; and one whose name stands nowhere any more is not shown.
import { type Accessor, createEffect, createSignal } from "solid-js";
import type { Core, PageName } from "../channel";
import { nameKey } from "../surface";
import { livesOn, pagesOf } from "./leading";

export interface Recent {
  readonly pages: Accessor<readonly PageName[]>;
  readonly take: (visited: readonly PageName[]) => void;
}

export function recentPages(core: Core): Recent {
  const [visited, take] = createSignal<readonly PageName[]>(core.opening.recent);
  const pageOf = pagesOf(core, visited);
  /** Those that have been seen with a file. */
  const there = new Set<string>();
  createEffect(() => {
    for (const name of visited()) {
      const key = nameKey(name);
      const page = pageOf(name)?.page;
      if (page === null && there.delete(key)) core.tell({ Deleted: name });
      else if (page) there.add(key);
    }
  });
  return { pages: () => visited().filter((name) => livesOn(pageOf(name))), take: (names) => void take(names) };
}
