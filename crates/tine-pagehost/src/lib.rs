//! Page conflict review and resolution.
//! `sync_diff` and `concord_queue` work on supplied page versions and marker text.
//! `journals` reads the graph, `conflicts` reads and writes it, and `live_conflict`
//! and `run_revert` read graph information to build replacement pages.

mod concord_ledger;
pub mod concord_queue;
pub mod conflicts;
pub mod host_write;
pub mod journals;
pub mod ledger {
    #[cfg(feature = "test-faults")]
    pub use crate::concord_ledger::*;
    pub use crate::concord_ledger::{
        ConcordLedger, Report, WithStore, EXIT_DRAIN_BUDGET, LEDGER_DIR,
    };
}
pub mod live_conflict;
mod page_host;
/// Fault and abort plants in the page host's I/O (tests only, Q-P2b-2).
#[cfg(feature = "test-faults")]
pub use page_host::faults as host_faults;
pub use page_host::{
    admits_version, drafts_dir_empty, kept_drafts, Admission, ApplyRefusal, DiskToken,
    DraftOwnership, DraftStatus, HostInputs, HostRead, HostReadError, KeptDraft, KeptDraftPage,
    Opened, PageHost, PageMail, PageOperation, PublishedRevision, Reloaded, StopMode, StopState,
    Stopped, UnsavedPage, OPERATION_WAIT,
};
#[cfg(not(target_arch = "wasm32"))]
mod restore;
#[cfg(not(target_arch = "wasm32"))]
pub use restore::{RestoreFailed, RestoreFile, RestoreReport};
#[cfg(test)]
mod page_state;
pub mod run_revert;
pub mod sync_diff;
#[cfg(test)]
#[path = "../../tine-store/src/test_cfg.rs"]
mod test_cfg;
mod text_merge;
#[cfg(test)]
use tine_store::Store;
#[cfg(test)]
#[path = "../../tine-store/tests/conformance_fixture.rs"]
mod conformance_f3;
#[cfg(test)]
use tine_testhost as test_host_writer;
#[cfg(test)]
mod test_transactions {
    pub(crate) use super::conformance_f3;
}
