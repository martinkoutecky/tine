//! What a page shows beside its name (chapter 04).
use page::{Icon, Kind, icon_of, read};
use rules::{Page, PageId, Stamps};

fn icon(file: &str, text: &str) -> Option<Icon> {
    let mut stamps = Stamps::of(1);
    let row = read(text.as_bytes(), if file.ends_with(".org") { Kind::Org } else { Kind::Markdown }, &mut stamps).row;
    icon_of(&Page::of(PageId(stamps.one()), "A".into(), file, row))
}

#[test]
fn what_a_page_shows_beside_its_name() {
    let words = |w: &str| Some(Icon::Words(w.into()));
    let picture = |f: &str| Some(Icon::Picture(f.into()));
    for (text, is) in [
        ("- a\n", None),
        ("icon:: 🌱\n\n- a\n", words("🌱")),
        ("icon:: 🌱\ntine.icon:: 👩‍🌾\n\n- a\n", words("👩‍🌾")),
        ("tine.icon:: Garden plot\n", words("Gard")),
        ("tine.icon::\nicon:: X\n", words("X")),
        ("tine.icon:: ../assets/leaf.png\n", picture("assets/leaf.png")),
        ("tine.icon:: ![leaf](../assets/a%20leaf.png)\n", picture("assets/a leaf.png")),
        ("- title:: A\n  tine.icon:: 🌱\n- b\n", words("🌱")),
        ("- an icon\n  icon:: 🌱\n", None),
    ] {
        assert_eq!(icon("pages/A.md", text), is, "{text}");
    }
    assert_eq!(icon("pages/A.org", "#+title: A\n#+tine.icon: 🌱\n\n* a\n"), words("🌱"));
}
