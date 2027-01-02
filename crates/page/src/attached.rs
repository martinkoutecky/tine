//! The link to a file that was put beside the notes (chapter 03, "What stands in the files").
use crate::format::link_signs;
use crate::names::path_for;
use crate::slots::file_type;
use crate::{Kind, Settings};
use rules::Page;

/// `file`: its way from the graph's folder; `name`: what the user calls it. Pictures, sound and film show themselves.
pub fn link_to_file(page: &Page, settings: &Settings, file: &str, name: &str) -> String {
    let own = page.file.clone().unwrap_or_else(|| path_for(&page.name, settings));
    let up = "../".repeat(own.matches('/').count());
    let address = format!("{up}{}", file.replace('%', "%25"));
    // no sign in it may end the link
    let name = name.replace(char::is_control, " ").replace('[', "(").replace(']', ")");
    let name = name.trim();
    let kind = file_type(file).unwrap_or_default();
    let is_seen = ["image/", "audio/", "video/"].iter().any(|seen| kind.starts_with(seen));
    if page.kind() == Kind::Org {
        let is_picture = kind.starts_with("image/") || name.is_empty();
        return if is_picture { format!("[[{address}]]") } else { format!("[[{address}][{name}]]") };
    }
    let (before, behind) = link_signs(Kind::Markdown, &address);
    let sign = if is_seen || kind == "application/pdf" { "!" } else { "" };
    format!("{sign}{before}{}{behind}", if is_seen { "" } else { name })
}
