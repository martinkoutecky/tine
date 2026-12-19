use super::{newline, splice, BlockRegions, Property};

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
    pub(crate) fn is_swallowed(&self, p: &Property) -> bool {
        self.swallowed_region.0 == Some(p.region)
    }
    pub fn set_swallowed_region(&mut self, region: usize) {
        self.swallowed_region.0 = (region < self.property_regions.len()).then_some(region);
    }
    /// Reads the highest-priority fold state in one pass over this block's rows.
    pub fn fold_state(&self) -> FoldState {
        self.properties
            .iter()
            .map(fold_row)
            .max()
            .unwrap_or(FoldState::Absent)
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
        let (collapsed, edits) = match value {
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
                (false, Vec::new())
            }
            Some(true) => {
                let accepted = |p: &Property| org || !self.is_swallowed(p);
                if folded.clone().any(accepted) {
                    return Ok(raw.to_string());
                }
                let mut edits: Vec<_> = folded.map(remove).collect();
                if let Some(row) = rows.clone().filter(|p| open(p)).find(|p| accepted(p)) {
                    edits.push(row.refill(raw, "true"));
                    return Ok(splice(raw, edits));
                }
                (true, edits)
            }
        };

        let row = [
            ["collapsed:: false", "collapsed:: true"],
            [":collapsed: false", ":collapsed: true"],
        ][usize::from(org)][usize::from(collapsed)];
        let head = self.head_end(raw, org);
        let kept = |p: &&Property| p.primary && !self.is_swallowed(p);
        let at_head = |p: &Property| {
            self.property_regions
                .get(p.region)
                .is_some_and(|r| super::at_head(raw, head, r.0))
        };
        let trailer = !org && rows.clone().any(|p| kept(&p)) && !rows.filter(kept).any(at_head);
        self.add_properties(raw, org, row, trailer, newline(raw), edits)
    }
}
