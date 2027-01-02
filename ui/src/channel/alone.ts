// What is done for several, one after the other: who fails costs only himself. design/16-surface.md, W17

/** Does it; a fault of ours in it is reported, and whoever comes next goes on. null: it has failed. */
export function alone<T>(does: () => T): T | null {
  try {
    return does();
  } catch (why) {
    reportError(why);
    return null;
  }
}

/** For each that is there now: who is told may come, go or fail meanwhile. */
export function each<T>(all: Iterable<T>, does: (one: T) => void): void {
  for (const one of [...all]) alone(() => does(one));
}
