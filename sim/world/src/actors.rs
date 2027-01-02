//! What other programs do to the files, call by call, as `world.md` describes them; Syncthing and Git after their
//! sources (`lib/model/folder_sendrecv.go` 1.29, `entry.c` 2.47). Each is one run of one deed; it tells the recorder
//! what it means by it, gives up quietly when a call fails, as these programs do, and flushes only where they do.
//! A second instance of the program under test needs nothing here: add its main twice.

use crate::calls::*;
use crate::run::{Env, File};
use std::io::Result;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// What a program makes of the text it has read.
pub type Edit<'a> = &'a dyn Fn(&str) -> String;

const REPLACE: Open = Open { write: true, make: Make::IfMissing, empty: true, follow: true };
const NEW: Open = Open { write: true, make: Make::New, empty: false, follow: false };

fn read(env: &Env, path: &Path) -> Result<String> {
    let file = env.open(path, Open { follow: true, ..Open::default() })?;
    Ok(String::from_utf8_lossy(&read_all(env, &file)?).into_owned())
}

/// Truncates and writes. The file is empty or half there meanwhile.
fn write_in_place(env: &Env, path: &Path, text: &str) -> Result<File> {
    let file = env.open(path, REPLACE)?;
    write_all(env, &file, 0, text.as_bytes())?;
    Ok(file)
}

fn make(env: &Env, path: &Path, text: &str) -> Result<File> {
    let file = env.open(path, NEW)?;
    write_all(env, &file, 0, text.as_bytes())?;
    Ok(file)
}

/// Records what the change from `old` to `new` means, and takes it back if the writing fails.
fn change<T>(env: &Env, old: &str, new: &str, write: impl FnOnce() -> Result<T>) -> Result<T> {
    let meant = env.meant(old, new);
    write().inspect_err(|_| env.take_back(meant))
}

fn beside(path: &Path, name: impl FnOnce(&str) -> String) -> PathBuf {
    path.with_file_name(name(path.file_name().and_then(|n| n.to_str()).unwrap_or_default()))
}

/// An edit that adds a line at the end.
pub fn adding(line: &str) -> impl Fn(&str) -> String {
    let line = line.to_string();
    move |text| match text {
        "" => line.clone(),
        _ => format!("{}\n{line}", text.trim_end_matches('\n')),
    }
}

/// An edit that removes a sentence.
pub fn removing(sentence: &str) -> impl Fn(&str) -> String {
    let sentence = sentence.to_string();
    move |text| text.replace(&sentence, "")
}

/// Logseq knows the page from its database, waits a second, and writes the whole of it in place, without a flush.
/// It makes a file writable that is not.
pub fn logseq(env: &Env, path: &Path, edit: Edit) -> Result<()> {
    let old = read(env, path).unwrap_or_default();
    env.sleep(Duration::from_secs(1));
    let new = edit(&old);
    change(env, &old, &new, || {
        if env.stat(path).is_ok_and(|s| !s.writable) {
            env.set_allowed(&path.to_string_lossy(), true, true)?;
        }
        write_in_place(env, path, &new).map(drop)
    })
}

/// An editor that saves in place, and flushes.
pub fn editor_in_place(env: &Env, path: &Path, edit: Edit) -> Result<()> {
    agent(env, path, Duration::from_secs(5), edit)?;
    let file = env.open(path, Open { write: true, follow: true, ..Open::default() })?;
    env.flush(&file)
}

/// An editor that writes a new file beside the old and renames it over it.
pub fn editor_by_rename(env: &Env, path: &Path, edit: Edit) -> Result<()> {
    let old = read(env, path)?;
    env.sleep(Duration::from_secs(5));
    let new = edit(&old);
    let beside = beside(path, |name| format!(".{name}.tmp"));
    change(env, &old, &new, || {
        env.flush(&make(env, &beside, &new)?)?;
        env.rename(&beside, path, Rename::Over)
    })
}

/// An editor (Vim, in one of its ways) that renames the old file away, writes a new one, and removes the old. For a
/// moment there is no file.
pub fn editor_by_backup(env: &Env, path: &Path, edit: Edit) -> Result<()> {
    let old = read(env, path)?;
    env.sleep(Duration::from_secs(5));
    let new = edit(&old);
    let backup = beside(path, |name| format!("{name}~"));
    change(env, &old, &new, || {
        env.rename(path, &backup, Rename::Over)?;
        env.flush(&make(env, path, &new)?)
    })?;
    env.remove(&backup)
}

/// An agent that read the page long ago and writes its whole copy back, with its edit; what came between, it does not
/// know. With `removing`, one that takes a sentence away on purpose.
pub fn agent(env: &Env, path: &Path, read_ago: Duration, edit: Edit) -> Result<()> {
    let old = read(env, path)?;
    env.sleep(read_ago);
    let new = edit(&old);
    change(env, &old, &new, || write_in_place(env, path, &new).map(drop))
}

/// A script: `echo line >> file`.
pub fn append(env: &Env, path: &Path, line: &str) -> Result<()> {
    change(env, "", line, || {
        let file = env.open(path, Open { write: true, make: Make::IfMissing, follow: true, ..Open::default() })?;
        let line = format!("\n{line}");
        let mut done = 0;
        while done < line.len() {
            done += env.append(&file, &line.as_bytes()[done..])?;
        }
        Ok(())
    })
}

