//! The graph's trash: what lies there, and the way back (chapter 12). A file comes back as a copy, and leaves the trash when
//! that stands under its name on the medium: after a crash it may be in both places, never in none.

use crate::add::{Copied, Place, Reader};
use crate::drawer::is_mark;
use crate::graph::{Graph, Seen};
use crate::{Errand, FilePath, Held, Hindrance, InTrash, Number, Replaced, TRASH, Was, Why};
use calls::{Kind, Open, System};
use std::io::{Error, ErrorKind};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// `mark-log-count-s5.9__pages_sub_a.md`: the errand that brought it, where the path had its `/`, and the path with `_` for
/// `/` (chapter 12). Without the places its beginning may be gone.
pub(crate) fn name_for(mark: &str, number: Number, path: &FilePath) -> String {
    const LONGEST: usize = 255;
    let path = path.as_str();
    let old = path.replace('/', "_");
    let places: Vec<String> = path.match_indices('/').map(|(at, _)| at.to_string()).collect();
    let whole = format!("{mark}-{number}-s{}__{old}", places.join("."));
    if whole.len() <= LONGEST {
        return whole;
    }
    let begin = format!("{mark}-{number}__");
    let mut from = old.len().saturating_sub(LONGEST - begin.len());
    while !old.is_char_boundary(from) {
        from += 1;
    }
    begin + &old[from..]
}

/// Of a name in the trash: the number of the errand that brought it there, if Tine did, and the path it had.
fn parts_of(name: &str) -> (Option<Number>, Was) {
    let of_tine = || {
        let (begin, was) = name.split_once("__")?;
        let (mark, rest) = begin.split_once('-')?;
        let (number, places) = rest.split_once("-s").map_or((rest, None), |(number, places)| (number, Some(places)));
        let was = places.and_then(|places| path_with(was, places)).map_or_else(|| Was::Like(was.to_owned()), Was::At);
        is_mark(mark).then_some((Some(Number::from_name(number)?), was))
    };
    of_tine().unwrap_or_else(|| (None, Was::Like(name.to_owned()))) // Logseq's own have the path alone
}

fn path_with(old: &str, places: &str) -> Option<FilePath> {
    let mut path = old.to_owned();
    for place in places.split('.').filter(|p| !p.is_empty()) {
        let at: usize = place.parse().ok()?;
        path.get(at..at + 1).filter(|sign| *sign == "_")?;
        path.replace_range(at..at + 1, "/");
    }
    FilePath::new(&path)
}

/// The path of a file in the trash as its name there has it. `None`: it is no name of a file.
pub fn was_of(name: &str) -> Option<Was> {
    let is_empty = |was: &Was| matches!(was, Was::Like(was) if was.is_empty());
    Some(parts_of(name).1)
        .filter(|was| !is_empty(was) && !name.contains(std::path::is_separator) && !name.starts_with('.'))
}

/// Another device's file may have the same number; then this one waits a little with it.
pub(crate) fn number_of(name: &str) -> Option<Number> {
    parts_of(name).0
}

pub(crate) fn list<S: System>(graph: &Graph<S>, owed: &[Number]) -> Result<Vec<InTrash>, Why> {
    let folder = Path::new(TRASH);
    let listed = match graph.inside.list(folder) {
        Err(e) if e.kind() == ErrorKind::NotFound => vec![],
        listed => listed?,
    };
    let now = graph.inside.now();
    let mut all = vec![];
    for listed in listed.into_iter().filter(|l| l.kind == Kind::File && !l.name.starts_with('.')) {
        let (number, was) = parts_of(&listed.name);
        if number.is_some_and(|n| owed.contains(&n)) {
            continue;
        }
        let stat = match graph.inside.stat(&folder.join(&listed.name)) {
            Err(e) if e.kind() == ErrorKind::NotFound => continue, // somebody has emptied the trash meanwhile
            stat => stat?,
        };
        let age = now.duration_since(stat.modified).unwrap_or(Duration::ZERO);
        let is_ours = listed.name.strip_prefix(&graph.mark).is_some_and(|rest| rest.starts_with('-'));
        all.push(InTrash { was, len: stat.len, age, ours: number.filter(|_| is_ours), name: listed.name });
    }
    Ok(all)
}

