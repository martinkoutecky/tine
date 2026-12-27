//! A file that is no page counts as written only when, read back, it holds
//! what Tine wrote. Another program's version found there stays as it is, and
//! the user is told that theirs is not in the file.
use crate::test_support::fresh_dir;
use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use tine_engine::Content;
use tine_ops::custom_css::{read_graph_stylesheet, save_graph_stylesheet};
use tine_ops::pdf::{Highlight, Position, Rect};
use tine_ops::pdf_graph::{read_highlights, write_highlights, write_pdf_area_image};
use tine_store::test_host_probes::PUBLICATION_READ_HOOK;
use tine_store::Store;

const A: &str = "11111111-1111-1111-1111-111111111111";
const B: &str = "22222222-2222-2222-2222-222222222222";

struct Graph {
    root: PathBuf,
    store: Arc<Store>,
}

impl Graph {
    fn new(files: &[(&str, &str)]) -> Self {
        let root = fresh_dir("tine-read-back-");
        for area in ["pages", "assets/paper", "logseq"] {
            fs::create_dir_all(root.join(area)).unwrap();
        }
        for (rel, text) in files {
            fs::write(root.join(rel), text).unwrap();
        }
        let root = fs::canonicalize(root).unwrap();
        let store = Arc::new(Store::open(&root, Default::default()).unwrap().0);
        store.whole_graph().unwrap();
        Graph { root, store }
    }

    fn disk(&self, rel: &str) -> String {
        fs::read_to_string(self.root.join(rel)).unwrap()
    }
}

