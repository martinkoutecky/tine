use super::*;
use tine_engine::WriteEngine;
use tine_index::model::{BlockDto, PageDto};
use tine_names::Day;
use tine_pagehost::host_write;
use tine_store::{feature_refusal::FeatureRefusal, EditKind, PageRead, SaveBase, WholeGraph};

pub struct WrittenProposal {
    pub day: Option<Day>,
    pub dto: PageDto,
}

pub enum WrittenCreate {
    File(PageRead),
    Proposed(PageId, WrittenProposal),
}

/// A written name's file, with first contents only when it needs creating.
pub fn written_create_target(view: &WholeGraph, text: &str) -> (PageId, Option<WrittenProposal>) {
    let answer = view.resolve_written(text);
    let day = answer.day();
    let Some(proposal) = answer.proposal() else {
        return (answer.file().expect("resolved owner").clone(), None);
    };
    let id = proposal.path().clone();
    let name = day.map_or_else(
        || tine_base::key_fold::PageKey::trim(text).to_owned(),
        |day| view.journal_title(day),
    );
    let dto = PageDto {
        title: name.clone(),
        name,
        kind: PageKind::from_journal(day.is_some()),
        pre_block: None,
        blocks: vec![BlockDto::default()],
        stamp: None,
        rev: None,
        format: view.config().preferred_format,
        read_only: false,
        guide: false,
    };
    (id, Some(WrittenProposal { day, dto }))
}

/// A vacant name can propose a path held by a page with another title.
/// Check both in the served view, without reading or creating a page.
pub fn written_proposal(view: &WholeGraph, text: &str) -> Option<(String, String, Option<i64>)> {
    let answer = view.resolve_written(text);
    let day = answer.day();
    let proposal = answer.proposal()?;
    if !view.names().is_vacant(proposal) {
        return None;
    }
    let name = day.map_or_else(
        || tine_base::key_fold::PageKey::trim(text).to_owned(),
        |day| view.journal_title(day),
    );
    Some((
        name,
        proposal.path().as_str().to_owned(),
        day.map(Day::ordinal),
    ))
}

/// Open the owner of the written name or exclusively create its proposed file,
/// returning the unwritten proposal if the host could not record the draft.
/// One graph stamp walk, with bounded journal checks and no window state.
pub fn create_written(store: &Store, host: &PageHost, text: &str) -> io::Result<WrittenCreate> {
    let view = store.plan_view()?;
    let mut selected = None;
    let result = host_write::operation(
        host,
        Input::Refuse,
        &[],
        "creating a page",
        "the page's name changed repeatedly",
        || {
            let view = view.latest(store)?;
            let (id, proposal) = written_create_target(&view, text);
            let Some(WrittenProposal { day, dto }) = proposal else {
                selected = Some((id, None));
                return Ok(None);
            };
            if selected
                .as_ref()
                .is_some_and(|(path, prior): &(PageId, Option<WrittenProposal>)| {
                    path != &id || prior.as_ref().and_then(|proposal| proposal.day) != day
                })
            {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
            let mut plan = store.page_plan(Some(EditKind::CreatePage));
            plan.expect_view(&view).save_page(
                &[EditKind::CreatePage],
                &id,
                SaveBase::CreateNew,
                &dto,
            );
            selected = Some((id.clone(), Some(WrittenProposal { day, dto })));
            let mut op = host_write::plan(plan)?;
            op.journal_create = day.map(|day| (id, day));
            Ok(Some(op))
        },
    );
    if result.as_ref().is_err_and(FeatureRefusal::draft_failed) {
        let (id, proposal) = selected.expect("refused Create has a file");
        return Ok(WrittenCreate::Proposed(
            id,
            proposal.expect("refused Create has a proposal"),
        ));
    }
    result?;
    let (id, _) = selected.expect("successful Create has a file");
    store
        .page(&id)
        .map(WrittenCreate::File)
        .map_err(std::io::Error::from)
}
