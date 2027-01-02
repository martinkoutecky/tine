//! Where the parts of a row stand in whose place a picture is drawn (W9).
mod small;
use small::*;

#[test]
fn a_picture_stands_where_the_screen_has_its_text() {
    let id = "6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001";
    let picture = "![a](../assets/a.png)";
    let core = Core::of(&[&format!("- 𝒳é\n  id:: {id}\n  b {picture}\n")]);
    let mut me = Screen::of(&core, ME, &[PAGE]);
    me.goes(Some(me.at(&format!("𝒳é|\nb {picture}"))));
    let places = |me: &Screen, row: &str| -> Vec<(usize, usize)> {
        me.near.slots(1, me.block(row)).iter().map(|s| (s.from, s.to)).collect()
    };
    assert_eq!(places(&me, &format!("𝒳é\nb {picture}")), [(6, 27)]);
    me.writes("𝒴");
    assert_eq!(places(&me, &format!("𝒳é𝒴\nb {picture}")), [(8, 29)]);
}
