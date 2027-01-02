//! What a command answers (spec/16, Output). The same fields are printed as data or as text to read.
use crate::commands::Said;
use crate::find::{Placed, placed};
use crate::wire::Failure;
use crate::words;
use authority::{BlockId, Clash, NoColumnName, Page, PageNews, Reason, WhyKept, WhyNotInCell};
use page::{
    Kind, Property, PropertyLinks, PropertyName, ReadOnly, meaning, print_of_page, tags_of, text_in_file, title_of,
};
use serde::ser::SerializeStruct;
use serde::{Deserialize, Serialize, Serializer};
use std::collections::HashSet;
use std::fmt::Write;
use std::ops::Range;

const SCHEMA: &str = "tine.cli/1";

/// What Git got of a write in a run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Recorded {
    pub committed: bool,
    pub commit: Option<String>,
    /// Why not. The write itself is done all the same.
    pub error: Option<String>,
    /// The first line of the entry.
    pub message: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct PageRead {
    /// The page's file.
    pub id: String,
    pub rev: String,
    pub read_only: Option<String>,
    /// The whole file as it would be written now; `None`: the page can't be written.
    pub text: Option<String>,
    pub page: PageSaid,
    /// The other files that claim its name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub same_name: Vec<String>,
}

/// Several pages, in the order they were asked for.
pub(crate) struct PagesRead {
    /// The name each was asked for by, and the page, or why it did not come.
    pub pages: Vec<(String, Result<PageRead, Failure>)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct PageSaid {
    pub name: String,
    /// `page` or `journal`.
    pub kind: String,
    pub title: Option<String>,
    /// What stands above the first block.
    pub pre_block: Option<String>,
    /// `md` or `org`.
    pub format: String,
    pub blocks: Vec<BlockSaid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct BlockSaid {
    /// Its lasting one if it has one, else its name on the page.
    pub id: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_id: bool,
    /// `PAGE/POS~FP`, for the next command.
    pub handle: String,
    pub raw: String,
    pub collapsed: bool,
    /// The first lines of the blocks it stands under.
    pub breadcrumb: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub marker: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub priority: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heading_level: Option<u8>,
    /// As it is written, with its brackets and its repeat.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scheduled: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deadline: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<(String, String)>,
    /// Whose words they are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    pub children: Vec<BlockSaid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename = "written")]
pub(crate) struct Written {
    /// The page's file.
    pub page: String,
    pub name: String,
    pub rev: String,
    /// The names of the blocks it made or changed, at most `MOST`.
    pub blocks: Vec<String>,
    /// There are others.
    pub more: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git: Option<Recorded>,
}
const MOST: usize = 200;

/// The page's revision: the same as long as the page says the same.
pub(crate) fn rev(page: &Page) -> String {
    format!("{:016x}", print_of_page(page).0)
}

impl PageRead {
    /// Told beside the text: which file this is, if others claim the name as well.
    pub(crate) fn remark(&self) -> Option<String> {
        let (is, name, others) = (&self.id, &self.page.name, self.same_name.join(", "));
        (!self.same_name.is_empty()).then(|| format!("this is {is}; the name {name} is claimed by {others} too"))
    }

    pub(crate) fn of(
        name: &str,
        news: &PageNews,
        text: Option<String>,
        is_journal: bool,
        same_name: Vec<String>,
        links: &PropertyLinks,
    ) -> Self {
        let page = &news.page;
        let kind = page.kind();
        PageRead {
            id: page.file.clone().unwrap_or_default(),
            rev: rev(page),
            same_name,
            read_only: news.read_only.as_ref().map(why_read_only),
            text,
            page: PageSaid {
                name: name.into(),
                kind: if is_journal { "journal" } else { "page" }.into(),
                title: title_of(page),
                pre_block: Some(text_in_file(page.head(), page.kind())).filter(|t| !t.is_empty()),
                format: format_of(kind).into(),
                blocks: outline(name, page, links),
            },
        }
    }
}

/// Pairs of name and value, as they are spelled.
pub(crate) fn of_properties<'a>(all: impl Iterator<Item = &'a Property>) -> Vec<(String, String)> {
    all.map(|p| (p.spelled.clone(), p.value.clone())).collect()
}

pub(crate) fn outline(name: &str, page: &Page, links: &PropertyLinks) -> Vec<BlockSaid> {
    said(name, (page.kind(), links), &[], &placed(page).collect::<Vec<_>>())
}

/// Some blocks in the order of the page, each with what stands under it, and one that stands under another once more if
/// `twice`. The rest of the page isn't read, as a query finds blocks on thousands of pages.
pub(crate) fn chosen(
    name: &str,
    page: &Page,
    links: &PropertyLinks,
    wanted: &HashSet<BlockId>,
    twice: bool,
) -> Vec<(BlockId, BlockSaid)> {
    let kind = page.kind();
    let row: Vec<Placed> = placed(page).collect();
    let mut above = Vec::new();
    let mut told = 0;
    let mut chosen = Vec::new();
    for (at, p) in row.iter().enumerate() {
        above.truncate(p.position.len() - 1);
        if wanted.contains(&p.block.id) && (twice || at >= told) {
            let under = row[at + 1..].iter().take_while(|u| u.position.len() > p.position.len()).count();
            told = at + 1 + under;
            chosen.extend(said(name, (kind, links), &above, &row[at..told]).pop().map(|said| (p.block.id, said)));
        }
        above.push(first_line(&text_in_file(p.block, kind)).to_owned());
    }
    chosen
}

/// Blocks that follow each other on a page, under one with this breadcrumb.
fn said(name: &str, (kind, links): (Kind, &PropertyLinks), above: &[String], row: &[Placed]) -> Vec<BlockSaid> {
    let mut open: Vec<BlockSaid> = Vec::new(); // each stands under the one before
    let mut top = Vec::new();
    let mut close = |open: &mut Vec<BlockSaid>| {
        if let Some(block) = open.pop() {
            open.last_mut().map_or(&mut top, |above| &mut above.children).push(block);
        }
    };
    for p in row {
        while above.len() + open.len() >= p.position.len() {
            close(&mut open);
        }
        let text = p.block.text();
        let says = meaning(p.block, kind);
        let handle = format!("{name}/{}", p.name());
        let date = |name| says.date(&name).map(|date| date.value.clone());
        let within = open.iter().map(|b| first_line(&b.raw).to_owned());
        open.push(BlockSaid {
            id: says.id().map_or_else(|| handle.clone(), |id| id.to_string()),
            has_id: says.id().is_some(),
            handle,
            raw: text_in_file(p.block, kind),
            collapsed: says.folded(),
            breadcrumb: above.iter().cloned().chain(within).collect(),
            marker: says.state.as_ref().map(|(state, _)| state.word().into()),
            priority: says
                .priority
                .clone()
                .map(|sign: Range<usize>| text[sign].chars().filter(|c| c.is_ascii_alphanumeric()).collect()),
            heading_level: says.heading,
            scheduled: date(PropertyName::SCHEDULED),
            deadline: date(PropertyName::DEADLINE),
            tags: tags_of(p.block, kind, links),
            properties: of_properties(says.values()),
            author: says.author().map(str::to_owned),
            children: Vec::new(),
        });
    }
    while !open.is_empty() {
        close(&mut open);
    }
    top
}

pub(crate) fn format_of(kind: Kind) -> &'static str {
    if kind == Kind::Org { "org" } else { "md" }
}

pub(crate) fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or_default()
}

