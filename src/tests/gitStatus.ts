import type { GitStatus, LastAttempt } from "../interface/ipc.gen";

export function lastGitAttempt(overrides: Partial<LastAttempt> = {}): LastAttempt {
  return {
    gitignore_added: null, gitignore_lines: [], gitignore_failed: false, repack_deferred: false,
    committed_at: null, commit: null, refused: null, stale_lock: null, stale_lock_offer: null,
    sync: {
      running: false, at: null, code: null, message: null, path: null, ok_at: null,
      failures: 0, persistent: false, line_endings: null,
    },
    ...overrides,
  };
}

export function gitStatus(overrides: Partial<GitStatus> = {}): GitStatus {
  return {
    available: true, repository: true, branch: "main", unusable: null, policy: "off", interval_minutes: 10,
    last: lastGitAttempt(), remote: null, sync_unusable: null, line_endings: null, signed_in: null, setup_pending: false,
    ...overrides,
  };
}
