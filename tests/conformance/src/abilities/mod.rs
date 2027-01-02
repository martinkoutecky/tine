//! What no command reaches, asked through one small interface.
//!
//! To connect a part of the program: implement [`Subject`] for a type of yours, only the methods you have, and in a
//! test of your crate (with `conformance` as a dev-dependency):
//!
//! ```ignore
//! let mut report = conformance::report::Report { verbose: true, ..Default::default() };
//! conformance::abilities::run(&mut Mine, &mut report);
//! assert_eq!(report.failed.len(), 0);
//! ```
//!
//! A method left as it is answers `None`, and its cases count as skipped, never as passed.

pub mod days;
pub mod export;
pub mod formulas;
pub mod names;
pub mod queries;
pub mod roundtrip;

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;

use crate::report::{Check, Fail, Report};

/// The value of a formula. `Date` is `yyyy-mm-dd`.
#[derive(Debug, Clone, PartialEq)]
pub enum Formula {
    Number(f64),
    Text(String),
    Bool(bool),
    Date(String),
    Nothing,
    Error,
}

/// What a calculator line shows beside itself.
#[derive(Debug, Clone, PartialEq)]
pub enum Calc {
    Value(String),
    Error,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    TodaysJournal,
    Page(String),
}

/// One row of a view: the block's `name:: value` lines and its built-in columns (`state`, `priority`, `tags` as a
/// list, `scheduled`, `deadline`, `page`), as `formulas/expressions.json` writes them.
pub type Row = Value;

#[allow(unused_variables)]
pub trait Subject {
    // names/
    /// `name-to-file.json`: the file stem written for a page name; `legacy` is the older format.
    fn file_stem(&mut self, name: &str, legacy: bool) -> Option<String> {
        None
    }
    /// `file-to-name.json`.
    fn page_name(&mut self, stem: &str, legacy: bool) -> Option<String> {
        None
    }
    /// `which-file.json`: of a graph with these files (paths to content, newer name format), the file the name
    /// opens.
    fn which_file(&mut self, files: &BTreeMap<String, String>, name: &str) -> Option<Option<String>> {
        None
    }
    /// `which-files-are-pages.json`; `link` is the target where the path is a symbolic link.
    fn is_page(&mut self, path: &str, hidden: &[String], link: Option<&str>) -> Option<bool> {
        None
    }
    /// `links-and-tags.json`: the link and the tag written for a name.
    fn link_and_tag(&mut self, name: &str) -> Option<(String, String)> {
        None
    }
    /// `pdf-to-highlights-page.json`: key, highlight file and notes page of a PDF.
    fn highlights_of(&mut self, asset: &str) -> Option<(String, String, String)> {
        None
    }

    // graphs/research (the rest of graphs/ is checked by the command line)
    /// The entries of a highlight file, as objects like those in `research.expected.json` (`image` may be left out).
    fn highlights(&mut self, graph: &Path, pdf: &str) -> Option<Vec<Value>> {
        None
    }
    /// The sidecar's bytes after giving highlight `id` another colour.
    fn recolour_highlight(&mut self, sidecar: &[u8], id: &str, colour: &str) -> Option<Vec<u8>> {
        None
    }
    /// `config-states/`: the values in force for this `config.edn` (`None`: no file), an object with the keys of
    /// `effective`; `null` when it cannot be read, so that the graph opens for reading only.
    fn config_in_force(&mut self, config: Option<&[u8]>) -> Option<Value> {
        None
    }

    // dates/
    /// `journal-title-formats.json` and `ordinals.json`: the title of the day `yyyy-mm-dd` under a format.
    fn journal_title(&mut self, format: &str, day: &str) -> Option<String> {
        None
    }
    /// `link-to-day.json`.
    fn day_of_link(&mut self, title_format: &str, link: &str) -> Option<Option<String>> {
        None
    }
    /// `unusable-title-formats.json`: the format used when the settings say `format`.
    fn title_format_used(&mut self, format: &str) -> Option<String> {
        None
    }
    /// `repeaters.json`: `action` on the block `before` (first line and date lines); gives those lines after, and
    /// the line the time record gets.
    fn repeat(
        &mut self,
        workflow: &str,
        local_time: &str,
        action: &str,
        before: &str,
    ) -> Option<(String, Option<String>)> {
        None
    }
    /// `relative-days.json`: a bound of `(between …)`, or with `input` an entry of `:inputs`, as `yyyy-mm-dd`.
    fn relative_day(&mut self, today: &str, text: &str, input: bool) -> Option<String> {
        None
    }

    // queries/
    /// The graph in `graph`, seen on `today` with `current_page` in view; `query` is the block's text.
    fn query(&mut self, graph: &Path, today: &str, current_page: Option<&str>, query: &str) -> Option<queries::Answer> {
        None
    }

