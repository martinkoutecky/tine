//! One commit of the whole folder as it stands (chapter 14), the same as `git add -A . && git commit` there, but for what
//! that would do wrong: nothing prepared is lost, nothing of the repository's is run, and no bytes are recorded that differ
//! from the file's. What can't be recorded so is refused with its reason.
//!
//! The order is what makes it safe to be cut off: objects, Git's list, the branch. In between, the files are prepared for
//! the next commit, as after `git add`; the note says that it was Tine who prepared them, and whose the lock is.
use super::keeper::Rules;
use super::{History, IndexEntry, Repository, listed};
use authority::Files;
use git2::{
    AttrCheckFlags, AttrValue, Error, ErrorCode, Index, ObjectType, Oid, RepositoryInitOptions, RepositoryState,
    Status, StatusOptions,
};
use serde::Serialize;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use store::outside::Own;
use store::outside::git_files::{self, Objects, Seen};
use ts_rs::TS;

pub(super) const AUTOSAVE: &str = "Tine: autosave";
const INITIAL: &str = "Tine: initial graph";
/// The commits that were being made; the last may be the one that stands.
const NOTE: &str = "git-commits";

/// Why there is no commit. With the file, the lock, the hook, or what the system says.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "GitStop")]
pub enum Stop {
    NoRepository,
    /// It belongs to another user of the system.
    Untrusted,
    /// Not the one that the history was turned on for.
    Other(String),
    NoBranch,
    Unfinished,
    Signed,
    Hook(String),
    NoList,
    NotLaidOut(String),
    Prepared(String),
    Filter(String),
    LineEnds(String),
    Busy(String),
    Changed,
    Unsaved,
    /// The drive.
    Full,
    Failed(String),
}

/// As the system's words for it stand in what the library says.
fn no_space() -> String {
    let said = io::Error::from_raw_os_error(if cfg!(windows) { 112 } else { 28 });
    said.to_string().split(" (os error").next().unwrap_or_default().to_owned()
}

impl From<Error> for Stop {
    fn from(e: Error) -> Self {
        match e.code() {
            ErrorCode::Owner => Self::Untrusted,
            ErrorCode::Modified => Self::Changed,
            _ if e.message().contains(&no_space()) => Self::Full,
            _ => Self::Failed(e.message().into()),
        }
    }
}

impl From<io::Error> for Stop {
    fn from(e: io::Error) -> Self {
        if e.kind() == io::ErrorKind::StorageFull { Self::Full } else { Self::Failed(e.to_string()) }
    }
}

pub(super) type Attempt<T> = Result<T, Stop>;

/// What a commit is to hold.
pub(super) enum Of<'a> {
    /// All of the folder, but these files as an act over several files found them.
    Folder(&'a Files),
    /// Nothing else than that it left these behind.
    Act(&'a str, &'a Files),
}

impl History {
    /// The repository at the graph's folder or above it. One that is told to ignore the graph is none of its.
    pub(super) fn around(graph: &Path) -> Attempt<Self> {
        let history = Self::open(graph)?;
        let prefix = history.prefix()?;
        if !prefix.is_empty() && history.repository.status_should_ignore(&history.graph)? {
            let list = history.repository.index().map_err(|_| Stop::NoList)?;
            if !list.iter().any(|entry| entry.path.starts_with(prefix.as_bytes())) {
                return Err(Stop::NoRepository);
            }
        }
        Ok(history)
    }

    /// A new one in the graph's own folder.
    pub(super) fn begin_at(graph: &Path) -> Attempt<()> {
        match Self::around(graph) {
            Err(Stop::NoRepository) => {}
            Err(why) => return Err(why),
            Ok(_) => return Err(Stop::Changed),
        }
        let mut how = RepositoryInitOptions::new();
        how.no_reinit(true).mkpath(false).external_template(false);
        let settings = git2::Config::open_default()?;
        how.initial_head(&settings.get_string("init.defaultbranch").unwrap_or_else(|_| "main".into()))?;
        Repository::init_opts(graph, &how)?;
        Ok(())
    }

    pub(super) fn top(&self) -> Attempt<PathBuf> {
        Ok(self.repository.workdir().ok_or(Stop::NoRepository)?.canonicalize()?)
    }

    pub(super) fn is_the_graphs(&self) -> bool {
        self.graph.as_os_str().is_empty()
    }

