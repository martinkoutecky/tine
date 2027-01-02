//! What a window holds, its unanswered wishes, and what is to be shown; without a screen. design/16-surface.md
//!
//! `Near` is all of it, in Rust, as the simulator uses it. `Window` is the same for TypeScript.

mod alike;
mod cursor;
mod find;
mod folding;
mod given;
mod held;
mod left;
mod made;
mod near;
mod nested;
mod rows;
mod search;
mod shown;
mod utf16;
mod window;

pub use alike::{begins, day_title, fits, holds, name_key, page_name, property_name, said};
pub use folding::Folding;
pub use given::{given_id, id_as_written};
pub use near::Near;
pub use search::{
    arranges_today, formula_literal, formula_name, formula_source, looks_with, search_for, search_text,
    sections_of_today, tasks_of_page,
};
pub use shown::{
    Arrow, Author, Begun, Brought, Caret, Child, Children, CodeHere, Copied, Done, Embed, Ends, Grid, Holding, Match,
    Matches, Part, PasteAs, Pastes, Planned, QueryRow, Row, RowState, Rows, SectionPage, Selected, Shape, Shown,
    Stamped, Submission, Undone, Waiting, Waypoint,
};
pub use window::Window;