pub(crate) fn why_kept(why: &WhyKept) -> &'static str {
    match why {
        WhyKept::Changed => "it was changed since",
        WhyKept::HasOthersUnder => "something that is not the run's stands under it",
        WhyKept::NotKnown => "nobody can tell whether, or where, it should come back",
    }
}

/// The same sentence that the window has (17, H10).
pub(crate) fn why(reason: &Reason) -> String {
    match reason {
        Reason::BreaksTine(version) => words::refused_breaks_tine(version),
        Reason::CalledOff => words::refused_called_off(),
        Reason::CannotGoThere => words::refused_cannot_go_there(),
        Reason::CannotJoin(Clash::LinksToBoth) => words::refused_cannot_join_links_to_both(),
        Reason::CannotJoin(Clash::NotOnlyWords) => words::refused_cannot_join_not_only_words(),
        Reason::CannotJoin(Clash::OnlyOne) => words::refused_cannot_join_only_one(),
        Reason::CannotJoin(Clash::Property(property)) => words::refused_cannot_join_property(property),
        Reason::CannotJoin(Clash::State) => words::refused_cannot_join_state(),
        Reason::CannotLog => words::refused_cannot_log(),
        Reason::CannotReadBackup(why) => words::refused_cannot_read_backup(why),
        Reason::CannotWrite(_, file) => words::refused_cannot_write(file),
        Reason::ChangedByOthers => words::refused_changed_by_others(),
        Reason::ChangedSince(_) => words::refused_changed_since(),
        Reason::DaysKeepTheirNames => words::refused_days_keep_their_names(),
        Reason::DoesNotReadBack => words::refused_does_not_read_back(),
        Reason::EmptyTemplate(name) => words::refused_empty_template(name),
        Reason::SaysOtherwiseThere { words } => words::refused_says_otherwise_there(words),
        Reason::IsReferredTo(_) => words::refused_is_referred_to(),
        Reason::LeadsNowhere => words::refused_leads_nowhere(),
        Reason::NameIsAlias { .. } => words::refused_name_is_alias(),
        Reason::NameIsLinked { links: 1, .. } => words::refused_name_is_linked_one(),
        Reason::NameIsLinked { links, .. } => words::refused_name_is_linked_other(&links.to_string()),
        Reason::NameIsTaken(_) | Reason::WouldMerge { .. } => words::refused_name_is_taken(),
        Reason::NameLeftOut => words::refused_name_left_out(),
        Reason::TitleIsTaken { name, old, .. } => words::refused_title_is_taken(name, old),
        Reason::OtherSyntax(_) => words::refused_other_syntax(),
        Reason::NewerStep { name, .. } => words::refused_newer_step(name),
        Reason::NoAnswer(_) => words::refused_no_answer(),
        Reason::NoBackup(why) => words::refused_no_backup(why),
        Reason::NotWhole => words::refused_not_whole(),
        Reason::NotInCell(cell) => why_not_in_cell(cell.why),
        Reason::NoColumnName(why) => match why {
            NoColumnName::CannotBe => words::refused_column_cannot_be(),
            NoColumnName::IsNamed => words::refused_column_is_named(),
            NoColumnName::IsUsed(page) => words::refused_column_is_used(page),
            NoColumnName::NotInFormula => words::refused_column_not_in_formula(),
            NoColumnName::NotInQuery => words::refused_column_not_in_query(),
            NoColumnName::OfPrograms => words::refused_column_of_programs(),
        },
        Reason::NoHeading => words::refused_no_heading(),
        Reason::NoName => words::refused_no_name(),
        Reason::PlaceIsGone { files } => words::refused_place_is_gone(&files.join(", ")),
        Reason::NoFile(_) => words::refused_no_file(),
        Reason::NoDate => words::refused_no_date(),
        Reason::NoNextTime(_) => words::refused_no_next_time(),
        Reason::NoFreeId => words::refused_no_free_id(),
        Reason::NoOldText => words::refused_no_old_text(),
        Reason::NoDay => words::refused_no_day(),
        Reason::NoTemplate(name) => words::refused_no_template(name),
        Reason::NotAsAsked => words::refused_not_as_asked(),
        Reason::NotKept => words::refused_not_kept(),
        Reason::NotKnown => words::refused_not_known(),
        Reason::NotYet => words::refused_not_yet(),
        Reason::NothingAbove => words::refused_nothing_above(),
        Reason::NothingToUndo => words::refused_nothing_to_undo(),
        Reason::NothingToRedo => words::refused_nothing_to_redo(),
        Reason::NothingToUndoHere => words::refused_nothing_to_undo_here(),
        Reason::NothingToRedoHere => words::refused_nothing_to_redo_here(),
        Reason::TakenBack => words::refused_taken_back(),
        Reason::NotAllowed => words::refused_not_allowed(),
        Reason::StepIsGone => words::refused_step_is_gone(),
        Reason::UndoneLater { name, .. } => words::refused_undone_later(name),
        Reason::OnlyCapitalsDiffer => words::refused_only_capitals_differ(),
        Reason::OverProperties => words::refused_over_properties(),
        Reason::PageChangedSince(_) => words::refused_page_changed_since(),
        Reason::ReadOnly(_, why) => words::refused_read_only(&why_read_only(why)),
        Reason::RenamesPage => words::refused_renames_page(),
        Reason::SettingsBroken => words::refused_settings_broken(),
        Reason::TemplateIsTaken { name, page, .. } => words::refused_template_is_taken(name, page),
        Reason::TooLarge => words::refused_too_large(),
        Reason::WouldBeOfPage => words::refused_would_be_of_page(),
    }
}

