//! A website in a folder (chapter 15). It is written whole beside the old one and then takes its place, so at every moment the old
//! or the new one is there. Only a folder that is empty or was written here is replaced: a file in it lists what is ours. Single
//! files at its top that aren't (`CNAME`, `.nojekyll`) move into the new one.
use calls::{Files, Kind, Make, Open, Rename, read_all, write_all};
use std::collections::BTreeSet;
use std::io::{Error, ErrorKind, Read, Result};
use std::path::{Path, PathBuf};

/// In each site and each part of one: what was written there, one way in a line, each noted before its file is made.
const LIST: &str = ".tine-site";
const HEAD: &str = "A website written by Tine. These files are replaced when it is written again:";
/// What systems put into every folder that is looked at.
const LITTER: [&str; 4] = [".DS_Store", "Thumbs.db", "desktop.ini", ".directory"];
const QUERIES: &str = "published-queries";

/// Why no site is written there. What was there is as before, but for `OldStays`.
#[derive(Debug)]
pub enum NoSite {
    /// It would be in a graph, its attachments or Tine's own folder.
    InAGraph,
    /// This is in the folder and not ours; nothing: the folder is no folder.
    NotOurs(Option<String>),
    /// Another one is being written there.
    Busy,
    Cannot(Error),
    /// The new site stands; what is left of the old one lies in this folder, with pages that may have been taken back.
    OldStays(String),
}

impl From<Error> for NoSite {
    fn from(error: Error) -> Self {
        NoSite::Cannot(error)
    }
}

/// One that is being written. Dropped before `finish`, it leaves nothing.
pub(crate) struct Site<S: Files> {
    /// Held open: a link put in its way leads nowhere else.
    above: S,
    name: PathBuf,
    part: PathBuf,
    /// Open and locked as long as it is written. Given up just before the folder is renamed: Windows renames none in which
    /// something is open.
    list: Option<S::File>,
    listed: u64,
    ways: BTreeSet<String>,
    folders: BTreeSet<PathBuf>,
    is_done: bool,
}

const READ: Open = Open { write: false, make: Make::No, empty: false, follow: false };

impl<S: Files> Site<S> {
    /// In the folder `name` of `above`, whose caller has made sure that one may write there.
    pub(crate) fn begin(above: S, name: &str) -> std::result::Result<Self, NoSite> {
        let is_name = Path::new(name).file_name() == Some(name.as_ref()) && !name.contains(['/', '\\', '\n']);
        if !is_name {
            return Err(Error::from(ErrorKind::InvalidInput).into());
        }
        let (name, part) = (PathBuf::from(name), PathBuf::from(format!(".{name}.tine-part")));
        put_back(&above, &name)?;
        is_ours(&above, &name)?;
        match clear(&above, &part) {
            Err(NoSite::NotOurs(what)) => {
                let what = what.unwrap_or_default();
                return Err(NoSite::NotOurs(Some(part.join(what).to_string_lossy().into_owned())));
            }
            cleared => cleared?,
        }
        match above.make_folder(&part) {
            Err(e) if e.kind() == ErrorKind::AlreadyExists => return Err(NoSite::Busy),
            made => made?,
        }
        let how = Open { write: true, make: Make::New, empty: false, follow: false };
        let list = match above.open(&part.join(LIST), how) {
            Err(e) => {
                let _ = above.remove_folder(&part);
                return Err(e.into());
            }
            Ok(list) => list,
        };
        let mut site = Site {
            above,
            name,
            part,
            list: Some(list),
            listed: 0,
            ways: BTreeSet::new(),
            folders: BTreeSet::new(),
            is_done: false,
        };
        // a drive that has no locks writes without one
        match site.list.as_ref().map(|list| site.above.lock(list, false)) {
            Some(Err(e)) if e.kind() == ErrorKind::WouldBlock => return Err(NoSite::Busy),
            _ => site.note(HEAD)?,
        }
        Ok(site)
    }

    fn note(&mut self, line: &str) -> Result<()> {
        let line = format!("{line}\n");
        let list = self.list.as_ref().ok_or(ErrorKind::NotFound)?;
        write_all(&self.above, list, self.listed, line.as_bytes())?;
        self.listed += line.len() as u64;
        Ok(())
    }

