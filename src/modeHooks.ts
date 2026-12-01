type EditingStartListener = (id: string, owner: string | null) => void;

const editingStartListeners = new Set<EditingStartListener>();
let clearOutlineSelection: (() => void) | null = null;

export function installClearOutlineSelection(fn: () => void): void { clearOutlineSelection = fn; }
export function notifyClearOutlineSelection(): void { clearOutlineSelection?.(); }

export function registerEditingStartListener(fn: EditingStartListener): () => void {
  editingStartListeners.add(fn);
  return () => editingStartListeners.delete(fn);
}

export function notifyEditingStarted(id: string, owner: string | null): void {
  for (const fn of editingStartListeners) fn(id, owner);
}
