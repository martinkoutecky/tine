//! Git, as a library in the process (N10): it reads files and reads and writes `.git`, nothing else. What an agent's run
//! records here are the bytes a write left behind and those it found, never what a file holds at that moment, so nothing
//! of the user's comes under the agent's name (chapter 16).
use git2::build::TreeUpdateBuilder;
use git2::{
    AttrCheckFlags, Commit, Error, ErrorCode, FileMode, IndexEntry, IndexTime, ObjectType, Oid, Repository,
    RepositoryOpenFlags, RepositoryState, Signature, Sort,
};
use serde::{Deserialize, Serialize};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

mod keeper;
mod save;
#[cfg(test)]
mod saving;
pub(crate) use keeper::Keeper;
pub use keeper::{GitAction, GitStatus};
pub use save::Stop as GitStop;

/// Where a run began: for a command that comes later, and to know how far back to look. `git log` does not show it.
const RUNS: &str = "refs/tine/runs/";
/// The address of whoever is no person.
const AGENT: &str = "agent@tine.invalid";
const RUN: &str = "Tine-Run: ";
const SNAPSHOT: &str = "Tine-Snapshot: ";
const REVERT: &str = "Tine-Run-Revert: ";
/// The bit of an entry in Git's list whose file is not laid out (a sparse checkout).
const NOT_LAID_OUT: u16 = 1 << 14;

/// Why Git can't take it, in words for whoever commands.
type Result<T> = std::result::Result<T, String>;

/// The repository a graph lies in: the graph's own, or that of a project around it.
pub(crate) struct History {
    repository: Repository,
    /// The way from the repository's folder to the graph's.
    graph: PathBuf,
}

/// A file before and after a write; `None`: there was none, or is none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Changed {
    /// From the graph's folder.
    pub file: String,
    pub before: Option<Vec<u8>>,
    pub after: Option<Vec<u8>>,
}

/// One entry of a run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Entry {
    pub commit: String,
    pub agent: String,
    pub author: String,
    pub subject: String,
}

/// What became of a run's entries at its end.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Ended {
    Folded(String),
    /// They stay as they are, and why.
    Kept(Vec<String>, &'static str),
}

fn said(e: Error) -> String {
    e.message().to_owned()
}

impl History {
    pub(crate) fn of(graph: &Path) -> Result<Self> {
        Self::open(graph).map_err(|why| match why {
            save::Stop::NoRepository => "the graph is in no Git repository".to_owned(),
            save::Stop::Untrusted => "the repository belongs to another user of this computer".into(),
            save::Stop::Failed(why) => why,
            other => format!("{other:?}"),
        })
    }

    fn open(graph: &Path) -> std::result::Result<Self, save::Stop> {
        let graph = graph.canonicalize()?;
        let found = Repository::open_ext(&graph, RepositoryOpenFlags::empty(), &[] as &[&OsStr]);
        let repository = found.map_err(|e| match e.code() {
            ErrorCode::NotFound => save::Stop::NoRepository,
            _ => e.into(),
        })?;
        let around = repository.workdir().ok_or(save::Stop::NoRepository)?.canonicalize()?;
        let graph = graph.strip_prefix(&around).map_err(|_| save::Stop::NoRepository)?.to_owned();
        Ok(History { repository, graph })
    }

    fn path(&self, file: &str) -> PathBuf {
        self.graph.join(file)
    }