    /// `way`: from the top of the site, with slashes; each once.
    pub(crate) fn put(&mut self, way: &str, from: &mut dyn Read) -> Result<()> {
        if !is_way(way) || way == LIST || !self.ways.insert(way.to_owned()) {
            return Err(Error::new(ErrorKind::InvalidInput, way.to_owned()));
        }
        self.note(way)?;
        let above = |path: &Path| path.parent().filter(|p| !p.as_os_str().is_empty()).map(Path::to_owned);
        let mut folders: Vec<PathBuf> = std::iter::successors(above(Path::new(way)), |path| above(path)).collect();
        while let Some(folder) = folders.pop() {
            if !self.folders.contains(&folder) {
                self.above.make_folder(&self.part.join(&folder))?;
                self.folders.insert(folder);
            }
        }
        let how = Open { write: true, make: Make::New, empty: false, follow: false };
        let file = self.above.open(&self.part.join(way), how)?;
        let (mut piece, mut at) = (vec![0; 256 * 1024], 0);
        loop {
            let n = match from.read(&mut piece) {
                Ok(0) => return Ok(()),
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                read => read?,
            };
            write_all(&self.above, &file, at, &piece[..n])?;
            at += n as u64;
        }
    }

    /// All of it is on the medium. That takes a while, so whoever has to look at something last does it behind this.
    pub(crate) fn flush(&self) -> Result<()> {
        for way in &self.ways {
            self.above.flush(&self.above.open(&self.part.join(way), Open { write: true, ..READ })?)?;
        }
        self.list.as_ref().map_or(Ok(()), |list| self.above.flush(list))?;
        for folder in &self.folders {
            self.above.flush_folder(&self.part.join(folder))?;
        }
        self.above.flush_folder(&self.part)
    }

    /// It takes the place of the old one, which goes.
    pub(crate) fn finish(mut self) -> std::result::Result<(), NoSite> {
        self.flush()?;
        // something may have been put there while this one was written
        let theirs = if is_ours(&self.above, &self.name)? { contents(&self.above, &self.name)?.theirs } else { vec![] };
        let needs = |file: &&PathBuf| self.folders.contains(*file) || self.ways.contains(&*file.to_string_lossy());
        if let Some(file) = theirs.iter().find(needs) {
            return Err(NoSite::NotOurs(Some(file.to_string_lossy().into_owned())));
        }
        self.list = None;
        if kind(&self.above, &self.name)?.is_some() {
            self.exchange()?;
        } else {
            // a folder takes the place of nothing but an empty one
            self.above.rename(&self.part, &self.name, Rename::Over)?;
        }
        self.is_done = true;
        self.above.flush_folder(Path::new(""))?;
        // the next time it is tried again
        let stays = |_| NoSite::OldStays(self.part.to_string_lossy().into_owned());
        // moved, not copied: whoever writes into one meanwhile loses nothing
        for file in &theirs {
            move_over(&self.above, &self.part.join(file), &self.name.join(file)).map_err(|e| stays(e.into()))?;
        }
        if !theirs.is_empty() {
            self.above.flush_folder(&self.name).map_err(|e| stays(e.into()))?;
        }
        clear(&self.above, &self.part).map_err(stays)
    }

    fn exchange(&self) -> Result<()> {
        match self.above.rename(&self.part, &self.name, Rename::Swap) {
            // this drive can't do it at once: `put_back` mends what a fall in between leaves
            Err(e) if calls::is_unknown(&e) => {
                let old = old(&self.name);
                self.above.rename(&self.name, &old, Rename::Over)?;
                if let Err(e) = self.above.rename(&self.part, &self.name, Rename::Over) {
                    self.above.rename(&old, &self.name, Rename::Over)?;
                    return Err(e);
                }
                self.above.rename(&old, &self.part, Rename::Over)
            }
            swapped => swapped,
        }
    }
}

impl<S: Files> Drop for Site<S> {
    fn drop(&mut self) {
        if !self.is_done {
            self.list = None;
            let _ = clear(&self.above, &self.part);
        }
    }
}

/// Never onto something else.
fn move_over<S: Files>(files: &S, from: &Path, to: &Path) -> Result<()> {
    match files.rename(from, to, Rename::IfFree) {
        Err(e) if calls::is_unknown(&e) && kind(files, to)?.is_none() => files.rename(from, to, Rename::Over),
        moved => moved,
    }
}

fn old(name: &Path) -> PathBuf {
    format!(".{}.tine-old", name.display()).into()
}

/// The old site, if a fall has left it under its other name.
fn put_back<S: Files>(above: &S, name: &Path) -> std::result::Result<(), NoSite> {
    let old = old(name);
    match (kind(above, &old)?, kind(above, name)?) {
        (None, _) => Ok(()),
        (Some(_), None) => Ok(above.rename(&old, name, Rename::Over)?),
        (Some(_), Some(_)) => clear(above, &old),
    }
}

fn kind<S: Files>(files: &S, path: &Path) -> Result<Option<Kind>> {
    match files.stat(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        stat => Ok(Some(stat?.kind)),
    }
}

