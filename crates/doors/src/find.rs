//! The one place where a block is found by its name `PAGE/POS~FP` (N8).
use authority::{Block, BlockId, Page};
use page::{GivenId, Kind, Print, print_of_all, print_of_rows};
use std::sync::Arc;

/// `POS~FP` of a block: `2.1`, and a short mark of what was read. Its first part is of the block, and finds it; the second is of
/// all that stands under it, if something does, and only who takes that away as well needs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Mark {
    pub position: Vec<usize>,
    pub print: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Name {
    /// The page's name, and where on it.
    OnPage(String, Mark),
    /// Its `id::`.
    Id(GivenId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum NotFound {
    /// Its words are gone, or it is.
    Changed,
    /// Several blocks have these words.
    Ambiguous,
}

pub(crate) fn name_of(block: &str) -> Option<Name> {
    if GivenId::of(block).is_usual() {
        return Some(Name::Id(block.into()));
    }
    let (page, rest) = block.rsplit_once('/')?;
    let (position, print) = match rest.split_once('~') {
        Some((position, print)) => (position, Some(print.to_lowercase())),
        None => (rest, None),
    };
    let position = position.split('.').map(|n| n.parse().ok().filter(|n| *n > 0)).collect::<Option<Vec<_>>>()?;
    (!page.is_empty()).then(|| Name::OnPage(page.into(), Mark { position, print }))
}

/// A block of a page as commands name it.
pub(crate) struct Placed<'a> {
    pub position: Vec<usize>,
    pub block: &'a Arc<Block>,
    /// What stands under it is in here, if something does.
    behind: &'a [Arc<Block>],
    kind: Kind,
}

impl Placed<'_> {
    pub(crate) fn name(&self) -> String {
        let position: Vec<String> = self.position.iter().map(usize::to_string).collect();
        format!("{}~{}", position.join("."), self.mark())
    }
    /// What the name vouches for: the block as it is, and what is under it.
    pub(crate) fn mark(&self) -> String {
        let mut under =
            self.behind.iter().take_while(|b| b.depth > self.block.depth).filter(|b| b.is_here()).peekable();
        let below = under.peek().is_some().then(|| short(print_of_rows(under)));
        self.own_mark() + &below.unwrap_or_default()
    }
    /// Reads the text, which is what costs on a long page.
    fn own_mark(&self) -> String {
        short(print_of_all(self.block, self.kind))
    }
}

/// Eight of its thirteen digits: two blocks with other words have the same once in four thousand million.
const DIGITS: usize = 8;
fn short(print: Print) -> String {
    format!("{:013x}", print.0)[..DIGITS].into()
}

pub(crate) fn placed(page: &Page) -> impl Iterator<Item = Placed<'_>> {
    let kind: Kind = page.kind();
    let mut above: Vec<(u16, usize)> = Vec::new(); // depth and number of the last block of each level
    let here = page.row().iter().enumerate().skip(1).filter(|(_, b)| b.is_here());
    here.map(move |(at, block)| {
        while above.last().is_some_and(|(depth, _)| *depth > block.depth) {
            above.pop();
        }
        match above.last_mut() {
            Some((depth, number)) if *depth == block.depth => *number += 1,
            _ => above.push((block.depth, 1)),
        }
        Placed {
            position: above.iter().map(|(_, number)| *number).collect(),
            block,
            behind: &page.row()[at + 1..],
            kind,
        }
    })
}

