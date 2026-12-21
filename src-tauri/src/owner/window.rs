//! The owner's link to the window bound to its graph (CLI slice 2, design §1).
//!
//! A command-line write is not started by the window, so the window's own
//! barriers never run for it. Before the write reads the page, the owner asks
//! the window to submit and save the text typed on that page (its `flushPage`
//! barrier), and waits for the answer; the host's `flush_input` only sees
//! text the window has already submitted (it debounces typing). The write's
//! own publication then reaches the window like any other own write. Unset
//! under `tine serve`, which has no window.
//! `page.current` also uses this link: the frontend answers from its existing
//! focused-window/pane route; the owner keeps only the pending question.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use tauri::Emitter;
use tine_names::PageKind;

use crate::event_surface::{
    CurrentPageRequest, OwnerFlushRequest, OwnerPageRename, OWNER_CURRENT_PAGE_REQUEST,
    OWNER_FLUSH_REQUEST, OWNER_PAGE_RENAMED,
};
use tine_owner::verbs::Diag;
use tine_owner::wire::CurrentPage;
#[cfg(all(test, desktop))]
use tine_owner::wire::NoCurrentPage;
use tine_owner::write::Flushed;

/// How long a write waits for the window to save the typed text. The barrier
/// sends the input and waits for its publication (one guarded save); a
/// window that does not answer in this time refuses the write, never guesses.
const FLUSH_WAIT: Duration = Duration::from_secs(5);

/// Request ids are unique in the process, not per link: a late answer from a
/// window's previous binding can never match a newer link's request.
static NEXT_REQUEST: AtomicU64 = AtomicU64::new(1);

/// Pending frontend questions belong to this graph binding; timeout removes
/// them and late answers cannot satisfy later requests. No route cache;
/// identity comes from the Store's bounded read or first guarded create.
#[derive(Default)]
struct CurrentPageRequests(Mutex<HashMap<u64, mpsc::SyncSender<CurrentPage>>>);

impl CurrentPageRequests {
    fn ask_current_page(
        &self,
        store: &tine_store::Store,
        send: impl FnOnce(u64, String) -> Result<(), tauri::Error>,
    ) -> Result<Value, tine_owner::wire::ErrorBody> {
        let graph_id =
            tine_engine::link_identity::ensure_link_identity(&store).map_err(|cause| {
                tine_owner::verbs::internal(super::debug_log, Diag::WriteFailed, cause)
            })?;
        let id = NEXT_REQUEST.fetch_add(1, Ordering::Relaxed);
        let (answer, answered) = mpsc::sync_channel(1);
        self.0.lock().unwrap().insert(id, answer);
        let result = send(id, graph_id)
            .ok()
            .and_then(|()| answered.recv_timeout(FLUSH_WAIT).ok());
        self.0.lock().unwrap().remove(&id);
        result.map(CurrentPage::payload).ok_or_else(|| {
            tine_owner::wire::ErrorBody::new(
                "busy",
                "the focused Tine window did not answer the page request",
                false,
            )
        })
    }

    fn deliver_current_page(&self, id: u64, page: CurrentPage) {
        if let Some(answer) = self.0.lock().unwrap().remove(&id) {
            let _ = answer.try_send(page);
        }
    }
}

pub(crate) struct WindowLink {
    app: tauri::AppHandle,
    label: String,
    binding_generation: u64,
    store: std::sync::Weak<tine_store::Store>,
    waiting: Mutex<HashMap<u64, mpsc::SyncSender<bool>>>,
    current: CurrentPageRequests,
}

impl WindowLink {
    pub(crate) fn new(
        app: tauri::AppHandle,
        label: String,
        binding_generation: u64,
        store: std::sync::Weak<tine_store::Store>,
    ) -> Self {
        Self {
            app,
            label,
            binding_generation,
            store,
            waiting: Mutex::new(HashMap::new()),
            current: CurrentPageRequests::default(),
        }
    }

    /// Ask the window to save the text typed on page `name`, and wait for
    /// its answer. Called on the owner's request thread, never the main one.
    pub(crate) fn flush_page(&self, name: &str) -> Flushed {
        self.request_flush(name, false)
    }

    pub(crate) fn flush_all(&self) -> Flushed {
        self.request_flush("", true)
    }

    fn request_flush(&self, name: &str, all: bool) -> Flushed {
        let id = NEXT_REQUEST.fetch_add(1, Ordering::Relaxed);
        let (answer, answered) = mpsc::sync_channel(1);
        self.waiting.lock().unwrap().insert(id, answer);
        let sent = self.app.emit_to(
            self.label.as_str(),
            OWNER_FLUSH_REQUEST,
            json!(OwnerFlushRequest {
                id,
                page: name,
                all,
                binding_generation: self.binding_generation
            }),
        );
        let outcome = match sent {
            Err(_) => Flushed::NoAnswer,
            Ok(()) => match answered.recv_timeout(FLUSH_WAIT) {
                Ok(true) => Flushed::Saved,
                Ok(false) => Flushed::Unsaved,
                Err(_) => Flushed::NoAnswer,
            },
        };
        self.waiting.lock().unwrap().remove(&id);
        outcome
    }

    /// The window's answer to request `id` (`owner_flush_answer`), made under
    /// `binding_generation`; an answer from another binding is ignored.
    pub(crate) fn answer_flush(&self, id: u64, saved: bool, binding_generation: u64) {
        if binding_generation != self.binding_generation {
            return;
        }
        if let Some(answer) = self.waiting.lock().unwrap().remove(&id) {
            let _ = answer.try_send(saved);
        }
    }

    /// One frontend route question on the admitted owner's request thread.
    /// The frontend owns workspace-window and pane focus. O(answer bytes), plus
    /// one bounded identity read, plus a guarded create on first use.
    /// Unresponsive or retired bindings answer busy within 5 s.
    pub(crate) fn current_page(&self) -> Result<Value, tine_owner::wire::ErrorBody> {
        let store = self.store.upgrade().ok_or_else(|| {
            tine_owner::verbs::internal(super::debug_log, Diag::GraphLoad, "the Store closed")
        })?;
        self.current.ask_current_page(&store, |id, graph_id| {
            self.app.emit_to(
                self.label.as_str(),
                OWNER_CURRENT_PAGE_REQUEST,
                CurrentPageRequest {
                    binding_generation: self.binding_generation,
                    graph_id,
                    id,
                },
            )
        })
    }

    /// Accept only the graph binding that received the question.
    pub(crate) fn answer_current_page(&self, id: u64, page: CurrentPage, binding_generation: u64) {
        if binding_generation == self.binding_generation {
            self.current.deliver_current_page(id, page);
        }
    }

    pub(crate) fn renamed(
        &self,
        old: &str,
        new: &str,
        path: Option<&str>,
        kind: PageKind,
        report: &tine_ops::pages::RenameReport,
    ) {
        let _ = self.app.emit_to(
            self.label.as_str(),
            OWNER_PAGE_RENAMED,
            json!(OwnerPageRename {
                old,
                name: new,
                path,
                kind,
                report,
                binding_generation: self.binding_generation,
            }),
        );
    }
}

#[cfg(all(test, desktop))]
#[path = "current_page_tests.rs"]
mod current_page_tests;