impl Drop for Graph {
    fn drop(&mut self) {
        self.store.close();
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// Another program's in-place write, past the clock tick of Tine's own.
fn deliver(path: &Path, text: &str) {
    std::thread::sleep(std::time::Duration::from_millis(20));
    fs::write(path, text).unwrap();
}

/// `text` lands at `rel` right after Tine's next replace of it.
fn after_the_replace(graph: &Graph, rel: &str, text: String) {
    let path = graph.root.join(rel);
    tine_files::atomic_file::on_step(&path.clone(), "inspect", move || {
        deliver(&path, &text);
        Ok(())
    });
}

/// `text` lands at `rel` in place, right after the last byte of Tine's next
/// read back.
fn during_the_read_back(graph: &Graph, rel: &str, text: &str) {
    let (path, text) = (graph.root.join(rel), text.to_owned());
    PUBLICATION_READ_HOOK.set(Some(Box::new(move || deliver(&path, &text))));
}

fn highlight(id: &str, text: &str) -> Highlight {
    let rect = Rect {
        top: 1.0,
        left: 1.0,
        width: 2.0,
        height: 2.0,
        source_width: None,
        source_height: None,
    };
    Highlight {
        id: id.into(),
        page: 1,
        position: Position {
            page: 1,
            bounding: rect.clone(),
            rects: vec![rect],
        },
        color: "yellow".into(),
        text: Some(text.into()),
        image: None,
    }
}

fn sidecar(items: &[Highlight]) -> String {
    tine_ops::pdf::write_highlights(items, "")
}

#[test]
fn a_stylesheet_another_program_replaced_is_not_told_saved() {
    let _integration_guard = crate::integration_lock();
    let g = Graph::new(&[("logseq/custom.css", "/* base */")]);
    let (_, base) = read_graph_stylesheet(&g.store).unwrap();
    after_the_replace(&g, "logseq/custom.css", "/* theirs */".into());
    let saved = save_graph_stylesheet(&g.store, "/* mine */".into(), base.clone());
    assert!(saved.is_err(), "told saved: {saved:?}");
    assert_eq!(g.disk("logseq/custom.css"), "/* theirs */");
    // The editor still has the text and the old revision: it cannot overwrite
    // theirs before the user has seen it, and then it can.
    assert!(save_graph_stylesheet(&g.store, "/* mine */".into(), base).is_err());
    assert_eq!(g.disk("logseq/custom.css"), "/* theirs */");
    let (_, seen) = read_graph_stylesheet(&g.store).unwrap();
    save_graph_stylesheet(&g.store, "/* mine */".into(), seen).unwrap();
    assert_eq!(g.disk("logseq/custom.css"), "/* mine */");
}

#[test]
fn a_highlight_joins_the_version_another_program_put_there() {
    let _integration_guard = crate::integration_lock();
    let theirs = sidecar(&[highlight(B, "from peer")]);
    let g = Graph::new(&[("assets/paper.edn", &sidecar(&[]))]);
    let host = crate::test_host(&g.store);
    after_the_replace(&g, "assets/paper.edn", theirs);
    let mine = [highlight(A, "mine")];
    let saved = write_highlights(&g.store, &host, "paper.pdf", "Paper", &mine, &[]).unwrap();
    let mut on_disk: Vec<_> = (read_highlights(&g.store, "paper.pdf").into_iter())
        .map(|h| h.id)
        .collect();
    on_disk.sort();
    assert_eq!(on_disk, [A, B], "told saved: {saved:?}");
}

#[test]
fn an_area_image_another_program_replaced_is_left_and_told() {
    let _integration_guard = crate::integration_lock();
    let g = Graph::new(&[("assets/paper/1_a_42.png", "old")]);
    after_the_replace(&g, "assets/paper/1_a_42.png", "theirs".into());
    let saved = write_pdf_area_image(&g.store, "paper.pdf", 1, "a", 42, b"mine");
    assert!(saved.is_err(), "told saved: {saved:?}");
    assert_eq!(g.disk("assets/paper/1_a_42.png"), "theirs");
}

#[test]
fn a_first_stylesheet_another_program_overwrote_is_not_told_saved() {
    let _integration_guard = crate::integration_lock();
    let g = Graph::new(&[]);
    during_the_read_back(&g, "logseq/custom.css", "/* theirs */");
    let saved = save_graph_stylesheet(&g.store, "/* mine */".into(), None);
    assert!(saved.is_err(), "told saved: {saved:?}");
    assert_eq!(g.disk("logseq/custom.css"), "/* theirs */");
}

#[test]
fn the_same_text_by_another_program_is_the_save() {
    let _integration_guard = crate::integration_lock();
    let g = Graph::new(&[("logseq/custom.css", "/* base */")]);
    let (_, base) = read_graph_stylesheet(&g.store).unwrap();
    during_the_read_back(&g, "logseq/custom.css", "/* mine */");
    save_graph_stylesheet(&g.store, "/* mine */".into(), base).unwrap();
    assert_eq!(g.disk("logseq/custom.css"), "/* mine */");
}

#[test]
fn an_ordinary_write_is_read_back_once() {
    let _integration_guard = crate::integration_lock();
    let g = Graph::new(&[("logseq/custom.css", "/* base */")]);
    let (_, base) = read_graph_stylesheet(&g.store).unwrap();
    let reads = Rc::new(Cell::new(0));
    fn count(reads: Rc<Cell<u32>>) {
        PUBLICATION_READ_HOOK.set(Some(Box::new(move || {
            reads.set(reads.get() + 1);
            count(reads);
        })));
    }
    count(reads.clone());
    save_graph_stylesheet(&g.store, "/* mine */".into(), base).unwrap();
    assert_eq!(reads.take(), 1);
    tine_ops::assets::save_asset(&g.store, "a.png", b"mine").unwrap();
    assert_eq!(reads.take(), 1);
    PUBLICATION_READ_HOOK.take();
}

#[test]
fn a_setting_joins_the_config_another_program_put_there() {
    let _integration_guard = crate::integration_lock();
    let g = Graph::new(&[("logseq/config.edn", "{:a 1}\n")]);
    after_the_replace(&g, "logseq/config.edn", "{:theirs 2}\n".into());
    tine_ops::config::set_show_brackets(&g.store, false).unwrap();
    let now = g.disk("logseq/config.edn");
    assert!(now.contains(":theirs 2") && !now.contains(":a 1"), "{now}");
    assert_ne!(now, "{:theirs 2}\n", "the setting is missing");
}

#[test]
fn a_config_that_vanished_is_not_replaced_by_one_setting() {
    let _integration_guard = crate::integration_lock();
    let g = Graph::new(&[("logseq/config.edn", "{:a 1}\n")]);
    let path = g.root.join("logseq/config.edn");
    tine_files::atomic_file::on_step(&path.clone(), "inspect", move || fs::remove_file(path));
    let saved = tine_ops::config::set_show_brackets(&g.store, false);
    assert!(saved.is_err(), "told saved: {saved:?}");
    assert!(!g.root.join("logseq/config.edn").exists());
}

#[test]
fn an_attachment_whose_name_another_program_took_gets_the_next_name() {
    let _integration_guard = crate::integration_lock();
    let g = Graph::new(&[]);
    let source = g.root.join("source.bin");
    fs::write(&source, "mine").unwrap();
    for streamed in [false, true] {
        let name = format!("shot{streamed}.png");
        during_the_read_back(&g, &format!("assets/{name}"), "theirs");
        let saved = if streamed {
            let source = fs::File::open(&source).unwrap();
            let max_bytes = u64::MAX;
            let content = Content::Stream { source, max_bytes };
            tine_ops::assets::import_asset(&g.store, &name, content)
        } else {
            tine_ops::assets::save_asset(&g.store, &name, b"mine")
        }
        .unwrap();
        assert_ne!(saved, name);
        assert_eq!(g.disk(&format!("assets/{saved}")), "mine");
        assert_eq!(g.disk(&format!("assets/{name}")), "theirs");
    }
}
