//! The bytes a page save publishes, as one pure function with two callers:
//! every save ([`Graph::prepare_page_content`], after it has parsed the bytes
//! on disk and given their blocks the cache's runtime ids) and the model's P3
//! check ([`unchanged_save`]: what saving a page loaded from candidate bytes,
//! with no edit, would publish). No lock, no disk, no graph cache.

use super::*;
use tine_text::layout_retention::{self, SaveError};

#[cfg(test)]
mod tests;

/// How a page save's content firewalls refuse ([`guarded_save`]).
pub(crate) enum Guard {
    /// The old or the new bytes cannot be parsed safely (size, encoding,
    /// nesting).
    Content(io::Error),
    /// Refusal R-VCS-MARKERS, with its message.
    Markers(String),
    /// The preparation's own refusal or failure.
    Prepare(io::Error),
}

/// Every content firewall of a page save, in order, around `prepare` (which
/// renders the new bytes from the old text, `None` creating): parse
/// validation of the old bytes, VCS conflict markers (unless `resolving`
/// them), parse validation of the new bytes. The one place that decides
/// them, for every page save (`serialize_page_at`) and for the model's P3
/// check ([`unchanged_save`]).
pub(crate) fn guarded_save<B: AsRef<[u8]>, T>(
    old: Option<&[u8]>,
    path: &Path,
    resolving: bool,
    prepare: impl FnOnce(Option<&str>) -> io::Result<(B, T)>,
) -> Result<(B, T), Guard> {
    let text = match old {
        Some(bytes) => Some(validate_parse_text(bytes, path).map_err(Guard::Content)?),
        None => None,
    };
    // Refusal R-VCS-MARKERS (docs/storage-contract.md). Threat scenario: a
    // VCS merge by an external writer left unresolved markers; a rewrite
    // would re-indent them and silently lose a side. Every page save reaches
    // this (ordinary, forced, merged and PDF-highlight page saves, and the
    // page host's submits). Only a resolving save passes.
    let found = text
        .map(|text| tine_text::vcs_markers::vcs_conflict_markers(text, Format::from_path(path)))
        .unwrap_or_default();
    if !found.is_empty() && !resolving {
        return Err(Guard::Markers(format!(
            "unresolved VCS merge conflict markers ({}); resolve them first",
            found.join(" ")
        )));
    }
    let (new, saved) = prepare(text).map_err(Guard::Prepare)?;
    validate_parse_bytes_for_path(new.as_ref(), path).map_err(Guard::Content)?;
    Ok((new, saved))
}

/// `prepare`, with a parser panic turned into the error every save reports
/// for it ([`ParserPanicked`]).
pub(super) fn parser_unwind<T>(prepare: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(prepare))
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, ParserPanicked))?
}

/// The bytes a page whose content is `candidate` at `path` (`owner` is its
/// graph-relative path, giving its blocks a fresh read's runtime ids) would
/// publish if read and saved with no edit, or that save's refusal: the
/// content firewalls of [`guarded_save`] (a VCS-marker refusal is
/// `PermissionDenied`, as the save's read-only refusals are) around
/// [`save_content`], whose preparation (runtime ids, projections, the page
/// as an editor holds it) runs inside the parser-panic boundary, after the
/// firewalls, as every save's does. `parsed` is `candidate` parsed by the store
/// ([`parse_page`]), so a caller that also reads the text for P2
/// parses it once.
///
/// Cost: no parse of `candidate` (the caller's); a validation scan of the
/// candidate and of the result; one serialization and the save's own parse
/// of what it rendered (Markdown layout retention's fallback and header
/// promotion render and parse again); per-block projections. Everything
/// [`save_content`] does.
pub fn unchanged_save(
    path: &Path,
    owner: Option<&str>,
    candidate: &str,
    parsed: (Document, doc::SerializeOpts),
) -> io::Result<String> {
    let (mut old, opts) = parsed;
    let is_org = matches!(Format::from_path(path), Format::Org);
    // Everything after the validation of `candidate` runs where a save's
    // preparation runs: after the firewalls, inside the parser-panic boundary.
    let save = |_: Option<&str>| {
        parser_unwind(|| {
            if let Some(owner) = owner.filter(|owner| !owner.is_empty()) {
                assign_doc_runtime_ids(&mut old.roots, owner);
            }
            prime_projections(&old);
            // The page an editor holds after loading `candidate`: its DTO, back.
            let page = Document {
                pre_block: old.pre_block.clone(),
                roots: old
                    .roots
                    .iter()
                    .map(|b| tine_index::projection::dto_block_to_doc(&block_to_dto(b), is_org))
                    .collect(),
                org: is_org,
            };
            save_content(page, path, Some((candidate, &old, &opts)), true)
        })
    };
    match guarded_save(Some(candidate.as_bytes()), path, false, save) {
        Ok((content, _)) => Ok(content),
        Err(Guard::Content(error) | Guard::Prepare(error)) => Err(error),
        Err(Guard::Markers(why)) => Err(io::Error::new(io::ErrorKind::PermissionDenied, why)),
    }
}

/// Bytes a save writes for `doc` at `path` over `base` (the bytes on disk,
/// their parse with the cache's runtime ids, and their detected layout).
/// Markdown reuses every unchanged block's lines (`layout_retention`), else
/// re-serializes in the file's detected style (no Syncthing churn); equal
/// parses keep the disk bytes and revision (A5); CRLF and lone-CR files keep
/// their terminators (`line_endings`). The bytes re-parse to `doc`, except a
/// document that cannot round-trip (blocks after an unterminated fence): it
/// gets the whole-page serializer's meaning. Returns the bytes and their parse
/// and whether the parse kept the submitted outline and ids (K09). The CLI
/// needs even a changed parse to explain a refusal. A window needs the changed
/// page. `path` is the caller's resolved and locked path
/// (M2: never re-resolved here); it names only the format. `edited`: whether
/// `doc` was edited from `base`'s text, so that what an edit must not do to
/// the page header is checked against it.
pub(super) fn save_content(
    mut doc: Document,
    path: &Path,
    base: Option<(&str, &Document, &doc::SerializeOpts)>,
    edited: bool,
) -> io::Result<(String, (Document, bool))> {
    let edited_from = base.map(|(_, old, _)| old).filter(|_| edited);
    let dto_is_org = Format::from_path(path).is_org();
    if let Some(existing_doc) = edited_from {
        if existing_doc
            .pre_block
            .as_deref()
            .is_some_and(|pre| !pre.is_empty())
            && doc.pre_block.as_deref().unwrap_or("").is_empty()
            && doc.roots.first().is_some_and(|root| root.is_header_root())
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "refusing to drop an existing page preamble while authoring page-header properties",
            ));
        }
        if let Some(line) = newly_reclassified_page_property_line(existing_doc, &doc, dto_is_org) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("refusing to move page-header property into outline content: {line}"),
            ));
        }
    }
    let (content, mut parsed) =
        layout_retention::save_page(&mut doc, dto_is_org, base).map_err(|err| match err {
            SaveError::OrgReadOnly => io::Error::new(
                io::ErrorKind::PermissionDenied,
                "org file is read-only (does not round-trip)",
            ),
        })?;
    let exact = keep_ids(&mut parsed, Some(&doc));
    if !exact {
        keep_written_ids(&mut parsed, &doc);
    }
    Ok((content, (parsed, exact)))
}