fn why_not_in_cell(why: WhyNotInCell) -> String {
    match why {
        WhyNotInCell::Changed => words::refused_cell_changed(),
        WhyNotInCell::Gone => words::refused_cell_gone(),
        WhyNotInCell::OnlyShown => words::refused_cell_only_shown(),
        WhyNotInCell::TwoValues => words::refused_cell_two_values(),
        WhyNotInCell::ReadsOtherwise => words::refused_cell_reads_otherwise(),
        WhyNotInCell::InSentence => words::refused_cell_in_sentence(),
        WhyNotInCell::NoDate => words::refused_no_date(),
        WhyNotInCell::NoState => words::refused_cell_no_state(),
        WhyNotInCell::NoPriority => words::refused_cell_no_priority(),
    }
}

pub(crate) fn why_read_only(why: &ReadOnly) -> String {
    match why {
        ReadOnly::BreaksTine(version) => words::read_only_breaks_tine(version),
        ReadOnly::CannotRead(why) => words::read_only_cannot_read(why),
        ReadOnly::FileOf(page) => words::read_only_file_of(page),
        ReadOnly::LeftOut => words::read_only_left_out(),
        ReadOnly::MergeMarkers => words::read_only_merge_markers(),
        ReadOnly::NoSettings => words::read_only_no_settings(),
        ReadOnly::NoText => words::read_only_no_text(),
        ReadOnly::NotWritableBack => words::read_only_not_writable_back(),
        ReadOnly::Published => words::read_only_published(),
    }
}

