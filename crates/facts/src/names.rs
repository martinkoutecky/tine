//! Questions about names: which there are, and which fit what was typed.
use crate::asked::Liking;
use crate::lists::{Lists, Used, key_of, key_with};
use crate::words::{By, Term, Words};
use crate::{Around, BySound, Name};
use page::{
    Answer, Day, Fit, PropertyName, Settings, Snapshot, State, fit, fold, fold_into, has_words, is_address,
    is_something, name_key, said_by_page,
};
use rules::{Page, PageId};
use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Those that fit best first; among these, the habits in their order, then days behind pages, the newest first, and pages before
/// names that are only linked to. Letters without a number mean no day: `a` stands in every April. Then the days come
/// behind all the others. What only sounds so stands behind what has the letters. A day may be there that nobody has written
/// on yet (`day_meant`). Of the first `most`, which alone are shown, it is said whether they begin so; `links` and what is read
/// on the pages is still to come.
pub(crate) fn fitting(
    graph: &Snapshot,
    lists: &Lists,
    typed: &str,
    liking: &Liking,
    today: Day,
    most: usize,
) -> Vec<Name> {
    let title = &graph.settings.day_title;
    let day_meant = day_meant(typed, today, title);
    let query = Typed::new(typed, graph, liking.by_sound);
    let habits: Vec<String> = liking.habits.iter().map(|name| key_of(name, &graph.settings)).collect();
    let means_day = query.whole.letters.needle().iter().any(u8::is_ascii_digit);
    let ranked = |mut r: Row| {
        let habit = habits.iter().position(|key| *key == r.key).unwrap_or(habits.len());
        r.name.by_sound = match r.quality {
            Quality::Sound(how) => Some(how),
            _ => None,
        };
        let is_beside = r.day.is_some() && !means_day && habit == habits.len();
        (
            (r.name.by_sound.is_some(), is_beside, r.quality, habit, r.day.map(Reverse), r.name.page.is_none(), r.key),
            r.name,
        )
    };
    let mut found = all(graph, lists, true, &|name| query.in_name(name));
    if let Some(day) = day_meant.filter(|day| found.iter().all(|row| row.day != Some(*day))) {
        let (name, key) = (day.as_said(title), key_with(Some(day), "", title));
        let name = Name {
            name,
            alias_of: None,
            page: None,
            is_empty: false,
            is_day: true,
            icon: None,
            by_sound: None,
            begins: false,
            links: 0,
        };
        let quality = query.in_name(&name.name).unwrap_or_default();
        found.push(Row { key, day: Some(day), name, quality });
    }
    let mut all: Vec<_> = found.into_iter().map(ranked).collect();
    all.sort_unstable_by(|a, b| a.0.cmp(&b.0)); // no key stands twice
    let mut names: Vec<Name> = all.into_iter().map(|(_, name)| name).collect();
    for name in names.iter_mut().take(most) {
        name.begins = name.by_sound == Some(BySound::Begins) || begins_as_meant(&name.name, typed);
    }
    names
}

/// What was typed, ready to be sought in many names.
pub(crate) struct Typed {
    whole: Term,
    words: Option<Words>,
    accents_count: bool,
    name: RefCell<Vec<u8>>,
}

/// Within a group of names, a whole phrase comes before words in any order.
#[derive(Default, PartialEq, Eq, PartialOrd, Ord)]
enum Quality {
    Phrase(Fit),
    #[default]
    Words,
    Sound(BySound),
}

impl Typed {
    pub(crate) fn new(typed: &str, graph: &Snapshot, by_sound: bool) -> Self {
        let accents_count = graph.settings.accents_count;
        let typed = typed.trim();
        let whole = Term::new(typed, accents_count, by_sound);
        let words = (typed.contains(char::is_whitespace) || typed.starts_with(['-', '"']) || typed == "OR")
            .then(|| Words::with_sound(typed, accents_count, by_sound));
        Typed { whole, words, accents_count, name: RefCell::default() }
    }

    fn in_name(&self, name: &str) -> Option<Quality> {
        let mut folded = self.name.borrow_mut();
        folded.clear();
        fold_into(name.trim(), self.accents_count, &mut folded);
        self.compare(&[(name, folded.as_slice())])
    }

