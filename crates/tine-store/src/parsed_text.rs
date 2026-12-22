//! Shared reads for feature clients that parse stored text: a file's text admitted as parser
//! input and an area's listing with its unreadable entries.

use crate::{Area, FileEntry, FileRev, Store};
use std::io;
use tine_base::format::Format;
use tine_names::FileId;

/// Admit raw page bytes as parser input (size, UTF-8, 128-level Markdown/Org nesting).
pub fn admit_bytes<'a>(bytes: &'a [u8], file: &FileId) -> io::Result<&'a str> {
    admit_bytes_format(bytes, Format::from_path(file.as_str().as_ref()))
}

pub(crate) fn admit_bytes_format(bytes: &[u8], format: Format) -> io::Result<&str> {
    admit(bytes.len(), std::str::from_utf8(bytes), format)
}

/// As [`admit_bytes_format`], for a buffer that becomes the text without a copy.
pub(crate) fn admit_owned(bytes: Vec<u8>, format: Format) -> io::Result<String> {
    admit(bytes.len(), String::from_utf8(bytes), format)
}

/// The one admission rule: `text`, decoded from `len` bytes.
fn admit<T: AsRef<str>, E>(len: usize, text: Result<T, E>, format: Format) -> io::Result<T> {
    let len = len as u64;
    if len > crate::PARSE_INPUT_MAX_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            crate::model::ParseInputTooLarge { len },
        ));
    }
    let text = text.map_err(|_| crate::model::not_utf8())?;
    let source = text.as_ref();
    if !tine_text::parse_depth::within_limit(source, crate::model::PARSE_INPUT_MAX_DEPTH)
        || (format == Format::Org && !tine_text::org::headline_levels_within_limit(source, 128))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "outline nesting exceeds 128 levels",
        ));
    }
    Ok(text)
}

impl Store {
    /// The text of `file` and its revision, admitted as parser input (size, UTF-8, nesting).
    pub fn read_text(&self, file: &FileId) -> io::Result<(String, FileRev)> {
        let (bytes, rev) = self.read(file, Some(crate::PARSE_INPUT_MAX_BYTES))?;
        Ok((
            admit_owned(bytes, Format::from_path(file.as_str().as_ref()))?,
            rev,
        ))
    }

    /// The pages or journals listing (callers pass `Area::Pages` or
    /// `Area::Journals`; failures are labelled with that directory): the listed
    /// files, plus one line per scan failure, reported by the caller and never a
    /// reason to drop the rest. The one answerer for both conflict listings and
    /// the journal listings.
    pub fn area_listing(&self, area: Area) -> io::Result<(Vec<FileEntry>, Vec<String>)> {
        let listing = self.scan_area(area, None)?;
        let config = self.config();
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

    /// Validate a graph text ID accepted by the configured pages or journals area.
    /// Cost O(path length), with no I/O.
    pub fn text_file(&self, rel: &str) -> io::Result<FileId> {
        let invalid = || io::Error::new(io::ErrorKind::InvalidInput, "invalid file path");
        let config = self.config();
        let (journal, tail) =
            tine_config::layout::file_id_parts(&config.pages_dir, &config.journals_dir, rel)
                .ok_or_else(invalid)?;
        let area = if journal { Area::Journals } else { Area::Pages };
        let file = self.file_id(area, tail).map_err(|_| invalid())?;
        tine_names::file_kind::is_graph_text(&file)
            .then_some(file)
            .ok_or_else(invalid)
    }
}
