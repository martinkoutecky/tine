use super::small::*;
use acts::*;
use page::Kept;

fn keep(kept: &[Kept]) -> What {
    What::Keep(Keep { page: PAGE, kept: kept.to_vec() })
}

#[test]
fn the_last_ones_on_the_page_that_arranges_them() {
    let all = [Kept::Heading("Work\nand play".into()), Kept::Page("Ada".into())];
    makes("- [[Tea]]\n\t- under it\n", |_| keep(&all), "- [[Tea]]\n\t- under it\n- Work and play\n- [[Ada]]\n");
}

#[test]
fn an_empty_page_becomes_such_a_page() {
    for (file, after) in [
        ("pages/a.md", "tine.favorites:: true\n\n- [[Ada]]\n- Work\n"),
        ("pages/a.org", "#+tine.favorites: true\n\n* [[Ada]]\n* Work\n"),
    ] {
        let mut g = Graph::at(file, "");
        g.does(keep(&[Kept::Page("Ada".into()), Kept::Heading("Work".into())]));
        assert_eq!(g.text(), after);
        assert!(page::is_favorites(g.pages.get(PAGE).unwrap()));
    }
}

/// Its file comes with the first word, and will be one in Org.
#[test]
fn an_empty_page_without_a_file_in_an_org_graph() {
    let mut g = Graph::of("");
    g.settings.preferred_kind = page::Kind::Org;
    g.directory = page::Directory::new(&g.settings);
    g.pages.put(std::sync::Arc::new(rules::Page::new(
        PAGE,
        "a".into(),
        page::Kind::Org,
        g.pages.get(PAGE).unwrap().head().id,
    )));
    g.does(keep(&[Kept::Page("Ada".into())]));
    let page = g.pages.get(PAGE).unwrap();
    assert_eq!(page.head().whole_text().trim_end(), "#+tine.favorites: true");
}
