//! Commands about blocks and their properties.
use super::desk::{Beside, Desk, PageWanted, Result, Touched, blocks_before, expects_rev};
use super::desk::{gone, no_name, no_page, refusal};
use super::frame::{Plan, Reads, Said, Wishes, command};
use super::given::{Author, Destination, OnlyHere, Owner, Signs, Text, Yes};
use crate::find::{self, Name};
use crate::found::Group;
use crate::report::{self, Recorded, Written};
use crate::wire::{Code, Failure};
use authority::{
    Accepted, Add as AddBlocks, Block, BlockId, Change, Delete as DeleteBlocks, Expects, GiveId, Move as MoveBlocks,
    Page, Place, Reason, Rewrite, Running, Seen, SetProperty, Told, What,
};
use page::{GivenId, PropertyName, print_of, text_in_file};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::sync::Arc;

command! {
    BlockShow "block show BLOCK": "a block with everything under it" { block: String = "a block" }
}

/// A block with everything under it.
#[derive(Serialize)]
#[serde(tag = "kind", rename = "block")]
pub(crate) struct BlockShown {
    block: BlockRead,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct BlockRead {
    pub group: Group,
    /// So many blocks were left out.
    pub truncated: usize,
}

impl Reads for BlockShow {
    type Answer = BlockShown;

    /// Where nothing is written, its position alone is enough of a name.
    fn answer(&self, desk: &mut Desk) -> Result<BlockShown> {
        let block = &self.block[..];
        let name = find::name_of(block).ok_or_else(|| no_name(block))?;
        let page = desk.page_of_block(block)?;
        let position_counts = matches!(&name, Name::OnPage(_, mark) if mark.print.is_none());
        let block = desk.block_on(&page, &name, position_counts)?;
        let (of, settings) = (desk.name(&page), &desk.graph.snapshot().settings);
        let blocks = report::chosen(&of, &page, &settings.properties, &[block].into(), false)
            .into_iter()
            .map(|(_, said)| said)
            .collect();
        let kind = if desk.is_a_day(&page) { "journal" } else { "page" }.into();
        let block = BlockRead { group: Group { page: of, kind, pre_block: None, blocks }, truncated: 0 };
        Ok(BlockShown { block })
    }
}

impl Said for BlockShown {
    fn as_text(&self) -> String {
        self.block.group.as_text()
    }
}

// --- references

command! {
    Ref "ref BLOCK": "the text of a reference to a block; it gets an id if it has none" { block: String = "a block" }
}
command! {
    Embed "embed BLOCK": "the same for an embed, which shows the block" { block: String = "a block" }
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub(crate) enum Reference {
    Ref(ToBlock),
    Embed(ToBlock),
}

#[derive(Serialize)]
pub(crate) struct ToBlock {
    uuid: String,
    text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    git: Option<Recorded>,
}

impl Wishes for Ref {
    type Kept = Named;
    type Answer = Reference;

    fn already(&self, desk: &mut Desk) -> Result<Option<Reference>> {
        Ok(desk.id_of(&self.block)?.map(Reference::of))
    }
    fn plan(&self, desk: &mut Desk) -> Result<Plan<Named>> {
        desk.gives_id(&self.block)
    }
    fn told(&self, desk: &mut Desk, kept: Named, accepted: &Accepted) -> Result<Reference> {
        desk.id_given(kept, accepted).map(Reference::of)
    }
}

impl Wishes for Embed {
    type Kept = Named;
    type Answer = Reference;

    fn already(&self, desk: &mut Desk) -> Result<Option<Reference>> {
        Ok(desk.id_of(&self.block)?.map(Reference::embed_of))
    }
    fn plan(&self, desk: &mut Desk) -> Result<Plan<Named>> {
        desk.gives_id(&self.block)
    }
    fn told(&self, desk: &mut Desk, kept: Named, accepted: &Accepted) -> Result<Reference> {
        desk.id_given(kept, accepted).map(Reference::embed_of)
    }
}

/// A block that is about to get this id.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Named {
    id: String,
    block: Touched,
}

impl Reference {
    fn of(uuid: String) -> Self {
        Reference::Ref(ToBlock { text: format!("(({uuid}))"), uuid, git: None })
    }
    fn embed_of(uuid: String) -> Self {
        Reference::Embed(ToBlock { text: format!("{{{{embed (({uuid}))}}}}"), uuid, git: None })
    }
}

impl Said for Reference {
    fn as_text(&self) -> String {
        let (Reference::Ref(to) | Reference::Embed(to)) = self;
        format!("{}\n", to.text)
    }
    fn recorded(&mut self, by_git: Recorded) {
        let (Reference::Ref(to) | Reference::Embed(to)) = self;
        to.git = Some(by_git);
    }
}

impl Desk {
    /// The lasting id of a block, if it has one.
    fn id_of(&mut self, block: &str) -> Result<Option<String>> {
        let name = find::name_of(block).ok_or_else(|| no_name(block))?;
        let page = self.page_of_block(block)?;
        let id = self.block_on(&page, &name, false)?;
        let block = page.block(id).ok_or_else(gone)?;
        Ok(page::meaning(block, page.kind()).id().map(|id| id.to_string()))
    }

