//! Pages of which somebody holds only what he shows. Whoever goes along the row of one and comes to a gap, or asks for a block that
//! isn't held, is noted here. So what he has made of it doesn't count (`acts`: `NotHere`), and nobody who writes an act has to
//! think of it: a `Result` at each of these places could be passed over, as `else { return Ok(()) }` does.
use std::cell::Cell;

thread_local! {
    /// `None`: nobody would hear of it.
    static REACHED: Cell<Option<bool>> = const { Cell::new(None) };
}

/// Somebody has walked to where the page isn't held.
pub(crate) fn reaches() {
    debug_assert!(REACHED.get().is_some(), "a gap in a page, and whoever came to it goes on as if nothing stood there");
    misses();
}
/// Somebody was told that it isn't held, and may have taken that for "is not there".
pub(crate) fn misses() {
    REACHED.set(REACHED.get().map(|_| true));
}

/// Did it come to what isn't held? Of two around each other both hear it.
pub fn watched<T>(what: impl FnOnce() -> T) -> (T, bool) {
    let before = REACHED.replace(Some(false));
    let done = what();
    let is_reached = REACHED.replace(before) == Some(true);
    if is_reached {
        misses();
    }
    (done, is_reached)
}
