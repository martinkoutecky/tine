//! What a save that a crash interrupted left beside its page, and the rule by
//! which the next start takes it.
use std::collections::BTreeSet;
use std::{fs, io, path::Path, path::PathBuf};

use super::{conflict_copy, holds, now, parse_temp_name, EntryKind, TempTag, TEMP_NAME_FLOOR};

/// The sequence of each prepared write this process holds now: its temporary
/// is no leftover.
static WRITING: std::sync::Mutex<BTreeSet<u64>> = std::sync::Mutex::new(BTreeSet::new());

/// The file name a replacing save wrote the temporary `name` for, and whether
/// `name` is its displaced name ([`TempTag::Displaced`]) or the unpublished
/// one: what a launch listing hands to [`keep_displaced`]. `None` for another
/// kind of temporary, and for an unpublished name that may be cut
/// ([`temp_path`] cuts to at least [`TEMP_NAME_FLOOR`] bytes, less at most 3
/// of a character): a cut name can be another file's.
pub fn interrupted_save(name: &str) -> Option<(&str, bool)> {
    let (target, tag) = parse_temp_name(name)?;
    let displaced = tag == TempTag::Displaced.suffix();
    let whole = name.len() < TEMP_NAME_FLOOR - 3;
    (displaced || tag == TempTag::Replace.suffix() && whole).then_some((target, displaced))
}

pub(super) fn writing() -> std::sync::MutexGuard<'static, BTreeSet<u64>> {
    WRITING.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether the writer that the temporary `name` tells by pid and sequence is
/// still at work, as far as this process can know: this process itself, or
/// another running process of this machine (on Windows: unknown, no). A pid
/// taken over by another program only delays its leftover to a later start.
fn writer_runs(name: &str) -> bool {
    let mut parts = name.trim_end_matches(".tmp").rsplit('.');
    let seq = parts.next().and_then(|part| part.parse::<u64>().ok());
    let pid = parts.next().and_then(|part| part.parse::<u32>().ok());
    let (Some(seq), Some(pid)) = (seq, pid) else {
        return false;
    };
    if pid == std::process::id() {
        return writing().contains(&seq);
    }
    #[cfg(unix)]
    {
        // SAFETY: signal 0 only asks whether the process exists.
        i32::try_from(pid).is_ok_and(|pid| {
            pid > 0
                && (unsafe { libc::kill(pid, 0) } == 0
                    || io::Error::last_os_error().raw_os_error() == Some(libc::EPERM))
        })
    }
    #[cfg(not(unix))]
    false
}

/// Launch's rule for one entry a listing found under a displaced name, or
/// one file under an unpublished save's name ([`interrupted_save`]), which
/// a save that a crash interrupted left. It never writes, names or removes a
/// page: a leftover is removed when its text is known, else it is offered.
///
/// A regular file whose text the page, or one of the bytes `known` names for
/// that page (a durable record's base or text), already holds is removed. A
/// displaced file must equal one of them, since it can be another program's
/// text. An unpublished file is Tine's own and may be cut off or empty: it
/// is also removed when it is a beginning of one of them, and stays when it is
/// one only without the damage at its end ([`written_part`]). Any other regular
/// file is moved to a conflict copy beside that page, dated as the file is.
/// A displaced directory is moved back to that page's name when nothing
/// stands there; anything else, and anything a move cannot place (every copy
/// name taken, an I/O error), stays, with a fixed diagnostic line (no path:
/// I-5). An entry gone since the listing is left alone. Launch never
/// exchanges. Returns the copy made. Cost: no listing; one read of the entry
/// and of the page, then one rename or unlink; no lock: every move is
/// no-replace.
pub fn keep_displaced<B: AsRef<[u8]>>(
    entry: &Path,
    kind: EntryKind,
    known: impl FnOnce(&Path) -> Vec<B>,
) -> Option<PathBuf> {
    let name = entry.file_name().and_then(|name| name.to_str())?;
    let (page, displaced) = interrupted_save(name)?;
    if !displaced && (kind != EntryKind::File || writer_runs(name)) {
        return None;
    }
    let page = entry.with_file_name(page);
    let placed = match kind {
        EntryKind::File => keep_text(entry, &page, displaced, &known(&page)),
        EntryKind::Dir => crate::no_replace::move_file_noreplace(entry, &page).map(|()| None),
        EntryKind::Other => Err(io::ErrorKind::Unsupported.into()),
    };
    match placed {
        Ok(copy) => copy,
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(_) => {
            tine_base::diag_line::diagnostic_line(
                "An interrupted save's file stays under its hidden name",
            );
            None
        }
    }
}

/// [`keep_displaced`] for a regular file.
fn keep_text<B: AsRef<[u8]>>(
    entry: &Path,
    page: &Path,
    displaced: bool,
    known: &[B],
) -> io::Result<Option<PathBuf>> {
    let made = fs::symlink_metadata(entry)?
        .modified()
        .unwrap_or_else(|_| now());
    let current = fs::read(page).ok();
    let mut texts = known.iter().map(AsRef::as_ref).chain(current.as_deref());
    let own = if displaced {
        texts.any(|text| holds(entry, text).unwrap_or(false))
    } else {
        let held = fs::read(entry)?;
        let text = written_part(&held);
        let texts: Vec<_> = texts.collect();
        let beginning = |part: &[u8]| texts.iter().any(|known| known.starts_with(part));
        let own = held.is_empty() || beginning(&held);
        if !own && (text.is_empty() || beginning(text)) {
            // Nothing to offer, but not exactly a known text either.
            return Ok(None);
        }
        if !own && text.len() < held.len() {
            let file = fs::File::options().write(true).open(entry)?;
            file.set_len(text.len() as u64)?;
        }
        own
    };
    if own {
        return fs::remove_file(entry).map(|()| None);
    }
    conflict_copy(entry, page, made).map(Some)
}

/// What a write cut off by a crash certainly wrote of a text: without the
/// zero bytes a power loss can leave at the end, and without a last
/// character that is only partly there.
fn written_part(held: &[u8]) -> &[u8] {
    let end = held.iter().rposition(|byte| *byte != 0);
    let held = &held[..end.map_or(0, |at| at + 1)];
    match std::str::from_utf8(held) {
        Err(error) if error.error_len().is_none() => &held[..error.valid_up_to()],
        _ => held,
    }
}