    /// The way from the repository's folder into the graph, as Git writes it: `notes/`.
    fn prefix(&self) -> Attempt<String> {
        let parts = self.graph.iter().map(|part| part.to_str());
        let parts =
            parts.collect::<Option<Vec<_>>>().ok_or_else(|| Stop::Failed("the folder's name is no text".into()))?;
        Ok(parts.into_iter().map(|part| format!("{part}/")).collect())
    }

    /// The branch, and the commit it stands on; `None`: there is none yet. In the middle of a rebase there is no branch
    /// either, but what is to be done then is another thing.
    pub(super) fn tip(&self) -> Attempt<(String, Option<Oid>)> {
        if self.repository.state() != RepositoryState::Clean {
            return Err(Stop::Unfinished);
        }
        let head = self.repository.find_reference("HEAD")?;
        let branch = head.symbolic_target()?.filter(|name| name.starts_with("refs/heads/")).ok_or(Stop::NoBranch)?;
        match self.repository.find_reference(branch) {
            Err(e) if e.code() == ErrorCode::NotFound => Ok((branch.into(), None)),
            found => Ok((branch.into(), Some(found?.target().ok_or(Stop::NoBranch)?))),
        }
    }

    /// What would be wrong whatever the files hold.
    fn may_commit(&self) -> Attempt<()> {
        let repository = &self.repository;
        self.tip()?;
        let settings = repository.config()?;
        if settings.get_bool("commit.gpgsign").unwrap_or(false) {
            return Err(Stop::Signed);
        }
        let hooks = match settings.get_path("core.hookspath") {
            Err(e) if e.code() == ErrorCode::NotFound => repository.commondir().join("hooks"),
            path => self.top()?.join(path?),
        };
        // all that `git commit` would run
        let on_commit = ["pre-commit", "prepare-commit-msg", "commit-msg", "post-commit"];
        for name in on_commit.into_iter().chain(["reference-transaction", "post-index-change"]) {
            let hook = hooks.join(name);
            if git_files::is_program(&hook)? {
                return Err(Stop::Hook(hook.components().collect::<PathBuf>().display().to_string()));
            }
        }
        Ok(())
    }

    fn list(&self) -> PathBuf {
        self.repository.path().join("index")
    }

    /// Whoever has one of these is at work on what a commit changes, or was when he ended.
    fn locks(&self, branch: &str) -> [PathBuf; 2] {
        [self.list().with_extension("lock"), self.repository.commondir().join(format!("{branch}.lock"))]
    }

    /// The lock in the way. Those that Tine itself has left are told by what stands in them, and go.
    pub(super) fn lock(&self, own: &Own) -> Attempt<Option<(PathBuf, Seen)>> {
        let ours = noted(own);
        for path in self.locks(&self.tip()?.0) {
            let Some(seen) = git_files::seen(&path)? else { continue };
            let holds = git_files::read(&path)?.unwrap_or_default();
            if ours.iter().any(|id| id.as_bytes() == holds.trim_ascii_end()) {
                git_files::remove(&path)?;
            } else {
                return Ok(Some((path, seen)));
            }
        }
        Ok(None)
    }

    /// `None`: nothing is otherwise than in the last commit.
    pub(super) fn save(&self, own: &Own, of: &Of, rules: Option<&Rules>) -> Attempt<Option<Oid>> {
        self.may_commit()?;
        if let Some((path, _)) = self.lock(own)? {
            return Err(Stop::Busy(path.display().to_string()));
        }
        // one for each graph in this repository: several programs may be at it
        let copy = Oid::hash_object(ObjectType::Blob, self.prefix()?.as_bytes())?;
        let copy = self.repository.path().join(format!("tine-index-{copy}"));
        let saved = self.save_by(own, of, rules, &copy);
        let _ = git_files::remove(&copy);
        saved
    }

