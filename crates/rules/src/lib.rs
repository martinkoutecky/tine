//! What a page is made of (blocks, letters, their stamps), what an edit is and what it does. design/10-rules.md

mod apply;
mod beyond;
mod block;
mod edit;
mod looked;
mod page;
mod pages;
mod seek;
mod stamp;

pub use apply::apply;
pub use beyond::watched;
pub use block::{Block, Fate, Seat, Standing, Stretch};
pub use edit::{Change, Edit, Fresh, Letters, Place, Spot};
pub use looked::{By, Looked, counts, looked};
pub use page::{FileOf, Kind, Page};
pub use pages::{Pages, Stand};
pub use stamp::{BlockId, PageId, Run, Stamp, Stamps, TYPED_BEFORE, TYPED_NOW};
