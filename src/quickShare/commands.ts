// Quick share (DESIGN §3.9, docs/contracts/quick-share.md): the shapes the native
// `quick_share_*` commands answer, and the sentence each failure shows. Every
// GitHub call, the token and every share key stay in Rust; a link reaches the
// clipboard from Rust and never this webview.
import { t } from "../i18n";

/** A command's failure (`QsError` in src-tauri/src/quick_share/mod.rs). */
export type QuickShareError =
  | { kind: "disabled" }
  | { kind: "notConnected" }
  | { kind: "reconnect" }
  | { kind: "rateLimited"; minutes: number }
  | { kind: "github"; message: string }
  | { kind: "network" }
  | { kind: "unavailable" }
  | { kind: "maybeUploaded"; shareId: string }
  | { kind: "maybeUpdated" }
  | { kind: "shareChanged" }
  | { kind: "previewExpired" }
  | { kind: "previewCapacity" }
  | { kind: "wrongAccount"; login: string }
  | { kind: "notFound" }
  | { kind: "refused"; message: string }
  | { kind: "records"; message: string };

import type { QuickShareConnectStatus, QuickShareListing } from "../interface/ipc.gen";
export type {
  QuickShareConnectStart, QuickShareConnectStatus, QuickShareCreated, QuickShareFound,
  QuickShareConnectionTest, QuickShareListed, QuickShareListing, QuickSharePrepared,
} from "../interface/ipc.gen";

/** The empty listing: the fallback while the listing is unread or failed. */
export const QUICK_SHARE_OFF: Omit<QuickShareListing, "connectionTestAvailable"> =
  Object.freeze({ account: null, shares: [], error: null });

/** GitHub's page for revoking Tine's grant (DESIGN §3.9; OAUTH-APP.md client id). */
export const GITHUB_APPLICATION_SETTINGS = "https://github.com/settings/connections/applications/Ov23liMHqsgTkxqKqFG6";

function isQuickShareError(error: unknown): error is QuickShareError {
  return typeof error === "object" && error !== null && typeof (error as { kind?: unknown }).kind === "string";
}

/** The sentence a failure shows: it names the cause (DESIGN §3.9). */
export function quickShareErrorText(error: unknown): string {
  if (!isQuickShareError(error)) return t("quick-share-error-other", { error: error instanceof Error ? error.message : String(error) });
  switch (error.kind) {
    case "disabled": return t("quick-share-error-disabled");
    case "notConnected": return t("quick-share-error-not-connected");
    case "reconnect": return t("quick-share-error-reconnect");
    case "rateLimited": return t("quick-share-error-rate-limited", { minutes: Math.max(1, error.minutes) });
    case "github": return t("quick-share-error-github", { message: error.message });
    case "network": return t("quick-share-error-network");
    case "unavailable": return t("quick-share-error-unavailable");
    case "maybeUploaded": return t("quick-share-error-maybe-uploaded");
    case "maybeUpdated": return t("quick-share-error-maybe-updated");
    case "shareChanged": return t("quick-share-error-share-changed");
    case "previewExpired": return t("quick-share-error-preview-expired");
    case "previewCapacity": return t("quick-share-error-preview-capacity");
    case "wrongAccount": return t("quick-share-error-wrong-account", { login: error.login });
    case "notFound": return t("quick-share-error-not-found");
    case "refused": return t("quick-share-error-refused", { message: error.message });
    case "records": return t("quick-share-error-records", { message: error.message });
  }
}

/** The sentence an ended connection attempt shows. */
export function quickShareConnectText(status: QuickShareConnectStatus): string {
  switch (status.state) {
    case "pending": return t("quick-share-connect-waiting");
    case "connected": return t("quick-share-connected-as", { login: status.login });
    case "expired": return t("quick-share-connect-expired");
    case "denied": return t("quick-share-connect-denied");
    case "failed":
      return status.reason === "scope" ? t("quick-share-connect-no-gist-scope")
        : status.reason === "records" ? t("quick-share-connect-records")
        : status.reason === "superseded" ? t("quick-share-connect-superseded")
        : t("quick-share-connect-refused");
  }
}

/** The share's size as shown before upload (the envelope text GitHub stores). */
export function quickShareSize(bytes: number): string {
  return bytes < 1024 ? t("quick-share-size-bytes", { bytes })
    : bytes < 1024 * 1024 ? t("quick-share-size-kib", { size: (bytes / 1024).toFixed(1) })
    : t("quick-share-size-mib", { size: (bytes / (1024 * 1024)).toFixed(1) });
}