    /// In a kept search all aliases count together.
    pub(crate) fn among<'a>(&self, names: impl Iterator<Item = &'a String>) -> bool {
        // Empty search lists recent names, but an empty query condition matches no page.
        if self.whole.letters.needle().is_empty() {
            return false;
        }
        let names: Vec<_> = names.map(|s| (s.as_str(), fold(s.trim(), self.accents_count))).collect();
        self.compare(&names).is_some()
    }

    fn compare(&self, names: &[(&str, impl AsRef<[u8]>)]) -> Option<Quality> {
        let letters = |term: &Term| names.iter().find(|(_, text)| term.letters.find(text.as_ref()).is_some());
        let sound = |term: &Term| {
            let sound = term.sound.as_ref()?;
            names.iter().find_map(|(name, _)| {
                let before = name[..sound.place_in(name)?.start].trim_end();
                Some(if before.is_empty() || before.ends_with('/') { BySound::Begins } else { BySound::Holds })
            })
        };
        if let Some((_, text)) = letters(&self.whole) {
            return fit(text.as_ref(), self.whole.letters.needle()).map(Quality::Phrase);
        }
        let words = self.words.as_ref().and_then(|words| {
            words.matches(
                |term| if letters(term).is_some() { Some(By::Letters) } else { sound(term).map(|_| By::Sound) },
            )
        });
        if words == Some(By::Letters) {
            return Some(Quality::Words);
        }
        // the whole knows nothing of a minus, so where there are words they decide, and it only says whether the name begins so
        if self.words.is_some() && words.is_none() {
            return None;
        }
        let sound = sound(&self.whole).or_else(|| words.map(|_| BySound::Holds))?;
        Some(Quality::Sound(sound))
    }
}

/// Those of these names that have in them what was typed, in the order they stand in.
pub(crate) fn holding(graph: &Snapshot, mut names: Vec<Name>, typed: &str, liking: &Liking) -> Vec<Name> {
    let typed = Typed::new(typed, graph, liking.by_sound);
    names.retain(|name| typed.in_name(&name.name).is_some());
    names
}

/// Does it begin so, or one of its parts after a slash, as one means who types it (Q68)? A letter typed without an accent stands
/// for one with it; one typed with it means itself.
pub(crate) fn begins_as_meant(text: &str, typed: &str) -> bool {
    let as_written = |text: &str| String::from_utf8(fold(text.trim(), true)).unwrap_or_default();
    let (text, typed) = (as_written(text), as_written(typed));
    let parts = text.match_indices('/').map(|(at, _)| text[at + 1..].trim_start());
    std::iter::once(&text[..]).chain(parts).any(|part| stands_for(part, &typed))
}
fn stands_for(text: &str, mut typed: &str) -> bool {
    for (at, c) in text.char_indices() {
        let written = &text[at..at + c.len_utf8()];
        let plain = String::from_utf8(fold(written, false)).unwrap_or_default();
        if plain.starts_with(typed) {
            return true;
        }
        let Some(rest) = typed.strip_prefix(written).or_else(|| typed.strip_prefix(&plain)) else { return false };
        typed = rest;
    }
    typed.is_empty()
}

/// So many days around today are looked at: each date stands among them once.
const HALF_A_YEAR: i64 = 182;