pub(crate) fn put_back<S: System>(
    graph: &Graph<S>,
    number: Number,
    name: &str,
    to: &FilePath,
    owed: &[Number],
    may_go_on: &dyn Fn() -> Result<(), Why>,
) -> Result<FilePath, Why> {
    may_go_on()?;
    if was_of(name).is_none() {
        return Err(Error::from(ErrorKind::InvalidFilename).into());
    }
    if number_of(name).is_some_and(|n| owed.contains(&n)) {
        return Err(Why { kind: Hindrance::Failed, detail: "it is just being deleted".into() });
    }
    let from = Path::new(TRASH).join(name);
    let file = graph.inside.open(&from, Open::default())?;
    let (folder, last) = to.as_str().rsplit_once('/').unwrap_or(("", to.as_str()));
    let place = Place::find(graph, number, folder, None)?;
    let back = place.take(last, &mut Reader { files: &graph.inside, file, at: 0 }, may_go_on)?;
    drop(graph.inside.remove(&from)); // else it is in both places
    Ok(back)
}

/// Other files than pages get older texts, each of them whole or not at all; what stood there goes to the trash first.
pub(crate) fn replace<S: System>(
    graph: &Graph<S>,
    number: Number,
    files: &[(FilePath, Arc<[u8]>)],
    may_go_on: &dyn Fn() -> Result<(), Why>,
) -> Replaced {
    let mut replaced = Replaced::default();
    for (path, text) in files {
        match replace_one(graph, number, path, text, may_go_on) {
            Ok(Some(from)) => replaced.changes.push(Errand { path: path.clone(), from, to: Some(text.clone()) }),
            Ok(None) => {}
            Err(why) => replaced.failed.push((path.clone(), why)),
        }
    }
    replaced
}

/// What it held before. `None`: it holds this already.
fn replace_one<S: System>(
    graph: &Graph<S>,
    number: Number,
    path: &FilePath,
    text: &[u8],
    may_go_on: &dyn Fn() -> Result<(), Why>,
) -> Result<Option<Held>, Why> {
    may_go_on()?;
    graph.may_change(path.as_ref())?;
    let Some(Seen { holds: there, .. }) = graph.read(path.as_ref())? else {
        return Err(Why { kind: Hindrance::Failed, detail: "another program is writing it".into() });
    };
    if there.as_deref() == Some(text) {
        return Ok(None);
    }
    let trash = Place::find(graph, number, TRASH, None)?;
    let copied = match &there {
        None => None,
        Some(there) => {
            let name = name_for(&graph.mark, number, path);
            Some(Copied { text: there, name: trash.take_there(&name, &mut &there[..], may_go_on)?, trash: &trash })
        }
    };
    let (folder, last) = path.as_str().rsplit_once('/').unwrap_or(("", path.as_str()));
    Place::find(graph, number, folder, None)?.put_over(graph, number, last, text, copied, may_go_on)?;
    Ok(Some(there))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_read_back() {
        let number = Number { log: 3, count: 12 };
        for path in
            ["pages/a.md", "pages/sub/a_b.md", "100%.md", "my_pages/a__b/c.md", "pages/%2F.md", "pages/čaj/日記.md"]
        {
            let name = name_for("bgxeqe", number, &FilePath::new(path).unwrap());
            assert!(name.ends_with(&format!("__{}", path.replace('/', "_"))), "{name}");
            assert_eq!(parts_of(&name), (Some(number), Was::At(FilePath::new(path).unwrap())), "{name}");
        }
        for letter in ["x", "日"] {
            for len in 200 / letter.len()..252 / letter.len() {
                let path = FilePath::new(&format!("pages/s/{}.md", letter.repeat(len))).unwrap();
                let name = name_for("bgxeqe", number, &path);
                assert!(name.len() <= 255);
                match parts_of(&name).1 {
                    Was::At(was) => assert_eq!(was, path),
                    Was::Like(was) => assert!(path.as_str().replace('/', "_").ends_with(&was)),
                }
            }
        }
        for name in ["bgxeqe-3-12-s4__pages_a.md", "bgxeqe-3-12-s99__pages_a.md", "bgxeqe-3-12-sx__pages_a.md"] {
            assert_eq!(parts_of(name), (Some(number), Was::Like("pages_a.md".into())), "{name}");
        }
        assert!(matches!(parts_of("bgxeqe-3-12-s2__.._a.md").1, Was::Like(_)));
    }

    #[test]
    fn names_in_the_trash() {
        let number = Some(Number { log: 3, count: 12 });
        let cases = [
            ("bgxeqe-3-12__pages_a.md", (number, "pages_a.md")),
            ("bgxeqe-3-12__pages_a__b.md", (number, "pages_a__b.md")),
            ("4bxj5v-3-12__pages_a.md", (number, "pages_a.md")),
            ("pages_a.md", (None, "pages_a.md")),
            ("pages_my-3-1__x.md", (None, "pages_my-3-1__x.md")),
            ("assets_bgxeqe__x.png", (None, "assets_bgxeqe__x.png")),
        ];
        for (name, parts) in cases {
            let (number, was) = parts;
            assert_eq!(parts_of(name), (number, Was::Like(was.to_owned())), "{name}");
        }
    }
}