    fn gives_id(&mut self, block: &str) -> Result<Plan<Named>> {
        let name = find::name_of(block).ok_or_else(|| no_name(block))?;
        let page = self.page_of_block(block)?;
        let block = self.block_on(&page, &name, false)?;
        let id = store::outside::new_id();
        let what = What::GiveId(GiveId { page: page.id, ids: vec![(block, GivenId::of(&id))] });
        let kept = Named { id, block: self.touches(&page, block) };
        Ok(Plan { what, expects: Expects::Nothing, page: page.id, kept })
    }

    /// Somebody may have been quicker, so it is read off the block.
    fn id_given(&mut self, kept: Named, accepted: &Accepted) -> Result<String> {
        let (page, blocks) = self.touched(&kept.block, accepted)?;
        let says = |id: &_| Some(page::meaning(page.block(*id)?, page.kind()).id()?.to_string());
        let found = blocks.iter().find_map(says);
        found.ok_or_else(|| Failure::new(Code::Internal, "the block has got no id"))
    }
}

// --- writing

command! {
    Add "add TEXT --page NAME | --journal[=DATE] | --under B | --after B | --before B [--rev REV]": "new blocks; TEXT -: standard input" {
        author: Author,
        rev: Option<String>,
        to: Destination,
        text: Text = "a text",
    }
}

impl Wishes for Add {
    type Kept = Touched;
    type Answer = Written;

    fn plan(&self, desk: &mut Desk) -> Result<Plan<Touched>> {
        let (page, place) = match &self.to {
            Destination::Page(wanted) => (desk.page(wanted)?.page, None),
            Destination::Beside(beside) => {
                let (page, place) = desk.place(beside, self.rev.is_some())?;
                (page, Some(place))
            }
        };
        let expects = expects_rev(&page, self.rev.clone())?.unwrap_or_default();
        let at = place.as_ref().map_or(usize::MAX, |place| number_at(&page, place));
        let kept = Touched { page: desk.name(&page), at, line: None };
        let (text, author) = (self.text.0.clone(), self.author.0.clone());
        let what = What::Add(AddBlocks { page: page.id, place, text, author, sent: Some(Running::now_in_utc()) });
        Ok(Plan { what, expects, page: page.id, kept })
    }
    fn told(&self, desk: &mut Desk, kept: Touched, accepted: &Accepted) -> Result<Written> {
        desk.written(&kept, accepted)
    }
}

/// So many blocks will stand above what comes to this place.
fn number_at(page: &Page, place: &Place) -> usize {
    let behind = |block| page.position(block).map(|at| page.end_of(at));
    let first_under = |block| page.position(block).map(|at| at + 1);
    let at = place.after.map_or_else(|| place.under.and_then(first_under), behind).unwrap_or(1);
    blocks_before(page, at)
}

command! {
    Edit "edit BLOCK TEXT [--rev REV | --overwrite]": "other words for a block" {
        author: Signs,
        rev: Option<String>,
        overwrite: OnlyHere,
        block: String = "a block",
        text: Text = "a text",
    }
}

impl Wishes for Edit {
    type Kept = Touched;
    type Answer = Written;

