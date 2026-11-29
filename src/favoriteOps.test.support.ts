// A fake config file's `:favorites` for tests: the operations applied as the
// backend applies them (`config::FavoriteOp` in tine-graph-features).
import type { FavoriteOp } from "./types";

export function applyFavoriteOps(names: readonly string[], ops: readonly FavoriteOp[]): string[] {
  const next = [...names];
  for (const op of ops) {
    const name = "remove" in op ? op.remove : op.place.name;
    for (let i = next.indexOf(name); i >= 0; i = next.indexOf(name)) next.splice(i, 1);
    if ("place" in op) {
      const at = op.place.before === null ? -1 : next.indexOf(op.place.before);
      next.splice(at < 0 ? next.length : at, 0, name);
    }
  }
  return next;
}
