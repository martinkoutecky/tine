//! A file that is no note goes to the trash, if nothing in the graph names it (chapter 03). It is moved, so whoever has it open
//! goes on writing into it there; and where it can't be moved it goes only when its copy is whole.

use crate::add::Place;
use crate::eyes::is_left_out;
use crate::graph::{Graph, READ};
use crate::trash::name_for;
use crate::{Discarded, FilePath, Hindrance, Number, TRASH, Why};
use calls::{Kind, System};
use std::io::ErrorKind;
use std::path::Path;
use unicode_normalization::UnicodeNormalization;

/// The endings of files that name no other: they are not opened. All others are.
const NAME_NOTHING: [&str; 24] = [
    "png", "jpg", "jpeg", "gif", "webp", "avif", "bmp", "ico", "tif", "tiff", "heic", "pdf", "mp3", "m4a", "ogg",
    "opus", "wav", "flac", "mp4", "m4v", "webm", "mov", "zip", "gz",
];
/// So much of a file tells whether it is a text.
const HEAD: usize = 8 * 1024;
const LARGEST: u64 = 64 << 20;

pub(crate) fn discard<S: System>(
    graph: &Graph<S>,
    number: Number,
    path: &FilePath,
    may_go_on: &dyn Fn() -> Result<(), Why>,
) -> Result<Discarded, Why> {
    may_go_on()?;
    let (folder, last) = path.as_str().rsplit_once('/').unwrap_or(("", path.as_str()));
    match graph.inside.inside(Path::new(folder)) {
        Err(e) if e.kind() == ErrorKind::CrossesDevices => return Ok(Discarded::Outside),
        _ => {} // the search or the move meets it again
    }
    if let Some(by) = named_in(graph, path, may_go_on)? {
        return Ok(Discarded::NamedIn(by));
    }
    let place = Place::find(graph, number, folder, None)?;
    let trash = Place::find(graph, number, TRASH, None)?;
    let is_torn = !graph.ways()?.swap; // a stick with exFAT; what can swap keeps a journal
    let name = place.give(last, &trash, &name_for(&graph.mark, number, path), is_torn, may_go_on)?;
    Ok(name.map_or(Discarded::Missing, Discarded::InTrash))
}

fn unread(path: &str) -> Why {
    Why { kind: Hindrance::Failed, detail: format!("{path} can't be read, and may use it") }
}

/// The first file in which it is named, also of the deleted notes, as they can come back. What can't be read may name it: a
/// link too, for nobody follows it.
fn named_in<S: System>(
    graph: &Graph<S>,
    path: &FilePath,
    may_go_on: &dyn Fn() -> Result<(), Why>,
) -> Result<Option<String>, Why> {
    let named = Named::of(path);
    let mut folders = vec![String::new()];
    while let Some(folder) = folders.pop() {
        may_go_on()?;
        for one in graph.inside.list(Path::new(&folder)).map_err(|_| unread(&folder))? {
            let there = if folder.is_empty() { one.name } else { format!("{folder}/{}", one.name) };
            if is_left_out(&there) && !Path::new(&there).starts_with(TRASH) {
                continue;
            }
            match one.kind {
                Kind::Folder => folders.push(there),
                Kind::File if there == path.as_str() => {}
                Kind::File => {
                    may_go_on()?;
                    if says(graph, &there, &named)? {
                        return Ok(Some(there));
                    }
                }
                Kind::Link => return Err(unread(&there)),
                Kind::Other => {}
            }
        }
    }
    Ok(None)
}