    fn plan(&self, desk: &mut Desk) -> Result<Plan<Touched>> {
        let (page, block, expects) = desk.proved(&self.block, self.rev.clone(), self.overwrite.0)?;
        let (text, author) = (self.text.0.clone(), self.author.0.clone());
        let line = text.lines().next().map(|line| line.trim().to_owned());
        let kept = Touched { line, ..desk.touches(&page, block) };
        Ok(Plan { what: What::Rewrite(Rewrite { page: page.id, block, text, author }), expects, page: page.id, kept })
    }
    fn told(&self, desk: &mut Desk, kept: Touched, accepted: &Accepted) -> Result<Written> {
        desk.written(&kept, accepted)
    }
}

command! {
    Move "move BLOCK --under B | --after B | --before B [--rev REV]": "with everything under it" {
        rev: Option<String>,
        overwrite: OnlyHere,
        to: Beside,
        block: String = "a block",
    }
}

impl Wishes for Move {
    type Kept = Touched;
    type Answer = Written;

    fn plan(&self, desk: &mut Desk) -> Result<Plan<Touched>> {
        let is_id = matches!(find::name_of(&self.block), Some(Name::Id(_))); // moving takes no words away
        let (page, block, expects) = desk.proved(&self.block, self.rev.clone(), self.overwrite.0 || is_id)?;
        let (target, place) = desk.place(&self.to, false)?;
        let was = desk.touches(&page, block);
        let mut at = number_at(&target, &place);
        if page.id == target.id && was.at < at {
            let from = page.position(block).unwrap_or(0);
            at -= blocks_before(&page, page.end_of(from)) - was.at;
        }
        let kept = Touched { page: desk.name(&target), at, line: was.line };
        let what = What::Move(MoveBlocks { page: page.id, blocks: vec![block], to: place });
        Ok(Plan { what, expects, page: target.id, kept })
    }
    fn told(&self, desk: &mut Desk, kept: Touched, accepted: &Accepted) -> Result<Written> {
        desk.written(&kept, accepted)
    }
}

command! {
    PropSet "prop set BLOCK|--page NAME|--journal[=DATE] NAME VALUE [--rev REV]": "a property of a block or a page" {
        rev: Option<String>,
        of: Owner,
        name: String = "the name of the property",
        value: String = "its value",
    }
}
command! {
    PropRemove "prop remove BLOCK|--page NAME|--journal[=DATE] NAME [--rev REV]": "takes it away" {
        rev: Option<String>,
        of: Owner,
        name: String = "the name of the property",
    }
}

impl Wishes for PropSet {
    type Kept = Touched;
    type Answer = Written;

    fn plan(&self, desk: &mut Desk) -> Result<Plan<Touched>> {
        desk.sets_property(&self.of, &self.name, Some(&self.value), &self.rev)
    }
    fn told(&self, desk: &mut Desk, kept: Touched, accepted: &Accepted) -> Result<Written> {
        desk.written(&kept, accepted)
    }
}

impl Wishes for PropRemove {
    type Kept = Touched;
    type Answer = Written;

