//! The conditions of a query, made ready to be asked of many blocks and pages (chapter 08).
use crate::compared::{Comparison, One, values};
use crate::lens::Lens;
use crate::lists::key_of;
use crate::target::Target;
use crate::web::{Ground, Names};
use crate::words::Words;
use memchr::memmem::Finder;
use page::{DateKind, Day, How, Moment, Priority, PropertyName, Said, Settings, State, fold};
use queries::{Around, BlockInput, Condition, Fact, NotRun, WhyNotRun};
use regex::Regex;
use rules::{BlockId, Page};
use std::cell::Cell;

/// `Condition`, made ready.
pub(crate) enum Sieve {
    All(Vec<Sieve>),
    Any(Vec<Sieve>),
    Not(Box<Sieve>),
    Block(Box<Test>),
    Page(Box<OfPage>),
    Value(Box<Comparison>),
    /// Blocks round one on its page.
    Some(Round, Box<Sieve>),
    /// The values of a property, one after the other.
    Values(Box<Seeker>, Box<Sieve>),
    ValuesOfPage(PropertyName, Box<Sieve>),
}

/// Which blocks are asked in place of one.
#[derive(Clone, Copy)]
pub(crate) enum Round {
    Children,
    Parent,
    ParentOrPage,
    Above,
    Below,
}