    // formulas/
    /// `expressions.json`: `formulas` are the view's other named formulas.
    fn formula(
        &mut self,
        formula: &str,
        formulas: &BTreeMap<String, String>,
        row: &Row,
        today: &str,
    ) -> Option<Formula> {
        None
    }
    /// `stored-lines.json`: how an expression stands after `tine.formula.<name>::`, and what reading that gives.
    fn stored_formula(&mut self, expression: &str) -> Option<(String, String)> {
        None
    }
    /// `filters.json`: which rows (objects of column to text) `tine.filter` keeps, by index.
    fn filter(&mut self, filter: &str, rows: &[Row]) -> Option<Vec<usize>> {
        None
    }
    /// `column-totals.json`: a number, or a date as `Formula::Date`.
    fn column_total(&mut self, function: &str, cells: &[String]) -> Option<Formula> {
        None
    }
    /// `calculator.json`: one result for each line of a `calc` block; `None` where nothing is shown.
    fn calculate(&mut self, lines: &[String]) -> Option<Vec<Option<Calc>>> {
        None
    }

    // export/ (copy-reference and the recycled name are also checked by the command line)
    /// `copy-blocks.json`: the clipboard's plain text for the blocks of `page` selected by their first words.
    fn copy_blocks(&mut self, format: &str, page: &str, select: &[String]) -> Option<String> {
        None
    }
    /// `copy-reference.json`: `embed` or a plain reference.
    fn copy_reference(&mut self, id: &str, embed: bool) -> Option<String> {
        None
    }
    /// `paste-address-over-words.json`.
    fn paste_over(&mut self, format: &str, selected: &str, pasted: &str) -> Option<String> {
        None
    }
    /// `copied-cells.json`: the tab-separated text and the HTML offered for these cells.
    fn copy_cells(&mut self, cells: &[Vec<String>]) -> Option<(String, String)> {
        None
    }
    /// `capture.json`, from the desktop: the Markdown written for what was typed, `template` being `{:text …}`.
    fn capture_typed(&mut self, template: Option<&str>, typed: &str) -> Option<String> {
        None
    }
    /// `capture.json`, a phone's share; the time of day stands as `HH:mm`.
    fn capture_shared(&mut self, text: &str, link: &str) -> Option<String> {
        None
    }
    /// `capture-target.json`: `options` are `:quick-capture-options`.
    fn capture_target(&mut self, options: &Value, journals_on: bool, typed_page: Option<&str>) -> Option<Target> {
        None
    }
    /// `set-aside-names.json`: the path a conflicted copy (`deleted: false`) or a deleted page gets.
    fn set_aside_name(&mut self, file: &str, local_time: &str, deleted: bool) -> Option<String> {
        None
    }
    /// `tine-links.json`: `what` is `page`, `block`, `graph`, `today`, `capture` or `search`; `name` the page's name,
    /// the id or the searched text.
    fn tine_link(&mut self, what: &str, name: &str, graph: Option<&str>) -> Option<String> {
        None
    }
    /// `gitignore.json`: the `.gitignore` after automatic commits are switched on.
    fn gitignore(&mut self, before: Option<&str>) -> Option<String> {
        None
    }
    /// `commit-messages.json`: `event` is `autosave`, `initial`, `rename`, `merge` or `delete`; the pages are
    /// `Old` and `New`.
    fn commit_message(&mut self, event: &str) -> Option<String> {
        None
    }

    // round-trip/
    /// Opens the file, shows it and saves it with nothing changed; `format` is `md` or `org`.
    fn open_and_save(&mut self, format: &str, content: &[u8]) -> Option<Vec<u8>> {
        None
    }
    /// The file after one edit, under the graph's `config.edn` and, where it counts, at `local_time`.
    fn edit(&mut self, case: &roundtrip::Case) -> Option<Vec<u8>> {
        None
    }
}

/// Stands for a program of which nothing is connected: every case is skipped.
pub struct NothingConnected;
impl Subject for NothingConnected {}

/// The answer of a `Subject` method, or the skip.
pub(crate) fn connected<T>(answer: Option<T>, method: &str) -> Result<T, Fail> {
    answer.ok_or_else(|| Fail::Skip(format!("`{method}` is not connected")))
}

/// One case that asks one method and compares.
pub(crate) fn ask<T: PartialEq + std::fmt::Debug>(
    report: &mut Report,
    name: String,
    method: &str,
    wanted: T,
    answer: impl FnOnce() -> Option<T>,
) {
    report
        .case(name, || -> Check { crate::report::same(&format!("`{method}`"), wanted, connected(answer(), method)?) });
}

pub fn run(s: &mut dyn Subject, report: &mut Report) {
    names::run(s, report);
    days::run(s, report);
    queries::run(s, report);
    formulas::run(s, report);
    export::run(s, report);
    roundtrip::run(s, report);
}