/// The day whose title begins with what was typed, if there is only one near today: of `dec 31st` the year goes without
/// saying (chapter 06).
fn day_meant(typed: &str, today: Day, title: &str) -> Option<Day> {
    let typed = typed.trim().to_lowercase();
    if !typed.contains(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let near = (-HALF_A_YEAR..=HALF_A_YEAR).map(|n| today.plus(n));
    let mut fitting = near.filter(|day| day.as_said(title).to_lowercase().starts_with(&typed));
    let day = fitting.next()?;
    fitting.next().is_none().then_some(day)
}

/// Days first, the newest first, then by name; those without a page among the others. `links` is still to be counted.
pub(crate) fn all_pages(graph: &Snapshot, lists: &Lists, under: Option<&str>) -> Vec<Name> {
    let above = under.map(|name| name_key(name.trim().trim_end_matches('/')) + "/");
    let mut found = match &above {
        None => all(graph, lists, false, &|_| Some(Quality::default())),
        Some(above) => {
            let those = Those { pages: lists.pages_under(graph, above), linked: lists.linked_under(above).collect() };
            gathered(graph, those, false, &|name| name_key(name).starts_with(above.as_str()).then(Quality::default))
        }
    };
    found.sort_unstable_by(|a, b| (Reverse(a.day), &a.key).cmp(&(Reverse(b.day), &b.key)));
    found.into_iter().map(|row| row.name).collect()
}

/// The days of the journal (`Question::Days`). `links` is still to be counted.
pub(crate) fn days(graph: &Snapshot, lists: &Lists, today: Day, ahead: bool) -> Vec<Name> {
    let title = &graph.settings.day_title;
    let is_asked = |day: Day| if ahead { day > today } else { day <= today };
    let mut days =
        all(graph, lists, false, &|name| Day::named(name, title).is_some_and(is_asked).then(Quality::default));
    if !ahead && !days.iter().any(|row| row.day == Some(today)) {
        let name = graph.directory.name_of_day(today);
        let name = Name {
            name,
            alias_of: None,
            page: None,
            is_empty: false,
            is_day: true,
            icon: None,
            by_sound: None,
            begins: false,
            links: 0,
        };
        days.push(Row { key: String::new(), day: Some(today), name, quality: Quality::default() });
    }
    days.sort_unstable_by_key(|row| row.day);
    let days = days.into_iter().map(|row| row.name);
    if ahead { days.collect() } else { days.rev().collect() }
}

/// These names, as they were asked for, and where they lead.
pub(crate) fn named(graph: &Snapshot, lists: &Lists, names: &[String]) -> Vec<Name> {
    let title = &graph.settings.day_title;
    let named = |name: &String| {
        let page = page_of(graph, name);
        let day = Day::named(name, title);
        let own = page.and_then(|page| graph.directory.name_of(page)).filter(|own| name_key(own) != name_key(name));
        let links = lists.links_to(name, graph);
        Name {
            name: name.clone(),
            alias_of: own.map(str::to_owned),
            page,
            is_empty: false,
            is_day: day.is_some(),
            icon: None,
            by_sound: None,
            begins: false,
            links,
        }
    };
    names.iter().map(named).collect()
}

/// What stands round this page. Numbers and icons are still to be found.
pub(crate) fn around(graph: &Snapshot, lists: &Lists, asked: &str) -> Around {
    let settings = &graph.settings;
    let own_page = page_of(graph, asked);
    let own = own_page.and_then(|page| graph.directory.name_of(page)).unwrap_or(asked).trim().to_owned();
    let key = |name: &str| key_of(name, settings);
    let (mut seen, mut aliases, mut others) = (HashSet::from([key(&own)]), Vec::new(), Vec::new());
    let rivals = own_page.map_or(vec![], |page| graph.directory.others_of_name(page));
    let same_name: Vec<String> =
        rivals.into_iter().filter_map(|page| graph.directory.name_of(page).map(str::to_owned)).collect();
    seen.extend(same_name.iter().map(|name| key(name)));
    for name in graph.directory.names_of(&own).into_iter().filter(|name| seen.insert(key(name))) {
        let page = graph.directory.whose_own(&name).filter(|p| graph.pages.get(*p).is_some_and(|p| is_something(p)));
        if page.is_some() { others.push(name) } else { aliases.push(name) }
    }
    let is_one = is_address(&own) || own.starts_with('.');
    let above: Vec<String> = own.match_indices('/').map(|(at, _)| own[..at].trim_end().to_owned()).collect();
    let above = if is_one { vec![] } else { named(graph, lists, &above) };
    let is_meant: HashSet<String> = graph.directory.names_of(&own).iter().map(|name| key(name)).collect();
    let says_so = |page: &&Arc<Page>| {
        Some(page.id) != own_page && tags_of(page, settings).iter().any(|name| is_meant.contains(&key(name)))
    };
    let linking = lists.pages_that_link_to(&own, graph);
    let tagged: Vec<String> = lists
        .these_in_order(graph, linking.into_iter())
        .into_iter()
        .filter(says_so)
        .filter_map(|page| graph.directory.name_of(page.id).map(str::to_owned))
        .collect();
    Around {
        aliases,
        others: named(graph, lists, &others),
        same_name,
        above,
        below: if is_one { vec![] } else { all_pages(graph, lists, Some(&own)) },
        tagged: named(graph, lists, &tagged),
    }
}

/// The names in the tags of the page.
pub(crate) fn tags_of(page: &Page, settings: &Settings) -> Vec<String> {
    // most pages have none, and need not be read for it
    if !page
        .row()
        .iter()
        .filter(|b| b.is_here())
        .take(2)
        .any(|b| b.whole_text().as_bytes().windows(4).any(|w| w.eq_ignore_ascii_case(b"tags")))
    {
        return vec![];
    }
    let said = said_by_page(page, &settings.properties).into_iter();
    said.filter(|s| s.name == PropertyName::TAGS).flat_map(|s| s.names).collect()
}

pub(crate) fn page_of(graph: &Snapshot, name: &str) -> Option<PageId> {
    match graph.directory.page_there(name, &graph.pages) {
        Answer::Is(page) => page,
        Answer::NotYet => None,
    }
}

struct Row {
    /// What all spellings of the name have in common.
    key: String,
    day: Option<Day>,
    name: Name,
    quality: Quality,
}

/// Among which names is looked.
struct Those<'a> {
    pages: Vec<PageId>,
    linked: Vec<(&'a str, &'a Used)>,
}

