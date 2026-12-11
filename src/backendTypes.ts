/** Window-side backend types for adapters and IPC shapes awaiting generation. */
import type { Commands } from "./ipc.gen";
export type { EditorFocusGuard, EditorFocusMissed } from "./ipc.gen";

export type DiagnosticFrontendKind =
  | "uncaught_error" | "unhandled_rejection" | "heartbeat_delay"
  | "updater_failure" | "updater_manual_only" | "close_discarded_unsaved" | "error_toast" | "journal_feed" | "page_open_refused"
  | "editor_focus_missed";

/** Closed tokens only: journal names, paths and backend error text never enter
 * the always-on report (I-5). These describe the read/publication boundary. */
export type JournalFeedReason =
  | "template-deferred" | "template-stale" | "template-error" | "template-day-changed"
  | "active-edit" | "owner-retired" | "window-unbound" | "read-stale"
  | "day-mismatch" | "generation-changed" | "admission-stale" | "admission-refused"
  | "feed-error" | "route-unpublished";

export type JournalFeedCause = "empty-rejection" | "other-rejection";

/** Why a close discarded drafts: a save failed, or saves were still running. */
export type DiscardReason = "failed" | "still-saving";

type DiagnosticArgs = Commands["diagnostic_frontend_event"]["args"];
export type DiagnosticFrontendFields = Omit<DiagnosticArgs, "kind" | "journalFeedReason" | "journalFeedCause" | "closeReason"> & {
  journalFeedReason?: JournalFeedReason;
  journalFeedCause?: JournalFeedCause;
  closeReason?: DiscardReason;
};

export type PreparedGraphFolder =
  | { status: "ready"; location: "local" | "icloud"; path?: string }
  | { status: "refused"; location?: undefined };
