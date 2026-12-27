//! The pages of the texts a held page is made of, every block with its key:
//! by them a change is made in the very block it was made in. In memory only;
//! a text without one, as after a crash, is told by its words.
use super::page::strings;
use super::*;
use tine_text::block_id::BlockId;
use tine_text::doc::{parse_page, serialize, DocBlock, Document};
use tine_text::org::serialize_org;
use tine_text::page_join::{join_files, words_that_went, Keyed, Which};

#[derive(Clone)]
struct Known {
    text: Text,
    page: Arc<Document>,
    /// The blocks in question, when `text` is what a question is asked from.
    asked: Vec<BlockId>,
}

#[derive(Clone, Default)]
pub(super) struct Documents(BTreeMap<PageKey, Vec<Known>>);

impl Documents {
    /// `text` is `page`: the latest keys count.
    pub fn keep(&mut self, key: &str, text: &Text, page: &Arc<Document>) {
        self.of(key, Format::Md)
            .keep(text, page.clone(), Vec::new());
    }

    pub fn page(&self, key: &str, text: &Text) -> Option<&Arc<Document>> {
        let mut known = self.0.get(key)?.iter();
        known
            .find(|known| known.text == *text)
            .map(|known| &known.page)
    }

    /// Only these texts of `key` are still in use.
    pub fn retain(&mut self, key: &str, texts: &[&Text]) {
        if let Some(all) = self.0.get_mut(key) {
            all.retain(|known| texts.contains(&&known.text));
            if all.is_empty() {
                self.0.remove(key);
            }
        }
    }

    pub fn of(&mut self, key: &str, format: Format) -> Texts<'_> {
        let known = self.0.entry(key.to_owned()).or_default();
        Texts { format, known }
    }
}

/// The texts of one page.
pub(super) struct Texts<'a> {
    pub format: Format,
    known: &'a mut Vec<Known>,
}

impl Texts<'_> {
    fn keep(&mut self, text: &Text, page: Arc<Document>, asked: Vec<BlockId>) {
        self.known.retain(|known| known.text != *text);
        let text = text.clone();
        self.known.push(Known { text, page, asked });
    }

    /// The change from `was` to `mine`, made in `theirs` ([`join_files`]), and
    /// what the page asks from. `None` when a text is not one.
    pub fn join(&mut self, was: &Text, mine: &Text, theirs: &Text) -> Option<(Text, Option<Text>)> {
        let [a, b, c] = strings([was, mine, theirs])?;
        let known = |text: &Text| self.known.iter().find(|known| known.text == *text);
        let [before, own, file] = [was, mine, theirs].map(known);
        fn keyed<'t>(text: &'t str, known: Option<&'t Known>) -> Keyed<'t> {
            let page = known.map(|known| &*known.page);
            Keyed { text, page }
        }
        let asked = before.map_or(&[][..], |known| &known.asked);
        let mut new_key = || BlockId::from(uuid::Uuid::new_v4());
        let (a, b, c) = (keyed(a, before), keyed(b, own), keyed(c, file));
        let joined = join_files(self.format, a, b, c, asked, &mut new_key);
        let text = |text: String| Some(Arc::from(text.into_bytes()));
        let asks = joined.asks.map(|asks| {
            let left = text(asks.text);
            self.keep(&left, Arc::new(asks.page), asks.blocks);
            left
        });
        let page = text(joined.text);
        self.keep(&page, Arc::new(joined.page), Vec::new());
        Some((page, asks))
    }

    /// What `old` asks from, with what the change from `held` to `left`, asked
    /// about too, was made from.
    pub fn ask_too(&mut self, held: &Text, left: &Text, old: &Text) -> Text {
        let asked = |texts: &Self, text: &Text| {
            let known = texts.known.iter().find(|known| known.text == *text);
            known.map_or(Vec::new(), |known| known.asked.clone())
        };
        let asked = [asked(self, old), asked(self, left)].concat();
        let Some((text, _)) = self.join(held, left, old) else {
            return left.clone();
        };
        let page = self.known.iter().find(|known| known.text == text);
        let page = page.unwrap().page.clone();
        self.keep(&text, page, asked);
        text
    }

    /// The blocks `held` has more than `from`, and that lost words in `page`,
    /// as a page's text.
    pub fn lost(&self, from: &Text, held: &Text, page: &Text) -> Text {
        let [from, held, page] = strings([from, held, page])?;
        let lost = words_that_went(self.format, from, held, page, Which::All)?;
        let org = self.format == Format::Org;
        let block = |raw: &String| {
            let mut block = DocBlock::new(raw.as_str());
            block.set_org(org);
            block
        };
        let page = Document {
            pre_block: None,
            roots: lost.blocks.iter().map(block).collect(),
            org,
        };
        let text = [serialize, serialize_org][usize::from(org)](&page);
        Some(Arc::from(text.into_bytes()))
    }

    /// `page` with the blocks of `lost` after its own.
    pub fn beside(&mut self, page: &Text, lost: &Text) -> Text {
        let text = and(page, lost);
        let known = self.known.iter().find(|known| known.text == *page);
        let read = || std::str::from_utf8(lost.as_deref()?).ok();
        if let Some((known, lost)) = known.zip(read()) {
            let (mut whole, mut lost) = (
                (*known.page).clone(),
                parse_page(self.format, lost, false).0,
            );
            for block in &mut lost.roots {
                block.uuid = BlockId::from(uuid::Uuid::new_v4());
            }
            whole.roots.append(&mut lost.roots);
            self.keep(&text, Arc::new(whole), Vec::new());
        }
        text
    }
}

/// The text of a page, and `more` blocks after it.
pub(super) fn and(page: &Text, more: &Text) -> Text {
    let Some((page, more)) = page.as_deref().zip(more.as_deref()) else {
        return page.clone();
    };
    let end: &[u8] = match page.last() {
        None | Some(b'\n') => b"",
        Some(_) => b"\n",
    };
    Some(Arc::from([page, end, more].concat()))
}
