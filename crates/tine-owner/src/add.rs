//! CLI page-fragment insertion. The kernel owns the tree edit; write.rs owns
//! flush/read/plan/reparse/apply, including the CreateNew creation checks.
use serde::Deserialize;
use serde_json::{json, Value};
use tine_base::format::Format;
use tine_index::model::BlockDto;
use tine_outline::outline;
use tine_store::EditKind;
use tine_text::block_regions::{self, Edit};
use tine_text::page_header;

use crate::claimants::{journal_write_page, plan_view};
use crate::handles::{block_at, block_at_mut, resolve_on, Handle};
use crate::verbs::{internal, parse, parse_journal_day, Binding, Diag, Log};
use crate::wire::ErrorBody;
use crate::write::{
    creation_turn, handle_page, outline_refused, page_turn, refused, store_refused,
    write_page_in_turn, Planned,
};

#[derive(Deserialize)]
struct Args {
    #[serde(default)]
    under: Option<String>,
    #[serde(default)]
    after: Option<String>,
    #[serde(default)]
    before: Option<String>,
    #[serde(default)]
    page: Option<String>,
    /// Absent = no journal target; an empty string = today.
    #[serde(default)]
    journal: Option<String>,
    content: String,
    #[serde(default)]
    author: Option<String>,
    #[serde(default)]
    no_author: bool,
    #[serde(default)]
    rev: Option<String>,
}

