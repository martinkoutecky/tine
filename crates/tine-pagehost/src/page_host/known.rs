//! The texts of the pages held, each with its blocks' keys. In memory only.
use super::*;
use tine_text::doc::Document;
use tine_text::page_texts::Texts;

#[derive(Clone, Default)]
pub(super) struct Documents(BTreeMap<PageKey, Texts>);

impl Documents {
    pub fn page(&self, key: &str, text: &Text) -> Option<&Arc<Document>> {
        self.0.get(key)?.page(text)
    }

    /// Only these texts of `key` are still in use.
    pub fn retain(&mut self, key: &str, texts: &[&Text]) {
        if self.0.get_mut(key).is_some_and(|all| !all.retain(texts)) {
            self.0.remove(key);
        }
    }

    pub fn of(&mut self, key: &str) -> &mut Texts {
        let new = || Texts::new(Format::from_path(key.as_ref()));
        self.0.entry(key.to_owned()).or_insert_with(new)
    }
}