    fn save_by(&self, own: &Own, of: &Of, rules: Option<&Rules>, copy: &Path) -> Attempt<Option<Oid>> {
        let repository = &self.repository;
        let (branch, last) = self.tip()?;
        let last = last.map(|id| repository.find_commit(id)).transpose()?;
        let was = git_files::copy(&self.list(), copy)?;
        // without it every file would seem to be deleted
        if was.as_ref().map_or(last.is_some(), Vec::is_empty) {
            return Err(Stop::NoList);
        }
        let mut list = Index::open_ext(copy, repository.object_format()).map_err(|_| Stop::NoList)?;
        repository.set_index(&mut list)?;
        if list.has_conflicts() {
            return Err(Stop::Unfinished);
        }
        // Git's list holds what others have prepared; the commit begins with what the last one holds
        let mut tree = Index::new_ext(repository.object_format())?;
        if let Some(last) = &last {
            tree.read_tree(&last.tree()?)?;
        }
        let mut change = Changing { history: self, prefix: self.prefix()?, ours: noted(own), list, tree, gone: vec![] };
        let files = match of {
            Of::Folder(files) | Of::Act(_, files) => files,
        };
        for file in files.iter().filter(|(_, holds)| holds.is_some()).map(|(file, _)| file) {
            change.may_be_recorded(&format!("{}{file}", change.prefix))?;
        }
        let subject = match of {
            Of::Folder(files) => {
                change.takes_the_folder(files, rules)?;
                if last.is_some() { AUTOSAVE } else { INITIAL }
            }
            Of::Act(subject, _) => subject,
        };
        files.iter().try_for_each(|(file, holds)| change.takes(file, holds.as_deref()))?;
        let Changing { mut list, mut tree, gone, .. } = change;
        let holds = tree.write_tree_to(repository)?;
        if last.as_ref().map_or(tree.is_empty(), |last| last.tree_id() == holds) {
            return Ok(None);
        }
        list.write()?;
        let me = self.user().map_err(Stop::Failed)?;
        let parents: Vec<_> = last.iter().collect();
        let commit = repository.commit(None, &me, &me, subject, &repository.find_tree(holds)?, &parents)?;

        let before = noted(own);
        let last = last.map(|last| last.id());
        let stands = last.is_some_and(|last| before.last() == Some(&last.to_string()));
        let mut ours = if stands { vec![] } else { before.clone() };
        ours.push(commit.to_string());
        note(own, &ours)?;
        let lock = self.list().with_extension("lock");
        git_files::make(&lock, &commit.to_string()).map_err(|e| match e.kind() {
            io::ErrorKind::AlreadyExists => Stop::Busy(lock.display().to_string()),
            _ => e.into(),
        })?;
        // Git lays out another branch only while it holds this lock. So if the list is as it was, so was the branch.
        let done = (|| {
            if git_files::read(&self.list())? != was || self.tip()? != (branch.clone(), last) {
                return Err(Stop::Changed);
            }
            for path in gone {
                if git_files::seen(&path)?.is_some() {
                    return Err(Stop::Changed);
                }
            }
            git_files::exchange(copy, &self.list())?;
            let moved = match last {
                Some(last) => repository.reference_matching(&branch, commit, true, last, subject),
                None => repository.reference(&branch, commit, false, subject),
            };
            if let Err(why) = moved {
                if let Some(was) = was {
                    git_files::put(copy, &was)?;
                    git_files::exchange(copy, &self.list())?;
                    note(own, &before)?;
                }
                return Err(why.into());
            }
            Ok(Some(commit))
        })();
        let _ = git_files::remove(&lock); // if it stays, the next commit knows it
        done
    }

    /// Packs what stands in a file each, if that is so many, and answers with how much all takes. Nothing is dropped: what
    /// no branch leads to goes along, and a file goes only after the pack has been read without it.
    pub(super) fn pack(&self, if_more_than: usize) -> Attempt<u64> {
        let repository = &self.repository;
        let all = Objects::of(repository.commondir())?;
        if all.loose.len() <= if_more_than {
            return Ok(all.bytes);
        }
        let beside = all.beside()?;
        let packed = (|| {
            let mut pack = repository.packbuilder()?;
            pack.set_threads(1); // nobody waits for it
            all.loose
                .iter()
                .try_for_each(|id| pack.insert_object(Oid::from_str_ext(id, repository.object_format())?, None))?;
            pack.write(&beside.join("pack"), 0)?;
            let alone = git2::Odb::new_ext(repository.object_format())?;
            alone.add_disk_alternate(beside.to_str().ok_or(Stop::NoRepository)?)?;
            for id in &all.loose {
                let id = Oid::from_str_ext(id, repository.object_format())?;
                let object = alone.read(id)?;
                if Oid::hash_object_ext(object.kind(), object.data(), repository.object_format())? != id {
                    return Err(Stop::Failed("a pack can't be read back".into()));
                }
            }
            drop(alone); // it has the pack open, and Windows moves none that is
            Ok(all.are_packed(&beside)?)
        })();
        Objects::leave(&beside);
        packed?;
        Ok(Objects::of(repository.commondir())?.bytes)
    }
}

/// Git's list and the tree of the commit, while the files go into both.
struct Changing<'a> {
    history: &'a History,
    prefix: String,
    /// What these commits hold, Tine has prepared itself.
    ours: Vec<String>,
    list: Index,
    tree: Index,
    /// Files that are recorded as gone.
    gone: Vec<PathBuf>,
}