/// The only block that says this. The position does not decide between several, as what stands above may have changed;
/// it decides alone where there is no mark, which is for a page that was proved to be as it was read.
pub(crate) fn find(page: &Page, mark: &Mark) -> Result<BlockId, NotFound> {
    let mut fitting = placed(page).filter(|p| match &mark.print {
        Some(print) => print.get(..DIGITS) == Some(&p.own_mark()),
        None => p.position == mark.position,
    });
    match (fitting.next(), fitting.next()) {
        (Some(one), None) => Ok(one.block.id),
        (None, _) => Err(NotFound::Changed),
        (Some(_), Some(_)) => Err(NotFound::Ambiguous),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use authority::{PageId, Stamp};

    fn stamp(count: u64) -> Stamp {
        serde_json::from_value(serde_json::json!(count)).expect("a stamp is a number")
    }
    pub(crate) fn page(blocks: &[(u16, &str)]) -> Page {
        let mut row = vec![Arc::new(Block::new(BlockId(stamp(1)), 0, String::new(), stamp(1)))];
        for (n, (depth, text)) in blocks.iter().enumerate() {
            let first = 1_000 * (n as u64 + 1);
            row.push(Arc::new(Block::new(BlockId(stamp(first)), *depth, text.to_string(), stamp(first + 1))));
        }
        Page::of(PageId(stamp(2)), "A".into(), "pages/A.md", row)
    }
    fn names(page: &Page) -> Vec<String> {
        placed(page).map(|p| p.name()).collect()
    }

    #[test]
    fn names_are_read_back() {
        let mark = |print: Option<&str>| Mark { position: vec![2, 1], print: print.map(str::to_owned) };
        assert_eq!(name_of("Shed/Tools/2.1~AB12"), Some(Name::OnPage("Shed/Tools".into(), mark(Some("ab12")))));
        assert_eq!(name_of("a/2.1"), Some(Name::OnPage("a".into(), mark(None))));
        for nothing in ["a", "a/", "a/b", "/1", "a/0", "a/1.~x"] {
            assert_eq!(name_of(nothing), None, "{nothing}");
        }
    }

    #[test]
    fn a_block_is_found_where_it_has_gone() {
        let before = page(&[(0, "one"), (1, "child"), (1, "other child"), (0, "two")]);
        let positions: Vec<_> =
            names(&before).iter().map(|n| n.split('~').next().unwrap_or_default().to_owned()).collect();
        assert_eq!(positions, ["1", "1.1", "1.2", "2"]);
        let after = page(&[(0, "new"), (0, "one"), (0, "two"), (0, "child")]);
        for name in names(&before) {
            let Some(Name::OnPage(_, mark)) = name_of(&format!("A/{name}")) else { panic!("{name}") };
            match find(&after, &mark) {
                Ok(found) => {
                    let is = &names(&after)[after.position(found).unwrap() - 1];
                    assert_eq!(is.split_once('~').unwrap().1[..DIGITS], mark.print.unwrap()[..DIGITS]);
                }
                Err(e) => assert_eq!((name.starts_with("1.2"), e), (true, NotFound::Changed)),
            }
        }
    }

    /// Folding and an `id::` come without anybody having written; each blank was read, and so was what stands under it.
    #[test]
    fn a_name_vouches_for_what_was_read() {
        let first = |blocks: &[(u16, &str)]| names(&page(blocks)).remove(0);
        let name = first(&[(0, "a b")]);
        assert_eq!(first(&[(0, "a b\ncollapsed:: true\nid:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001")]), name);
        assert_ne!(first(&[(0, "a  b")]), name);
        let with_one = first(&[(0, "a b"), (1, "c")]);
        assert!(with_one != name && with_one.starts_with(&name), "{with_one}");
        assert_ne!(first(&[(0, "a b"), (1, "c "), (0, "d")]), with_one);
        assert_eq!(first(&[(0, "a b"), (1, "c"), (0, "d")]), with_one);
    }

    #[test]
    fn two_that_look_the_same_are_not_guessed() {
        let page = page(&[(0, "same"), (0, "same")]);
        let Some(Name::OnPage(_, mark)) = name_of(&format!("A/{}", names(&page)[1])) else { panic!() };
        assert_eq!(find(&page, &mark), Err(NotFound::Ambiguous));
        assert!(find(&page, &Mark { print: None, ..mark }).is_ok());
    }
}
