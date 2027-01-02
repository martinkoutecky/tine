use crate::{PasteAt, What, Wish};
use rules::{Pages, Run, Spot, Stand};
use std::borrow::Cow;

/// The spot behind what has come there already of links that were on their way when somebody acted there (T17): he saw none
/// of them yet, and means the place behind them. `links`: the stamps their wishes were given.
pub fn behind_links(pages: &Pages, spot: Spot, links: &[Run]) -> Spot {
    if links.is_empty() {
        return spot;
    }
    let Stand::At { page, position, at } = pages.stand(spot) else { return spot };
    let Some(block) = pages.get(page).map(|p| &p.row()[position]) else { return spot };
    let mut last = None;
    for (i, letter) in block.text()[at..].char_indices() {
        let stamp = block.behind(at + i + letter.len_utf8());
        if !stamp.is_some_and(|s| links.iter().any(|run| run.holds(s))) {
            break;
        }
        last = stamp;
    }
    last.map_or(spot, |last| Spot { page, block: block.id, behind: Some(last) })
}

/// The wish at the spot he means.
pub(crate) fn as_meant<'a>(pages: &Pages, wish: &'a Wish) -> Cow<'a, Wish> {
    let Some(spot) = wish.what.at() else { return Cow::Borrowed(wish) };
    let meant = behind_links(pages, spot, &wish.given.links);
    if meant == spot {
        return Cow::Borrowed(wish);
    }
    let mut wish = wish.clone();
    wish.what.at_mut().into_iter().for_each(|at| *at = meant);
    Cow::Owned(wish)
}

impl What {
    /// Where the cursor was, if this puts something in there.
    pub fn at(&self) -> Option<Spot> {
        self.clone().at_mut().copied()
    }
    fn at_mut(&mut self) -> Option<&mut Spot> {
        match self {
            What::Attach(act) => act.at.spot_mut(),
            What::Paste(act) => act.at.spot_mut(),
            What::Complete(act) => Some(&mut act.at),
            What::Enter(act) => Some(&mut act.spot),
            What::EnterInText(act) => Some(&mut act.spot),
            What::Format(act) => Some(&mut act.at),
            What::LinkToDay(act) => Some(&mut act.spot),
            What::Type(act) => Some(&mut act.spot),
            _ => None,
        }
    }
}

impl PasteAt {
    fn spot_mut(&mut self) -> Option<&mut Spot> {
        match self {
            PasteAt::Spot(spot) => Some(spot),
            PasteAt::Blocks { .. } => None,
        }
    }
}
