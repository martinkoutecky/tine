use lsdoc::ast::{Block, Inline};
use tine_text::render::parse_block;
use tine_text::standalone_macro::sole_macro;
#[test]
fn sole_visible_macro_uses_accepted_nodes_not_lines_or_html() {
    for org in [false, true] {
        for raw in [
            "{{embed [[A]]}} {{embed [[B]]}}",
            "`{{embed [[A]]}}`",
            "TODO {{embed [[A]]}}",
            "{{query (task TODO)}}\nfoo::bar",
        ] {
            assert!(
                sole_macro(parse_block(raw, org).tree()).is_none(),
                "{org}: {raw}"
            );
        }
        let raw = if org {
            "{{embed [[A]]}}\n:PROPERTIES:\n:klíč: hodnota\n:END:"
        } else {
            "{{embed [[A]]}}\nklíč:: hodnota"
        };
        assert!(
            matches!(sole_macro(parse_block(raw, org).tree()), Some(Inline::Macro { name, .. }) if name == "embed")
        );
        // Its place names the same node, past the plain text before it.
        let text = parse_block(&format!(" {raw}"), org);
        let (block, inline) = text.sole_macro_at().unwrap();
        let (Block::Bullet { inline: nodes, .. } | Block::Paragraph { inline: nodes, .. }) =
            &text.tree()[block]
        else {
            panic!("{org}: a macro stands in a text block");
        };
        assert!(std::ptr::eq(
            &nodes[inline],
            sole_macro(text.tree()).unwrap()
        ));
    }
}
