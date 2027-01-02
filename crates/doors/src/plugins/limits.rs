//! What a plugin may use. These numbers stand here alone.

/// So much a program may hold for itself: an honest one that lays out 10,000 blocks stays under 400 MB in the trial, and one that
/// eats without end is ended long before the computer is short of memory. WebKit's own limit came too late (2 GB).
pub const MEMORY: u64 = 600_000_000;

/// How often that is looked at, while one runs: an eater takes some 2 GB a second.
pub const LOOK: std::time::Duration = std::time::Duration::from_millis(100);

/// So much of what a program says is on its way at a time, in letters; the rest waits in its own process. A flood then stays
/// there, and the app's thread that draws and takes keys is never busy with one batch for longer than a few milliseconds.
pub const BATCH: usize = 64_000;

/// A single line can't be handed on in parts, so a longer one is refused to the program, as an error that it can catch.
pub const LINE: usize = 8_000_000;

/// So long without a line in or out, and one rests that the door doesn't need. It holds some 40 MB, and the next press waits up to
/// half a second for it; who presses again and again never waits.
pub(crate) fn rest() -> std::time::Duration {
    crate::trial::plugins_rest().unwrap_or(std::time::Duration::from_secs(60))
}

/// So long a plugin may be at what it was given last, while it waits for nothing of ours: then it is ended, and the press with it.
/// It holds up nobody, so the time is long enough for real work on a slow computer; he can take the press back at once by Undo.
pub(crate) fn time() -> std::time::Duration {
    crate::trial::plugins_time().unwrap_or(std::time::Duration::from_secs(30))
}

/// A change may have so many letters: the authority does nothing else while it writes them.
pub(crate) const CHANGE: usize = 1_000_000;

/// So many changes one press may wish for. Each is made as quickly as Tine can, so this isn't there for speed: one that goes round
/// and round would write into the notes for ever. Who has more puts several blocks into one change.
pub(crate) const CHANGES: usize = 50_000;

/// Entries of one plugin, and letters in the name of one: a list that somebody reads.
pub(crate) const ENTRIES: usize = 500;
pub(crate) const LABEL: usize = 100;
