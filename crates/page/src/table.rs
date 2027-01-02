//! A table written as text (chapter 03): where its cells stand. What a cell says is told by the parser, so a `|` in code or in
//! a link is none of its edges.
use crate::Kind;
use crate::meaning::own;
use crate::paint::{MarkKind, Marks, covered};
use lsdoc::ast::{Align, Inline, Span};
use serde::{Deserialize, Serialize};
use std::ops::Range;
use ts_rs::TS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Side {
    Left,
    Center,
    Right,
}

impl From<&Align> for Side {
    fn from(align: &Align) -> Side {
        match align {
            Align::Left => Side::Left,
            Align::Center => Side::Center,
            Align::Right => Side::Right,
        }
    }
}

impl Marks<'_> {
    pub(crate) fn table(&mut self, span: Span, rows: &[&Vec<Vec<Inline>>], head: bool, sides: &[Option<Align>]) {
        let lines = self.lines(own(span));
        let Some((first, last)) = lines.first().zip(lines.last()) else { return };
        let whole = first.start..last.end;
        let mut cells = Vec::new();
        let mut spare = lines.len().saturating_sub(rows.len());
        let mut lines = lines.iter();
        for row in rows {
            // the lines between them that are only lines
            let line = lines.find(|line| {
                let is_line = spare > 0 && is_only_line(&self.text[(*line).clone()]);
                spare -= usize::from(is_line);
                !is_line
            });
            let Some(line) = line else { return };
            cells.extend(self.cells(line, row));
        }
        self.add(whole, MarkKind::Table { head, sides: sides.iter().map(|s| s.as_ref().map(Side::from)).collect() });
        for cell in cells {
            self.add(cell, MarkKind::Cell);
        }
    }

    /// Each with the `|` in front of it.
    fn cells(&self, line: &Range<usize>, row: &[Vec<Inline>]) -> Vec<Range<usize>> {
        let edge = |from: usize| self.text[from..line.end].find('|').map(|at| from + at);
        let mut from = line.start;
        let mut starts = Vec::new();
        for (i, cell) in row.iter().enumerate() {
            let words = covered(cell).filter(|words| from <= words.start && words.end <= line.end);
            let start = match (&words, edge(from)) {
                (Some(words), Some(at)) if i > 0 || at < words.start => at,
                (None, Some(at)) => at,
                _ => from, // the first without an edge
            };
            starts.push(start);
            from = words.map_or((start + 1).min(line.end), |words| words.end);
        }
        let end = edge(from).unwrap_or(line.end);
        starts.iter().zip(starts[1..].iter().chain([&end])).map(|(a, b)| *a..*b).collect()
    }
}

/// A table of these cells, written as text; a line across stands under the first row.
pub fn table_of(rows: &[Vec<String>], kind: Kind) -> String {
    let (edge, between) = if kind == Kind::Org { ("\\vert{}", "+") } else { ("\\|", "|") };
    let line = |row: &Vec<String>| {
        let cells: Vec<_> = row.iter().map(|cell| cell.replace('|', edge).replace('\n', " ")).collect();
        format!("| {} |", cells.join(" | "))
    };
    let mut lines: Vec<String> = rows.iter().map(line).collect();
    if let Some(head) = rows.first() {
        lines.insert(1, format!("|{}|", vec!["---"; head.len()].join(between)));
    }
    lines.join("\n")
}

fn is_only_line(line: &str) -> bool {
    line.contains('-') && line.chars().all(|c| matches!(c, '|' | '-' | '+' | ':' | ' ' | '\t'))
}
