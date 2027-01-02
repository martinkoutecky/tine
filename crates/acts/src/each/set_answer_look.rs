use super::Act;
use crate::draft::{Done, Draft, Stop};
use crate::{NoColumnName, Reason};
use page::{Field, LookChange, Looks, PropertyName, formula, set_answer_look, set_property};
use rules::{BlockId, PageId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The answer of the query in this block is to look otherwise from now on (08): kept in the block's properties.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SetAnswerLook {
    pub page: PageId,
    pub block: BlockId,
    /// Pages are found, not blocks.
    pub of_pages: bool,
    pub change: LookChange,
}

impl Act for SetAnswerLook {
    on_its_page!();
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        let find = |draft: &mut Draft| {
            draft.find(self.page, self.block)?.ok_or(Stop::Refused(Reason::ChangedSince(self.block)))
        };
        let found = find(draft)?;
        if let LookChange::Expression { name, was, .. } = &self.change {
            let looks = Looks::of(found.block(), found.kind());
            if looks.expression(name.as_ref()) != was.as_deref() {
                return Err(Stop::Refused(Reason::ChangedSince(self.block)));
            }
            if let Some(name) = name.as_ref().filter(|_| was.is_none()) {
                may_be_new(name, &looks)?;
            }
        }
        for (name, value) in set_answer_look(found.block(), found.kind(), self.of_pages, &self.change) {
            let found = find(draft)?;
            draft.patch(&found, set_property(found.block(), found.kind(), &name, value.as_deref()));
        }
        if let LookChange::Expression { name, source, .. } = &self.change {
            let now = find(draft)?;
            if Looks::of(now.block(), now.kind()).expression(name.as_ref()) != source.as_deref() {
                return Err(Stop::Refused(Reason::DoesNotReadBack));
            }
        }
        Ok(())
    }
}

/// A computed column beside the others. The rows are not asked: if one of them gets a property of this name, both columns stand there.
fn may_be_new(name: &PropertyName, looks: &Looks) -> Done {
    if formula::name(name.as_page()).is_none() {
        return Err(Stop::Refused(Reason::NoName));
    }
    let field = Field::Property(name.clone());
    let chosen =
        [&looks.blocks, &looks.pages, &looks.logseq].into_iter().flat_map(|look| look.columns.iter().flatten());
    if Field::named(name.as_page()).as_ref() != Some(&field) || looks.declared.iter().chain(chosen).any(|f| *f == field)
    {
        return Err(Stop::Refused(Reason::NoColumnName(NoColumnName::IsNamed)));
    }
    Ok(())
}