fn all(graph: &Snapshot, lists: &Lists, with_aliases: bool, is_asked: &dyn Fn(&str) -> Option<Quality>) -> Vec<Row> {
    let those = Those { pages: graph.pages.iter().map(|p| p.id).collect(), linked: lists.linked().collect() };
    gathered(graph, those, with_aliases, is_asked)
}

/// Every name once: that of a page, of its aliases if they are wanted and lead to it, and what has no page and is only
/// linked to. `is_asked` holds for all spellings of a name or for none, and is asked first: there may be tens of thousands.
fn gathered(
    graph: &Snapshot,
    those: Those,
    with_aliases: bool,
    is_asked: &dyn Fn(&str) -> Option<Quality>,
) -> Vec<Row> {
    let title = &graph.settings.day_title;
    let mut rows: HashMap<String, Row> = HashMap::new();
    let mut put = |name: &str, page: PageId, alias_of: Option<&str>| {
        let Some(quality) = is_asked(name) else { return };
        let day = Day::named(name, title);
        if alias_of.is_some() && day.is_some() {
            return; // a day is always its own page (P6)
        }
        let key = key_with(day, name, title);
        if let Some(other) = rows.get(&key) {
            // a page's own name goes before an alias; else the directory knows whose it is
            let is_own = other.name.alias_of.is_none() && alias_of.is_some();
            if is_own || graph.directory.page_named(name) != Answer::Is(Some(page)) {
                return;
            }
        }
        let (alias_of, links) = (alias_of.map(str::to_owned), 0);
        let name = Name {
            name: name.to_owned(),
            alias_of,
            page: Some(page),
            is_empty: false,
            is_day: day.is_some(),
            icon: None,
            by_sound: None,
            begins: false,
            links,
        };
        rows.insert(key.clone(), Row { key, day, name, quality });
    };
    let named = || those.pages.iter().filter_map(|page| Some((*page, graph.directory.name_of(*page)?)));
    named().for_each(|(page, name)| put(name, page, None));
    for (page, name) in named().filter(|_| with_aliases) {
        graph.directory.aliases_of(page).iter().for_each(|alias| put(alias, page, Some(name)));
    }
    let is_there = |page: Option<PageId>| page.and_then(|p| graph.pages.get(p)).is_some_and(|p| is_something(p));
    rows.retain(|_, row| is_there(row.name.page));
    // a key is one of the spellings, that of a day too
    for (key, used) in &those.linked {
        if rows.contains_key(*key) {
            continue;
        }
        let Some(quality) = is_asked(key) else { continue };
        let leads_to_a_page =
            || matches!(graph.directory.page_named(used.spelling()), Answer::Is(page) if is_there(page));
        if !is_a_name(used.spelling()) || leads_to_a_page() {
            continue;
        }
        let day = Day::named(used.spelling(), title);
        let name = day.map_or(used.spelling().to_owned(), |day| day.as_said(title));
        let name = Name {
            name,
            alias_of: None,
            page: None,
            is_empty: false,
            is_day: day.is_some(),
            icon: None,
            by_sound: None,
            begins: false,
            links: 0,
        };
        rows.insert((*key).to_owned(), Row { key: (*key).to_owned(), day, name, quality });
    }
    rows.into_values().collect()
}

/// A name that was only looked at has a page in memory, without a file and without a word.
/// Of a page whose file is still to be read, or cannot be, nobody knows it.
pub(crate) fn is_empty(graph: &Snapshot) -> impl Fn(PageId) -> bool {
    let is_read = |page| !graph.reading && graph.not_read.iter().all(|(other, _)| *other != page);
    move |page| is_read(page) && graph.pages.get(page).is_some_and(|p| !has_words(p))
}

/// Not the state or the priority of a task that somebody wrote as a link or tag, and not a block's `id::` (chapter 07).
pub(crate) fn is_a_name(name: &str) -> bool {
    State::of_word(name).is_none() && !["A", "B", "C"].contains(&name) && !page::GivenId::of(name).is_usual()
}

#[cfg(test)]
/// Q68 (4): only one way.
#[test]
fn an_accent_that_is_typed_means_itself() {
    use begins_as_meant as begins;
    for (text, typed) in [("Kůň", "kun"), ("Kůň", "ků"), ("Kůň", "kůn"), ("a/Kůň", "kun"), ("Kun", "KUN"), ("Kun", "")]
    {
        assert!(begins(text, typed), "{text} {typed}");
    }
    for (text, typed) in [("Kun", "kůň"), ("Kun", "ků"), ("Kůň", "kúň"), ("Kun", "kuna"), ("skun", "kun")] {
        assert!(!begins(text, typed), "{text} {typed}");
    }
}
