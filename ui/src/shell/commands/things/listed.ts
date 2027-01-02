// A graph in the list of those this computer knows (chapters 10, 13 and 19). It is listed where none is open, too, so its commands are given no frame.
import { graphs, type Listed } from "../../../channel";
import { say } from "../../../speech";
import { type Asking, copyPath, goTo, openFolder, showFolder, whyMissing } from "../../graphs";
import type { Now } from "../command";
import type { OnListed } from "./thing";

export interface ListedGraph {
  readonly graph: Listed;
  readonly asking: Asking;
}

const isMissing = ({ graph }: ListedGraph): boolean => whyMissing(graph) !== null;
const here = (is: boolean): Now => (is ? {} : null);

async function remove({ graph: { name, drawer }, asking }: ListedGraph): Promise<boolean> {
  const why = await graphs.unlist(drawer).then(() => null, String);
  asking.tell(why === null ? say("graphs.removed", { name }) : say("graphs.removeFailed", { name, why }));
  asking.changed?.();
  return why === null;
}

export const listed: readonly OnListed[] = [
  { name: "listed/locate", listed: ({ asking, graph }) => openFolder(asking, graph), now: (it) => here(isMissing(it)) },
  { name: "listed/try-again", listed: ({ asking, graph }) => goTo(asking, graph, false), now: (it) => here(isMissing(it)) },
  { name: "listed/switch", listed: ({ asking, graph }) => goTo(asking, graph, false), now: ({ graph }) => here(graph.stands === "Closed") },
  { name: "listed/new-window", listed: ({ asking, graph }) => goTo(asking, graph, true), now: ({ asking, graph }) => here(graph.stands === "Closed" && asking.hasGraph) },
  { name: "listed/focus", listed: ({ asking, graph }) => goTo(asking, graph, false), now: ({ graph }) => here(graph.stands === "Open") },
  { name: "listed/show-folder", listed: ({ asking, graph }) => showFolder(asking.tell, graph.folder), now: (it) => here(!isMissing(it)) },
  { name: "listed/copy-path", listed: ({ asking, graph }) => copyPath(asking.tell, graph.folder) },
  { name: "listed/remove", listed: remove, now: ({ graph }) => here(graph.stands !== "Here" && graph.stands !== "Open") },
];
