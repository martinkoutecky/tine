/** Window-side backend types for adapters and IPC shapes awaiting generation. */
import type { GraphMeta, PageInventoryDelta } from "./types";
import type { ConfigProblem } from "./ipc.gen";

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


export interface GraphChange {
  answers?: import("./backend").GraphAnswersChange | null;
  binding_generation?: number;
  path?: string;
  name: string;
  kind: "journal" | "page";
  created: boolean;
  removed: boolean;
}

/** One coalesced watcher publication of files outside actors created, replaced
 *  or deleted under the graph's assets capability. Paths are relative to
 *  `assets/`; absolute device paths never cross the bridge. */
export interface AssetChangedBatch {
  paths: string[];
  binding_generation?: number;
}

export interface GraphConfigChange {
  config_problem?: ConfigProblem | null;
  binding_generation: number;
  meta: GraphMeta;
}


export type PreparedGraphFolder =
  | { status: "ready"; location: "local" | "icloud"; path?: string }
  | { status: "refused"; location?: undefined };



/** Typed result of `trashAsset`: `referenced` = another reference remains, file kept. */
export type TrashAssetOutcome = "trashed" | "referenced";

/** Native publication delta of a watcher event.
 * Values are final counts for only the changed targets; zero clears a badge. */
export interface GraphAnswersChange {
  rev: string;
  /** Session that submitted the published bytes, when a window wrote them. */
  writerSession?: number;
  inventoryChanged: boolean;
  /** With `inventoryChanged`: the entries that moved, for the page index to
   *  patch instead of refetching. Absent: refetch (a claim changed, or an
   *  older host). */
  inventoryDelta?: PageInventoryDelta;
  nameDelta?: string;
  blockRefCounts: Record<string, number>;
  /** Final metric rows; null removes a row. A null count delta means a cold
   *  seed raced publication and must read a current snapshot. */
  pageModified?: [string, number | null][];
  pageBacklinkCounts?: [string, number | null][] | null;
  /** Absent with older hosts and synthetic legacy notifications. */
  summary?: ChangeSummary;
}

/** Publication invalidation evidence for the shared keyed refresh layer.
 * `blocks` includes runtime and persisted ids, plus affected ancestors.
 * `props` maps source-page/alias keys to changed property keys; `linksTo`
 * includes old and new explicit targets even if membership did not change. */
export interface ChangeSummary {
  rev: string;
  pages: string[];
  blocks: string[];
  linksTo: string[];
  /** S2 fields are optional for older hosts. */
  textTo?: string[];
  tagsTo?: string[];
  tagTableTo?: string[];
  tagTableMembershipTo?: string[];
  refsTo?: string[];
  /** Mounted query subscription identities affected by this publication. */
  queryTo?: string[];
  /** S5 hints; absent on older hosts means conservative family invalidation. */
  days?: boolean;
  journals?: boolean;
  templates?: boolean;
  props: Record<string, string[]>;
  inventoryChanged: boolean;
  full: boolean;
}

/** `graph-custom-css-changed`: an outside actor created, replaced or deleted
 *  `logseq/custom.css`. Carries only the binding; the window re-reads it. */
export interface CustomCssChange {
  global?: boolean;
  binding_generation?: number;
}
