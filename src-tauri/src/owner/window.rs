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

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::Emitter;
use tine_names::PageKind;

use crate::event_surface::{
    CurrentPageRequest, OwnerFlushRequest, OwnerPageRename, OWNER_CURRENT_PAGE_REQUEST,
    OWNER_FLUSH_REQUEST, OWNER_PAGE_RENAMED,
};
use tine_owner::verbs::Diag;
use tine_owner::write::Flushed;

/// How long a write waits for the window to save the typed text. The barrier
/// sends the input and waits for its publication (one guarded save); a
/// window that does not answer in this time refuses the write, never guesses.
const FLUSH_WAIT: Duration = Duration::from_secs(5);

/// Request ids are unique in the process, not per link: a late answer from a
/// window's previous binding can never match a newer link's request.
static NEXT_REQUEST: AtomicU64 = AtomicU64::new(1);

/// The frontend's focused route, read once without consulting the Store.
#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub(crate) enum CurrentPage {
    CurrentPage {
        name: String,
        url: String,
        block_url: Option<String>,
    },
    NoCurrentPage {
        reason: NoCurrentPage,
    },
}

#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub(crate) enum NoCurrentPage {
    NoOwnerEndpoint,
    NoFocusedWindow,
    NotPage,
    Journals,
}

impl CurrentPage {
    pub(crate) fn absent() -> Self {
        Self::NoCurrentPage {
            reason: NoCurrentPage::NoFocusedWindow,
        }
    }

