import { clearOnBindingInvalidated, graphScopedSignal } from "./binding";

/** Where a new graph would go. `inApp`: the app's private storage on Android,
 * which no other app can read and which is erased with Tine. */
export type NewGraphPlace = { dir: string; inApp: boolean; suggestion: string;
  /** The refused file access is the Storage permission of Android 10 and older. */
  ordinaryPermission?: boolean };
/** How the prompt moves to another place; null keeps the current one. */
export type NewGraphMoves = {
  /** Ask for file access again and answer the usual place. */
  allowAccess: () => Promise<NewGraphPlace | null>;
  pickFolder: () => Promise<NewGraphPlace | null>;
};
export type GraphNameRequest = {
  place: NewGraphPlace;
  /** Set when the user has not chosen the place yet: the prompt then shows it. */
  moves?: NewGraphMoves;
  create: (dir: string, name: string) => Promise<string | null>;
  finish: (root: string | null) => void;
};
let pendingRequest: GraphNameRequest | null = null;
// The scoped getter is already stale when invalidation callbacks run.
clearOnBindingInvalidated(() => pendingRequest?.finish(null));
export const [graphNameRequest, setGraphNameRequest] = graphScopedSignal<GraphNameRequest>();

/** One pending creation prompt; its caller owns native reads and writes. A
 * place in app storage is created in only after the user accepted its limits. */
export function askGraphName(place: NewGraphPlace, create: GraphNameRequest["create"], moves?: NewGraphMoves): Promise<string | null> {
  if (pendingRequest) return Promise.resolve(null);
  return new Promise(resolve => {
    const request: GraphNameRequest = { place, moves, create, finish(root) {
      if (pendingRequest !== request) return;
      pendingRequest = null;
      setGraphNameRequest(null);
      resolve(root);
    } };
    pendingRequest = request;
    setGraphNameRequest(request);
  });
}
