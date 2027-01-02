//! How little of a nested name has to be shown so that nobody takes it for another (chapter 04, "Following links").
use crate::lists::{Lists, key_of};
use crate::names::is_a_name;
use page::{Answer, Day, Snapshot, endings as endings_of, is_something, name_key, names_above};
use rules::PageId;
use std::collections::{HashMap, HashSet};

/// Where a name leads: two that lead to one page need not be told apart.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Leads {
    To(PageId),
    /// Nowhere yet: the name itself.
    Nowhere(String),
}

/// Of each name the shortest ending with which no name ends that leads elsewhere, and which is no such name itself. Names count
/// whether they are a page's own, another one of it, only linked to, or only have pages under them. A day is always whole, and
/// no ending reads like one. As they are written in `names`.
pub(crate) fn endings(graph: &Snapshot, lists: &Lists, names: &[String]) -> Vec<String> {
    let title = &graph.settings.day_title;
    let is_day = |name: &str| Day::named(name, title).is_some();
    let possible = |name: &str| -> Vec<String> {
        if is_day(name) { vec![] } else { endings_of(name).filter(|end| !is_day(end)).map(str::to_owned).collect() }
    };
    let asked: Vec<Vec<String>> = names.iter().map(|name| possible(name)).collect();
    let mut who: HashMap<String, HashSet<Leads>> =
        asked.iter().flatten().map(|end| (name_key(end), HashSet::new())).collect();
    if !who.is_empty() {
        every_name(graph, lists, &mut |name| note(graph, name, &mut who));
    }
    let shortest = |(name, ends): (&String, Vec<String>)| {
        let own = leads(graph, name);
        let is_own = |end: &String| who[&name_key(end)].iter().all(|other| *other == own);
        ends.into_iter().find(is_own).unwrap_or_else(|| name.clone())
    };
    names.iter().zip(asked).map(shortest).collect()
}

/// Under each ending that is asked for: does this name end so, or one that it lives under?
fn note(graph: &Snapshot, name: &str, who: &mut HashMap<String, HashSet<Leads>>) {
    let key = name_key(name);
    for name in names_above(&key).chain([key.as_str()]) {
        for end in endings_of(name).chain([name]) {
            if let Some(those) = who.get_mut(end) {
                those.insert(leads(graph, name));
            }
        }
    }
}

fn every_name(graph: &Snapshot, lists: &Lists, take: &mut dyn FnMut(&str)) {
    for page in graph.pages.iter().filter(|page| is_something(page)) {
        graph.directory.name_of(page.id).into_iter().for_each(&mut *take);
        graph.directory.aliases_of(page.id).iter().for_each(|alias| take(alias));
    }
    lists.linked().filter(|(_, used)| is_a_name(used.spelling())).for_each(|(key, _)| take(key));
}

fn leads(graph: &Snapshot, name: &str) -> Leads {
    match graph.directory.page_named(name) {
        Answer::Is(Some(page)) if graph.pages.get(page).is_some_and(|page| is_something(page)) => Leads::To(page),
        _ => Leads::Nowhere(key_of(name, &graph.settings)),
    }
}
