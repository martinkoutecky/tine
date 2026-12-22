use std::fs::File;
use std::io::{self, Seek, SeekFrom};
use std::path::Path;
use tine_base::format::Format;

use super::io_helpers::failed;
use super::{rename_format, Content, FileId, Refusal, RenameMap, Why};
use crate::write_door::{content_refusal, validate_parse_bytes_for_path, Door};
use crate::PARSE_INPUT_MAX_BYTES;
use std::sync::Arc;

/// A rewrite's new bytes, with the model's reading of `old` from the parse
/// the rewrite read (the rename check's old observation).
pub(crate) type Rewritten = (Vec<u8>, Option<Arc<tine_names::cm_check::Content>>);

pub(crate) fn rewrite(old: &[u8], path: &Path, map: &RenameMap) -> Result<Rewritten, Why> {
    let proposal = rewrite_proposal(old, path, map)?;
    let is_org = Format::from_path(path) == Format::Org;
    refuse_read_only_org(old, proposal.text.as_bytes(), is_org)?;
    Ok((proposal.text.into_bytes(), proposal.observed))
}

/// Check the actual title image, including a stationary namespace and reused
/// prepared bytes. Titles and namespace images retain their existing owners.
/// O(affected page bytes), no I/O; journals keep their filename identity,
/// and a title that is a day stays (O2).
pub(super) fn title_identity(
    old: &[u8],
    new: &[u8],
    format: Format,
    map: &RenameMap,
) -> Result<(), Why> {
    let old = std::str::from_utf8(old).map_err(|_| Why::Refused(Refusal::Undecodable))?;
    let new = std::str::from_utf8(new).map_err(|_| Why::Refused(Refusal::Undecodable))?;
    if let Some(title) = tine_names::page_title::page_title_from_header(old, format) {
        let expected = map.map_site(&title);
        let actual = tine_names::page_title::page_title_from_header(new, format);
        if actual.as_deref().is_none_or(|actual| {
            !tine_names::refs::same_page(actual, expected.as_deref().unwrap_or(&title))
        }) {
            return Err(Why::Refused(Refusal::TextRealization(
                tine_text::text_trace::TraceError::TitleIdentity,
            )));
        }
    }
    Ok(())
}

fn rewrite_proposal(
    old: &[u8],
    path: &Path,
    map: &RenameMap,
) -> Result<tine_names::refs::RenameProposal, Why> {
    #[cfg(feature = "test-faults")]
    tine_base::cost_counters::transaction_rewrite();
    let text = std::str::from_utf8(old).map_err(|_| Why::Refused(Refusal::Undecodable))?;
    let is_org = Format::from_path(path) == Format::Org;
    let folder = path.to_string_lossy();
    let proposal = tine_names::refs::rename_proposal(text, is_org, map, rename_format(&folder))
        .map_err(|e| Why::Refused(Refusal::TextRealization(e)))?;
    Ok(proposal)
}

/// Refuse changing an Org file that does not round-trip. Scenario: malformed
/// imported Org content that Tine cannot rewrite without losing bytes.
pub(super) fn refuse_read_only_org(old: &[u8], new: &[u8], is_org: bool) -> Result<(), Why> {
    if is_org && old != new && !std::str::from_utf8(old).is_ok_and(tine_text::org::org_editable) {
        return Err(Why::Refused(Refusal::ReadOnly(
            "org file is read-only (does not round-trip)".into(),
        )));
    }
    Ok(())
}

/// A rename move changes a file's logical identity as well as its path. Keep
/// the own header title (Markdown `title::`, Org `#+title:` or `:title:`) in
/// the same guarded transaction when it still names the old identity; a custom
/// title remains untouched. A non-round-tripping Org file is refused rather
/// than rewritten.
pub(crate) fn rewrite_move(
    old: &[u8],
    path: &Path,
    map: &RenameMap,
    names: tine_config::FileNameFormat,
    proposed: Option<tine_names::refs::RenameProposal>,
) -> Result<Rewritten, Why> {
    // `proposed`: the reference rewrite already proposed for these `old`
    // bytes (carried from the caller's planning read and checked by
    // `PreparedRewrite::reuse_proposal`), so the page is not walked again.
    let mut proposal = match proposed {
        Some(proposal) => proposal,
        None => rewrite_proposal(old, path, map)?,
    };
    let observed = proposal.observed.take();
    refuse_read_only_org(
        old,
        proposal.text.as_bytes(),
        Format::from_path(path) == Format::Org,
    )?;
    let format = Format::from_path(path);
    let done = |proposal: tine_names::refs::RenameProposal| {
        Ok((proposal.text.into_bytes(), observed.clone()))
    };
    let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
        return done(proposal);
    };
    let destination_name = tine_names::decode_page_name(stem, names);
    let source = std::str::from_utf8(old).map_err(|_| Why::Refused(Refusal::Undecodable))?;
    #[cfg(any(test, feature = "test-faults"))]
    if source.contains(crate::write_door::FaultPoint::TITLE_READ_PANIC) {
        panic!("deterministic test sentinel for a rename title-read panic");
    }
    let Some(title) = tine_names::page_title::page_title_from_header(source, format) else {
        return done(proposal);
    };
    let new_name =
        (map.map_name(&title)).filter(|name| tine_names::refs::same_page(name, &destination_name));
    let Some(new_name) = new_name else {
        return done(proposal);
    };
    proposal
        .rebind_title(format == Format::Org, &new_name)
        .map_err(|e| Why::Refused(Refusal::TextRealization(e)))?;
    if format == Format::Org && !tine_text::org::org_editable(source) {
        return Err(Why::Refused(Refusal::ReadOnly(
            "org file is read-only (does not round-trip)".into(),
        )));
    }
    done(proposal)
}

