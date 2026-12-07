//! Shared reads for feature clients that parse stored text: a file's text admitted as parser
//! input, the parser for its format, and an area's listing with its unreadable entries.

use crate::io_error::store_error;
use crate::{Area, FileEntry, FileRev, Store};
use std::io;
use tine_base::format::Format;
use tine_core::doc::{self, Document};
use tine_names::FileId;

/// The text of `file` and its revision, admitted as parser input (size, UTF-8, nesting).
pub fn read(store: &Store, file: &FileId) -> io::Result<(String, FileRev)> {
    let (bytes, rev) = store
        .read(file, Some(crate::PARSE_INPUT_MAX_BYTES))
        .map_err(store_error)?;
    let text = String::from_utf8(bytes).map_err(|_| crate::not_utf8())?;
    if !crate::parse_input_depth_within_limit(&text)
        || (Format::from_path(file.as_str().as_ref()) == Format::Org
            && !tine_core::org::headline_levels_within_limit(&text, 128))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "I-22: outline nesting exceeds 128 levels",
        ));
    }
    Ok((text, rev))
}

/// Parse a page in its file format. When requested, infer Markdown serialization
/// layout from the same outline. Org has no Markdown layout. O(page bytes).
pub fn parse(format: Format, text: &str, layout: bool) -> (Document, Option<doc::SerializeOpts>) {
    #[cfg(feature = "test-faults")]
    tine_base::cost_counters::parse();
    #[cfg(test)]
    crate::model::unchanged_save::counted_parse();
    match format {
        Format::Org => (tine_core::org::parse_org(text), None),
        Format::Md if layout => {
            let (document, opts) = doc::parse_with_opts(text);
            (document, Some(opts))
        }
        Format::Md => (doc::parse(text), None),
    }
}

/// The pages or journals listing (callers pass `Area::Pages` or
/// `Area::Journals`; failures are labelled with that directory): the listed
/// files, plus one line per scan failure, reported by the caller and never a
/// reason to drop the rest. The one answerer for both conflict listings and
/// the journal listings.
pub fn area_listing(store: &Store, area: Area) -> io::Result<(Vec<FileEntry>, Vec<String>)> {
    let listing = store.scan_area(area, None).map_err(store_error)?;
    let config = store.config();
    let dir = match area {
        Area::Journals => &config.journals_dir,
        _ => &config.pages_dir,
    };
    let unreadable = listing
        .unreadable
        .into_iter()
        .map(|(name, error)| {
            if name.is_empty() {
                format!("{dir}: listing incomplete ({})", error.message)
            } else {
                format!("{dir}/{name}: {}", error.message)
            }
        })
        .collect();
    Ok((listing.files, unreadable))
}
