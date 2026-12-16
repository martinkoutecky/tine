//! Q41: which page and editable stem an Org `file:` link denotes through the
//! graph's file-name codec.

use std::ops::Range;
use tine_config::FileNameFormat;

use crate::identity::{decode_page_name, encode_page_name};

/// Sealed reading of an Org `[[file:dir/stem.ext]]` or `[[file:…][label]]`
/// link's page-naming stem. Constructed only by [`file_reference`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileReference {
    stem_range: Range<usize>,
    page_name: String,
}

impl FileReference {
    /// Byte range of the stem within the link slice passed to [`file_reference`].
    pub fn stem_range(&self) -> Range<usize> {
        self.stem_range.clone()
    }

    /// Decoded page name denoted by the stem under the graph's file-name codec.
    pub fn page_name(&self) -> &str {
        &self.page_name
    }

    /// The encoded replacement stem for `to` under `format`.
    pub fn encode_replacement(&self, to: &str, format: FileNameFormat) -> String {
        encode_page_name(to, format)
    }

    /// Candidate link bytes with the stem replaced by `spelling`.
    pub fn replace_stem(&self, link: &str, spelling: &str) -> String {
        format!(
            "{}{}{}",
            &link[..self.stem_range.start],
            spelling,
            &link[self.stem_range.end..]
        )
    }
}

/// Read the page-naming stem of an Org `file:` link (`[[file:dir/stem.ext]]`
/// or `[[file:…][label]]`) through `format`. Returns `None` for any link
/// without a `file:` path or with an empty stem. Cost O(link bytes).
pub fn file_reference(link: &str, format: FileNameFormat) -> Option<FileReference> {
    let body = link
        .get(2..link.len().saturating_sub(2))?
        .strip_prefix("file:")?;
    let path = &body[..body.find("][").unwrap_or(body.len())];
    let slash = path.rfind('/').map_or(0, |at| at + 1);
    let file = &path[slash..];
    let stem_len = file.rfind('.').unwrap_or(file.len());
    if stem_len == 0 {
        return None;
    }
    let start = "[[file:".len() + slash;
    let stem_range = start..start + stem_len;
    let page_name = decode_page_name(&link[stem_range.clone()], format);
    Some(FileReference {
        stem_range,
        page_name,
    })
}
