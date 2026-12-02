//! Shared admission for feature clients that parse stored text.

use crate::io_error::store_error;
use crate::{FileRev, Store};
use std::io;
use tine_core::model::Format;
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