    fn plan(&self, desk: &mut Desk) -> Result<Plan<Touched>> {
        desk.sets_property(&self.of, &self.name, None, &self.rev)
    }
    fn told(&self, desk: &mut Desk, kept: Touched, accepted: &Accepted) -> Result<Written> {
        desk.written(&kept, accepted)
    }
}

impl Desk {
    fn sets_property(
        &mut self,
        of: &Owner,
        name: &str,
        value: Option<&String>,
        rev: &Option<String>,
    ) -> Result<Plan<Touched>> {
        let (page, block, expects) = match of {
            Owner::Block(block) => {
                // it takes no words away, so the id alone is enough
                let is_id = matches!(find::name_of(block), Some(Name::Id(_)));
                let (page, block, expects) = self.proved(block, rev.clone(), is_id)?;
                (page, Some(block), expects)
            }
            Owner::Page(wanted) => {
                let page = match wanted {
                    PageWanted::Named(name) => self.page_meant(name)?.page,
                    wanted => self.page(wanted)?.page,
                };
                if value.is_none() && page.file.is_none() {
                    return Err(no_page(&self.name(&page)));
                }
                let expects = expects_rev(&page, rev.clone())?.unwrap_or_default();
                (page, None, expects)
            }
        };
        let kept = match block {
            Some(block) => self.touches(&page, block),
            None => Touched { page: self.name(&page), at: 0, line: None },
        };
        let (name, value, sent) = (PropertyName::of(name), value.cloned(), Some(Running::now_in_utc()));
        let what = What::SetProperty(SetProperty { page: page.id, block, name, value, sent });
        Ok(Plan { what, expects, page: page.id, kept })
    }
}

command! {
    Delete "delete BLOCK [--yes] [--rev REV | --overwrite]": "with everything under it; --yes: also if something refers to it" {
        rev: Option<String>,
        overwrite: OnlyHere,
        block: String = "a block",
        yes: Yes,
    }
}

/// The blocks that are to go, in their order.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Going {
    page: String,
    blocks: Vec<Goes>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Goes {
    /// Not told to the caller, as it means nothing after a restart.
    #[serde(skip)]
    block: Option<BlockId>,
    depth: u16,
    text: String,
    /// By which others refer to it.
    id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename = "deleted")]
pub(crate) struct Deleted {
    pub page: String,
    pub name: String,
    pub rev: String,
    /// The blocks elsewhere that refer to what is gone.
    pub broken_refs: Vec<String>,
    /// The words of the blocks, a tab for each level.
    pub removed_text: String,
    /// None: the reply carries them all, however many they are.
    pub removed_text_omitted_bytes: usize,
    /// So many of the blocks stayed, as they were changed at that moment, or something was written under them.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub stayed: usize,
    pub format: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git: Option<Recorded>,
}

impl Wishes for Delete {
    type Kept = Going;
    type Answer = Deleted;

    fn plan(&self, desk: &mut Desk) -> Result<Plan<Going>> {
        let (page, block, expects) = desk.proved_with_all(&self.block, self.rev.clone(), self.overwrite.0)?;
        let from = page.position(block).ok_or_else(gone)?;
        let kind = page.kind();
        let going: Vec<_> = page.row()[from..page.end_of(from)].iter().filter(|b| b.is_here()).collect();
        let broken_refs = desk.breaks(&page, &going)?;
        if !self.yes.0 && !broken_refs.is_empty() {
            return Err(Desk::unconfirmed("--yes deletes it all the same", broken_refs));
        }
        let goes = |b: &&Arc<Block>| Goes {
            block: Some(b.id),
            depth: b.depth,
            text: text_in_file(b, kind),
            id: page::meaning(b, kind).id().map(|id| id.to_string()),
        };
        let kept = Going { page: desk.name(&page), blocks: going.iter().map(goes).collect() };
        let blocks = going.iter().map(|b| Seen { block: b.id, print: print_of(b, kind) }).collect();
        Ok(Plan {
            what: What::Delete(DeleteBlocks { page: page.id, blocks, unseen: false }),
            expects,
            page: page.id,
            kept,
        })
    }

