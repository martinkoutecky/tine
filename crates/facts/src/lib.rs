//! Answers about the graph, computed from a snapshot. design/15-facts.md

mod answer;
mod arranged;
mod asked;
mod brought;
mod compared;
mod computed;
mod endings;
mod fields;
pub mod formula;
mod heads;
mod html;
mod lens;
mod lists;
mod material;
mod names;
mod narrowed;
/// Chinese names found by Pinyin. Public for its tests alone.
pub mod pinyin;

mod own_html;
mod print;
mod publication;
mod query;
mod sieve;
mod site;
mod take;
mod target;
pub mod totals;
mod used;
mod walk;
mod web;
mod words;

pub use answer::{
    Above, Answer, Around, Arranged, AskedQuery, Building, BySound, Cell, Found, Group, Hit, InColumn, Mentioned, Name,
    NotRead, Outline, OutlineOf, OutlineRow, Piece, Proposal, Question, Quotable, Quote, Section, Totalled, Used,
    Whole,
};
pub use asked::{Asked, Liking, answer, answer_and};
pub use brought::AnswerLabels;
pub use lists::{Lists, Meanwhile};
pub use material::{Material, MaterialPage, OfSettings};
pub use print::{PrintLabels, PrintPage, PrintState, Printable};
pub use publication::{AllOfIt, NotPublished, Publication, Selected, StandingQuery, View};
pub use query::Clock;
pub use site::{Attachment, Attachments, Drawn, FORMULAS, OWN_STYLE, STYLE, Site, SiteWords, sign_of};
pub use take::{
    AddressKind, Take, TakeFormat, TakeFrom, TakeIndent, TakeLabels, TakeNote, TakeState, Taken, address_kind,
};
pub use used::{PropertyKind, ValueKind};

use page::Snapshot;

/// One question, asked once.
pub fn ask(graph: &Snapshot, clock: Clock, lists: &mut Lists, question: &Question, most: usize) -> Answer {
    let mut asked = Asked::new(question.clone(), most);
    let mut last = None;
    answer(graph, clock, lists, &mut [&mut asked], |_, answer| last = Some(answer));
    last.expect("nobody else can stop it")
}