/// So that no list, whoever wrote it, leads out of the folder.
fn is_way(way: &str) -> bool {
    !way.contains(['\\', '\n', '\r', '\0']) && way.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

/// As the list has it, whatever this system puts between folders.
fn with_slashes(way: &Path) -> String {
    way.iter().map(|part| part.to_string_lossy()).collect::<Vec<_>>().join("/")
}

/// What its list says. `None`: it has none, so nothing in it is ours.
pub(crate) fn listed<S: Files>(files: &S, folder: &Path) -> Result<Option<BTreeSet<String>>> {
    let list = match files.open(&folder.join(LIST), READ) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        list => read_all(files, &list?)?,
    };
    let list = String::from_utf8_lossy(&list);
    // a fall may have cut it short
    let ways = list.strip_prefix(HEAD).or_else(|| HEAD.starts_with(&*list).then_some(""));
    Ok(ways.map(|ways| ways.lines().filter(|way| is_way(way)).map(str::to_owned).collect()))
}

/// What is in the folder of a site.
struct Contents {
    found: Vec<PathBuf>,
    /// The deepest last.
    folders: Vec<PathBuf>,
    /// Single files at its top that aren't listed: he who owns the site, or its host, has put them there.
    theirs: Vec<PathBuf>,
}

/// `NotOurs`: something else that isn't listed, or no site at all.
fn contents<S: Files>(files: &S, folder: &Path) -> std::result::Result<Contents, NoSite> {
    let listed = listed(files, folder)?;
    let has_list = listed.is_some();
    let ours = listed.unwrap_or_default();
    let (mut found, mut folders, mut theirs) = (vec![], vec![PathBuf::new()], vec![]);
    let mut at = 0;
    while let Some(here) = folders.get(at).cloned() {
        for one in files.list(&folder.join(&here))? {
            let way = here.join(&one.name);
            let said = with_slashes(&way);
            let is_known = match one.kind {
                Kind::File => ours.contains(&said) || said == LIST && has_list || LITTER.contains(&&*one.name),
                Kind::Folder => {
                    let within = format!("{said}/");
                    ours.range(within.clone()..).next().is_some_and(|way| way.starts_with(&within))
                }
                _ => false,
            };
            match one.kind {
                Kind::File if !is_known && has_list && at == 0 => theirs.push(way),
                _ if !is_known => return Err(NoSite::NotOurs(Some(said))),
                Kind::Folder => folders.push(way),
                _ => found.push(way),
            }
        }
        at += 1;
    }
    Ok(Contents { found, folders, theirs })
}

/// May this be replaced? `false`: nothing is there.
fn is_ours<S: Files>(files: &S, folder: &Path) -> std::result::Result<bool, NoSite> {
    match kind(files, folder)? {
        None => Ok(false),
        Some(Kind::Folder) => contents(files, folder).map(|_| true),
        Some(_) => Err(NoSite::NotOurs(None)),
    }
}

/// Takes away a site or a part of one, if nothing else is in it, not even a file at its top. Its list goes last, so that it can be gone on with.
fn clear<S: Files>(files: &S, folder: &Path) -> std::result::Result<(), NoSite> {
    if !is_ours(files, folder)? {
        return Ok(());
    }
    let list = folder.join(LIST);
    if let Ok(list) = files.open(&list, Open { write: true, ..READ }) {
        match files.lock(&list, false) {
            Err(e) if e.kind() == ErrorKind::WouldBlock => return Err(NoSite::Busy),
            _ => {}
        }
    }
    let Contents { found, folders, theirs } = contents(files, folder)?;
    if let Some(file) = theirs.first() {
        return Err(NoSite::NotOurs(Some(file.to_string_lossy().into_owned())));
    }
    for file in found.iter().filter(|file| *file != Path::new(LIST)) {
        files.remove(&folder.join(file))?;
    }
    for one in folders.iter().skip(1).rev() {
        files.remove_folder(&folder.join(one))?;
    }
    if kind(files, &list)?.is_some() {
        files.remove(&list)?;
    }
    Ok(files.remove_folder(folder)?)
}

