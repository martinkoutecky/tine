use super::{newline, splice, BlockRegions, Property, Range};

fn is_fold_row(p: &Property) -> bool {
    p.primary && p.key.eq_ignore_ascii_case("collapsed")
}

fn is_folded(p: &Property) -> bool {
    is_fold_row(p) && p.value == "true"
}

impl BlockRegions {
    /// Whether any primary `collapsed` row says `true`. Scans this block's rows.
    pub fn collapsed(&self) -> bool {
        self.properties.iter().any(is_folded)
    }

    pub(super) fn set_fold(
        &self,
        raw: &str,
        org: bool,
        value: Option<bool>,
    ) -> Result<String, String> {
        let rows = self.properties.iter();
        let mut folded = rows.clone().filter(|p| is_folded(p));
        let open = |p: &Property| is_fold_row(p) && p.value == "false";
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
                let swallowed = if org || !rows.clone().any(is_fold_row) {
                    None
                } else {
                    crate::swallowed_rows::quote_tail(raw).and_then(|tail| {
                        Some(Range(tail.swallowed.first()?.0, tail.swallowed.last()?.1))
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
