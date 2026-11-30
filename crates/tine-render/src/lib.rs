//! What a block shows: its shown text as pieces with the stored bytes each comes
//! from ([`shown`]), the render facts every renderer answers alike
//! ([`render_facets`]), and the callout lead rule ([`callout_lead`]).

mod callout;
pub mod render_facets;
mod shown;

pub use callout::{callout_lead, CalloutLead};
pub use shown::{shown, Class, Generated, Kind, Piece, ShownOptions, ShownText};
