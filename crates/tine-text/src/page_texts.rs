//! The texts one page is made of while two programs write it, every block with
//! its key where it is known: by them a change is made in the very block it was
//! made in. A text without a page, as after a crash, is told by its words.
use crate::block_id::BlockId;
use crate::doc::{parse_page, serialize, DocBlock, Document};
use crate::org::serialize_org;
use crate::page_join::{join_files, words_that_went, Keyed, Lost};
use std::sync::Arc;
use tine_base::format::Format;

/// A page file's bytes; none: no file.
type Text = Option<Arc<[u8]>>;

#[derive(Clone)]
struct Known {
    text: Text,
    page: Arc<Document>,
    /// The blocks in question, when `text` is what a question is asked from.
    asked: Vec<BlockId>,
}

/// The texts of one page.
#[derive(Clone)]
pub struct Texts {
    format: Format,
    known: Vec<Known>,
}

impl Texts {
    pub fn new(format: Format) -> Self {
        Texts {
            format,
            known: Vec::new(),
        }
    }

    pub fn page(&self, text: &Text) -> Option<&Arc<Document>> {
        let mut known = self.known.iter();
        known
            .find(|known| known.text == *text)
            .map(|known| &known.page)
    }

    /// Only these are still in use; whether any is known.
    pub fn retain(&mut self, texts: &[&Text]) -> bool {
        self.known.retain(|known| texts.contains(&&known.text));
        !self.known.is_empty()
    }

    /// `text` is `page`: the latest keys count.
    pub fn keep(&mut self, text: &Text, page: &Arc<Document>) {
        self.know(text, page.clone(), Vec::new());
    }

    fn know(&mut self, text: &Text, page: Arc<Document>, asked: Vec<BlockId>) {
        self.known.retain(|known| known.text != *text);
        let text = text.clone();
        self.known.push(Known { text, page, asked });
    }

    /// The text of a page, and `more` blocks after it.
    pub fn and(page: &Text, more: &Text) -> Text {
        let Some((page, more)) = page.as_deref().zip(more.as_deref()) else {
            return page.clone();
        };
        let end: &[u8] = match page.last() {
            None | Some(b'\n') => b"",
            Some(_) => b"\n",
        };
        Some(Arc::from([page, end, more].concat()))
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
            self.know(&left, Arc::new(asks.page), asks.blocks);
            left
        });
        let page = text(joined.text);
        self.know(&page, Arc::new(joined.page), Vec::new());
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
        self.know(&text, page, asked);
        text
    }

    /// The blocks `held` has more than `from`, and that lost words in `page`,
    /// as a page's text.
    pub fn lost(&self, from: &Text, held: &Text, page: &Text) -> Text {
        let lost = Self::went(self.format, [from, held, page])?;
        Some(blocks(self.format, &lost.blocks))
    }

    /// `page` with the blocks of `lost` after its own.
    pub fn beside(&mut self, page: &Text, lost: &Text) -> Text {
        let text = Self::and(page, lost);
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
            self.know(&text, Arc::new(whole), Vec::new());
        }
        text
    }

    /// The words of the change from `from` to `saved` that are not in `now`
    /// ([`words_that_went`]).
    pub fn went(format: Format, texts: [&Text; 3]) -> Option<Lost> {
        let [from, saved, now] = strings(texts)?;
        words_that_went(format, from, saved, now)
    }

    /// `text` with the change from `was` to `now`, the words of both where both
    /// changed the same.
    pub fn carry(format: Format, text: &Text, was: &Text, now: &Text) -> Option<Text> {
        let (both, asks) = Self::new(format).join(was, text, now)?;
        let theirs = asks.and_then(|_| Self::went(format, [was, now, &both]));
        let theirs = theirs.map(|theirs| blocks(format, &theirs.words));
        Some(match theirs {
            Some(theirs) => Self::and(&both, &Some(theirs)),
            None => both,
        })
    }
}

/// A page of these blocks.
fn blocks(format: Format, texts: &[String]) -> Arc<[u8]> {
    let org = format == Format::Org;
    let block = |text: &String| {
        let mut block = DocBlock::new(text.as_str());
        block.set_org(org);
        block
    };
    let page = Document {
        pre_block: None,
        roots: texts.iter().map(block).collect(),
        org,
    };
    let text = [serialize, serialize_org][usize::from(org)](&page);
    Arc::from(text.into_bytes())
}

/// What was, and two texts made from it, when they can be joined: to two texts
/// for a page that had no file all is new, but a page one side took away is
/// a question.
fn strings([was, a, b]: [&Text; 3]) -> Option<[&str; 3]> {
    let read = |text| std::str::from_utf8(text).ok();
    let was = read(was.as_deref().unwrap_or_default())?;
    Some([was, read(a.as_deref()?)?, read(b.as_deref()?)?])
}
