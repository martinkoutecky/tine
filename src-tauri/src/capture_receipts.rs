//! Process-local capture claims survive WebView reloads. Claim before the JS
//! insertion: an interrupted attempt remains uncertain, never permission to
//! insert again. No graph bytes, visible properties or persisted records.
use crate::state::{slot_for_context, GraphContext};
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub(crate) enum CaptureReceiptAction {
    Claim,
    Saved,
    Release,
    Forget,
    Status,
}

#[derive(Default)]
pub(crate) struct CaptureReceipts(Mutex<ReceiptBook>);

#[derive(Default)]
struct ReceiptBook {
    entries: HashMap<(String, String), (u64, bool)>,
    completed: VecDeque<(String, String)>,
}

impl CaptureReceipts {
    fn apply(
        &self,
        window: &str,
        id: String,
        generation: u64,
        action: CaptureReceiptAction,
    ) -> Result<&'static str, String> {
        let mut book = self.0.lock().unwrap();
        let key = (window.to_owned(), id);
        match action {
            CaptureReceiptAction::Status => Ok(match book.entries.get(&key) {
                Some((_, true)) => "saved",
                Some(_) => "pending",
                None => "missing",
            }),
            CaptureReceiptAction::Claim => match book.entries.get(&key) {
                Some((_, true)) => Ok("saved"),
                Some(_) => Ok("pending"),
                None => {
                    book.entries.insert(key, (generation, false));
                    Ok("new")
                }
            },
            CaptureReceiptAction::Saved
            | CaptureReceiptAction::Release
            | CaptureReceiptAction::Forget => {
                let Some((prior, saved)) = book.entries.get_mut(&key) else {
                    return Err("missing capture claim".into());
                };
                if *prior != generation {
                    return Err("stale capture claim".into());
                }
                if action == CaptureReceiptAction::Saved {
                    if !*saved {
                        *saved = true;
                        book.completed.push_back(key);
                        // As in the receiver, only proved completions have a
                        // cap. An unconfirmed sender cannot advance its id.
                        while book.completed.len() > 100 {
                            if let Some(old) = book.completed.pop_front() {
                                book.entries.remove(&old);
                            }
                        }
                    }
                } else if !*saved {
                    book.entries.remove(&key);
                    if action == CaptureReceiptAction::Forget {
                        return Ok("missing");
                    }
                }
                Ok("saved")
            }
        }
    }
}

// Reviewed synchronous command: registry lookup and process-memory bookkeeping
// only, amortized O(1); no store writer, file read, fsync or graph-size work.
#[tine_interface::command]
pub(crate) fn capture_receipt(
    id: String,
    action: CaptureReceiptAction,
    receipt_generation: u64,
    ctx: GraphContext<'_>,
    receipts: tauri::State<'_, CaptureReceipts>,
) -> Result<&'static str, String> {
    // Forget is the receiver's proof that its own newly acquired claim never
    // reached insertion. It must work after that binding retires. The book
    // still requires the same window, id and original claim generation and
    // never removes saved receipts. It performs no graph access.
    if action != CaptureReceiptAction::Forget {
        let slot = slot_for_context(&ctx)?;
        if action != CaptureReceiptAction::Status && slot.binding_generation != receipt_generation {
            return Err(crate::state::STALE_BINDING.into());
        }
    }
    receipts.apply(ctx.window.label(), id, receipt_generation, action)
}

#[cfg(test)]
mod tests {
    use super::*;
    use CaptureReceiptAction::*;
    #[test]
    fn forget_only_drops_the_matching_unsaved_claim_after_rebind() {
        let receipts = CaptureReceipts::default();
        assert_eq!(
            receipts.apply("main", "id".into(), 11, Claim).unwrap(),
            "new"
        );
        assert!(receipts.apply("main", "id".into(), 12, Forget).is_err());
        assert_eq!(
            receipts.apply("main", "id".into(), 11, Forget).unwrap(),
            "missing"
        );
        assert_eq!(
            receipts.apply("main", "id".into(), 12, Status).unwrap(),
            "missing"
        );
        receipts.apply("main", "saved".into(), 11, Claim).unwrap();
        receipts.apply("main", "saved".into(), 11, Saved).unwrap();
        assert_eq!(
            receipts.apply("main", "saved".into(), 11, Forget).unwrap(),
            "saved"
        );
        assert_eq!(
            receipts.apply("main", "saved".into(), 12, Status).unwrap(),
            "saved"
        );
    }
    #[test]
    fn reload_and_rebind_do_not_turn_an_existing_claim_into_a_new_insertion() {
        let receipts = CaptureReceipts::default();
        assert_eq!(
            receipts.apply("main", "id".into(), 12, Status).unwrap(),
            "missing"
        );
        assert_eq!(
            receipts.apply("main", "id".into(), 12, Status).unwrap(),
            "missing"
        );
        assert_eq!(
            receipts.apply("main", "id".into(), 11, Claim).unwrap(),
            "new"
        );
        assert_eq!(
            receipts.apply("main", "id".into(), 11, Claim).unwrap(),
            "pending"
        );
        assert_eq!(
            receipts.apply("main", "id".into(), 12, Claim).unwrap(),
            "pending"
        );
        assert_eq!(
            receipts.apply("main", "id".into(), 12, Status).unwrap(),
            "pending"
        );
        assert!(receipts.apply("main", "id".into(), 12, Release).is_err());
        receipts.apply("main", "id".into(), 11, Saved).unwrap();
        assert_eq!(
            receipts.apply("main", "id".into(), 12, Status).unwrap(),
            "saved"
        );
        assert_eq!(
            receipts.apply("main", "id".into(), 11, Claim).unwrap(),
            "saved"
        );
        assert!(serde_json::from_str::<CaptureReceiptAction>("\"bogus\"").is_err());
    }
}
