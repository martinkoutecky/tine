//! Properties are edits of the existing block or page-header surface. Both
//! run in the same owner turn and guarded save as ordinary app edits.
use serde::Deserialize;
use serde_json::Value;
use tine_base::format::Format;
use tine_store::EditKind;
use tine_text::page_header;

use crate::claimants::{journal_write_page, plan_view, resolve_write_page};
use crate::handles::{block_at_mut, resolve_on, Handle};
use crate::verbs::{parse, parse_journal_day, Binding};
use crate::wire::ErrorBody;
use crate::write::{handle_page, refused, write_page, Planned};

#[derive(Deserialize)]
struct Args {
    #[serde(default)]
    handle: Option<String>,
    #[serde(default)]
    page: Option<String>,
    #[serde(default)]
    journal: Option<String>,
    key: String,
    #[serde(default)]
    value: Option<String>,
    #[serde(default)]
    rev: Option<String>,
}

pub fn prop_block(slot: &impl Binding, args: &Value) -> Result<Value, ErrorBody> {
    let args: Args = parse(args)?;
    let text = args
        .handle
        .as_deref()
        .ok_or_else(|| ErrorBody::new("bad-args", "block.prop needs a handle", false))?;
    let handle = Handle::parse(text)?;
    let page = handle_page(slot, &handle, None)?;
    let value = if args.key.eq_ignore_ascii_case(tine_text::tine_keys::AUTHOR) {
        args.value
            .as_deref()
            .map(|name| crate::write::author_name(Some(name)))
            .transpose()
            .map_err(|e| refused("kernel", Some(&page), e))?
    } else {
        args.value.clone()
    };
    write_page(
        slot,
        &page,
        EditKind::SaveBlock,
        args.rev.as_deref(),
        |doc, page| {
            let path = resolve_on(doc, page, &handle, text, args.rev.is_some())?;
            let mut next = doc.clone();
            let block = block_at_mut(&mut next.blocks, &path).expect("resolved path");
            let raw = tine_text::block_regions::edit(
                &block.raw,
                doc.format == Format::Org,
                tine_text::block_regions::Edit::Property {
                    key: args.key.clone(),
                    value: value.clone(),
                    exact: false,
                },
            )
            .map_err(|e| refused("kernel", Some(page), e))?;
            if block.raw == raw {
                return Ok(Planned::Unchanged(crate::handles::handle_of(doc, &path)));
            }
            block.raw = raw;
            Ok(Planned::Write {
                doc: next,
                changed: vec![path],
            })
        },
    )
}

pub fn prop_page(slot: &impl Binding, args: &Value) -> Result<Value, ErrorBody> {
    let args: Args = parse(args)?;
    if args.handle.is_some() || args.page.is_some() == args.journal.is_some() {
        return Err(ErrorBody::new(
            "bad-args",
            "choose exactly one of page or journal",
            false,
        ));
    }
    let graph = plan_view(slot)?;
    let page = if let Some(name) = &args.page {
        resolve_write_page(slot, &graph, name)?
    } else {
        let day = parse_journal_day(slot, args.journal.as_deref().filter(|s| !s.is_empty()))?;
        journal_write_page(slot, &graph, day)?
    };
    write_page(
        slot,
        &page,
        EditKind::SaveBlock,
        args.rev.as_deref(),
        |doc, page| {
            let mut next = doc.clone();
            // A headerless Markdown file can still carry OG's first-bullet header.
            // Canonicalize that existing header exactly as the store does on save.
            let first = doc
                .blocks
                .first()
                .map(|b| (b.raw.as_str(), !b.children.is_empty()));
            if page_header::promotable_first_root(
                doc.pre_block.as_deref(),
                first,
                doc.format == Format::Org,
            ) {
                next.pre_block = Some(next.blocks.remove(0).raw);
            }
            let parts = tine_text::block_regions::set_page_properties(
                &[next.pre_block.clone().unwrap_or_default()],
                doc.format == Format::Org,
                &args.key,
                args.value.as_deref(),
            )
            .map_err(|e| refused("kernel", Some(page), e))?;
            if parts[0] == next.pre_block.as_deref().unwrap_or_default() {
                return Ok(Planned::Unchanged(None));
            }
            next.pre_block = parts.into_iter().next().filter(|s| !s.trim().is_empty());
            Ok(Planned::Write {
                doc: next,
                changed: vec![],
            })
        },
    )
}
