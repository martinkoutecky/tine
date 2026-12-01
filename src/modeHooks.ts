/** The editor controller tells src/actions that an edit started, under which owner (null: unscoped). One slot,
 * installed by src/actions/selection.ts; src/editorController.ts sits below src/actions and cannot import it. */
let editingStarted: ((owner: string | null) => void) | null = null;

export function installEditingStarted(fn: (owner: string | null) => void): void { editingStarted = fn; }
export function notifyEditingStarted(owner: string | null): void { editingStarted?.(owner); }
