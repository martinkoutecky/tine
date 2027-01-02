//! Looking (T3, D9, D12): what stands in files, what files there are. Changes nothing.

use crate::FilePath;
use crate::Why;
use crate::graph::{Graph, Seen, Stamp, is_read_through_a_link};
use crate::log::is_missing;
use calls::{Kind, System};
use std::io::Result;
use std::path::Path;

/// One file to look at.
pub(crate) struct Ask {
    pub(crate) path: FilePath,
    /// How it was when it was last read; if it is still so, it is not read again.
    pub(crate) stamp: Option<Stamp>,
    pub(crate) must_read: bool,
    pub(crate) rivals: Vec<Rival>,
}

/// Another path that may lead to the same file, and to which the file then belongs.
pub(crate) struct Rival {
    pub(crate) path: FilePath,
    /// The one asked for has as much right to it: it belongs to the name that the folder lists.
    pub(crate) is_equal: bool,
}

/// The rival to which the file at this path belongs. `None`: it is a file of its own, or none.
pub(crate) fn owner<'r, S: System>(
    graph: &Graph<S>,
    path: &FilePath,
    rivals: &'r [Rival],
) -> Result<Option<&'r FilePath>> {
    for rival in rivals {
        let Some([is_listed, other_is_listed]) = graph.one_file(path.as_str(), rival.path.as_str())? else { continue };
        if !rival.is_equal || other_is_listed || !is_listed && rival.path < *path {
            return Ok(Some(&rival.path));
        }
    }
    Ok(None)
}

pub(crate) enum Sight {
    Unchanged {
        writable: bool,
    },
    Read(Seen),
    /// It is being written.
    Unquiet,
    Cannot(Why),
}

impl Sight {
    pub(crate) fn is_missing(&self) -> bool {
        matches!(self, Sight::Read(Seen { holds: None, .. }))
    }
}

pub(crate) fn look<S: System>(graph: &Graph<S>, ask: &Ask) -> Sight {
    match owner(graph, &ask.path, &ask.rivals) {
        Ok(None) => {}
        Ok(Some(_)) => return Sight::Read(Seen::nothing()),
        Err(e) => return Sight::Cannot(e.into()),
    }
    let path = ask.path.as_ref();
    if !ask.must_read {
        match graph.is_unchanged(path, &ask.stamp) {
            Ok(Some(writable)) => return Sight::Unchanged { writable },
            Ok(None) => {}
            Err(e) => return Sight::Cannot(e.into()),
        }
    }
    match graph.read(path) {
        Ok(Some(seen)) => Sight::Read(seen),
        Ok(None) => Sight::Unquiet,
        Err(e) => Sight::Cannot(e.into()),
    }
}

/// What stands at a path that some notice named.
pub(crate) enum There {
    Nothing,
    File(FilePath),
    /// All files in it and below.
    Folder {
        files: Vec<FilePath>,
        /// The folders below that would not be read.
        closed: Vec<String>,
        /// Something stands there that is no file of the graph: a link, or a name that is no text.
        has_more: bool,
    },
}

impl There {
    pub(crate) fn is_empty(&self) -> bool {
        match self {
            There::Nothing => true,
            There::File(_) => false,
            There::Folder { files, closed, .. } => files.is_empty() && closed.is_empty(),
        }
    }
}

pub(crate) fn explore<S: System>(graph: &Graph<S>, path: &str) -> Result<There> {
    if is_left_out(path) {
        return Ok(There::Nothing);
    }
    if !path.is_empty() {
        match graph.inside.stat(Path::new(path)) {
            Ok(stat) if stat.kind == Kind::Folder => {}
            Ok(stat) if stat.kind == Kind::File => {
                return Ok(FilePath::new(path).map_or(There::Nothing, There::File));
            }
            Ok(stat) if stat.kind == Kind::Link && is_read_through_a_link(Path::new(path)) => {
                return Ok(FilePath::new(path).map_or(There::Nothing, There::File));
            }
            Ok(_) => return Ok(There::Nothing),
            Err(e) if is_missing(&e) => return Ok(There::Nothing),
            Err(e) => return Err(e),
        }
    }
    let (mut files, mut closed, mut has_more) = (vec![], vec![], false);
    let mut folders = vec![path.to_string()];
    while let Some(folder) = folders.pop() {
        let listed = match graph.inside.list(Path::new(&folder)) {
            Ok(listed) => listed,
            Err(e) if folder.is_empty() => return Err(e),
            Err(e) if is_missing(&e) => continue, // gone meanwhile, or no longer a folder
            // It costs only itself (12).
            Err(_) => {
                closed.push(folder);
                continue;
            }
        };
        for one in listed {
            let path = if folder.is_empty() { one.name } else { format!("{folder}/{}", one.name) };
            match one.kind {
                _ if is_left_out(&path) => {}
                Kind::Folder => folders.push(path),
                Kind::File => files.extend(FilePath::new(&path)),
                Kind::Link if is_read_through_a_link(Path::new(&path)) => files.extend(FilePath::new(&path)),
                // Links are not followed: they may lead out of the graph, or round in a circle.
                Kind::Link | Kind::Other => has_more = true,
            }
        }
    }
    files.sort_unstable();
    Ok(There::Folder { files, closed, has_more })
}

/// Not part of the graph: Logseq leaves out the same.
pub(crate) fn is_left_out(path: &str) -> bool {
    let own = ["logseq/bak", "logseq/version-files"].iter().any(|own| Path::new(path).starts_with(own));
    own || path.split('/').any(|part| part.starts_with('.') || part == "node_modules")
}
