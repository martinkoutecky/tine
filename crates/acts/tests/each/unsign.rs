use super::small::*;
use acts::*;

fn unsigns(g: &mut Graph, blocks: &[&str]) {
    let blocks = blocks.iter().map(|b| g.id(b)).collect();
    g.does(What::Unsign(Unsign { page: PAGE, blocks }));
}

#[test]
fn the_name_goes_and_nothing_else() {
    let vera = "tine.author:: Vera";
    let mut g =
        Graph::of(&format!("- a\n  status:: open\n  {vera}\n\t- b\n\t  {vera}\n- mine\n- c\n  {vera}\n  more\n"));
    unsigns(&mut g, &["a", "mine", "c"]);
    assert_eq!(g.text(), format!("- a\n  status:: open\n\t- b\n\t  {vera}\n- mine\n- c\n  more\n"));
    unsigns(&mut g, &["b"]);
    assert_eq!(g.text(), "- a\n  status:: open\n\t- b\n- mine\n- c\n  more\n");
}

#[test]
fn nothing_else_is_left_and_nothing_is_there() {
    let mut g = Graph::of("- a\n- tine.author:: Vera\n- b\n  tine.author:: Vera\n");
    unsigns(&mut g, &["", "b"]);
    assert_eq!(g.text(), "- a\n-\n- b\n");
    unsigns(&mut g, &["a", "b"]);
    assert_eq!(g.text(), "- a\n-\n- b\n");
}

#[test]
fn an_org_block_loses_an_empty_drawer() {
    let mut g = Graph::at("pages/a.org", "* a\n:PROPERTIES:\n:tine.author: Vera\n:END:\n");
    unsigns(&mut g, &["a"]);
    assert_eq!(g.text(), "* a\n");
}
