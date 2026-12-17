use super::{newline, splice, BlockRegions, Property, Range};

/// A block's primary fold rows. Authored values can be present without an override.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FoldState {
    Absent,
    Authored,
    Expanded,
    Collapsed,
}

fn fold_row(p: &Property) -> FoldState {
    if !p.primary || !p.key.eq_ignore_ascii_case("collapsed") {
        return FoldState::Absent;
    }
    match p.value.as_str() {
        "true" => FoldState::Collapsed,
        "false" => FoldState::Expanded,
        _ => FoldState::Authored,
    }
}

fn is_folded(p: &Property) -> bool {
    fold_row(p) == FoldState::Collapsed
}

impl BlockRegions {
    /// Reads the highest-priority fold state in one pass over this block's rows.
    pub fn fold_state(&self) -> FoldState {
        let mut state = FoldState::Absent;
        for row in &self.properties {
            state = state.max(fold_row(row));
            if state == FoldState::Collapsed {
                break;
            }
        }
        state
    }

    /// Whether any primary `collapsed` row says `true`. Scans this block's rows.
    pub fn collapsed(&self) -> bool {
        self.fold_state() == FoldState::Collapsed
    }

    pub(super) fn set_fold(
        &self,
        raw: &str,
        org: bool,
        value: Option<bool>,
    ) -> Result<String, String> {
        let rows = self.properties.iter();
        let mut folded = rows.clone().filter(|p| is_folded(p));
        let open = |p: &Property| fold_row(p) == FoldState::Expanded;
        let remove = |p: &Property| (p.line, String::new());
        let (collapsed, edits, relocate) = match value {
            None => return Ok(self.remove_properties(raw, org, &is_folded)),
            Some(false) => {
                if rows.clone().any(open) {
                    return Ok(self.remove_properties(raw, org, &is_folded));
                }
                if let Some(row) = folded.next() {
                    let mut edits = vec![row.refill(raw, "false")];
                    edits.extend(folded.map(remove));
                    return Ok(splice(raw, edits));
                }
                (false, Vec::new(), false)
            }
            Some(true) => {
                let swallowed = if org || !rows.clone().any(|p| fold_row(p) != FoldState::Absent) {
                    None
                } else {
                    crate::swallowed_rows::quote_tail(raw).and_then(|tail| {
                        Some(Range(
                            tail.swallowed.first()?.line.0,
                            tail.swallowed.last()?.line.1,
                        ))
                    })
                };
                let accepted =
                    |p: &Property| !swallowed.is_some_and(|span| span.contains(p.line.0));
                if folded.clone().any(accepted) {
                    return Ok(raw.to_string());
                }
                let mut edits: Vec<_> = folded.map(remove).collect();
                if let Some(row) = rows.filter(|p| open(p)).find(|p| accepted(p)) {
                    edits.push(row.refill(raw, "true"));
                    return Ok(splice(raw, edits));
                }
                (true, edits, swallowed.is_some())
            }
        };

        let row = match (org, collapsed) {
            (true, true) => ":collapsed: true",
            (true, false) => ":collapsed: false",
            (false, true) => "collapsed:: true",
            (false, false) => "collapsed:: false",
        };
        if !org && !relocate {
            return Ok(crate::editor_text::append_markdown_property(raw, row, self));
        }
        self.add_properties(raw, org, row, true, newline(raw), edits)
    }
}
