//! Event names and payloads shared by the native app and its windows.

use serde::Serialize;
use tine_index::model::GraphMeta;
use tine_interface::graph_change_wire::GraphChange;
use tine_names::PageKind;
use tine_ops::pages::RenameReport;
use tine_store::store::GraphAnswers;

use crate::commands::discovery::InventoryDeltaWire;
use crate::graph::ConfigProblem;

macro_rules! events {
    (
        $($(#[$attr:meta])* $constant:ident: $payload:ty = $name:literal $(=> $method:literal)?),+;
        $($window_name:literal: $window_payload:ty),+ $(,)?
    ) => {
        $($(#[$attr])* pub(crate) const $constant: &str = $name;)+

        #[cfg(test)]
        pub(crate) fn signatures() -> Vec<tine_interface::EventSig> {
            vec![
                crate::page_commands::page_mail_event_signature(),
                $(tine_interface::EventSig::new::<$payload>($constant, None$(.or(Some($method)))?)),+,
                $(tine_interface::EventSig::new::<$window_payload>($window_name, None)),+,
                tine_interface::EventSig::plugin_signal::<InboxChanged>(
                    "inboxChanged",
                    tine_interface::NATIVE_INTEGRATIONS_PLUGIN,
                    "listenNativeInboxChanged",
                ),
            ]
        }
    };
}

events! {
    GRAPH_OPEN_WAITING: String = "graph-open-waiting" => "onGraphOpenWaiting",
    GRAPH_OPEN_OWNER_WAITING: String = "graph-open-owner-waiting" => "onGraphOpenOwnerWaiting",
    GRAPH_CHANGED: GraphChanged<'_> = "graph-changed" => "onGraphChanged",
    GRAPH_CHANGED_BULK: GraphChangedBulk<'_> = "graph-changed-bulk" => "onGraphChangedBulk",
    OWNER_FLUSH_REQUEST: OwnerFlushRequest<'_> = "owner-flush-request" => "onOwnerFlushRequest",
    OWNER_PAGE_RENAMED: OwnerPageRename<'_> = "owner-page-renamed" => "onOwnerPageRenamed",
    GRAPH_WATCH_REFUSED: GraphWatchStatus<'_> = "graph-watch-refused",
    GRAPH_WATCH_RESTORED: GraphWatchStatus<'_> = "graph-watch-restored",
    GRAPH_RESCAN_COMPLETE: u64 = "graph-rescan-complete" => "onGraphRescanComplete",
    ASSET_CHANGED: AssetChangedBatch<'_> = "asset-changed" => "onAssetChanged",
    GRAPH_CONFIG_CHANGED: GraphConfigChange = "graph-config-changed" => "onGraphConfigChanged",
    CUSTOM_CSS_CHANGED: CustomCssChange = "graph-custom-css-changed" => "onCustomCssChanged",
    GRAPH_VERIFICATION_PROGRESS: GraphVerificationProgress = "graph-verification-progress" => "onGraphVerificationProgress",
    CONFLICTS_CHANGED: () = "conflicts-changed" => "onConflictsChanged",
    OWNER_CURRENT_PAGE_REQUEST: CurrentPageRequest = "owner-current-page-request",
    WORKSPACE_WINDOW_CLOSE_REQUESTED: String = "workspace-window-close-requested",
    WORKSPACE_WINDOW_DESTROYED: String = "workspace-window-destroyed",
    BACKUP_FAILED: BackupFailed = "backup-failed",
    HISTORY_NAVIGATE: HistoryNavigate<'_> = "history-navigate",
    #[cfg(any(test, target_os = "macos"))]
    EDITOR_PASTE_PLAIN: () = "editor-paste-plain",
    #[cfg(any(test, target_os = "macos"))]
    // The payload: whether another graph was asked for, not this one.
    NEW_WINDOW_REQUESTED: bool = "new-window-requested",
    TINE_LINK_PENDING: () = "tine-link-pending",
    CAPTURE_SHOWN: u64 = "capture-shown";

    "link-scheme-consent-changed": PreferenceOrigin,
    "cm6-editor-setting-changed": PreferenceOrigin,
    "pinyin-page-matching-changed": PreferenceOrigin,
    "ui-language-changed": String,
    "quick-capture-abandon": QuickCaptureAbandon,
    "quick-capture": QuickCaptureRequest,
    "quick-capture-ack": QuickCaptureAck,
    "capture-request-unsaved": CaptureWindowTarget,
    "capture-unsaved": CaptureUnsaved,
    "capture-request-theme": CaptureWindowTarget,
    "capture-request-shortcuts": CaptureWindowTarget,
    "capture-apply-theme": CaptureTheme,
    "capture-apply-shortcuts": std::collections::BTreeMap<String, tine_config::ShortcutBinding>,
}

#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct CurrentPageRequest {
    pub binding_generation: u64,
    pub graph_id: String,
    pub id: u64,
}

#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct BackupFailed {
    pub binding_generation: u64,
    pub failure: String,
}

#[derive(Clone, Copy, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub(crate) enum MouseHistoryDirection {
    Back,
    Forward,
}

#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct HistoryNavigate<'a> {
    pub direction: MouseHistoryDirection,
    pub target: &'a str,
}

