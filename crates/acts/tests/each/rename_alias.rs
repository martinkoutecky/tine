use super::small::*;
use acts::*;

/// Another name of a page alone: its line and the links; the page is called as before.
#[test]
fn an_alias_by_itself() {
    let graph = || {
        let mut g = Graph::at("pages/Machine Learning.md", "alias:: ML, [[x, y]], z\n\n- [[ML]] [[ml/x]]\n");
        g.and(OTHER, "pages/b.md", "- #ml [[Notes on [[ML]]]] [[DL]]\n");
        g
    };
    let to = |alias: &str, name: &str, is_sure| {
        What::RenameAlias(RenameAlias { page: PAGE, alias: alias.into(), name: name.into(), is_sure })
    };
    let mut g = graph();
    g.does(to("ml", "Deep, wide", false));
    assert_eq!(g.text(), "alias:: [[Deep, wide]], [[x, y]], z\n\n- [[Deep, wide]] [[ml/x]]\n");
    assert_eq!(g.text_of(OTHER), "- #[[Deep, wide]] [[Notes on [[ML]]]] [[DL]]\n");
    assert_eq!(g.pages.get(PAGE).unwrap().file.as_deref(), Some("pages/Machine Learning.md"));
    let mut g = graph();
    let again = Box::new(to("ML", "DL", true));
    assert_eq!(
        g.refuses(to("ML", "DL", false)),
        Reason::NameIsLinked { again, name: "DL".into(), links: 1, on: vec!["b".into()] }
    );
    assert_eq!(g.refuses(to("ML", "b", false)), Reason::NameIsTaken(OTHER));
    let mut hashed = Graph::at("pages/a.md", "alias:: #tea, b\nalias:: c, tea\n\n- [[tea]]\n");
    hashed.does(to("tea", "chai", false));
    assert_eq!(hashed.text(), "alias:: chai, b\nalias:: c, chai\n\n- [[chai]]\n");
    // one that it has already
    g.does(to("x, y", "machine learning", false));
    assert_eq!(g.text(), "alias:: ML, z\n\n- [[ML]] [[ml/x]]\n");
}
