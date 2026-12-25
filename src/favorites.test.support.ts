import type { FavoritesChange } from "./interface/ipc.gen";

/** config.edn's list after `change`: what `tine_ops::config::FavoritesChange::apply` answers. */
export function favoritesAfter(names: string[], change: FavoritesChange): string[] {
  if (change.kind === "add") return names.includes(change.name) ? names : [...names, change.name];
  if (change.kind === "remove") return names.filter((name) => !change.names.includes(name));
  if (change.kind !== "move" || !names.includes(change.name)) return names;
  const rest = names.filter((_, i) => i !== names.indexOf(change.name));
  const to = change.before === null ? -1 : rest.indexOf(change.before);
  rest.splice(to < 0 ? rest.length : to, 0, change.name);
  return rest;
}