impl Written {
    pub(crate) fn of(name: &str, page: &Page, blocks: &[BlockId]) -> Self {
        let made = || placed(page).filter(|p| blocks.contains(&p.block.id));
        Written {
            page: page.file.clone().unwrap_or_default(),
            name: name.into(),
            rev: rev(page),
            blocks: made().take(MOST).map(|p| format!("{name}/{}", p.name())).collect(),
            more: made().nth(MOST).is_some(),
            git: None,
        }
    }
}

// --- printed

#[derive(Serialize)]
struct Data<'a, T: Serialize> {
    schema: &'static str,
    #[serde(flatten)]
    said: &'a T,
}

impl Said for Written {
    fn as_text(&self) -> String {
        let mut out = format!("written {} rev {}\n", self.name, self.rev);
        self.blocks.iter().for_each(|block| out.extend([block, "\n"]));
        if self.more {
            out += "and others\n";
        }
        out.extend(self.git.iter().map(Recorded::as_text));
        out
    }
    fn recorded(&mut self, by_git: Recorded) {
        self.git = Some(by_git);
    }
}

impl Recorded {
    pub(crate) fn not(why: impl Into<String>) -> Self {
        Recorded { committed: false, commit: None, error: Some(why.into()), message: None }
    }

    pub(crate) fn as_text(&self) -> String {
        match (&self.commit, &self.error) {
            (Some(commit), _) => format!("recorded in Git as {commit}\n"),
            (None, Some(why)) => format!("not recorded in Git: {why}\n"),
            (None, None) => "nothing to record in Git\n".into(),
        }
    }
}