pub(super) fn validate_stream(source: &File, max_bytes: u64) -> Result<(), Why> {
    use std::io::Read;
    let mut input = source.try_clone().map_err(failed)?;
    input.seek(SeekFrom::Start(0)).map_err(failed)?;
    let mut total = 0u64;
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = input.read(&mut buf).map_err(failed)?;
        if n == 0 {
            break;
        }
        total = total.saturating_add(n as u64);
        if total > max_bytes {
            return Err(failed(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("stream exceeds {max_bytes} byte limit"),
            )));
        }
    }
    Ok(())
}

pub(super) fn validate_config_bytes(door: Door<'_>, bytes: &[u8]) -> Result<(), Why> {
    let Ok(text) = std::str::from_utf8(bytes) else {
        // An undecodable config is recorded as ConfigState::problem. Keep the
        // existing repair path for callers replacing those raw bytes.
        return Ok(());
    };
    let config = tine_config::Config::parse(text);
    door.require_layout(&config)
        .map_err(|error| Why::Refused(Refusal::InvalidTarget(error.to_string())))
}

pub(super) fn validate_config_content(door: Door<'_>, content: &Content) -> Result<(), Why> {
    match content {
        Content::Bytes(bytes) => validate_config_bytes(door, bytes),
        Content::Stream { source, max_bytes } => {
            use std::io::Read;
            let mut input = source.try_clone().map_err(failed)?;
            input.seek(SeekFrom::Start(0)).map_err(failed)?;
            let mut bytes = Vec::new();
            input
                .take((*max_bytes).min(PARSE_INPUT_MAX_BYTES) + 1)
                .read_to_end(&mut bytes)
                .map_err(failed)?;
            validate_config_bytes(door, &bytes)
        }
    }
}

pub(super) fn validate_page_content(file: &FileId, content: &Content) -> Result<(), Why> {
    page_content_bytes(file, content).map(drop)
}

/// Stage raw creation bytes with the same bounds and validation on the
/// transaction and planning paths.
/// The page input checks of [`page_content_bytes`] for bytes in memory.
pub(super) fn page_bytes(file: &FileId, bytes: &[u8]) -> Result<(), Why> {
    validate_parse_bytes_for_path(bytes, Path::new(file.as_str())).map_err(content_refusal)
}

pub(super) fn page_content_bytes<'a>(
    file: &FileId,
    content: &'a Content,
) -> Result<std::borrow::Cow<'a, [u8]>, Why> {
    match content {
        Content::Bytes(bytes) => {
            validate_parse_bytes_for_path(bytes, Path::new(file.as_str()))
                .map_err(content_refusal)?;
            Ok(std::borrow::Cow::Borrowed(bytes))
        }
        Content::Stream { source, max_bytes } => {
            use std::io::Read;
            let mut input = source.try_clone().map_err(failed)?;
            input.seek(SeekFrom::Start(0)).map_err(failed)?;
            let limit = (*max_bytes).min(PARSE_INPUT_MAX_BYTES);
            let mut bytes = Vec::new();
            input
                .take(limit + 1)
                .read_to_end(&mut bytes)
                .map_err(failed)?;
            if bytes.len() as u64 > limit {
                return Err(Why::Refused(Refusal::InvalidTarget(format!(
                    "page content exceeds {limit} byte limit"
                ))));
            }
            validate_parse_bytes_for_path(&bytes, Path::new(file.as_str()))
                .map_err(content_refusal)?;
            Ok(std::borrow::Cow::Owned(bytes))
        }
    }
}
