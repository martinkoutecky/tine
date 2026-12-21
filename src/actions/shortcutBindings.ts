import type { ShortcutBinding } from "../interface/ipc.gen";

/** The legacy "false" binding still disables a command. */
export function bindingAlternatives(value: ShortcutBinding): string[] {
  return (Array.isArray(value) ? value : [value])
    .filter((binding) => typeof binding === "string" && !!binding.trim() && binding !== "false")
    .map((binding) => binding.trim());
}

/** Keep existing single-key settings byte-shape compatible. */
export function shortcutValue(bindings: string[]): ShortcutBinding {
  return bindings.length === 0 ? "false" : bindings.length === 1 ? bindings[0] : bindings;
}
