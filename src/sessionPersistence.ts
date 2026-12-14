// The session store installs these operations when it loads. UI and router
// callers can then schedule the same save without depending on each other.
export let sessionPersistence = {
  schedule: () => {},
  flush: async () => {},
  restore: async () => {},
};

export function installSessionPersistence(handlers: typeof sessionPersistence): void {
  sessionPersistence = handlers;
}

export function scheduleSessionSave(): void {
  sessionPersistence.schedule();
}