/// Appends lines at a steady pace: "name 1", "name 2" and so on.
pub fn logger(env: &Env, path: &Path, name: &str, every: Duration, lines: usize) {
    for i in 1..=lines {
        let _ = append(env, path, &format!("- {name} {i}."));
        env.sleep(every);
    }
}

/// Syncthing brings a new version of a file, or its deletion (`None`), made elsewhere from the version `known`, the
/// one its index holds. It writes a temporary file and flushes it; looks whether the file here is still the known one;
/// removes it, and renames the new one to its place. A file changed here is renamed to a conflict copy first.
/// `text`'s new lines count as written now, and what the other device left out as removed there.
pub fn syncthing(env: &Env, path: &Path, known: Option<&str>, text: Option<&str>) -> Result<()> {
    change(env, known.unwrap_or_default(), text.unwrap_or_default(), || {
        let Some(text) = text else {
            return if read(env, path).ok().as_deref() == known { env.remove(path) } else { Ok(()) };
        };
        let temporary = beside(path, |name| format!(".syncthing.{name}.tmp"));
        {
            let file = env.open(&temporary, REPLACE)?;
            let (first, rest) = text.as_bytes().split_at(text.len() / 2);
            write_all(env, &file, 0, first)?;
            write_all(env, &file, first.len() as u64, rest)?;
            let _ = env.flush(&file);
        }
        if env.stat(path).is_ok() {
            if read(env, path).ok().as_deref() == known {
                env.remove(path)?;
            } else {
                let (stem, end) = (path.file_stem().unwrap_or_default(), path.extension().unwrap_or_default());
                let copy = format!(
                    "{}.sync-conflict-20260302-090000-ABCDEFG.{}",
                    stem.to_string_lossy(),
                    end.to_string_lossy()
                );
                env.rename(path, &path.with_file_name(copy), Rename::Over)?;
            }
        }
        env.rename(&temporary, path, Rename::Over)?;
        if let Ok(file) = env.open(path, Open { write: true, ..Open::default() }) {
            let _ = env.set_modified(&file, env.now() - Duration::from_secs(600));
        }
        let _ = env.flush_folder(path.parent().unwrap_or(path));
        Ok(())
    })
}

/// A tool that delivers a file in place: cut to nothing, then so many pieces with pauses between them.
pub fn deliver_in_pieces(env: &Env, path: &Path, text: &str, pieces: usize, pause: Duration) -> Result<()> {
    let old = read(env, path).unwrap_or_default();
    change(env, &old, text, || {
        let file = env.open(path, REPLACE)?;
        for (i, piece) in text.as_bytes().chunks(text.len().div_ceil(pieces).max(1)).enumerate() {
            if i > 0 {
                env.sleep(pause);
            }
            write_all(env, &file, env.stat_file(&file)?.len, piece)?;
        }
        Ok(())
    })
}

/// One file in a switch of branches: its path, and its text on the old and on the new branch.
pub type Switched<'a> = (&'a Path, Option<&'a str>, Option<&'a str>);

/// Git switches a branch: it refuses if a file is not as on the old one; then it removes each file and makes it anew.
/// The history keeps the old texts, so they count as removed on purpose.
pub fn git_switch(env: &Env, folder: &Path, files: &[Switched]) -> Result<()> {
    let lock = folder.join(".git/index.lock");
    drop(env.open(&lock, NEW)?);
    let same = files.iter().all(|(path, old, _)| read(env, path).ok().as_deref() == *old);
    let result = if same { files.iter().try_for_each(|(path, _, new)| git_puts(env, path, *new)) } else { Ok(()) };
    env.rename(&lock, &folder.join(".git/index"), Rename::Over)?;
    result
}

fn git_puts(env: &Env, path: &Path, new: Option<&str>) -> Result<()> {
    let old = read(env, path).unwrap_or_default();
    change(env, &old, new.unwrap_or_default(), || {
        if env.stat(path).is_ok() {
            env.remove(path)?;
        }
        new.map_or(Ok(()), |text| make(env, path, text).map(drop))
    })
}

/// Git merges another branch's version of one file. If this side changed it too, both stand in it between markers.
pub fn git_merge(env: &Env, path: &Path, base: &str, theirs: &str) -> Result<()> {
    let ours = read(env, path)?;
    let merged = match ours == base {
        true => theirs.to_string(),
        false => format!("<<<<<<< HEAD\n{}\n=======\n{}\n>>>>>>> theirs\n", ours.trim_end(), theirs.trim_end()),
    };
    git_puts(env, path, Some(&merged))
}

/// A scanner or an indexer opens a file, reads it, and holds it for a while.
pub fn scanner(env: &Env, path: &Path, time: Duration) -> Result<()> {
    let file = env.hold(path)?;
    read_all(env, &file)?;
    env.sleep(time);
    Ok(())
}

/// Renames a folder away and puts another in its place.
pub fn swap_folder(env: &Env, folder: &Path, aside: &Path, instead: &Path) -> Result<()> {
    env.rename(folder, aside, Rename::Over)?;
    env.rename(instead, folder, Rename::Over)
}