fn says<S: System>(graph: &Graph<S>, path: &str, named: &Named) -> Result<bool, Why> {
    let ending = path.rsplit_once('.').map(|(_, ending)| ending.to_ascii_lowercase());
    if ending.is_some_and(|ending| NAME_NOTHING.contains(&&*ending)) {
        return Ok(false);
    }
    let file = graph.inside.open(Path::new(path), READ)?;
    let mut head = [0; HEAD];
    let len = graph.inside.read(&file, 0, &mut head)?;
    let is_wide = head.starts_with(&[0xff, 0xfe]) || head.starts_with(&[0xfe, 0xff]); // UTF-16
    let is_note = [".md", ".markdown", ".org"].iter().any(|note| path.to_ascii_lowercase().ends_with(note));
    if !is_wide && !is_note && head[..len].contains(&0) {
        return Ok(false);
    }
    if is_wide || graph.inside.stat_file(&file)?.len > LARGEST {
        return Err(unread(path));
    }
    let seen = graph.read(Path::new(path))?.ok_or_else(|| unread(path))?;
    let text = seen.holds.unwrap_or_default();
    // in another encoding only plain letters are the same
    if std::str::from_utf8(&text).is_err() && !named.0.iter().all(|name| name.is_ascii()) {
        return Err(unread(path));
    }
    Ok(named.is_in(&text))
}

/// How a file may be named in a text: by its name alone, whatever folder is written before it. One that was cut out of a PDF
/// is named by the number of its highlight.
pub struct Named(Vec<String>);

impl Named {
    pub fn of(path: &FilePath) -> Self {
        let name = path.as_str().rsplit('/').next().unwrap_or_default();
        let is_id = |part: &&str| part.len() == 36 && part.split('-').map(str::len).eq([8, 4, 4, 4, 12]);
        let id = name.split('_').find(is_id).map(|id| folded(id.as_bytes()));
        Named([folded(name.as_bytes()), folded(&decoded(name.as_bytes()))].into_iter().chain(id).collect())
    }

    /// However it is spelled there: with `%` signs or without, in capitals or not. A longer name that ends like it is another.
    pub fn is_in(&self, text: &[u8]) -> bool {
        let goes_on = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-');
        let is_in = |text: String| {
            let is_it = |name: &String| {
                text.match_indices(name.as_str()).any(|(at, _)| !text[..at].chars().next_back().is_some_and(goes_on))
            };
            self.0.iter().any(is_it)
        };
        is_in(folded(text)) || (text.contains(&b'%') && is_in(folded(&decoded(text))))
    }
}

fn folded(text: &[u8]) -> String {
    let text = String::from_utf8_lossy(text).replace("&amp;", "&").replace('\\', "");
    text.nfc().flat_map(char::to_lowercase).collect()
}

fn decoded(text: &[u8]) -> Vec<u8> {
    let digit = |at: usize| text.get(at).and_then(|b| (*b as char).to_digit(16)).map(|d| d as u8);
    let (mut out, mut at) = (Vec::with_capacity(text.len()), 0);
    while at < text.len() {
        match (text[at], digit(at + 1), digit(at + 2)) {
            (b'%', Some(high), Some(low)) => {
                out.push(high * 16 + low);
                at += 3;
            }
            (byte, ..) => {
                out.push(byte);
                at += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn however_it_is_spelled() {
        let id = "64a1b2c3-0001-4c2b-9d5a-000000000001";
        let highlight = format!("assets/a/1_{id}_12.png");
        for (path, text, wanted) in [
            ("assets/a.png", "![](../assets/a.png)", true),
            ("assets/a.png", "![](../assets/A.PNG)", true),
            ("assets/a.png", "a.png", true),
            ("assets/a.png", "![](../assets/ba.png) ![](../assets/b_a.png)", false),
            ("assets/a.png", "![](../assets/ba.png) ![](../assets/a.png)", true),
            ("assets/a.png", "a png", false),
            ("assets/a b.png", "![](../assets/a%20b.png)", true),
            ("assets/a%20b.png", "![](../assets/a%20b.png)", true),
            ("assets/a%20b.png", "![](../assets/a%2520b.png)", true),
            ("assets/a&b.png", "<img src=\"../assets/a&amp;b.png\">", true),
            ("assets/a_b.png", r"![](../assets/a\_b.png)", true),
            ("assets/ž.png", "![](../assets/z\u{30c}.png)", true),
            (&highlight, "{:highlights [{:id #uuid \"64a1b2c3-0001-4c2b-9d5a-000000000001\"}]}", true),
        ] {
            assert_eq!(Named::of(&FilePath::new(path).unwrap()).is_in(text.as_bytes()), wanted, "{path}: {text}");
        }
    }
}