#[cfg(test)]
mod projected_payloads {
    use serde::Serialize;
    use ts_rs::TS;

    #[derive(Serialize, TS)]
    pub(super) struct PreferenceOrigin {
        origin: String,
    }

    /// Dropped retry identity and the graph window that owns it.
    #[derive(Serialize, TS)]
    pub(super) struct QuickCaptureAbandon {
        id: String,
        target: String,
    }

    #[derive(Serialize, TS)]
    #[serde(rename_all = "camelCase")]
    pub(super) struct QuickCaptureRequest {
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        id: Option<String>,
        // Destination graph-window label. Receivers verify it explicitly.
        target: String,
        binding_generation: u64,
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        title: Option<String>,
    }

    #[derive(Serialize, TS)]
    #[serde(rename_all = "camelCase")]
    pub(super) struct QuickCaptureAck {
        id: String,
        ok: bool,
        // An insertion landed or cannot be ruled out. Retain the retry identity.
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        landed: Option<bool>,
        // The receiver cannot prove the insertion after reload or rebinding.
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        closed_graph: Option<bool>,
        // The page is settled without proof that a save wrote the capture.
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        unproved: Option<bool>,
    }

    #[derive(Serialize, TS)]
    pub(super) struct CaptureWindowTarget {
        target: String,
    }

    /// The titles of the captures that the capture window could not keep.
    #[derive(Serialize, TS)]
    pub(super) struct CaptureUnsaved {
        titles: Vec<String>,
    }

    #[derive(Serialize, TS)]
    pub(super) struct CaptureTheme {
        theme: String,
    }

    #[derive(Serialize, TS)]
    #[ts(type = "Record<string, never>")]
    pub(super) struct InboxChanged {}
}

#[cfg(test)]
use projected_payloads::*;

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct GraphChanged<'a> {
    #[serde(flatten)]
    pub page: GraphChange,
    pub binding_generation: u64,
    /// Omitted on subsequent events from the same publication.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub answers: Option<Option<GraphAnswersChange<'a>>>,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct GraphChangedBulk<'a> {
    pub changes: Vec<GraphChanged<'a>>,
    pub binding_generation: u64,
    pub answers: Option<GraphAnswersChange<'a>>,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct GraphAnswersChange<'a> {
    #[serde(flatten)]
    pub answers: GraphAnswers<'a>,
    /// Patchable alias and reference-only inventory entries, when available.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub inventory_delta: Option<InventoryDeltaWire>,
    /// The JSON encoding of the name patch, as accepted by the window's Wasm core.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub name_delta: Option<String>,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct OwnerFlushRequest<'a> {
    pub id: u64,
    pub page: &'a str,
    pub all: bool,
    pub binding_generation: u64,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct OwnerPageRename<'a> {
    pub old: &'a str,
    pub name: &'a str,
    /// Null for reference-only pages and fileless namespace parents.
    pub path: Option<&'a str>,
    pub kind: PageKind,
    pub report: &'a RenameReport,
    pub binding_generation: u64,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct GraphWatchStatus<'a> {
    pub message: &'a str,
    pub binding_generation: u64,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct AssetChangedBatch<'a> {
    /// Changed paths relative to the graph's assets directory.
    pub paths: Vec<&'a str>,
    pub binding_generation: u64,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct GraphConfigChange {
    pub config_problem: Option<ConfigProblem>,
    pub binding_generation: u64,
    pub meta: GraphMeta,
}

#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct CustomCssChange {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub global: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub binding_generation: Option<u64>,
}

impl CustomCssChange {
    pub(crate) const GLOBAL: Self = Self {
        global: Some(true),
        binding_generation: None,
    };
}

#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct GraphVerificationProgress {
    pub operation_id: String,
    pub processed: usize,
    pub total: usize,
}
