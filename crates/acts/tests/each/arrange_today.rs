use super::create_page::without_a_file;
use super::small::*;
use acts::*;

fn arrange(page: rules::PageId, sections: &[&str]) -> What {
    What::ArrangeToday(ArrangeToday { page, sections: sections.iter().map(|s| (*s).to_owned()).collect() })
}

#[test]
fn a_new_page_begins_with_what_shows_now() {
    let mut g = Graph::of("- see [[Oaks]]\n");
    without_a_file(&mut g, "Oaks");
    g.does(arrange(OTHER, &["{{upcoming}}", "#+BEGIN_QUERY\n{:query (task TODO)}\n#+END_QUERY"]));
    let blocks = "- {{upcoming}}\n- #+BEGIN_QUERY\n  {:query (task TODO)}\n  #+END_QUERY\n";
    assert_eq!(g.text_of(OTHER), format!("tine.journal-sections:: true\n\n{blocks}"));
}

#[test]
fn a_page_that_is_there_stays_as_it_is() {
    let mut g = Graph::of("- one\n");
    assert_eq!(g.refuses(arrange(PAGE, &["x"])), Reason::NameIsTaken(PAGE));
    assert_eq!(g.text(), "- one\n");
}
