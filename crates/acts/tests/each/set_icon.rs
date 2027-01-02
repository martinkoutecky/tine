use super::small::*;
use acts::*;

fn icon(icon: Option<&str>) -> What {
    What::SetIcon(SetIcon { page: PAGE, icon: icon.map(str::to_owned) })
}

#[test]
fn of_a_page() {
    for (file, before, with, without) in [
        ("pages/a.md", "- a\n", "tine.icon:: 🌱\n\n- a\n", "- a\n"),
        ("pages/a.md", "title:: A\n\n- a\n", "title:: A\ntine.icon:: 🌱\n\n- a\n", "title:: A\n\n- a\n"),
        ("pages/a.md", "icon:: X\n\n- a\n", "icon:: 🌱\n\n- a\n", "- a\n"),
        ("pages/a.md", "- title:: A\n- a\n", "title:: A\ntine.icon:: 🌱\n\n- a\n", "title:: A\n\n- a\n"),
        ("pages/a.org", "#+title: A\n\n* a\n", "#+title: A\n#+tine.icon: 🌱\n\n* a\n", "#+title: A\n\n* a\n"),
    ] {
        let mut g = Graph::at(file, before);
        g.does(icon(Some("X")));
        g.does(icon(Some(" 🌱\n")));
        assert_eq!(g.text(), with);
        g.does(icon(None));
        assert_eq!(g.text().trim_start(), without, "Logseq's goes as well");
    }
}

#[test]
fn a_picture_is_a_link_and_not_logseqs() {
    let mut g = Graph::at("pages/a.md", "icon:: X\n\n- a\n");
    g.does(icon(Some("../assets/leaf.png")));
    assert_eq!(g.text(), "icon:: X\ntine.icon:: ![](../assets/leaf.png)\n\n- a\n");
    g.does(icon(Some("🌱")));
    assert_eq!(g.text(), "icon:: 🌱\n\n- a\n", "one line for both");
    let mut g = Graph::at("pages/a.org", "* a\n");
    g.does(icon(Some("../assets/leaf.png")));
    assert_eq!(g.text(), "#+tine.icon: [[../assets/leaf.png]]\n\n* a\n");
}
