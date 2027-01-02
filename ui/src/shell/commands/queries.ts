// How the answer of a query looks (chapter 08): its menu, and the same by the list of commands for the query one is in.
import type { View } from "../../channel";
import { computed } from "../computed";
import { chooseColumns, chooseGroup, chooseOrder, choosePages, chooseSample, chooseTotals } from "../look";
import { say } from "../../speech";
import { openPublish } from "../publish";
import { view } from "../views";
import type { Command, OnQuery } from "./command";

const as = (view: View): OnQuery["query"] => (_, query) => query.change({ View: view });
const canChange: NonNullable<OnQuery["now"]> = (_, query) => (query.isRead ? null : {});
const is = (view: View): NonNullable<OnQuery["now"]> => (_, query) => (query.isRead ? null : { on: query.arranged()?.view === view });

const notInSearch: OnQuery["now"] = (_, query) => (query.isSearch || query.isRead || query.isUnder ? null : {});

export const queries: readonly Command[] = [
  { name: "query/build", keys: [], query: (_, query) => query.build?.(), now: notInSearch },
  { name: "query/as-list", keys: [], query: as("List"), now: (_, query) => (query.isRead ? null : { on: query.arranged()?.view === "List", ...(query.isUnder ? { words: say("query.asOutline") } : {}) }) },
  { name: "query/as-table", keys: [], query: as("Table"), now: is("Table") },
  { name: "query/as-excerpts", keys: [], query: as("Excerpts"), now: (frame, query) => (query.isUnder ? null : is("Excerpts")(frame, query)) },
  { name: "query/sort", keys: [], query: chooseOrder, now: canChange },
  { name: "query/group", keys: [], query: chooseGroup, now: canChange },
  { name: "query/largest-first", keys: [], query: (_, query) => query.change({ LargestFirst: !query.arranged()?.largest_first }), now: (_, query) => (query.arranged()?.group && !query.isRead ? { on: query.arranged()!.largest_first } : null) },
  { name: "query/columns", keys: [], query: chooseColumns, now: (_, query) => (query.arranged()?.view === "Table" ? canChange(_, query) : null) },
  { name: "query/computed", keys: [], query: (frame, query) => computed(frame, query), now: (_, q) => (!q.isRead && !q.isSearch && q.asked().within && q.arranged() && (q.arranged()?.view === "Table" || q.arranged()?.view === "Board" || q.asked().looks.expressions.length) ? {} : null) },
  { name: "query/totals", keys: [], query: chooseTotals, now: canChange },
  { name: "query/sample", keys: [], query: chooseSample, now: canChange },
  { name: "query/another-sample", keys: [], query: (_, query) => query.drawAgain(), now: (_, query) => (query.arranged()?.sample ? {} : null) },
  { name: "query/ways", keys: [], query: (_, query) => query.change({ Ways: !query.arranged()?.ways }), now: (_, query) => (query.showsBlocks() && !query.isRead ? { on: query.arranged()!.ways } : null) },
  { name: "query/fold-all", keys: [], query: (_, query) => query.openLevels(0), now: (_, query) => (query.showsBlocks() ? {} : null) },
  { name: "query/unfold-all", keys: [], query: (_, query) => query.openLevels("all"), now: (_, query) => (query.showsBlocks() ? {} : null) },
  { name: "query/pages", keys: [], query: choosePages, now: (_, query) => (query.isSearch || query.isRead ? null : {}) },
  { name: "query/as-search", keys: [], query: (frame, query) => frame.go(view("search", { Search: query.search() }), "front"), now: notInSearch },
  { name: "query/publish", keys: [], query: (frame, query) => openPublish(frame, query.asked()), now: notInSearch },
  { name: "query/copy", keys: [], query: (_, query) => query.copy() },
];