impl Changing<'_> {
    /// Every file that is otherwise than in the last commit. Git's list knows the time and length of each: only those are
    /// read for which they differ. Looks into nothing that Git is told to ignore, nor into other repositories.
    fn takes_the_folder(&mut self, but: &Files, rules: Option<&Rules>) -> Attempt<()> {
        let repository = &self.history.repository;
        let prefix = self.prefix.clone();
        let its = |path: &[u8]| path.strip_prefix(prefix.as_bytes()).map(<[u8]>::to_vec);
        for entry in self.list.iter() {
            // not laid out (sparse), or Git was told not to look at it
            if (entry.flags_extended & super::NOT_LAID_OUT != 0 || entry.flags & NOT_LOOKED_AT != 0)
                && let Some(file) = its(&entry.path)
            {
                return Err(Stop::NotLaidOut(shown(&file)));
            }
        }
        let mut how = StatusOptions::new();
        how.include_untracked(true).recurse_untracked_dirs(true).exclude_submodules(true);
        how.include_unreadable(true).update_index(true).disable_pathspec_match(true);
        if !self.prefix.is_empty() {
            how.pathspec(self.prefix.trim_end_matches('/'))?;
        }
        let differ = repository.statuses(Some(&mut how))?;
        let mut change = vec![];
        let prepared = Status::INDEX_NEW | Status::INDEX_MODIFIED | Status::INDEX_DELETED | Status::INDEX_TYPECHANGE;
        for one in differ.iter() {
            let (path, is) = (one.path_bytes().to_vec(), one.status());
            let Some(file) = its(&path) else { continue };
            let is_unknown = is == Status::WT_NEW;
            // a folder with a repository of its own
            if file.ends_with(b"/") || is_left_out(&shown(&file), is_unknown) {
                continue;
            }
            if std::str::from_utf8(&file).is_ok_and(|file| but.contains_key(file)) {
                continue;
            }
            let way = std::str::from_utf8(&path)
                .map_err(|_| Stop::Failed(format!("{}: its name is no text", shown(&path))))?;
            // the list and the file agree
            let is_prepared = (is - prepared).is_empty();
            if !is_prepared && is.intersects(prepared) && !self.was_prepared_here(way)? {
                return Err(Stop::Prepared(shown(&file)));
            }
            self.may_be_recorded(way)?;
            change.push((way.to_owned(), is_prepared));
        }
        // only now: with the first file the rules themselves may go into the list
        for (way, is_prepared) in change {
            if !is_prepared {
                self.reads(&way)?;
            }
            self.goes_into_the_tree(&way)?;
        }
        rules.map_or(Ok(()), |rules| self.takes_rules(rules))
    }

    /// Last, when nothing else is in the way any more: what is added to `.gitignore` belongs to the same commit. If he has
    /// prepared that file, or Git would change its line ends, it is for another time.
    fn takes_rules(&mut self, rules: &Rules) -> Attempt<()> {
        let missing = rules.missing(self.history)?;
        let way = format!("{}.gitignore", self.prefix);
        let path = Path::new(&way);
        let id = |list: &Index| list.get_path(path, 0).map(|entry| entry.id);
        if missing.is_empty() || id(&self.list) != id(&self.tree) {
            return Ok(());
        }
        let can = self.may_be_recorded(&way).and_then(|()| self.reads(&way));
        if matches!(can, Err(Stop::Filter(_) | Stop::LineEnds(_))) {
            return Ok(());
        }
        can?;
        self.gone.retain(|gone| !gone.ends_with(".gitignore"));
        if rules.are_added(missing) {
            self.reads(&way)?;
            self.goes_into_the_tree(&way)?;
        }
        Ok(())
    }

    /// The file as it stands.
    fn reads(&mut self, way: &str) -> Attempt<()> {
        let repository = &self.history.repository;
        let (path, disk) = (Path::new(way), self.history.top()?.join(way));
        let Some(before) = git_files::seen(&disk)? else {
            // with a file in the place of its folder it has gone from there already
            if self.list.get_path(path, 0).is_some() {
                self.list.remove(path, 0)?;
            }
            self.gone.push(disk);
            return Ok(());
        };
        if before.is_folder {
            return Ok(()); // it has become a repository of its own
        }
        let was = self.list.get_path(path, 0);
        self.list.add_path(path)?;
        if git_files::seen(&disk)? != Some(before.clone()) {
            // somebody is writing it: it comes with the next commit
            match was {
                Some(was) => self.list.add(&was)?,
                None => self.list.remove(path, 0)?,
            }
            return Ok(());
        }
        let recorded = self.list.get_path(path, 0).ok_or(Stop::NoList)?;
        if repository.odb()?.read_header(recorded.id)?.0 as u64 != before.len {
            return Err(Stop::LineEnds(self.named(way)));
        }
        Ok(())
    }

    /// What an act over several files found there, or left.
    fn takes(&mut self, file: &str, holds: Option<&[u8]>) -> Attempt<()> {
        let way = format!("{}{file}", self.prefix);
        let path = Path::new(&way);
        let recorded = self.tree.get_path(path, 0);
        if is_left_out(file, recorded.is_none())
            || recorded.is_none() && self.history.repository.status_should_ignore(path)?
        {
            return Ok(());
        }
        let prepared = self.list.get_path(path, 0);
        let new = match holds {
            None => None,
            Some(bytes) => {
                let mode = recorded.as_ref().map_or(0o100_644, |entry| entry.mode);
                Some(listed(way.clone(), self.history.repository.blob(bytes)?, mode))
            }
        };
        let id = |entry: &Option<IndexEntry>| entry.as_ref().map(|entry| entry.id);
        if id(&prepared) != id(&recorded) && id(&prepared) != id(&new) && !self.was_prepared_here(&way)? {
            return Err(Stop::Prepared(file.into()));
        }
        match new {
            Some(entry) => self.list.add(&entry)?,
            None if prepared.is_some() => self.list.remove(path, 0)?,
            None => {}
        }
        self.goes_into_the_tree(&way)
    }

    fn goes_into_the_tree(&mut self, way: &str) -> Attempt<()> {
        let path = Path::new(way);
        match self.list.get_path(path, 0) {
            Some(entry) => self.tree.add(&entry)?,
            None if self.tree.get_path(path, 0).is_some() => self.tree.remove(path, 0)?,
            None => {}
        }
        Ok(())
    }

    /// By Tine, when it was cut off: then it stands in a commit, and nothing is lost.
    fn was_prepared_here(&self, way: &str) -> Attempt<bool> {
        let path = Path::new(way);
        let prepared = self.list.get_path(path, 0).map(|entry| entry.id);
        for id in &self.ours {
            let Ok(commit) =
                self.history.repository.find_commit(Oid::from_str_ext(id, self.history.repository.object_format())?)
            else {
                continue;
            };
            if commit.tree()?.get_path(path).ok().map(|entry| entry.id()) == prepared {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Git would put something else into its history, made by a program that Tine doesn't run (large files, encryption).
    /// The files count as well as what is prepared of them.
    fn may_be_recorded(&self, way: &str) -> Attempt<()> {
        for from in [AttrCheckFlags::FILE_THEN_INDEX, AttrCheckFlags::INDEX_ONLY] {
            for name in ["filter", "working-tree-encoding"] {
                let is = self.history.repository.get_attr_bytes(Path::new(way), name, from)?;
                if !matches!(AttrValue::from_bytes(is), AttrValue::False | AttrValue::Unspecified) {
                    return Err(Stop::Filter(self.named(way)));
                }
            }
        }
        Ok(())
    }

    fn named(&self, way: &str) -> String {
        way.strip_prefix(&self.prefix).unwrap_or(way).into()
    }
}

/// The bit of an entry in Git's list that `git update-index --assume-unchanged` sets.
const NOT_LOOKED_AT: u16 = 1 << 15;

fn shown(path: &[u8]) -> String {
    String::from_utf8_lossy(path).into_owned()
}

/// Private and temporary files. What the user has once given to Git stays there, but for Tine's own.
fn is_left_out(file: &str, is_unknown: bool) -> bool {
    let is_temporary = |part: &str| {
        part.starts_with(".syncthing.")
            || part.starts_with("~syncthing~")
            || matches!(part, ".stfolder" | ".stversions" | ".DS_Store")
            || part.ends_with('~')
            || part.ends_with(".swp")
    };
    file.starts_with("logseq/.tine-")
        || is_unknown && (Path::new(file).starts_with("logseq/.recycle") || file.split('/').any(is_temporary))
}

fn noted(own: &Own) -> Vec<String> {
    own.remembered(NOTE).and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

fn note(own: &Own, commits: &[String]) -> Attempt<()> {
    Ok(own.remember(NOTE, &serde_json::to_vec(commits).expect("it is JSON"))?)
}

pub(super) fn since_1970(at: SystemTime) -> f64 {
    at.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs_f64()
}
