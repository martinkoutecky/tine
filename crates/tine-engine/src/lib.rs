//! Tine's write engine: transactions and the page host's write checks. It
//! changes files and hands the store what it left there; it reaches the store
//! through `tine_store::write_door` and the host seam (D-20261211-CU2).
//! Restore is the store's (D-20261210-CN5).
#![deny(missing_docs)]

pub mod io_error;
pub mod link_identity;
#[cfg(any(test, feature = "test-faults"))]
pub mod test_host_probes;
pub mod transaction;

pub use transaction::{
    check_admission, check_creating_owner, complete_case_moves,
    host_op::{Effect as HostEffect, Expected as HostExpected, HostOp, Input, Saved as HostSaved},
    respell_page, retain_spelling_inputs, serialize_host_input, CheckPlan, Content, MoveRewrite,
    OneChange, PagePlan, RenameCheck, RenameMap, RewriteEffect, Rollback, StepResult, TitleRebind,
    Transaction, TrashIf, TxOutcome, WriteEngine,
};

// The store's names, at the paths the engine's files had for them in the store.
#[allow(unused_imports)]
pub(crate) use tine_store::{
    feature_refusal, query_rename_macros, write_door, Area, Change, EditKind, FileRev, GraphRev,
    Guarantee, Origin, PlanView, Refusal, SaveBase, Store, StoreError, Why, PARSE_INPUT_MAX_BYTES,
};