/// Of a block.
pub(crate) enum Test {
    Block(BlockInput, BlockInput, BlockId),
    Links {
        page: Target,
        state: Option<State>,
        priority: Option<Priority>,
        itself: bool,
    },
    LinksToOneOf(Names),
    /// Directly under this one.
    Under(Option<BlockId>),
    Tag(String),
    Holds(Finder<'static>),
    Text(Comparison),
    Words(Words),
    /// The blocks of the page, taken together, but this one.
    PageHolds(Words, Option<BlockId>),
    Expression(Regex),
    State(Vec<State>),
    Priority(Vec<Priority>),
    Has(Seeker),
    Says(Seeker, Comparison),
    Dated(DateKind, Day, Day),
    /// In milliseconds since 1970.
    Since(PropertyName, Option<i64>, Option<i64>),
}

pub(crate) enum OfPage {
    Name(Comparison),
    NameAbove(Comparison),
    Under(Target),
    Has(PropertyName),
    Says(PropertyName, Comparison),
    Tagged(Vec<Target>),
    IsDay(Day, Day),
    /// What rests on other pages than the one looked at was found out before.
    IsOneOf(Names),
}

/// The name of a property, and what stands in every block that has it.
pub(crate) struct Seeker {
    name: PropertyName,
    word: Finder<'static>,
}

/// What a query rests on besides the pages that are looked at.
#[derive(PartialEq)]
pub(crate) enum Rest<'a> {
    Target(&'a Target),
    Names(&'a Names),
}

impl Sieve {
    pub(crate) fn new(what: &Condition, ground: &Ground) -> Result<Self, NotRun> {
        let all = |these: &[Condition]| -> Result<Vec<_>, _> { these.iter().map(|c| Sieve::new(c, ground)).collect() };
        Ok(match what {
            Condition::All(these) => Sieve::All(all(these)?),
            Condition::Any(these) => Sieve::Any(all(these)?),
            Condition::Not(this) => Sieve::Not(Box::new(Sieve::new(this, ground)?)),
            Condition::Is(Fact::Value(compared)) => Sieve::Value(Box::new(Comparison::new(compared, ground.graph)?)),
            Condition::Is(fact) if fact.is_of_page() => Sieve::Page(Box::new(OfPage::new(fact, ground)?)),
            Condition::Is(fact) => Sieve::Block(Box::new(Test::new(fact, ground)?)),
            Condition::Some(around, this) => {
                let one = |round| Ok(Sieve::Some(round, Box::new(Sieve::new(this, ground)?)));
                match around {
                    Around::Children => one(Round::Children)?,
                    Around::Parent => one(Round::Parent)?,
                    Around::Above => one(Round::Above)?,
                    Around::Below => one(Round::Below)?,
                    Around::Values(name) => {
                        Sieve::Values(Box::new(Seeker::new(name, ground)), Box::new(Sieve::new(this, ground)?))
                    }
                    Around::ValuesOfPage(name) => {
                        Sieve::ValuesOfPage(name.clone(), Box::new(Sieve::new(this, ground)?))
                    }
                    Around::PagesItLinksTo => Sieve::Block(Box::new(Test::LinksToOneOf(ground.pages(around, this)?))),
                    Around::Blocks | Around::LinksTo | Around::LinkedFrom | Around::Within(..) => {
                        Sieve::Page(Box::new(OfPage::IsOneOf(ground.pages(around, this)?)))
                    }
                }
            }
        })
    }

    /// Those of these rows that fit.
    pub(crate) fn fitting(&self, lens: &mut Lens, mut rows: Vec<usize>, skipped: &Cell<usize>) -> Vec<usize> {
        match self {
            _ if rows.is_empty() => rows,
            Sieve::All(these) => these.iter().fold(rows, |rows, one| one.fitting(lens, rows, skipped)),
            Sieve::Any(these) => {
                let (mut found, mut left) = (Vec::new(), rows);
                for one in these {
                    let fit = one.fitting(lens, left.clone(), skipped);
                    left.retain(|row| fit.binary_search(row).is_err());
                    found.extend(fit);
                }
                found.sort_unstable();
                found
            }
            Sieve::Not(this) => {
                let fit = this.fitting(lens, rows.clone(), skipped);
                rows.retain(|row| fit.binary_search(row).is_err());
                rows
            }
            Sieve::Block(test) => test.fitting(lens, rows, skipped),
            Sieve::Page(_) | Sieve::ValuesOfPage(..) => {
                if self.fits_page(lens.name, lens.said_by_page, lens.settings, skipped) { rows } else { vec![] }
            }
            Sieve::Some(round, this) => {
                let all = lens.rows();
                let fit = this.fitting(lens, all, skipped);
                let is_beside = round.beside(lens.page, &fit);
                rows.retain(|row| is_beside[*row]);
                rows
            }
            Sieve::Values(property, this) => {
                let settings = lens.settings;
                property.retain(lens, &mut rows, |said| {
                    values(said, &property.name).any(|one| this.fits_value(one, settings, skipped))
                });
                rows
            }
            Sieve::Value(_) => unreachable!("a value is asked about only within a property"),
        }
    }

    /// Does a page fit? All that is asked is about pages.
    pub(crate) fn fits_page(&self, name: &str, said: &[Said], settings: &Settings, skipped: &Cell<usize>) -> bool {
        let fits = |one: &Sieve| one.fits_page(name, said, settings, skipped);
        match self {
            Sieve::All(these) => these.iter().all(fits),
            Sieve::Any(these) => these.iter().any(fits),
            Sieve::Not(this) => !fits(this),
            Sieve::Page(test) => test.fits(name, said, settings, skipped),
            Sieve::ValuesOfPage(name, this) => values(said, name).any(|one| this.fits_value(one, settings, skipped)),
            _ => unreachable!("a page is asked only what is true of pages"),
        }
    }

    fn fits_value(&self, one: One, settings: &Settings, skipped: &Cell<usize>) -> bool {
        match self {
            Sieve::All(these) => these.iter().all(|this| this.fits_value(one, settings, skipped)),
            Sieve::Any(these) => these.iter().any(|this| this.fits_value(one, settings, skipped)),
            Sieve::Not(this) => !this.fits_value(one, settings, skipped),
            Sieve::Value(comparison) => comparison.property(one, settings, skipped),
            _ => unreachable!("a value is asked only what is true of values"),
        }
    }

    pub(crate) fn rests_on<'a>(&'a self, take: &mut impl FnMut(Rest<'a>)) {
        let compared = |comparison: &'a Comparison| comparison.target().map(Rest::Target);
        match self {
            Sieve::All(these) | Sieve::Any(these) => these.iter().for_each(|one| one.rests_on(take)),
            Sieve::Not(this) | Sieve::Some(_, this) | Sieve::Values(_, this) | Sieve::ValuesOfPage(_, this) => {
                this.rests_on(take);
            }
            Sieve::Value(comparison) => compared(comparison).into_iter().for_each(take),
            Sieve::Block(test) => match &**test {
                Test::Links { page, .. } => take(Rest::Target(page)),
                Test::LinksToOneOf(names) => take(Rest::Names(names)),
                Test::Text(comparison) | Test::Says(_, comparison) => compared(comparison).into_iter().for_each(take),
                _ => {}
            },
            Sieve::Page(test) => match &**test {
                OfPage::Name(comparison) | OfPage::NameAbove(comparison) | OfPage::Says(_, comparison) => {
                    compared(comparison).into_iter().for_each(take);
                }
                OfPage::Under(page) => take(Rest::Target(page)),
                OfPage::Tagged(pages) => pages.iter().map(Rest::Target).for_each(take),
                OfPage::IsOneOf(names) => take(Rest::Names(names)),
                OfPage::Has(_) | OfPage::IsDay(..) => {}
            },
        }
    }
}

impl Round {
    /// By their positions, the blocks that have one of these at that place. Nothing stands under the head.
    fn beside(self, page: &Page, fit: &[usize]) -> Vec<bool> {
        let row = page.row();
        let (mut is_fit, mut found) = (vec![false; row.len()], vec![false; row.len()]);
        fit.iter().for_each(|i| is_fit[*i] = true);
        let mut above: Vec<usize> = Vec::new();
        for (i, block) in row.iter().enumerate().skip(1).filter(|(_, b)| b.is_here()) {
            while above.last().is_some_and(|last| row[*last].depth >= block.depth) {
                above.pop();
            }
            let parent = above.last().copied();
            match self {
                Round::Children if is_fit[i] => parent.into_iter().for_each(|parent| found[parent] = true),
                Round::Below if is_fit[i] => {
                    // above one that is found all others are found already
                    for parent in above.iter().rev() {
                        if std::mem::replace(&mut found[*parent], true) {
                            break;
                        }
                    }
                }
                Round::Parent => found[i] = parent.is_some_and(|parent| is_fit[parent]),
                Round::ParentOrPage => found[i] = is_fit[parent.unwrap_or(0)],
                Round::Above => found[i] = parent.is_some_and(|parent| is_fit[parent] || found[parent]),
                Round::Children | Round::Below => {}
            }
            above.push(i);
        }
        found
    }
}

impl Seeker {
    fn new(name: &PropertyName, ground: &Ground) -> Self {
        // between its words there may be other signs in the text (chapter 05)
        let first = name.as_page().split('-').find(|word| !word.is_empty()).unwrap_or(name.as_page());
        let word = Finder::new(&fold(first, ground.graph.settings.accents_count)).into_owned();
        Seeker { name: name.clone(), word }
    }

    fn retain(&self, lens: &mut Lens, rows: &mut Vec<usize>, is_good: impl Fn(&[Said]) -> bool) {
        let fit = lens.holding(&self.word, |_, _| true);
        rows.retain(|row| fit.binary_search(row).is_ok() && is_good(&lens.said(*row)));
    }
}

impl Test {
    fn new(fact: &Fact, ground: &Ground) -> Result<Self, NotRun> {
        let graph = ground.graph;
        let since_1970 = |moment: &Option<Moment>| moment.map(ground.clock.since_1970);
        Ok(match fact {
            Fact::Links(name) | Fact::LinksItself(name) => {
                let word = name.trim().to_uppercase();
                let priority = Priority::of_word(&word);
                let itself = matches!(fact, Fact::LinksItself(_));
                Test::Links { page: Target::new(name, graph), state: State::of_word(&word), priority, itself }
            }
            Fact::Block(of, input) => {
                let within = ground.within.ok_or_else(|| NotRun {
                    part: match input {
                        BlockInput::Current => ":current-block",
                        BlockInput::Parent => ":parent-block",
                    }
                    .into(),
                    why: WhyNotRun::DoesNotFit,
                })?;
                Test::Block(*of, *input, within)
            }
            Fact::UnderIt => Test::Under(ground.within),
            Fact::Tag(name) => Test::Tag(key_of(name, &graph.settings)),
            Fact::Holds(text) => Test::Holds(Finder::new(text).into_owned()),
            Fact::Text(compared) => Test::Text(Comparison::new(compared, graph)?),
            Fact::Words(typed) => Test::Words(Words::new(typed, graph.settings.accents_count)),
            Fact::PageHolds(typed) => Test::PageHolds(Words::new(typed, graph.settings.accents_count), ground.within),
            Fact::Expression(said) => {
                let refused = |_| NotRun { part: said.clone(), why: WhyNotRun::DoesNotFit };
                Test::Expression(Regex::new(said).map_err(refused)?)
            }
            Fact::State(states) => Test::State(states.clone()),
            Fact::Priority(these) => Test::Priority(these.clone()),
            Fact::Has(name) => Test::Has(Seeker::new(name, ground)),
            Fact::Says(name, compared) => Test::Says(Seeker::new(name, ground), Comparison::new(compared, graph)?),
            Fact::Dated(kind, from, to) => Test::Dated(*kind, *from, *to),
            Fact::Since(name, from, to) => Test::Since(name.clone(), since_1970(from), since_1970(to)),
            _ => unreachable!("what is true of pages or values is no test of a block"),
        })
    }

    fn fitting(&self, lens: &mut Lens, mut rows: Vec<usize>, skipped: &Cell<usize>) -> Vec<usize> {
        let settings = lens.settings;
        match self {
            Test::Block(of, input, within) => {
                let page = lens.page;
                let Some(at) = page.position(*within) else { return vec![] };
                let target = match input {
                    BlockInput::Current => at,
                    BlockInput::Parent => page.parent(at).unwrap_or(0),
                };
                match of {
                    BlockInput::Current => rows.retain(|row| *row == target && target != 0),
                    BlockInput::Parent => {
                        let children = Round::ParentOrPage.beside(page, &[target]);
                        rows.retain(|row| children[*row]);
                    }
                }
            }
            Test::Links { page, state, priority, itself } => {
                if !itself && (page.is_page(lens.page.id) || page.is_meant(lens.name)) {
                    return rows;
                }
                let fit = page.mentioned(lens, *state, *priority);
                let fit = if *itself { fit } else { under(lens.page, &fit) };
                rows.retain(|row| fit.binary_search(row).is_ok());
            }
            Test::LinksToOneOf(names) => {
                rows.retain(|&row| lens.links(row).iter().any(|(_, link)| names.contains(&key_of(link, settings))));
            }
            Test::Under(block) => {
                let page = lens.page;
                let Some(at) = block.and_then(|b| page.position(b)) else { return vec![] };
                let part = at + 1..page.end_of(at);
                let here = page.row()[part.clone()].iter().filter(|b| b.is_here());
                let depth = here.map(|b| b.depth).min();
                rows.retain(|row| part.contains(row) && Some(page.row()[*row].depth) == depth);
                // a comment on the block is none of its rows (09)
                rows.retain(|&row| lens.said(row).iter().all(|said| said.name != PropertyName::QUOTE));
            }
            Test::Tag(key) => {
                let is_it = |(how, name): &(How, String)| {
                    matches!(how, How::Tag | How::InTags) && key_of(name, settings) == *key
                };
                rows.retain(|&row| lens.links(row).iter().any(is_it));
            }
            Test::Holds(text) => rows.retain(|&row| text.find(lens.page.row()[row].whole_text().as_bytes()).is_some()),
            Test::Text(this) => rows.retain(|&row| this.fits(One::Text(&lens.page.row()[row].whole_text()), settings)),
            Test::Words(words) => rows.retain(|&row| words.fit(&[lens.told(row)])),
            Test::PageHolds(words, but) => {
                if !lens.holds_together(words, *but) {
                    rows.clear();
                }
            }
            Test::Expression(this) => rows.retain(|&row| this.is_match(&lens.page.row()[row].whole_text())),
            Test::State(states) => rows.retain(|&row| lens.state(row).is_some_and(|s| states.contains(&s))),
            Test::Priority(these) => rows.retain(|&row| lens.priority(row).is_some_and(|p| these.contains(&p))),
            Test::Has(property) => {
                property.retain(lens, &mut rows, |said| said.iter().any(|s| s.name == property.name));
            }
            Test::Says(property, this) => {
                property.retain(lens, &mut rows, |said| this.fits_one_of(said, &property.name, settings, skipped));
            }
            Test::Dated(kind, from, to) => {
                rows.retain(|&row| lens.date(row, *kind).is_some_and(|when| (*from..=*to).contains(&when.day)));
            }
            Test::Since(name, from, to) => rows.retain(|&row| {
                let time = lens.said(row).iter().find(|s| s.name == *name).and_then(|s| s.value.parse::<i64>().ok());
                time.is_some_and(|time| from.is_none_or(|from| from <= time) && to.is_none_or(|to| time < to))
            }),
        }
        rows
    }
}

impl OfPage {
    fn new(fact: &Fact, ground: &Ground) -> Result<Self, NotRun> {
        let graph = ground.graph;
        Ok(match fact {
            Fact::Name(compared) => OfPage::Name(Comparison::new(compared, graph)?),
            Fact::NameAbove(compared) => OfPage::NameAbove(Comparison::new(compared, graph)?),
            Fact::Under(name) => OfPage::Under(Target::new(name, graph)),
            Fact::PageHas(name) => OfPage::Has(name.clone()),
            Fact::PageSays(name, compared) => OfPage::Says(name.clone(), Comparison::new(compared, graph)?),
            Fact::Tagged(names) => OfPage::Tagged(names.iter().map(|name| Target::new(name, graph)).collect()),
            Fact::NameHolds(typed) => OfPage::IsOneOf(ground.called(typed)),
            Fact::IsTag => OfPage::IsOneOf(ground.lists.heads.tags()),
            Fact::IsDay(from, to) => OfPage::IsDay(*from, *to),
            _ => unreachable!("what is true of blocks or values is no test of a page"),
        })
    }

    fn fits(&self, name: &str, said: &[Said], settings: &Settings, skipped: &Cell<usize>) -> bool {
        match self {
            OfPage::Name(this) => this.fits(One::Name(name), settings),
            OfPage::NameAbove(this) => {
                name.rsplit_once('/').is_some_and(|(above, _)| this.fits(One::Name(above), settings))
            }
            OfPage::Under(page) => name.match_indices('/').any(|(at, _)| page.is_meant(&name[..at])),
            OfPage::Has(name) => said.iter().any(|s| s.name == *name),
            OfPage::Says(name, this) => this.fits_one_of(said, name, settings, skipped),
            OfPage::Tagged(pages) => {
                let tags = said.iter().filter(|s| s.name == PropertyName::TAGS).flat_map(|s| &s.names);
                tags.into_iter().any(|tag| pages.iter().any(|page| page.is_meant(tag)))
            }
            OfPage::IsDay(from, to) => {
                Day::named(name, &settings.day_title).is_some_and(|day| (*from..=*to).contains(&day))
            }
            OfPage::IsOneOf(names) => names.contains(&key_of(name, settings)),
        }
    }
}

/// These rows and all that stand under them.
fn under(page: &Page, rows: &[usize]) -> Vec<usize> {
    let is_under = Round::Above.beside(page, rows);
    (0..page.row().len()).filter(|i| is_under[*i] || rows.binary_search(i).is_ok()).collect()
}
