//! Every act of every table, from every place where the cursor can be: after Undo the text and the cursor are as before,
//! after Redo as after the act (C14, T8). `Graph` does this with each wish it takes, so a new act is in it by itself.
use super::small::done;
use acts::{Back, Cursor, Outcome, Wish};
use page::{Directory, Settings};
use rules::{BlockId, Edit, PageId, Pages, Spot, Stand, apply};

pub(crate) fn there_and_back(pages: &Pages, directory: &Directory, settings: &Settings, wish: &Wish) {
    let selected = pages.iter().flat_map(|p| {
        let all: Vec<BlockId> = p.blocks().map(|b| b.id).collect();
        let each = all.iter().map(|b| vec![*b]).chain([all.clone()]).filter(|b| !b.is_empty()).collect::<Vec<_>>();
        each.into_iter().map(|blocks| Cursor::Selects { page: p.id, blocks })
    });
    let spots = spots(pages);
    for was in spots.into_iter().chain(selected).filter(|c| c.in_sight(pages, wish.given.within, &settings.quiet) == *c)
    {
        let mut wish = wish.clone();
        wish.given.cursor = was.clone();
        let Outcome::Edited(came) = done(pages, directory, settings, &wish) else {
            panic!("it hangs on the cursor: {wish:?}")
        };
        let after = apply(pages, &came.edit);
        let left = if came.cursor == Cursor::Stays { was.clone() } else { came.cursor };
        assert_eq!(left.in_sight(&after, wish.given.within, &settings.quiet), left, "it is out of sight: {wish:?}");
        let is_in_text = |cursor: &Cursor| matches!(cursor, Cursor::At(_));
        assert!(is_in_text(&left) || !is_in_text(&was), "who was writing goes on writing: {wish:?}");

        let (undo, undone) = back(pages, &came.edit, &after);
        assert_eq!(said(&undone), said(pages), "after Undo of {wish:?}");
        assert_eq!(
            seen(&undone, &was.in_sight(&undone, wish.given.within, &settings.quiet)),
            seen(pages, &was),
            "cursor after Undo of {wish:?}"
        );
        let (_, redone) = back(&after, &undo, &undone);
        assert_eq!(said(&redone), said(&after), "after Redo of {wish:?}");
        assert_eq!(
            seen(&redone, &left.in_sight(&redone, wish.given.within, &settings.quiet)),
            seen(&after, &left),
            "cursor after Redo of {wish:?}"
        );
    }
}

/// The reverse of an edit that has made `after` of `before`, and what it makes.
fn back(before: &Pages, edit: &Edit, after: &Pages) -> (Edit, Pages) {
    let back = Back::of(before, edit);
    assert!(back.stands(after), "nobody else has written, and it can't go back: {edit:?}");
    let edit = back.reverse(after);
    let pages = apply(after, &edit);
    (edit, pages)
}

/// At the start, in the middle and at the end of each row, or in the empty row.
fn spots(pages: &Pages) -> Vec<Cursor> {
    let mut spots = Vec::new();
    for page in pages.iter() {
        for block in page.row().iter().filter(|b| b.is_here()) {
            let middle = block.text().char_indices().nth(1).map_or(0, |(at, _)| at);
            let mut places = vec![0, middle, block.text().len()];
            places.dedup();
            spots.extend(
                places.iter().map(|at| Cursor::At(Spot { page: page.id, block: block.id, behind: block.behind(*at) })),
            );
        }
    }
    spots
}

type Row = (BlockId, u16, String);

pub(crate) fn said(pages: &Pages) -> Vec<(PageId, Option<String>, Vec<Row>)> {
    let rows = |p: &rules::Page| {
        p.row().iter().filter(|b| b.is_here()).map(|b| (b.id, b.depth, b.text().to_owned())).collect()
    };
    pages.iter().map(|p| (p.id, p.file.clone(), rows(p))).collect()
}

/// The row and the place in it; the selected blocks.
fn seen(pages: &Pages, cursor: &Cursor) -> (Vec<BlockId>, usize) {
    match cursor {
        Cursor::Stays => (vec![], 0),
        Cursor::Selects { blocks, .. } => (blocks.clone(), 0),
        Cursor::At(spot) => match pages.stand(*spot) {
            Stand::At { page, position, at } => (vec![pages.get(page).unwrap().row()[position].id], at),
            _ => (vec![], 0),
        },
    }
}
