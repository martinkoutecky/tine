use super::create_page::without_a_file;
use super::small::*;
use acts::*;
use page::{Field, Kind, Language, Looks, PagesBy, Refined, Search, SearchFor, SortBy, View, queries};

fn keep(page: rules::PageId, search: Search) -> What {
    What::KeepSearch(KeepSearch { page, search: search.into() })
}
fn of(asks: SearchFor, looks: Looks) -> Search {
    Search { asks, looks, here: None }
}
fn words(all: &str) -> SearchFor {
    SearchFor::Words(Refined { all: all.into(), ..Refined::default() })
}

#[test]
fn a_new_page_holds_it() {
    let mut g = Graph::of("- see [[Oaks]]\n");
    without_a_file(&mut g, "Oaks");
    let mut looks = Looks { pages_too: Some(PagesBy::Either), ..Looks::default() };
    looks.blocks.view = Some(View::Table);
    looks.pages.sort = Some(vec![SortBy { field: Field::Page, descending: true }]);
    g.does(keep(OTHER, of(words("oak's"), looks.clone())));
    let text = "- {{tine-query @block and content match 'oak''s'}}\n  tine.result-kinds:: pages-and-blocks\n  \
                tine.page-match-scope:: both\n  tine.block-view:: table\n  tine.page-sort:: page desc\n";
    assert_eq!(g.text_of(OTHER), text);
    assert_eq!(g.text(), "- see [[Oaks]]\n");
    let query = queries(g.pages.get(OTHER).unwrap().blocks().next().unwrap(), Kind::Markdown).remove(0);
    assert_eq!((SearchFor::of(&query.text, query.language), query.looks), (words("oak's"), looks));
}

#[test]
fn a_page_that_is_there_stays_as_it_is() {
    let mut g = Graph::of("- one\n");
    assert_eq!(g.refuses(keep(PAGE, of(words("x"), Looks::default()))), Reason::NameIsTaken(PAGE));
    assert_eq!(g.text(), "- one\n");
}

/// Undo leaves such a one behind, and the window asks the same (`Name::is_empty`).
#[test]
fn a_page_without_a_word_takes_it() {
    let mut g = Graph::of("");
    g.does(keep(PAGE, of(words("x"), Looks::default())));
    assert!(g.text().starts_with("- {{tine-query @block and content match 'x'}}\n"), "{}", g.text());
}

/// Also what only the text of a query says of its look: `:group-by-page?`.
#[test]
fn a_query_of_logseq_keeps_all_that_it_says() {
    let mut g = Graph::of("- see [[Oaks]]\n");
    without_a_file(&mut g, "Oaks");
    let text = "{:query (task TODO) :group-by-page? false :breadcrumb-show? false}";
    let asks = SearchFor::Query { text: text.into(), language: Language::Logseq };
    g.does(keep(OTHER, of(asks, Looks::default())));
    assert_eq!(g.text_of(OTHER), format!("- {{{{query {text}}}}}\n"));
}

#[test]
fn a_query_that_would_be_another_is_refused() {
    let mut g = Graph::of("- see [[Oaks]]\n");
    without_a_file(&mut g, "Oaks");
    for text in ["[[a]] }} b", "a}} {{query b"] {
        let asks = SearchFor::Query { text: text.into(), language: Language::Logseq };
        assert_eq!(g.refuses(keep(OTHER, of(asks, Looks::default()))), Reason::NotWhole, "{text}");
    }
    let asks = SearchFor::Query { text: "(and [[a]] \"}} b\") {:title \"T\"}".into(), language: Language::Logseq };
    g.does(keep(OTHER, of(asks, Looks::default())));
    assert_eq!(g.text_of(OTHER), "- {{query (and [[a]] \"}} b\") {:title \"T\"}}}\n");
}