    /// The commit everything stands on, if the repository is in a state in which one can be put behind it.
    fn last(&self) -> Result<Commit<'_>> {
        let repository = &self.repository;
        if repository.state() != RepositoryState::Clean {
            return Err("the repository is in the middle of a merge or the like".into());
        }
        if repository.head_detached().map_err(said)? {
            return Err("no branch is checked out".into());
        }
        let head = repository.head().map_err(|e| match e.code() {
            ErrorCode::UnbornBranch | ErrorCode::NotFound => "the repository has no commit yet".to_owned(),
            _ => said(e),
        })?;
        head.peel_to_commit().map_err(said)
    }

    /// The user, as Git knows him, else as chapter 14 calls him: he commits, also what the agent has written.
    fn user(&self) -> Result<Signature<'static>> {
        let settings = self.repository.config().map_err(said)?;
        let said_by_git = |name| settings.get_string(name).ok().filter(|v| !v.trim().is_empty());
        let name = said_by_git("user.name").unwrap_or_else(|| "Tine user".into());
        let address = said_by_git("user.email").unwrap_or_else(|| "user@tine.invalid".into());
        Signature::now(&name, &address).map_err(said)
    }

    // --- a run

    /// Answers with the branch.
    pub(crate) fn begin(&self, run: &str) -> Result<String> {
        self.user()?;
        let last = self.last()?;
        self.repository.reference(&format!("{RUNS}{run}"), last.id(), false, "tine run begin").map_err(said)?;
        let head = self.repository.head().map_err(said)?;
        Ok(head.shorthand().map_err(said)?.to_owned())
    }

    /// The commit the run began on. `Ok(None)`: there is no such run.
    pub(crate) fn began(&self, run: &str) -> Result<Option<Oid>> {
        if !page::GivenId::of(run).is_usual() {
            return Ok(None);
        }
        match self.repository.refname_to_id(&format!("{RUNS}{run}")) {
            Ok(id) => Ok(Some(id)),
            Err(e) if e.code() == ErrorCode::NotFound => Ok(None),
            Err(e) => Err(said(e)),
        }
    }

    /// Before anything is written: can a change of this file be recorded? `now`: what it holds.
    pub(crate) fn takes(&self, began: Oid, file: &str, now: Option<&[u8]>) -> Result<()> {
        let repository = &self.repository;
        self.user()?;
        let last = self.last()?;
        if last.id() != began && !repository.graph_descendant_of(last.id(), began).map_err(said)? {
            return Err("the run began on another branch".into());
        }
        if repository.path().join("index.lock").exists() {
            return Err("another Git program is at work, or has left index.lock behind".into());
        }
        let (path, tree) = (self.path(file), last.tree().map_err(said)?);
        let recorded = tree.get_path(&path).ok();
        if recorded
            .as_ref()
            .is_some_and(|entry| entry.kind() != Some(ObjectType::Blob) || entry.filemode() == 0o120_000)
        {
            return Err(format!("{file} is no plain file in Git"));
        }
        if recorded.is_none() && repository.status_should_ignore(&path).map_err(said)? {
            return Err(format!("Git is told to ignore {file}"));
        }
        let attribute = |name| repository.get_attr(&path, name, AttrCheckFlags::FILE_THEN_INDEX).map_err(said);
        if attribute("filter")?.is_some() {
            return Err(format!("{file} falls under rules for encrypted or large files"));
        }
        let settings = repository.config().map_err(said)?;
        if now.is_some_and(|now| now.windows(2).any(|two| two == b"\r\n")) {
            let changes = format!("Git would change the line ends of {file}");
            if attribute("text")?.is_some() || attribute("eol")?.is_some() {
                return Err(format!("{changes}, as .gitattributes says"));
            }
            if settings.get_string("core.autocrlf").is_ok_and(|v| v != "false") {
                return Err(format!("{changes}; `git config core.autocrlf false` turns that off for this repository"));
            }
        }
        let index = repository.index().map_err(said)?;
        if index.is_empty() && !tree.is_empty() {
            return Err("Git's own list of files is gone".into());
        }
        let prepared = index.get_path(&path, 0);
        if prepared.as_ref().is_some_and(|entry| entry.flags_extended & NOT_LAID_OUT != 0) {
            return Err(format!("{file} is not checked out here"));
        }
        let prepared = prepared.map(|entry| entry.id);
        let found = now.map(|now| Oid::hash_object_ext(ObjectType::Blob, now, repository.object_format()));
        let found = found.transpose().map_err(said)?;
        if prepared != recorded.map(|entry| entry.id()) && prepared != found {
            return Err(format!("you have prepared a part of {file} for your next commit"));
        }
        Ok(())
    }

    /// Records what a write has changed, and before that, under the user's name, what he had not recorded in these files.
    /// `reverts`: the run that this one undoes. Answers with the commit of the write; `None`: nothing has changed.
    pub(crate) fn record(
        &self,
        run: &str,
        agent: &str,
        subject: &str,
        changed: &[Changed],
        reverts: Option<&str>,
    ) -> Result<Option<String>> {
        let user = self.user()?;
        let by = |agent: &str| Signature::now(&agent.replace(['<', '>', '\n'], " "), AGENT).map_err(said);
        let of_run = format!("{RUN}{run}\n");
        let undoes = reverts.map(|run| format!("{REVERT}{run}\n")).unwrap_or_default();
        self.commit(&user, &user, &format!("Tine: autosave\n\n{SNAPSHOT}{run}\n"), changed, |c| c.before.as_deref())?;
        let message = format!("{subject}\n\n{of_run}{undoes}");
        let commit = self.commit(&by(agent)?, &user, &message, changed, |c| c.after.as_deref())?;
        self.is_in_the_list(changed)?;
        Ok(commit.map(|id| id.to_string()))
    }

    /// `None`: the files stand like this in the last commit already.
    fn commit(
        &self,
        author: &Signature,
        user: &Signature,
        message: &str,
        changed: &[Changed],
        holds: impl Fn(&Changed) -> Option<&[u8]>,
    ) -> Result<Option<Oid>> {
        let (repository, last) = (&self.repository, self.last()?);
        let tree = last.tree().map_err(said)?;
        let mut update = TreeUpdateBuilder::new();
        let mut is_other = false;
        for one in changed {
            let path = self.path(&one.file);
            let recorded = tree.get_path(&path).ok();
            match holds(one) {
                Some(bytes) => {
                    let blob = repository.blob(bytes).map_err(said)?;
                    if recorded.as_ref().is_some_and(|entry| entry.id() == blob) {
                        continue;
                    }
                    let is_run = recorded.is_some_and(|entry| entry.filemode() == 0o100_755);
                    let mode = if is_run { FileMode::BlobExecutable } else { FileMode::Blob };
                    update.upsert(path, blob, mode).map_err(said)?;
                }
                None if recorded.is_none() => continue,
                None => drop(update.remove(path).map_err(said)?),
            }
            is_other = true;
        }
        if !is_other {
            return Ok(None);
        }
        let tree = update.create_updated(repository, &tree).and_then(|id| repository.find_tree(id)).map_err(said)?;
        repository.commit(Some("HEAD"), author, user, message, &tree, &[&last]).map(Some).map_err(said)
    }

    /// Git's list of what the next commit holds says for these files what the last one does; for all others it stays.
    fn is_in_the_list(&self, changed: &[Changed]) -> Result<()> {
        let mut index = self.repository.index().map_err(said)?;
        let tree = self.last()?.tree().map_err(said)?;
        for one in changed {
            let path = self.path(&one.file);
            match tree.get_path(&path) {
                Ok(entry) => {
                    let path = path.to_str().ok_or("the name of the file is no text")?.replace('\\', "/");
                    let entry = listed(path, entry.id(), entry.filemode() as u32);
                    index.add(&entry).map_err(said)?;
                }
                Err(_) if index.get_path(&path, 0).is_some() => index.remove_path(&path).map_err(said)?,
                Err(_) => {}
            }
        }
        index.write().map_err(said)
    }

    // --- what a run has written

    /// All commits since the run began, the oldest first.
    fn since(&self, began: Oid) -> Result<Vec<Commit<'_>>> {
        let mut walk = self.repository.revwalk().map_err(said)?;
        walk.set_sorting(Sort::TOPOLOGICAL | Sort::REVERSE).map_err(said)?;
        walk.push(self.last()?.id()).map_err(said)?;
        walk.hide(began).map_err(said)?;
        walk.map(|id| self.repository.find_commit(id?)).collect::<std::result::Result<_, _>>().map_err(said)
    }

    fn is_of(commit: &Commit, run: &str) -> bool {
        let line = format!("{RUN}{run}");
        String::from_utf8_lossy(commit.message_bytes()).lines().any(|l| l == line)
    }

    pub(crate) fn entries(&self, run: &str, began: Oid) -> Result<Vec<Entry>> {
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        let entry = |commit: &Commit| Entry {
            commit: commit.id().to_string(),
            agent: text(commit.author().name_bytes()),
            author: text(commit.committer().name_bytes()),
            subject: text(commit.message_bytes()).lines().next().unwrap_or_default().to_owned(),
        };
        Ok(self.since(began)?.iter().filter(|c| Self::is_of(c, run)).map(entry).collect())
    }

    /// What each write of the run has changed in the graph, the oldest first.
    pub(crate) fn writes(&self, run: &str, began: Oid) -> Result<Vec<Changed>> {
        let mut writes = Vec::new();
        for commit in self.since(began)?.iter().filter(|c| Self::is_of(c, run)) {
            let before = commit.parent(0).and_then(|parent| parent.tree()).map_err(said)?;
            let after = commit.tree().map_err(said)?;
            let differs = self.repository.diff_tree_to_tree(Some(&before), Some(&after), None).map_err(said)?;
            let holds = |id: Oid| -> Result<Option<Vec<u8>>> {
                if id.is_zero() {
                    return Ok(None);
                }
                self.repository.find_blob(id).map(|blob| Some(blob.content().to_vec())).map_err(said)
            };
            for one in differs.deltas() {
                let path = one.new_file().path().or_else(|| one.old_file().path());
                let Some(file) = path.and_then(|p| p.strip_prefix(&self.graph).ok()?.to_str()) else { continue };
                writes.push(Changed {
                    file: file.replace('\\', "/"),
                    before: holds(one.old_file().id())?,
                    after: holds(one.new_file().id())?,
                });
            }
        }
        Ok(writes)
    }

    /// One entry with this summary instead of all, unless that would change what others have or what is not the run's.
    pub(crate) fn end(&self, run: &str, began: Oid, summary: Option<&str>) -> Result<Ended> {
        let all = self.since(began)?;
        let ids = || all.iter().filter(|c| Self::is_of(c, run)).map(|c| c.id().to_string()).collect();
        let Some(at) = all.iter().position(|c| Self::is_of(c, run)) else {
            return Ok(Ended::Kept(vec![], "the run has written nothing"));
        };
        let folded = &all[at..];
        let (Some(first), Some(last)) = (folded.first(), folded.last()) else { return Ok(Ended::Kept(ids(), "")) };
        if folded.iter().any(|c| !Self::is_of(c, run) || c.parent_count() != 1) {
            return Ok(Ended::Kept(ids(), "other work was recorded in between"));
        }
        if folded.iter().any(|c| c.author().name_bytes() != first.author().name_bytes()) {
            return Ok(Ended::Kept(ids(), "it was written under several names"));
        }
        if folded.len() == 1 && summary.is_none() {
            return Ok(Ended::Kept(ids(), "it is one entry already"));
        }
        if self.is_known_elsewhere(first.id())? {
            return Ok(Ended::Kept(ids(), "it is in another branch, or was sent to a server"));
        }
        let subjects: Vec<String> = folded
            .iter()
            .map(|c| String::from_utf8_lossy(c.summary_bytes().unwrap_or_default()).into_owned())
            .collect();
        let subject = summary.map_or_else(|| format!("{} changes by a script or agent", subjects.len()), str::to_owned);
        let listed: String = subjects.iter().map(|s| format!("- {s}\n")).collect();
        let message = format!("{subject}\n\n{listed}\n{RUN}{run}\n");
        let (tree, parent) = (last.tree().map_err(said)?, first.parent(0).map_err(said)?);
        let made = self.repository.commit(None, &first.author(), &self.user()?, &message, &tree, &[&parent]);
        let made = made.map_err(said)?;
        let head = self.repository.head().map_err(said)?;
        let branch = head.name().map_err(said)?;
        // only if nobody has committed meanwhile
        self.repository.reference_matching(branch, made, true, last.id(), "tine run end").map_err(said)?;
        Ok(Ended::Folded(made.to_string()))
    }

    /// Does any other branch, tag or server have this commit?
    fn is_known_elsewhere(&self, commit: Oid) -> Result<bool> {
        let head = self.repository.head().map_err(said)?;
        for reference in self.repository.references().map_err(said)? {
            let reference = reference.map_err(said)?;
            if reference.name_bytes() == head.name_bytes() || reference.name_bytes().starts_with(b"refs/tine/") {
                continue;
            }
            let Ok(there) = reference.peel_to_commit() else { continue };
            if there.id() == commit || self.repository.graph_descendant_of(there.id(), commit).map_err(said)? {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// An entry for Git's list without a time, so Git looks into the file.
fn listed(path: String, id: Oid, mode: u32) -> IndexEntry {
    let never = IndexTime::new(0, 0);
    IndexEntry {
        ctime: never,
        mtime: never,
        dev: 0,
        ino: 0,
        mode,
        uid: 0,
        gid: 0,
        file_size: 0,
        id,
        flags: 0,
        flags_extended: 0,
        path: path.into_bytes(),
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)] // makes files to look at
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicU32, Ordering};

    const ID: &str = "6a3f0c1e-0041-4c2b-9d5a-7e10b2c40041";
    const OTHER: &str = "6a3f0c1e-0041-4c2b-9d5a-7e10b2c40042";

    /// A repository of a project, with the graph in a folder of it.
    struct Place {
        folder: PathBuf,
        history: History,
    }

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.folder);
        }
    }

    impl Place {
        fn new(files: &[(&str, &str)]) -> Self {
            static COUNT: AtomicU32 = AtomicU32::new(0);
            let name = format!("tine-git-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
            let folder = std::env::temp_dir().join(name);
            fs::create_dir_all(folder.join("notes/pages")).unwrap();
            let repository = Repository::init(&folder).unwrap();
            let mut settings = repository.config().unwrap();
            for (name, value) in [("user.name", "Me"), ("user.email", "me@example.org"), ("core.autocrlf", "false")] {
                settings.set_str(name, value).unwrap();
            }
            let place = Place { history: History::of(&folder.join("notes")).unwrap(), folder };
            files.iter().for_each(|(file, text)| place.put(file, text));
            let mut index = place.list();
            index.add_all(["*"], git2::IndexAddOption::DEFAULT, None).unwrap();
            index.write().unwrap();
            {
                let repository = &place.history.repository;
                let tree = repository.find_tree(index.write_tree().unwrap()).unwrap();
                let me = repository.signature().unwrap();
                repository.commit(Some("HEAD"), &me, &me, "start", &tree, &[]).unwrap();
            }
            place
        }
        /// From the graph.
        fn put(&self, file: &str, text: &str) {
            fs::write(self.folder.join("notes").join(file), text).unwrap();
        }
        fn list(&self) -> git2::Index {
            let mut index = self.history.repository.index().unwrap();
            index.read(true).unwrap();
            index
        }
        fn begin(&self, run: &str) -> Oid {
            self.history.begin(run).unwrap();
            self.history.began(run).unwrap().unwrap()
        }
        fn takes(&self, began: Oid, now: &str) -> Result<()> {
            self.history.takes(began, "pages/a.md", Some(now.as_bytes()))
        }
        /// The agent makes `after` of what the file holds.
        fn writes(&self, run: &str, before: &str, after: &str) -> Option<String> {
            self.put("pages/a.md", after);
            self.history.record(run, "bot", "Edit a", &[changed(before, after)], None).unwrap()
        }
        /// Name and first line of each commit, the newest first.
        fn log(&self) -> Vec<String> {
            let repository = &self.history.repository;
            let mut walk = repository.revwalk().unwrap();
            walk.push_head().unwrap();
            walk.set_sorting(Sort::TOPOLOGICAL).unwrap();
            let line = |id| {
                let commit = repository.find_commit(id).unwrap();
                let text = String::from_utf8_lossy(commit.message_bytes()).into_owned();
                format!("{}: {}", commit.author().name().unwrap(), text.lines().next().unwrap())
            };
            walk.map(|id| line(id.unwrap())).collect()
        }
        /// How each file differs from the last commit and from what is prepared for the next.
        fn status(&self) -> Vec<(String, git2::Status)> {
            let all = self.history.repository.statuses(None).unwrap();
            all.iter().map(|s| (s.path().unwrap().to_owned(), s.status())).collect()
        }
        fn recorded(&self) -> String {
            let tree = self.history.last().unwrap().tree().unwrap();
            let entry = tree.get_path(Path::new("notes/pages/a.md")).unwrap();
            String::from_utf8(self.history.repository.find_blob(entry.id()).unwrap().content().to_vec()).unwrap()
        }
    }
    fn changed(before: &str, after: &str) -> Changed {
        let bytes = |text: &str| Some(text.as_bytes().to_vec());
        Changed { file: "pages/a.md".into(), before: bytes(before), after: bytes(after) }
    }

    #[test]
    fn what_the_user_had_not_recorded_goes_under_his_name() {
        let place = Place::new(&[("pages/a.md", "- a\n"), ("pages/b.md", "- b\n")]);
        place.put("pages/a.md", "- mine\n");
        place.put("pages/b.md", "- B\n");
        let began = place.begin(ID);
        place.takes(began, "- mine\n").unwrap();
        place.writes(ID, "- mine\n", "- mine\n- one\n").unwrap();
        place.writes(ID, "- mine\n- one\n", "- mine\n- one\n- two\n").unwrap();
        assert_eq!(place.log(), ["bot: Edit a", "bot: Edit a", "Me: Tine: autosave", "Me: start"]);
        assert_eq!(place.recorded(), "- mine\n- one\n- two\n");
        assert_eq!(place.status(), [("notes/pages/b.md".into(), git2::Status::WT_MODIFIED)]);
        let entries = place.history.entries(ID, began).unwrap();
        let said: Vec<_> = entries.iter().map(|e| (e.agent.as_str(), e.author.as_str())).collect();
        assert_eq!(said, [("bot", "Me"), ("bot", "Me")]);
        let writes = place.history.writes(ID, began).unwrap();
        assert_eq!(
            writes,
            [changed("- mine\n", "- mine\n- one\n"), changed("- mine\n- one\n", "- mine\n- one\n- two\n")]
        );
    }

    #[test]
    fn a_user_without_a_name_is_called_as_chapter_14_says() {
        let place = Place::new(&[("pages/a.md", "- a\n")]);
        let set = |name, value| place.history.repository.config().unwrap().set_str(name, value).unwrap();
        set("user.name", ""); // not left out: this computer may have one
        set("user.email", "");
        let began = place.begin(ID);
        place.writes(ID, "- a\n", "- a\n- one\n").unwrap();
        assert_eq!(place.history.entries(ID, began).unwrap()[0].author, "Tine user");
        let user = place.history.user().unwrap();
        assert_eq!(user.email(), Ok("user@tine.invalid"));
    }

    #[test]
    fn a_file_whose_line_ends_git_would_change_is_left_alone() {
        let place = Place::new(&[("pages/a.md", "- a\r\n")]);
        let began = place.begin(ID);
        place.takes(began, "- a\r\n").unwrap();
        place.history.repository.config().unwrap().set_str("core.autocrlf", "true").unwrap();
        assert!(place.takes(began, "- a\r\n").unwrap_err().contains("core.autocrlf false"));
        place.takes(began, "- a\n").unwrap();
        place.put("../.gitattributes", "*.md text\n");
        assert!(place.takes(began, "- a\r\n").unwrap_err().contains(".gitattributes"));
    }

    #[test]
    fn what_was_prepared_for_the_next_commit_stays_so() {
        let place = Place::new(&[("pages/a.md", "- a\n"), ("pages/b.md", "- b\n")]);
        place.put("pages/b.md", "- B\n");
        let mut index = place.list();
        index.add_path(Path::new("notes/pages/b.md")).unwrap();
        index.write().unwrap();
        let began = place.begin(ID);
        place.takes(began, "- a\n").unwrap();
        place.writes(ID, "- a\n", "- a\n- one\n").unwrap();
        assert_eq!(place.status(), [("notes/pages/b.md".into(), git2::Status::INDEX_MODIFIED)]);
        // of the file itself a part is prepared, and another one not
        place.put("pages/a.md", "- part\n");
        let mut index = place.list();
        index.add_path(Path::new("notes/pages/a.md")).unwrap();
        index.write().unwrap();
        assert!(place.takes(began, "- part\n").is_ok());
        assert!(place.takes(began, "- part\n- more\n").unwrap_err().contains("prepared"));
    }

    #[test]
    fn what_git_cannot_take_is_known_before() {
        let place = Place::new(&[("pages/a.md", "- a\n"), (".gitignore", "secret.md\n*.age filter\n")]);
        let began = place.begin(ID);
        let takes = |file: &str, now: Option<&[u8]>| place.history.takes(began, file, now);
        assert_eq!(takes("pages/new.md", None), Ok(()));
        assert!(takes("pages/secret.md", None).unwrap_err().contains("ignore"));
        assert!(place.history.began(OTHER).unwrap().is_none() && place.history.began("no id").unwrap().is_none());

        fs::write(place.folder.join(".gitattributes"), "a.md text\nlarge.md filter=lfs\n").unwrap();
        assert!(place.takes(began, "- a\r\n").unwrap_err().contains("line ends"));
        assert_eq!(place.takes(began, "- a\n"), Ok(()));
        assert!(takes("pages/large.md", None).unwrap_err().contains("large files"));

        let lock = place.folder.join(".git/index.lock");
        fs::write(&lock, "").unwrap();
        assert!(place.takes(began, "- a\n").unwrap_err().contains("index.lock"));
        fs::remove_file(&lock).unwrap();
        place.history.repository.set_head_detached(began).unwrap();
        assert!(place.takes(began, "- a\n").unwrap_err().contains("no branch"));
    }

    #[test]
    fn a_run_is_folded_only_if_nothing_else_is_in_it() {
        let place = Place::new(&[("pages/a.md", "- a\n")]);
        let began = place.begin(ID);
        assert_eq!(place.history.end(ID, began, None).unwrap(), Ended::Kept(vec![], "the run has written nothing"));
        place.writes(ID, "- a\n", "- b\n").unwrap();
        place.writes(ID, "- b\n", "- c\n").unwrap();
        let Ended::Folded(one) = place.history.end(ID, began, Some("both")).unwrap() else { panic!("not folded") };
        assert_eq!(place.log(), ["bot: both", "Me: start"]);
        assert_eq!(place.history.entries(ID, began).unwrap()[0].commit, one);
        assert_eq!(place.history.writes(ID, began).unwrap(), [changed("- a\n", "- c\n")]);

        place.writes(OTHER, "- c\n", "- d\n").unwrap();
        place.writes(ID, "- d\n", "- e\n").unwrap();
        let Ended::Kept(entries, why) = place.history.end(ID, began, Some("x")).unwrap() else { panic!("folded") };
        assert_eq!((entries.len(), why), (2, "other work was recorded in between"));

        // another branch has it
        let place = Place::new(&[("pages/a.md", "- a\n")]);
        let began = place.begin(ID);
        place.writes(ID, "- a\n", "- b\n").unwrap();
        place.history.repository.branch("copy", &place.history.last().unwrap(), false).unwrap();
        place.writes(ID, "- b\n", "- c\n").unwrap();
        assert!(
            matches!(place.history.end(ID, began, Some("x")).unwrap(), Ended::Kept(_, why) if why.contains("another branch"))
        );
        assert_eq!(place.log().len(), 3);
    }

    #[test]
    fn a_file_may_come_and_go() {
        let place = Place::new(&[("pages/a.md", "- a\n")]);
        let began = place.begin(ID);
        let new = Changed { file: "pages/new.md".into(), before: None, after: Some(vec![]) };
        let gone = Changed { file: "pages/a.md".into(), before: Some(b"- a\n".to_vec()), after: None };
        place.put("pages/new.md", "");
        fs::remove_file(place.folder.join("notes/pages/a.md")).unwrap();
        for one in [&new, &gone] {
            place.history.record(ID, "bot", "x", std::slice::from_ref(one), None).unwrap().unwrap();
        }
        assert_eq!(place.status(), []);
        assert_eq!(place.history.writes(ID, began).unwrap(), [new, gone]);
    }
}
