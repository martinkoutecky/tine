import { formatWhen, t } from "./i18n";
import type { LineEndingsProbe, StaleLock, SyncStatus } from "./interface/ipc.gen";

/** What the user can do about a sync problem (D-20261027-OF: a persistent indicator offers a fix). */
export type GitSyncFix = "sync-now" | "sign-in" | "copy-command" | "open-folder" | "line-endings" | "line-endings-guide" | "remove-stale-lock";

export interface GitSyncProblem {
  text: string;
  fixes: GitSyncFix[];
  /** The git command "copy the git command" copies. */
  command?: string;
  /** What "Remove the stale lock" passes back (`StaleLock.token`). */
  staleLock?: string;
}

/** A stale `index.lock` Tine offers to remove (GS-LOCK), for Settings and the app's notice alike. */
export function gitStaleLockProblem(lock: StaleLock | undefined | null): GitSyncProblem | null {
  if (!lock) return null;
  return {
    text: t("git-sync-stale-lock", { path: lock.path, time: formatWhen(lock.modified * 1000) }),
    fixes: ["remove-stale-lock"],
    staleLock: lock.token,
  };
}

export function gitLineEndingsProblem(probe: LineEndingsProbe | undefined | null): GitSyncProblem | null {
  if (!probe) return null;
  return {
    text: probe.safe ? t("git-sync-line-endings-safe")
      : probe.differing ? t("git-sync-line-endings-differ", { count: probe.differing, path: probe.sample ?? "" })
      : t("git-sync-line-endings-blocked", { reason: probe.reason ?? "" }),
    fixes: probe.safe ? ["line-endings"] : ["line-endings-guide", "sync-now"],
  };
}

/** One refusal-table row of ADR 0078 §4 in plain language, for Settings → Graph → Git and the app's notice
 *  alike; `null` for a cycle that succeeded or none yet. `root` is the graph folder the git commands name. */
export function gitSyncProblem(sync: Partial<SyncStatus> | undefined | null, root: string | undefined): GitSyncProblem | null {
  if (!sync?.code) return null;
  const lineEndings = gitLineEndingsProblem(sync.line_endings);
  if (lineEndings) return lineEndings;
  const staleLock = gitStaleLockProblem(sync.stale_lock);
  if (staleLock) return staleLock;
  const message = sync.message ?? "";
  const path = sync.path ?? "";
  const git = (args: string) => root ? `git -C "${root}" ${args}` : `git ${args}`;
  switch (sync.code) {
    case "up-to-date": case "pulled": case "pushed": case "cancelled":
      return null;
    case "diverged":
      return { text: t("git-sync-diverged"), fixes: ["copy-command", "sync-now"], command: git("pull") };
    case "auth-required":
      return { text: t("git-sync-auth-required"), fixes: ["sign-in"] };
    case "network":
      return { text: t("git-sync-network", { message }), fixes: ["sync-now"] };
    case "pull-held-unsaved":
      return { text: t("git-sync-held-unsaved", { path }), fixes: ["sync-now"] };
    case "pull-held-changed":
      return { text: path ? t("git-sync-held-changed", { path }) : t("git-sync-held-changed-unnamed"), fixes: ["open-folder", "sync-now"] };
    case "pull-held-busy": case "busy":
      return { text: t("git-sync-busy"), fixes: ["sync-now"] };
    case "pull-incomplete":
      return { text: t("git-sync-incomplete", { message }), fixes: ["sync-now"] };
    case "pull-refused":
      return { text: t("git-sync-pull-refused", { path, message }), fixes: ["open-folder", "copy-command", "sync-now"], command: git("status") };
    case "pull-stopped":
      return { text: t("git-sync-pull-stopped", { path, message }), fixes: ["open-folder", "copy-command", "sync-now"], command: git("status") };
    case "no-upstream":
      return { text: t("git-sync-no-upstream"), fixes: ["copy-command"], command: git("branch -vv") };
    case "ssh-address":
      return { text: t("git-sync-refused", { message: t("git-sync-ssh-address") }), fixes: ["open-folder", "sync-now"] };
    case "refused":
      return { text: t("git-sync-refused", { message }), fixes: ["open-folder", "sync-now"] };
    default:
      // A row this build has no wording for yet still names what it found and how to go on.
      return { text: path ? t("git-sync-other-path", { path, message }) : t("git-sync-other", { message: message || sync.code }), fixes: ["open-folder", "copy-command", "sync-now"], command: git("status") };
  }
}

/** The last result line, for Settings. */
export function gitSyncResult(sync: SyncStatus | undefined): string | null {
  if (!sync) return null;
  if (sync.running) return t("git-sync-running");
  if (!sync.at) return null;
  const time = formatWhen(sync.at * 1000, "time");
  switch (sync.code) {
    case "up-to-date": return t("git-sync-last-up-to-date", { time });
    case "pulled": return sync.path ? t("git-sync-last-pulled-except", { time, path: sync.path }) : t("git-sync-last-pulled", { time });
    case "pushed": return t("git-sync-last-pushed", { time });
    default: return sync.ok_at
      ? t("git-sync-last-failed-since", { time, ok: formatWhen(sync.ok_at * 1000, "time") })
      : t("git-sync-last-failed", { time });
  }
}
