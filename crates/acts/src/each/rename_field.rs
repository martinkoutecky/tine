use super::Act;
use crate::draft::{Done, Draft, Stop};
use crate::found::Found;
use crate::{Reason, Told};
use page::{
    Field, NoSuchColumn, Patch, PropertyName, has_property, queries, rename_property, set_property, with_other_column,
};
use rules::{BlockId, PageId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use ts_rs::TS;

/// A column of a table gets another name (09): the property in these rows, and what the block that shows the table says of it,
/// with its query, its formulas and its filter. All of it or nothing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct RenameField {
    /// Those of the whole answer that had it when the user was told how many they are; one that comes later keeps its name.
    pub rows: Vec<FieldRow>,
    pub old: PropertyName,
    pub new: PropertyName,
    /// The block that shows the table.
    pub page: PageId,
    pub block: BlockId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub struct FieldRow {
    pub page: PageId,
    /// `None`: it is the page that says it.
    pub block: Option<BlockId>,
}

/// Why a column can't have this name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum NoColumnName {
    /// With it the line would not be this property, as with `a::b`.
    CannotBe,
    /// The block that shows the table names it already, or has a formula of this name.
    IsNamed,
    /// A row on this page has a property of this name already.
    IsUsed(#[ts(as = "page::PageName")] String),
    NotInFormula,
    NotInQuery,
    /// Logseq or Tine reads something in it, of the old name or the new one.
    OfPrograms,
}

fn refused<T>(why: NoColumnName) -> Done<T> {
    Err(Stop::Refused(Reason::NoColumnName(why)))
}

impl Act for RenameField {
    fn pages(&self) -> Vec<PageId> {
        let mut pages: Vec<_> = self.rows.iter().map(|row| row.page).chain([self.page]).collect();
        pages.sort_unstable();
        pages.dedup();
        pages
    }
    no_own_text!();

    fn act(&self, draft: &mut Draft) -> Done {
        if self.new.is_empty() {
            return Err(Stop::Refused(Reason::NoName));
        }
        if self.new == self.old {
            return Ok(());
        }
        let is_users = |name: &PropertyName| {
            let is_date = [PropertyName::SCHEDULED, PropertyName::DEADLINE, PropertyName::CLOSED].contains(name);
            !is_date && !name.is_own() && Field::Property(name.clone()).is_writable(false)
        };
        if !is_users(&self.old) || !is_users(&self.new) {
            return refused(NoColumnName::OfPrograms);
        }
        let mut by_page: BTreeMap<PageId, Vec<BlockId>> = BTreeMap::new();
        for row in &self.rows {
            let head = || draft.page(row.page).map(|page| page.head().id);
            by_page.entry(row.page).or_default().push(row.block.map_or_else(head, Ok)?);
        }
        let mut known = HashSet::new();
        let mut renamed = Vec::new();
        for (page, blocks) in by_page {
            for found in draft.find_all(page, &blocks)? {
                // one that has gone to another page is found from both
                let found = draft.open(found);
                if known.insert(found.id()) && self.renames(draft, &found)? {
                    renamed.push(FieldRow { page, block: Some(found.id()).filter(|_| !found.is_head()) });
                }
            }
        }
        self.table(draft)?;
        draft.told.push(Told::FieldRenamed { old: self.old.clone(), new: self.new.clone(), rows: renamed });
        Ok(())
    }
}

impl RenameField {
    fn renames(&self, draft: &mut Draft, row: &Found) -> Done<bool> {
        if !has_property(&row.page, row.position, &self.old) {
            return Ok(false);
        }
        if has_property(&row.page, row.position, &self.new) {
            return refused(NoColumnName::IsUsed(page::own_name(&row.page)));
        }
        let patches = rename_property(&row.page, row.position, &self.old, &self.new);
        let Some(patches) = patches else {
            // is it the name, or the block?
            let plain = PropertyName::of("a-plain-name");
            let is_name = rename_property(&row.page, row.position, &self.old, &plain).is_some();
            return if is_name { refused(NoColumnName::CannotBe) } else { Err(Stop::Refused(Reason::DoesNotReadBack)) };
        };
        draft.patch(row, patches);
        Ok(true)
    }

    fn table(&self, draft: &mut Draft) -> Done {
        let find = |draft: &mut Draft| {
            draft.find(self.page, self.block)?.ok_or(Stop::Refused(Reason::ChangedSince(self.block)))
        };
        let found = find(draft)?;
        let text = found.block().text();
        let mut patches = Vec::new();
        for query in queries(found.block(), found.kind()) {
            let own = queries::rename_key(&query, &self.old, &self.new, &draft.settings.properties);
            let Some(own) = own else { return refused(NoColumnName::NotInQuery) };
            let from = query.part.start + text[query.part.clone()].rfind(&query.text).expect("it stands there");
            let there = |Patch { part, text }| Patch { part: from + part.start..from + part.end, text };
            patches.extend(own.into_iter().map(there));
        }
        draft.patch(&found, patches);
        other_column(draft, self.page, self.block, &self.old, Some(&self.new))
    }
}

/// What this block says of the column in its table, once that is called otherwise or is gone.
pub(super) fn other_column(
    draft: &mut Draft,
    page: PageId,
    block: BlockId,
    old: &PropertyName,
    new: Option<&PropertyName>,
) -> Done {
    let find = |draft: &mut Draft| draft.find(page, block)?.ok_or(Stop::Refused(Reason::ChangedSince(block)));
    let found = find(draft)?;
    let column = Field::Property(old.clone());
    let lines = with_other_column(found.block(), found.kind(), &column, new).or_else(|why| {
        refused(match why {
            NoSuchColumn::IsNamed => NoColumnName::IsNamed,
            NoSuchColumn::NotInFormula => NoColumnName::NotInFormula,
        })
    })?;
    for (name, value) in lines {
        let found = find(draft)?;
        draft.patch(&found, set_property(found.block(), found.kind(), &name, value.as_deref()));
    }
    Ok(())
}
