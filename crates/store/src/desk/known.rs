//! The files that are known, by their paths; and which paths may lead to one file. Drives differ in what is one name to
//! them: some ignore capitals, or how accents are composed. There a file belongs to one of its paths, and at the others
//! there is nothing (M6). That is the path whose text we hold or owe, however the folder may spell it; so a page is not
//! gone when another program changes its capitals, nor when the drive has a spelling of its own for what we make.

use super::File;
use crate::FilePath;
use crate::eyes::Rival;
use std::collections::BTreeMap;
use std::ops::Index;
use unicode_normalization::UnicodeNormalization;

/// A page of which the past is asked. What stood in its place under another spelling is its past as well, as other programs
/// change capitals; but not that of the files which stand beside it.
#[derive(Clone, Debug)]
pub(crate) struct Whose {
    pub(crate) page: FilePath,
    pub(crate) beside: Vec<FilePath>,
}

#[derive(Default)]
pub(super) struct Files {
    files: BTreeMap<FilePath, File>,
    /// Those that may be one file to some drive.
    alike: BTreeMap<String, Vec<FilePath>>,
}

/// Only says which names are worth asking the drive about; whether two are one file is the drive's to say, and whether they
/// are one page the directory's (P6). So it may be too wide, never too narrow.
pub(crate) fn loosely(path: &FilePath) -> String {
    path.as_str().nfd().collect::<String>().to_uppercase().to_lowercase()
}

impl Files {
    pub(super) fn get(&self, path: &FilePath) -> Option<&File> {
        self.files.get(path)
    }

    pub(super) fn get_mut(&mut self, path: &FilePath) -> Option<&mut File> {
        self.files.get_mut(path)
    }

    /// From now on it is known.
    pub(super) fn of(&mut self, path: &FilePath) -> &mut File {
        self.files.entry(path.clone()).or_insert_with(|| {
            self.alike.entry(loosely(path)).or_default().push(path.clone());
            File::default()
        })
    }

    pub(super) fn paths(&self) -> impl Iterator<Item = &FilePath> {
        self.files.keys()
    }

    /// The other paths that may lead to the same file.
    pub(super) fn twins(&self, path: &FilePath) -> impl Iterator<Item = &FilePath> {
        let alike = self.alike.get(&loosely(path)).into_iter().flatten();
        alike.filter(move |other| *other != path)
    }

    /// Under which spelling the page of this path has its text now, if it was only spelled anew.
    pub(super) fn heir<'a>(&'a self, path: &'a FilePath) -> &'a FilePath {
        if self.has_text(path) { path } else { self.twins(path).find(|other| self.has_text(other)).unwrap_or(path) }
    }

    /// Whose texts of before are this page's.
    pub(super) fn whose(&self, page: &FilePath) -> Whose {
        let beside = self.twins(page).filter(|other| self.files[*other].stands()).cloned().collect();
        Whose { page: page.clone(), beside }
    }

    /// If no other spelling of it has a file, whatever was there under one goes along.
    pub(super) fn moves_alone(&self, from: &FilePath, to: &FilePath) -> bool {
        self.twins(from).all(|other| other == to || !self.files[other].stands())
    }

    fn has_text(&self, path: &FilePath) -> bool {
        self.files.get(path).is_some_and(File::has_text)
    }

    /// Those to which the file at this path belongs rather than to it, if they lead to the same one.
    pub(super) fn rivals(&self, path: &FilePath) -> Vec<Rival> {
        let is_equal = self.has_text(path);
        let rivals = self.twins(path).filter(|other| self.has_text(other));
        rivals.map(|other| Rival { path: other.clone(), is_equal }).collect()
    }
}

impl Index<&FilePath> for Files {
    type Output = File;

    fn index(&self, path: &FilePath) -> &File {
        &self.files[path]
    }
}