    fn told(&self, desk: &mut Desk, Going { page, mut blocks }: Going, accepted: &Accepted) -> Result<Deleted> {
        let page = desk.now(&page)?;
        let removed = accepted.edit.0.iter().filter_map(|change| match change {
            Change::Remove { blocks, .. } => Some(blocks),
            _ => None,
        });
        let removed: HashSet<BlockId> = removed.flatten().copied().collect();
        let stayed = blocks.len().saturating_sub(removed.len());
        let first = accepted.told.iter().find_map(|told| match told {
            Told::Stayed { blocks, .. } => blocks.first(),
            _ => None,
        });
        if let (true, Some(block)) = (stayed == blocks.len(), first) {
            return Err(refusal(Reason::ChangedSince(*block)));
        }
        if stayed > 0 {
            only_gone(&mut blocks, &removed, &page, stayed);
        }
        let ids = blocks.iter().filter_map(|b| b.id.as_deref().map(GivenId::of));
        let broken_refs = desk.broken(ids)?;
        Ok(Deleted {
            page: page.file.clone().unwrap_or_default(),
            name: desk.name(&page),
            rev: report::rev(&page),
            broken_refs,
            stayed,
            removed_text: words_of(&blocks),
            removed_text_omitted_bytes: 0,
            format: report::format_of(page.kind()).into(),
            git: None,
        })
    }
}

/// So many of them were not deleted. After a restart they are those whose words still stand on the page.
fn only_gone(blocks: &mut Vec<Goes>, removed: &HashSet<BlockId>, page: &Page, mut stayed: usize) {
    let mut there: HashMap<String, usize> = HashMap::new();
    page.blocks().for_each(|b| *there.entry(text_in_file(b, page.kind())).or_default() += 1);
    blocks.retain(|b| {
        if let Some(block) = b.block {
            return removed.contains(&block);
        }
        let stays = stayed > 0 && there.get_mut(&b.text[..]).filter(|n| **n > 0).map(|n| *n -= 1).is_some();
        stayed -= usize::from(stays);
        !stays
    });
}

/// Blocks as they stood one under the other, a tab for each level.
fn words_of(blocks: &[Goes]) -> String {
    let mut out = String::new();
    let least = blocks.iter().map(|b| b.depth).min().unwrap_or(0);
    for block in blocks {
        let indent = "\t".repeat(usize::from(block.depth - least));
        // an empty one has its line as well
        for line in block.text.split('\n') {
            let _ = writeln!(out, "{indent}{line}");
        }
    }
    out
}

impl Said for Deleted {
    fn as_text(&self) -> String {
        let mut out = format!("deleted from {} rev {}\n{}", self.name, self.rev, self.removed_text);
        for block in &self.broken_refs {
            let _ = writeln!(out, "still refers to it: {block}");
        }
        out.extend(self.git.iter().map(Recorded::as_text));
        out
    }
    fn remarks(&self) -> Vec<String> {
        let remark = |n| format!("{n} of the blocks stayed: somebody has just changed them, or written under them");
        Some(self.stayed).filter(|n| *n > 0).map(remark).into_iter().collect()
    }
    fn recorded(&mut self, by_git: Recorded) {
        self.git = Some(by_git);
    }
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One was changed at that moment, one got something under it: neither is told as gone; after a restart as far as one can
    /// see.
    #[test]
    fn what_stayed_is_not_told_as_removed() {
        let was = find::tests::page(&[(0, "a"), (1, "changed"), (1, "has more"), (1, "goes")]);
        let is = find::tests::page(&[(0, "a"), (1, "other words"), (1, "has more"), (2, "new")]);
        let gone: Vec<BlockId> = was.blocks().map(|b| b.id).skip(3).collect();
        let left = |knows_ids: bool| {
            let goes = |b: &Arc<Block>| Goes {
                block: Some(b.id).filter(|_| knows_ids),
                depth: b.depth,
                text: b.text().to_owned(),
                id: None,
            };
            let mut blocks: Vec<Goes> = was.blocks().map(goes).collect();
            only_gone(&mut blocks, &gone.iter().copied().collect(), &is, 3);
            blocks.into_iter().map(|b| b.text).collect::<Vec<_>>()
        };
        assert_eq!(left(true), ["goes"]);
        // of words that somebody has changed nobody can say then that they did not go
        assert_eq!(left(false), ["changed", "goes"]);
    }
}