/// Each stands under the name it was asked for by, whether it came or not.
impl Serialize for PagesRead {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Asked<'a, T> {
            asked: &'a str,
            #[serde(flatten)]
            came: T,
        }
        #[derive(Serialize)]
        #[serde(untagged)]
        enum Came<'a, E> {
            Page(&'a PageRead),
            Not(E),
        }
        let each = self.pages.iter().map(|(asked, page)| Asked {
            asked,
            came: match page {
                Ok(page) => Came::Page(page),
                Err(failure) => Came::Not(failure.said()),
            },
        });
        let pages: Vec<_> = each.collect();
        let mut fields = to.serialize_struct("PagesRead", 1)?;
        fields.serialize_field("pages", &pages)?;
        fields.end()
    }
}

/// An answer as the program prints it, and ends with.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Printed {
    pub out: String,
    pub err: String,
    pub exit: u8,
}

impl Printed {
    /// What did not come stands in the data itself; beside a text it is told like any failure.
    pub(crate) fn of(said: &impl Said, as_data: bool) -> Self {
        let exit = said.exit();
        if as_data {
            return Printed { out: said.as_data(), err: String::new(), exit };
        }
        let remarks = said.remarks().into_iter().map(|remark| format!("tine: {remark}\n"));
        let err = remarks.chain(said.failures().iter().map(Failure::as_text)).collect();
        Printed { out: said.as_text(), err, exit }
    }
}

/// One line.
pub(crate) fn line(said: &impl Serialize) -> String {
    serde_json::to_string(&Data { schema: SCHEMA, said }).expect("fields and lists are always JSON") + "\n"
}

pub(crate) fn page_as_text(read: &PageRead) -> String {
    let mut out = format!("# {}\nid {} rev {}\n", read.page.name, read.id, read.rev);
    if let Some(why) = &read.read_only {
        let _ = writeln!(out, "can only be read: {why}");
    }
    for line in read.page.pre_block.iter().flat_map(|head| head.lines()) {
        let _ = writeln!(out, "{line}");
    }
    for block in &read.page.blocks {
        block_as_text(&mut out, block, 0);
    }
    out
}

pub(crate) fn block_as_text(out: &mut String, block: &BlockSaid, level: usize) {
    let indent = "  ".repeat(level);
    let name = block.handle.rsplit_once('/').map_or("", |(_, name)| name);
    let author = block.author.as_ref().map(|name| format!(" [tine.author:: {name}]")).unwrap_or_default();
    let _ = writeln!(out, "{indent}{name}{author} {}", first_line(&block.raw));
    for line in block.raw.lines().skip(1) {
        let _ = writeln!(out, "{indent}     {line}");
    }
    for child in &block.children {
        block_as_text(out, child, level + 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::find::tests::page;

    fn all(blocks: Vec<BlockSaid>) -> Vec<BlockSaid> {
        blocks.into_iter().flat_map(|b| [vec![b.clone()], all(b.children)].concat()).collect()
    }

    #[test]
    fn chosen_blocks_say_what_they_say_in_the_whole() {
        let page = page(&[(0, "a"), (1, "b\nmore"), (2, "TODO c"), (1, "d"), (0, "e"), (2, "f"), (3, "g"), (0, "h")]);
        let links = &page::Settings::default().properties;
        let whole = all(outline("A", &page, links));
        let ids: Vec<BlockId> = page.blocks().map(|b| b.id).collect();
        for some in 0..1_usize << ids.len() {
            let wanted: Vec<usize> = (0..ids.len()).filter(|n| some >> n & 1 == 1).collect();
            let set = wanted.iter().map(|n| ids[*n]).collect();
            let told: Vec<_> = wanted.iter().map(|n| (ids[*n], whole[*n].clone())).collect();
            assert_eq!(chosen("A", &page, links, &set, true), told, "{wanted:?}");

            let is_under = |n: &usize| wanted.iter().any(|w| all(whole[*w].children.clone()).contains(&whole[*n]));
            let once: Vec<_> = wanted.iter().filter(|n| !is_under(n)).map(|n| (ids[*n], whole[*n].clone())).collect();
            assert_eq!(chosen("A", &page, links, &set, false), once, "{wanted:?}, each once");
        }
    }
}