/// Of a query: in the graph's own folder for them and nowhere else. Nothing in it counts as a page.
pub(crate) fn in_graph<S: Files>(system: &S, graph: &Path, name: &str) -> std::result::Result<Site<S>, NoSite> {
    let graph = system.inside(graph)?;
    let folder = Path::new(QUERIES);
    match kind(&graph, folder)? {
        None => graph.make_folder(folder)?,
        Some(Kind::Folder) => {}
        Some(_) => return Err(NoSite::NotOurs(None)),
    }
    Site::begin(graph.inside(folder)?, name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::Machine;
    use conformance::system::symlink;
    use std::fs;

    fn folder(name: &str) -> PathBuf {
        let all = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-site");
        let folder = all.join(format!("{name}-{}", crate::outside::new_id()));
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn begin(above: &Path) -> std::result::Result<Site<Machine>, NoSite> {
        Site::begin(Machine::default().inside(above).unwrap(), "site")
    }

    fn write(above: &Path, files: &[(&str, &str)]) -> std::result::Result<(), NoSite> {
        let mut site = begin(above)?;
        for (way, text) in files {
            site.put(way, &mut text.as_bytes())?;
        }
        site.finish()
    }

    /// All names, also hidden ones, but for the list.
    fn names(folder: &Path) -> Vec<String> {
        let mut names = vec![];
        for one in fs::read_dir(folder).unwrap().map(|one| one.unwrap()) {
            let name = one.file_name().into_string().unwrap();
            if one.path().is_dir() {
                names.extend(super::tests::names(&one.path()).into_iter().map(|below| format!("{name}/{below}")));
            } else if name != LIST {
                names.push(name);
            }
        }
        names.sort();
        names
    }

    fn is_not_ours(result: std::result::Result<(), NoSite>, what: &str) {
        assert!(matches!(&result, Err(NoSite::NotOurs(Some(found))) if found == what), "{result:?}");
    }

    #[test]
    fn a_new_one_takes_the_place_of_the_old_one_whole() {
        let above = folder("new");
        write(&above, &[("index.html", "1"), ("pages/a.html", "a"), ("assets/x/y.png", "y")]).unwrap();
        assert_eq!(names(&above), ["site/assets/x/y.png", "site/index.html", "site/pages/a.html"]);
        fs::write(above.join("site/.DS_Store"), "").unwrap();
        write(&above, &[("index.html", "2"), ("pages/b.html", "b")]).unwrap();
        assert_eq!(names(&above), ["site/index.html", "site/pages/b.html"]);
        assert_eq!(fs::read_to_string(above.join("site/index.html")).unwrap(), "2");
    }

    #[test]
    fn one_given_up_leaves_the_old_one_and_nothing_else() {
        struct Breaks;
        impl Read for Breaks {
            fn read(&mut self, _: &mut [u8]) -> Result<usize> {
                Err(ErrorKind::StorageFull.into())
            }
        }
        let above = folder("given-up");
        write(&above, &[("index.html", "1")]).unwrap();
        let mut site = begin(&above).unwrap();
        site.put("pages/a.html", &mut "a".as_bytes()).unwrap();
        assert!(site.put("pages/b.html", &mut Breaks).is_err());
        assert!(matches!(begin(&above), Err(NoSite::Busy)), "only one at a time");
        drop(site);
        assert_eq!(names(&above), ["site/index.html"]);
        assert_eq!(fs::read_to_string(above.join("site/index.html")).unwrap(), "1");
    }

    #[test]
    fn what_isnt_ours_is_never_touched() {
        let above = folder("foreign");
        fs::create_dir(above.join("site")).unwrap();
        fs::write(above.join("site/thesis.md"), "mine").unwrap();
        is_not_ours(write(&above, &[("index.html", "1")]), "thesis.md");
        assert_eq!(names(&above), ["site/thesis.md"]);

        let above = folder("added");
        write(&above, &[("index.html", "1")]).unwrap();
        fs::create_dir(above.join("site/mine")).unwrap();
        is_not_ours(write(&above, &[("index.html", "2")]), "mine");
        assert_eq!(fs::read_to_string(above.join("site/index.html")).unwrap(), "1");

        let above = folder("late");
        write(&above, &[("index.html", "1")]).unwrap();
        let site = begin(&above).unwrap();
        fs::create_dir(above.join("site/late")).unwrap();
        is_not_ours(site.finish(), "late");
        assert_eq!(names(&above), ["site/index.html"]);

        let above = folder("link");
        let elsewhere = folder("elsewhere");
        symlink(&elsewhere, above.join("site")).unwrap();
        assert!(matches!(write(&above, &[("index.html", "1")]), Err(NoSite::NotOurs(None))));
        assert_eq!(names(&elsewhere), Vec::<String>::new());
    }

    #[test]
    fn what_he_or_his_host_put_at_the_top_stays() {
        let above = folder("theirs");
        write(&above, &[("index.html", "1"), ("old.html", "1")]).unwrap();
        fs::write(above.join("site/CNAME"), "notes.example").unwrap();
        fs::write(above.join("site/.nojekyll"), "").unwrap();
        let site = begin(&above).unwrap();
        fs::write(above.join("site/late.txt"), "mine").unwrap();
        drop(site);
        for text in ["2", "3"] {
            write(&above, &[("index.html", text), ("pages/a.html", "a")]).unwrap();
            assert_eq!(
                names(&above),
                [".nojekyll", "CNAME", "index.html", "late.txt", "pages/a.html"].map(|n| format!("site/{n}"))
            );
            assert_eq!(fs::read_to_string(above.join("site/index.html")).unwrap(), text);
        }
        let listed = listed(&Machine::default().inside(&above).unwrap(), Path::new("site")).unwrap().unwrap();
        assert_eq!(listed.into_iter().collect::<Vec<_>>(), ["index.html", "pages/a.html"], "they are not ours");
        // the site needs the name itself, for a file or for a folder
        is_not_ours(write(&above, &[("index.html", "4"), ("CNAME", "4")]), "CNAME");
        is_not_ours(write(&above, &[("index.html", "4"), ("late.txt/a", "4")]), "late.txt");
        assert_eq!(fs::read_to_string(above.join("site/CNAME")).unwrap(), "notes.example");
        assert_eq!(fs::read_to_string(above.join("site/index.html")).unwrap(), "3");
    }

    /// The new one stands, but he has to know that pages he has taken back still lie there.
    #[test]
    fn an_old_one_that_cant_be_taken_away_is_told() {
        use conformance::system::set_mode;
        let above = folder("stays");
        write(&above, &[("index.html", "1"), ("pages/a.html", "a")]).unwrap();
        let may = |folder: &str, mode| set_mode(above.join(folder), mode).unwrap();
        may("site/pages", 0o555);
        let told = write(&above, &[("index.html", "2")]);
        may(".site.tine-part/pages", 0o755);
        assert!(format!("{told:?}").contains("OldStays"), "{told:?}");
        assert_eq!(fs::read_to_string(above.join("site/index.html")).unwrap(), "2");
    }

    /// A list that somebody has written can't make us remove what lies elsewhere.
    #[test]
    fn no_list_leads_out_of_the_folder() {
        let above = folder("list");
        fs::write(above.join("mine.txt"), "mine").unwrap();
        fs::create_dir(above.join("site")).unwrap();
        fs::write(above.join("site").join(LIST), format!("{HEAD}\n../mine.txt\n/etc/passwd\n")).unwrap();
        write(&above, &[("index.html", "1")]).unwrap();
        assert_eq!(names(&above), ["mine.txt", "site/index.html"]);
        let mut site = begin(&above).unwrap();
        for way in ["../a", "/a", "a//b", "", ".", "a/../b", LIST] {
            assert!(site.put(way, &mut "".as_bytes()).is_err(), "{way}");
        }
    }

    /// As a fall at each step leaves it, and a drive that can't exchange two folders.
    #[test]
    fn it_goes_on_behind_a_fall() {
        let above = folder("fall");
        write(&above, &[("index.html", "1"), ("pages/a.html", "a")]).unwrap();
        for list in ["", "A web", &format!("{HEAD}\n"), &format!("{HEAD}\npages/b.html\npag")] {
            let part = above.join(".site.tine-part");
            fs::create_dir_all(part.join("pages")).unwrap();
            fs::write(part.join(LIST), list).unwrap();
            if list.contains("b.html") {
                fs::write(part.join("pages/b.html"), "half").unwrap();
            } else {
                fs::remove_dir(part.join("pages")).unwrap();
            }
            write(&above, &[("index.html", "2")]).unwrap();
            assert_eq!(names(&above), ["site/index.html"], "{list:?}");
        }
        fs::rename(above.join("site"), above.join(".site.tine-old")).unwrap();
        drop(begin(&above).unwrap());
        assert_eq!(names(&above), ["site/index.html"]);
    }

    #[test]
    fn a_query_has_its_site_in_the_graph_and_nowhere_else() {
        let (graph, elsewhere) = (folder("graph"), folder("elsewhere"));
        let system = Machine::default();
        for name in ["", "..", "a/b", "../pages"] {
            assert!(in_graph(&system, &graph, name).is_err(), "{name}");
        }
        let mut site = in_graph(&system, &graph, "q").unwrap();
        site.put("index.html", &mut "1".as_bytes()).unwrap();
        site.finish().unwrap();
        assert_eq!(names(&graph), ["published-queries/q/index.html"]);
        let graph = folder("graph");
        symlink(&elsewhere, graph.join(QUERIES)).unwrap();
        assert!(in_graph(&system, &graph, "q").is_err());
        assert_eq!(names(&elsewhere), Vec::<String>::new());
    }
}
