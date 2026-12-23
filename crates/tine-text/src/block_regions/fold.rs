use super::{newline, same_field, splice, BlockRegions, Property};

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
    /// Last accepted boolean wins. Other authored text is not an override.
    pub fn fold_state(&self) -> FoldState {
        self.properties
            .iter()
            .fold(FoldState::Absent, |state, p| match fold_row(p) {
                FoldState::Absent => state,
                FoldState::Authored => state.max(FoldState::Authored),
                value => value,
            })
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
        let Some(collapsed) = value else {
            // Implicit expansion preserves an explicit false override.
            return Ok(self.remove_properties(raw, org, &is_folded));
        };
        // Folding moves the rows a final quote swallowed out of it; unfolding
        // changes every row where it is.
        let (stuck, own): (Vec<_>, Vec<_>) = rows
            .clone()
            .filter(|p| fold_row(p) >= FoldState::Expanded)
            .partition(|p| collapsed && self.is_swallowed(p));
        let mut edits: Vec<_> = stuck.iter().map(|p| (p.line, String::new())).collect();
        if let Some(last) = own.last() {
            if is_folded(last) == collapsed {
                return Ok(raw.to_string());
            }
            let value = if collapsed { "true" } else { "false" };
            edits.extend(own.iter().map(|p| p.refill(raw, value)));
            return Ok(splice(raw, edits));
        }
        let row = [
            ["collapsed:: false", "collapsed:: true"],
            [":collapsed: false", ":collapsed: true"],
        ][usize::from(org)][usize::from(collapsed)];
        let trailer = self.trails(raw, org, "collapsed");
        self.add_properties(raw, org, row, trailer, newline(raw), edits)
    }
    /// Whether a new Markdown row of `key` goes to the end of the block: an id or a
    /// list row does, a fold row only to join a group that does not stand at the title.
    pub(super) fn trails(&self, raw: &str, org: bool, key: &str) -> bool {
        if !same_field(key, "collapsed") {
            return same_field(key, "id") || same_field(key, "logseq.order-list-type");
        }
        let kept = |p: &&Property| p.primary && !self.is_swallowed(p);
        let rows = || self.properties.iter().filter(kept);
        !org && rows().next().is_some() && {
            let head = self.row_place(raw, org, &self.opening(raw, org));
            let group = |p: &Property| self.property_regions.get(p.region);
            !rows().any(|p| group(p).is_some_and(|r| super::at_head(raw, head, r.0)))
        }
    }
}