pub fn add_block(slot: &impl Binding, args: &Value) -> Result<Value, ErrorBody> {
    let args: Args = parse(args)?;
    if [
        &args.under,
        &args.after,
        &args.before,
        &args.page,
        &args.journal,
    ]
    .iter()
    .filter(|a| a.is_some())
    .count()
        != 1
    {
        return Err(ErrorBody::new(
            "bad-args",
            "choose exactly one of under, after, before, page or journal",
            false,
        ));
    }
    let anchor = args
        .under
        .as_ref()
        .or(args.after.as_ref())
        .or(args.before.as_ref());
    let handle = anchor.map(|s| Handle::parse(s)).transpose()?;
    // A page named by a name nothing claimed is written under the whole graph's
    // turn (`creation_turn`); any other target under its page's own. A handle
    // resolves on the index view it was minted from (`handle_page`); a name or
    // a day decides the write on a plan view (T7).
    // That one walk also answers the fragment's references below.
    let mut walked = None;
    let (page, held) = if let Some(handle) = &handle {
        (handle_page(slot, handle, None)?, None)
    } else if let Some(name) = &args.page {
        if name.trim().is_empty() {
            return Err(ErrorBody::new("bad-args", "page name is empty", false));
        }
        let (named, held) = creation_turn(slot, walked.insert(plan_view(slot)?), name)?;
        let target = named.map_err(|r| crate::claimants::destination_error(name, r))?;
        let id = target
            .file_or_proposed_path()
            .cloned()
            .ok_or_else(|| crate::verbs::not_found(format!("no page is named `{name}`")))?;
        (id, held)
    } else {
        let day = parse_journal_day(slot, args.journal.as_deref().filter(|d| !d.is_empty()))?;
        (
            journal_write_page(slot, walked.insert(plan_view(slot)?), day)?,
            None,
        )
    };
    let turn = match held {
        Some(turn) => turn,
        None => page_turn(slot, &page)?,
    };
    let author = if args.no_author {
        None
    } else {
        Some(
            crate::write::author_name(args.author.as_deref())
                .map_err(|e| refused("kernel", Some(&page), e))?,
        )
    };
    write_page_in_turn(
        slot,
        turn,
        &page,
        EditKind::InsertBlocks,
        args.rev.as_deref(),
        handle.is_none(),
        |doc, page, _, creating| {
            let org = doc.format == Format::Org;
            // Use the very same bounded page parser as a file read. A fragment's
            // pre-block is its first imported block, like the app's visible header.
            let fragment = slot
                .store()
                .page_of(page, args.content.as_bytes())
                .map_err(|e| store_refused(slot.log(), e, page))?;
            if fragment.doc.read_only || fragment.read_only.is_some() {
                return Err(refused(
                    "read-only",
                    Some(page),
                    "the fragment cannot round-trip safely",
                ));
            }
            let mut blocks = fragment.doc.blocks;
            let mut explicit_header = false;
            if let Some(raw) = fragment.doc.pre_block.filter(|raw| !raw.trim().is_empty()) {
                explicit_header = !page_header::page_property_lines(&raw, org).is_empty()
                    && tine_text::page_properties::preamble_content_range(&raw, org).is_none();
                blocks.insert(
                    0,
                    BlockDto {
                        raw,
                        ..Default::default()
                    },
                );
            }
            if blocks.is_empty() {
                return Err(ErrorBody::new("bad-args", "content has no blocks", false));
            }
            let first = blocks
                .first()
                .map(|b| (b.raw.as_str(), !b.children.is_empty()));
            let header = creating
                && (explicit_header || page_header::promotable_first_root(None, first, org));
            let graph = match &walked {
                Some(view) => view
                    .latest(slot.store())
                    .map_err(|e| crate::verbs::graph_load_failed(slot.log(), e))?,
                None => plan_view(slot)?,
            };
            let mut live_ids = Vec::new();
            fn prepare(
                log: Log,
                blocks: &[BlockDto],
                org: bool,
                author: Option<&str>,
                graph: &tine_store::WholeGraph,
                live_ids: &mut Vec<String>,
                page: &tine_names::PageId,
                header: bool,
            ) -> Result<Vec<BlockDto>, ErrorBody> {
                blocks
                    .iter()
                    .enumerate()
                    .map(|(index, block)| {
                        for uuid in tine_text::block_text::block_refs(&block.raw, org).block {
                            let operand = tine_text::authored::IdOperand::exact(&uuid);
                            if graph
                                .preview_block(&operand, 1)
                                .map_err(|e| internal(log, Diag::ReadFailed, format!("{e:?}")))?
                                .is_none()
                            {
                                let mut error = refused(
                                    "broken-ref",
                                    Some(page),
                                    format!("no block has id:: {uuid}"),
                                );
                                error.detail.as_mut().unwrap()["uuid"] = json!(uuid);
                                return Err(error);
                            }
                        }
                        for id in block_regions::block_ids(&block.raw, org) {
                            let operand = tine_text::authored::IdOperand::exact(&id);
                            if graph
                                .preview_block(&operand, 1)
                                .map_err(|e| internal(log, Diag::ReadFailed, format!("{e:?}")))?
                                .is_some()
                            {
                                live_ids.push(id);
                            }
                        }
                        let raw = match (header && index == 0, author) {
                            (false, Some(author)) => block_regions::edit(
                                &block.raw,
                                org,
                                Edit::Property {
                                    key: tine_text::tine_keys::AUTHOR.into(),
                                    value: Some(author.into()),
                                    exact: false,
                                },
                            )
                            .map_err(|e| refused("kernel", Some(page), e))?,
                            _ => block.raw.clone(),
                        };
                        Ok(BlockDto {
                            raw,
                            children: prepare(
                                log,
                                &block.children,
                                org,
                                author,
                                graph,
                                live_ids,
                                page,
                                false,
                            )?,
                            ..BlockDto::default()
                        })
                    })
                    .collect()
            }
            let mut blocks = prepare(
                slot.log(),
                &blocks,
                org,
                author.as_deref(),
                &graph,
                &mut live_ids,
                page,
                header,
            )?;
            let mut next = doc.clone();
            if header {
                next.pre_block = Some(blocks.remove(0).raw);
                if blocks.is_empty() {
                    return Ok(Planned::Write {
                        doc: next,
                        changed: vec![],
                    });
                }
            }
            let path = handle
                .as_ref()
                .map(|h| resolve_on(doc, page, h, anchor.unwrap(), args.rev.is_some()))
                .transpose()?;
            // Only message roots get a creation date; their descendants
            // remain an ordinary outline. Ordinary --under is unchanged.
            let in_thread = args.under.is_some()
                && path.as_ref().is_some_and(|path| {
                    (2..=path.len()).any(|depth| {
                        block_at(&doc.blocks, &path[..depth]).is_some_and(|block| {
                            let regions = block_regions::parse(&block.raw, org);
                            tine_text::editor_text::comment_quote(
                                regions
                                    .properties
                                    .iter()
                                    .filter(|p| p.primary)
                                    .map(|p| (p.key.as_str(), p.value.as_str())),
                            )
                            .is_some()
                        })
                    })
                });
            if in_thread {
                let date = chrono::Utc::now().format("%Y-%m-%dT%H:%MZ").to_string();
                for block in &mut blocks {
                    block.raw = block_regions::edit(
                        &block.raw,
                        org,
                        Edit::Property {
                            key: "tine.date".into(),
                            value: Some(date.clone()),
                            exact: false,
                        },
                    )
                    .map_err(|e| refused("kernel", Some(page), e))?;
                }
            }
            if let Some(path) = &path {
                let block = block_at_mut(&mut next.blocks, path).expect("resolved path");
                let regions = block_regions::parse(&block.raw, org);
                if regions.id.is_none()
                    && !regions.properties.iter().any(|p| {
                        p.sheet_field
                            && tine_base::property_key::normalized_property_key_eq(
                                p.key_range.slice(&block.raw),
                                "id",
                            )
                    })
                {
                    block.raw = regions
                        .apply(
                            &block.raw,
                            org,
                            Edit::Property {
                                key: "id".into(),
                                value: Some(uuid::Uuid::new_v4().to_string()),
                                exact: false,
                            },
                        )
                        .map_err(|e| refused("kernel", Some(page), e))?;
                }
            }
            let arena = crate::arena::Arena::of(&next);
            let place = if let Some(path) = path {
                let key = arena.key_at(&path).expect("resolved path");
                if args.under.is_some() {
                    outline::Place::LastChild { key }
                } else if args.after.is_some() {
                    outline::Place::After { key }
                } else {
                    outline::Place::Before { key }
                }
            } else {
                outline::Place::Slot {
                    parent: None,
                    page: doc.name.clone(),
                    index: doc.blocks.len(),
                }
            };
            fn nodes(blocks: &[BlockDto]) -> Vec<outline::OutlineNode> {
                let node =
                    |b: &BlockDto| outline::OutlineNode::new(b.raw.clone(), nodes(&b.children));
                blocks.iter().map(node).collect()
            }
            let change = outline::apply(
                std::slice::from_ref(&arena.page),
                &outline::Verb::InsertOutline {
                    place,
                    blocks: nodes(&blocks),
                    live_ids,
                    source: Default::default(),
                    host: Default::default(),
                    host_referenced: false,
                },
                &outline::KeySource {
                    prefix: "added".into(),
                    next: 0,
                },
            )
            .map_err(|r| outline_refused(r, page, "add"))?;
            let keys: Vec<_> = (0..change.keys_used())
                .map(|n| format!("added{n}"))
                .collect();
            let (next, mut changed) = arena.apply(&next, &change, &keys);
            changed.sort();
            Ok(Planned::Write { doc: next, changed })
        },
    )
}
