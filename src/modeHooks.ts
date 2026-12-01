type EditingStartListener = (id: string, owner: string | null) => void;
type ModeResetListener = () => void;

const editingStartListeners = new Set<EditingStartListener>();
const modeResetListeners = new Set<ModeResetListener>();
let clearOutlineSelection: (() => void) | null = null;

export function installClearOutlineSelection(fn: () => void): void { clearOutlineSelection = fn; }
export function notifyClearOutlineSelection(): void { clearOutlineSelection?.(); }

export function registerEditingStartListener(fn: EditingStartListener): () => void {
  editingStartListeners.add(fn);
  return () => editingStartListeners.delete(fn);
}

export function registerModeResetListener(fn: ModeResetListener): () => void {
  modeResetListeners.add(fn);
  return () => modeResetListeners.delete(fn);
}

export function notifyEditingStarted(id: string, owner: string | null): void {
  for (const fn of editingStartListeners) fn(id, owner);
}

export function notifyModeReset(): void {
  for (const fn of modeResetListeners) fn();
}
