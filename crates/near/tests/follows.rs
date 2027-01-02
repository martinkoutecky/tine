//! Which pages a window holds, and what the core knows of it (W7).
mod small;
use small::*;

/// The core sends a page only to who did not follow it before, and is told only when `follows` says others than before. So one that goes
/// from one place of the window to the next between two askings is held all the time, or it would never come again.
#[test]
fn a_page_is_let_go_only_where_the_core_is_told_of_it() {
    let core = Core::of(&["- a\n", "- o\n"]);
    let mut me = Screen::of(&core, ME, &[PAGE, OTHER]);
    let followed = me.near.follows();
    let old = *me.rows.keys().max().unwrap();
    me.near.hide(old);
    me.rows.remove(&old);
    me.hear(core.page(PAGE)); // whatever else comes meanwhile
    let new = me.near.show(OTHER);
    assert_eq!(me.near.follows(), followed, "the core hears nothing of it");
    assert_eq!(me.near.rows(new).len(), 1, "and it stands there");
    me.near.hide(new);
    assert_eq!(me.near.follows(), [PAGE]);
    let again = me.near.show(OTHER);
    assert!(me.near.rows(again).is_empty(), "let go: it comes anew, as the core was told");
}