    pub(crate) fn payload(self) -> Value {
        let mut value = serde_json::to_value(self).expect("current page contains only strings");
        value["schema"] = json!(tine_owner::wire::SCHEMA);
        value
    }
}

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
        let graph_id = store.ensure_link_identity().map_err(|cause| {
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
mod current_page_tests {
    use super::*;

    #[test]
    fn current_page_delivery_failure_is_busy_and_releases_the_request() {
        let temp = tempfile::tempdir().unwrap();
        let (store, _, _) = tine_store::Store::open(temp.path(), Default::default()).unwrap();
        let requests = CurrentPageRequests::default();
        let result = requests.ask_current_page(&store, |_, _| {
            Err(std::io::Error::other("window gone").into())
        });
        let error = result.unwrap_err();
        assert_eq!(error.code, "busy");
        assert!(error.message.contains("window did not answer"));
        assert!(requests.0.lock().unwrap().is_empty());
    }

    #[test]
    fn current_page_identity_failure_returns_the_cause_without_a_page_link() {
        let temp = tempfile::tempdir().unwrap();
        let (store, _, _) = tine_store::Store::open(temp.path(), Default::default()).unwrap();
        let requests = CurrentPageRequests::default();
        store.inject_fault(tine_store::FaultPoint::MidStepIo);
        let error = requests
            .ask_current_page(&store, |_, _| {
                panic!("failed identity must not publish a link")
            })
            .unwrap_err();
        assert_eq!(error.code, "internal");
        assert_eq!(error.detail.unwrap()["diag"], "cli-write-failed");
        assert!(error.message.contains("Couldn't save graph link identity"));
        assert!(!temp.path().join("logseq/tine-graph-id").exists());
        assert!(requests.0.lock().unwrap().is_empty());
        let identity = store.ensure_link_identity().unwrap();
        let payload = requests
            .ask_current_page(&store, |id, graph_id| {
                assert_eq!(graph_id, identity);
                requests.deliver_current_page(
                    id,
                    CurrentPage::CurrentPage {
                        name: "Notes".into(),
                        url: format!("tine://page/Notes?graph={graph_id}"),
                        block_url: None,
                    },
                );
                Ok(())
            })
            .unwrap();
        assert!(payload["url"].as_str().unwrap().ends_with(&identity));
    }

    #[test]
    fn current_page_read_only_graph_returns_the_storage_refusal_without_a_link() {
        let temp = tempfile::tempdir().unwrap();
        std::fs::create_dir(temp.path().join("logseq")).unwrap();
        let config = temp.path().join("logseq/config.edn");
        let bytes = b"{:a \"\xff\"}\n";
        std::fs::write(&config, bytes).unwrap();
        let (store, _, _) = tine_store::Store::open(temp.path(), Default::default()).unwrap();
        assert!(store.config().problem.is_some(), "graph is read-only");
        let requests = CurrentPageRequests::default();
        let error = requests
            .ask_current_page(&store, |_, _| {
                panic!("read-only graph must not publish an unqualified link")
            })
            .unwrap_err();
        assert_eq!(error.code, "internal");
        assert!(error.message.contains("ConfigUnreadable"));
        assert_eq!(error.detail.unwrap()["diag"], "cli-write-failed");
        assert!(!temp.path().join("logseq/tine-graph-id").exists());
        assert_eq!(std::fs::read(config).unwrap(), bytes);
        assert!(requests.0.lock().unwrap().is_empty());
    }

    /// PC-3 for the whole successful window request: the owner's question to
    /// the frontend and the frontend's answer carry the graph identity. The frontend
    /// is a second thread answering through `answer`, as the webview answers
    /// through its command. The Store reads one tiny identity per request and
    /// creates it once; no page read, parse or graph listing. Its lower bound
    /// is two socket round trips and one frontend question/answer; the budget catches a
    /// graph scan, a sleep, or a retry loop. Like the wall-time bench in
    /// docs/BENCH.md, take the minimum of eight samples to limit scheduling
    /// noise. Each sample includes first creation and all request-work checks.
    /// The counters are process-global: each sample runs in its own child.
    #[test]
    fn a_successful_current_page_request_reads_one_identity_and_creates_it_once() {
        const CHILD: &str = "TINE_CURRENT_PAGE_COST_CHILD";
        const BUDGET: Duration = Duration::from_millis(50);
        if std::env::var_os(CHILD).is_none() {
            let mut best = Duration::MAX;
            for sample in 0..8 {
                let output = std::process::Command::new(tine_store::test_binary::own_test_binary())
                .args([
                    "--exact",
                    "owner::window::current_page_tests::a_successful_current_page_request_reads_one_identity_and_creates_it_once",
                    "--nocapture",
                    "--test-threads=1",
                ])
                .env(CHILD, "1")
                .output()
                .unwrap();
                let (out, err) = (
                    String::from_utf8_lossy(&output.stdout),
                    String::from_utf8_lossy(&output.stderr),
                );
                assert!(output.status.success(), "{out}\n{err}");
                assert!(
                    out.contains("1 passed"),
                    "the child ran no case:\n{out}\n{err}"
                );
                let nanos = out
                    .lines()
                    .find_map(|line| line.strip_prefix("current-page slowest-ns: "))
                    .expect("child reports its slowest request")
                    .parse::<u64>()
                    .unwrap();
                best = best.min(Duration::from_nanos(nanos));
                println!("current-page sample {sample}:\n{out}");
            }
            assert!(
                best < BUDGET,
                "best sample's slowest request {best:?} over {BUDGET:?}"
            );
            return;
        }
        const REQUESTS: u32 = 200;
        let temp = tempfile::tempdir().unwrap();
        std::fs::create_dir(temp.path().join("pages")).unwrap();
        std::fs::create_dir(temp.path().join("logseq")).unwrap();
        let note = temp.path().join("pages/Notes.md");
        let bytes = b"- unchanged\r\n";
        std::fs::write(&note, bytes).unwrap();
        std::fs::File::options()
            .write(true)
            .open(&note)
            .unwrap()
            .set_times(
                std::fs::FileTimes::new()
                    .set_modified(std::time::UNIX_EPOCH + Duration::from_secs(86_400)),
            )
            .unwrap();
        let (store, _, _) = tine_store::Store::open(temp.path(), Default::default()).unwrap();
        // An answering graph window already has its loaded view.
        store.whole_graph().unwrap();
        // Measure the request, with no background config/custom.css probes
        // racing the counter reset or the identity's own-write notification.
        store.stop_watcher_for_tests();
        let store = std::sync::Arc::new(store);
        let root = tine_store::Store::canonical_root(temp.path()).unwrap();
        #[cfg(unix)]
        let socket = temp.path().join("owner.sock");
        #[cfg(windows)]
        let socket = tine_owner::windows_security::pipe_name(&format!(
            "{:016x}",
            tine_owner::graph_hash(&root)
        ))
        .unwrap();
        #[cfg(unix)]
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        #[cfg(windows)]
        let listener = tine_owner::windows::Listener::bind(&socket).unwrap();
        let requests = std::sync::Arc::new(CurrentPageRequests::default());
        let (to_frontend, from_owner) = mpsc::channel::<(u64, String)>();
        let answers = std::sync::Arc::new(AtomicU64::new(0));
        let frontend = {
            let (requests, answers) = (requests.clone(), answers.clone());
            std::thread::spawn(move || {
                for (id, graph_id) in from_owner {
                    answers.fetch_add(1, Ordering::Relaxed);
                    requests.deliver_current_page(
                        id,
                        CurrentPage::CurrentPage {
                            name: "日本 / Notes".into(),
                            url: format!(
                                "tine://page/%E6%97%A5%E6%9C%AC%20%2F%20Notes?graph={graph_id}"
                            ),
                            block_url: Some(
                                "tine://block/92500000-0000-4000-8000-000000000001".into(),
                            ),
                        },
                    );
                }
            })
        };
        tine_base::cost_counters::reset();
        let owner = {
            let (requests, store, root) = (requests.clone(), store.clone(), root.clone());
            std::thread::spawn(move || {
                use tine_owner::wire::{self, Hello, Reply, Request, REQUEST_CAP};
                let (mut frames, mut questions) = (0, 0);
                for _ in 0..REQUESTS {
                    let (mut writer, _) = loop {
                        match listener.accept() {
                            Ok(connection) => break connection,
                            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                                std::thread::sleep(Duration::from_millis(1));
                            }
                            Err(error) => panic!("owner accept failed: {error}"),
                        }
                    };
                    let mut reader = std::io::BufReader::new(writer.try_clone().unwrap());
                    let line = wire::read_frame(&mut reader, REQUEST_CAP).unwrap().unwrap();
                    let hello: Hello = wire::read_line(&line).unwrap();
                    assert_eq!(hello.tine, "cli");
                    wire::write_frame(&mut writer, &tine_owner::lease::hello(&root, "app"))
                        .unwrap();
                    frames += 1;
                    let line = wire::read_frame(&mut reader, REQUEST_CAP).unwrap().unwrap();
                    let request: Request = wire::read_line(&line).unwrap();
                    assert_eq!(request.verb, "page.current");
                    let ok = requests
                        .ask_current_page(&store, |id, graph_id| {
                            questions += 1;
                            to_frontend.send((id, graph_id)).unwrap();
                            Ok(())
                        })
                        .unwrap();
                    wire::write_frame(
                        &mut writer,
                        &Reply {
                            id: request.id,
                            ok: Some(ok),
                            error: None,
                        },
                    )
                    .unwrap();
                    frames += 1;
                    assert!(
                        wire::read_frame(&mut reader, REQUEST_CAP)
                            .unwrap()
                            .is_none(),
                        "no extra owner request"
                    );
                }
                (frames, questions)
            })
        };
        let mut slowest = Duration::ZERO;
        let mut identity = None;
        for request in 0..REQUESTS {
            let started = std::time::Instant::now();
            let mut connection = tine_owner::client::dial(&socket, &root).unwrap().unwrap();
            let payload = connection.call("page.current", Value::Null).unwrap();
            drop(connection);
            slowest = slowest.max(started.elapsed());
            assert_eq!(payload["kind"], "current-page");
            assert_eq!(payload["name"], "日本 / Notes");
            let published =
                std::fs::read_to_string(temp.path().join("logseq/tine-graph-id")).unwrap();
            assert_eq!(published.len(), 37);
            if let Some(identity) = &identity {
                assert_eq!(&published, identity);
            } else {
                identity = Some(published.clone());
            }
            assert!(payload["url"].as_str().unwrap().ends_with(published.trim()));
            let counts = tine_base::cost_counters::snapshot();
            assert_eq!(counts.store_reads, u64::from(request + 1));
            assert_eq!(counts.files_written, 1, "only the first request creates");
            assert_eq!(counts.bytes_written, 37);
        }
        let (frames, questions) = owner.join().unwrap();
        frontend.join().unwrap();
        println!("{REQUESTS} requests, slowest {slowest:?} (budget {BUDGET:?})");
        assert_eq!(questions, REQUESTS, "one question each");
        assert_eq!(
            frames,
            REQUESTS * 2,
            "hello and verb: two socket round trips each"
        );
        assert_eq!(
            answers.load(Ordering::Relaxed),
            u64::from(REQUESTS),
            "one answer each"
        );
        assert!(
            requests.0.lock().unwrap().is_empty(),
            "every request retires"
        );
        let counts = tine_base::cost_counters::snapshot();
        println!("identity work: {counts:?}");
        let expected = tine_base::cost_counters::Counts {
            save_path_resolutions: 5,
            transaction_record_probes: 2,
            fsyncs: 2,
            bytes_written: 37,
            files_written: 1,
            asset_stamps_by_path: 1,
            store_reads: u64::from(REQUESTS),
            file_renames: 1,
            ..Default::default()
        };
        let counts = tine_base::cost_counters::Counts {
            snapshot_nanos: 0,
            ..counts
        };
        assert_eq!(
            format!("{counts:?}"),
            format!("{expected:?}"),
            "identity work only"
        );
        assert_eq!(std::fs::read(note).unwrap(), bytes);
        println!("current-page slowest-ns: {}", slowest.as_nanos());
    }

    #[test]
    fn current_page_question_answers_page_block_and_absence_once() {
        let temp = tempfile::tempdir().unwrap();
        let (store, _, _) = tine_store::Store::open(temp.path(), Default::default()).unwrap();
        for page in [
            CurrentPage::CurrentPage {
                name: "日本 / Notes".into(),
                url: "tine://page/Notes".into(),
                block_url: None,
            },
            CurrentPage::CurrentPage {
                name: "Notes".into(),
                url: "tine://page/Notes".into(),
                block_url: Some("tine://block/92500000-0000-4000-8000-000000000001".into()),
            },
            CurrentPage::NoCurrentPage {
                reason: NoCurrentPage::NotPage,
            },
            CurrentPage::NoCurrentPage {
                reason: NoCurrentPage::NoFocusedWindow,
            },
        ] {
            let expected = serde_json::to_value(&page).unwrap();
            let requests = CurrentPageRequests::default();
            let questions = std::cell::Cell::new(0);
            let started = std::time::Instant::now();
            let payload = requests
                .ask_current_page(&store, |id, _| {
                    questions.set(questions.get() + 1);
                    requests.deliver_current_page(id, page);
                    Ok(())
                })
                .unwrap();
            assert_eq!(questions.get(), 1);
            assert!(started.elapsed() < Duration::from_secs(1));
            assert!(requests.0.lock().unwrap().is_empty());
            assert_eq!(payload["schema"], tine_owner::wire::SCHEMA);
            for (key, value) in expected.as_object().unwrap() {
                assert_eq!(&payload[key], value);
            }
        }
    }
}
