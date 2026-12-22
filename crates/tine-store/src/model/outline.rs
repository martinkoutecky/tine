//! One outline stamp per parsed document, computed when an answer first needs it.
use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};
use tine_text::doc::Document;

type Stamps = HashMap<usize, (Weak<Document>, String)>;
static STAMPS: Mutex<Option<Stamps>> = Mutex::new(None);

/// `outline_stamp` of an indexed document. Keyed by the allocation: the weak
/// handle keeps an address from being reused, and `Arc::make_mut` moves a
/// document that has one, so a changed document is never answered from here.
/// O(blocks) once per document, then O(1); dead entries leave as the map grows.
pub(crate) fn stamp(doc: &Arc<Document>) -> String {
    let key = Arc::as_ptr(doc) as usize;
    let known = |stamps: &Option<Stamps>| Some(stamps.as_ref()?.get(&key)?.1.clone());
    if let Some(stamp) = known(&STAMPS.lock().unwrap()) {
        return stamp;
    }
    let stamp = tine_index::model::PageDto::outline_stamp(&doc.roots);
    let mut held = STAMPS.lock().unwrap();
    let stamps = held.get_or_insert_with(HashMap::new);
    if stamps.len() == stamps.capacity() {
        stamps.retain(|_, (doc, _)| doc.strong_count() > 0);
    }
    stamps.insert(key, (Arc::downgrade(doc), stamp.clone()));
    stamp
}
