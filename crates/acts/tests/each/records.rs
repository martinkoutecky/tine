//! A block that has nothing but a time record, or begins with it, as a drawer or code does (02, 06). That nothing of it goes
//! in any act, `law.rs` tries.
use super::small::*;
use acts::*;
use page::State;
use rules::{Block, PageId, Spot};

fn blocks(g: &Graph, page: PageId) -> Vec<Block> {
    g.pages.get(page).unwrap().blocks().map(|b| (**b).clone()).collect()
}

#[test]
fn a_state_or_a_priority_goes_above_what_begins_a_line() {
    for begin in ["```\n  x\n  ```\n", ":LOGBOOK:\n  CLOCK: x\n  :END:\n  ```\n  x\n  ```\n"] {
        let block = |g: &Graph| blocks(g, PAGE)[0].id;
        let state =
            |g: &Graph| What::SetState(SetState { page: PAGE, blocks: vec![block(g)], state: Some(State::Todo) });
        makes(&format!("- {begin}"), state, &format!("- TODO \n  {begin}"));
        let first = Some(page::Priority::A);
        let priority =
            |g: &Graph| What::SetPriority(SetPriority { page: PAGE, blocks: vec![block(g)], priority: first });
        makes(&format!("- {begin}"), priority, &format!("- [#A] \n  {begin}"));
    }
}

#[test]
fn a_numbered_block_with_a_record_is_not_empty() {
    let begin = "-\n  logseq.order-list-type:: number\n  :LOGBOOK:\n  CLOCK: x\n  :END:\n";
    let paste = |g: &Graph| {
        let at = PasteAt::Spot(Spot { page: PAGE, block: blocks(g, PAGE)[0].id, behind: None });
        What::Paste(Paste { at, text: "- one\n- two".into(), instead_of: None, clip: None, is_plain: false })
    };
    let mut g = Graph::of(begin);
    g.does(paste(&g));
    assert!(g.text().contains("CLOCK: x") && g.text().contains("- two"), "{}", g.text());
}

/// Before a heading nothing can stand: in the file its line would begin a block of its own.
#[test]
fn below_a_heading_that_becomes_a_quote_a_blank_line_keeps_them() {
    for own in [":LOGBOOK:\n  CLOCK: x\n  :END:\n", "p:: 1\n"] {
        let mut g = Graph::of(&format!("- ## a\n  {own}  b\n"));
        g.does(What::Type(Type { spot: g.spot("## |a"), text: "> ".into(), instead_of: None }));
        let all = blocks(&g, PAGE);
        assert_eq!(all.len(), 1, "{}", g.text());
        let said = page::meaning(&page::in_file(g.pages.get(PAGE).unwrap())[1], page::Kind::Markdown);
        assert_eq!(said.records.len() + said.property_lines().len(), 1, "{}", g.text());
    }
    let mut g = Graph::of("- ## > a\n  still\n");
    let name = page::PropertyName::of("p");
    let block = Some(blocks(&g, PAGE)[0].id);
    g.does(What::SetProperty(SetProperty { page: PAGE, block, name, value: Some("1".into()), sent: None }));
    assert_eq!(g.text(), "- ## > a\n  still\n\n  p:: 1\n");
}

/// In the file a list above it would take in the record, and a line of that would be a block.
#[test]
fn words_with_a_list_that_join_come_behind_the_record() {
    let record = ":LOGBOOK:\n\t  - Note taken on [2026-07-07 Tue 14:30] x\n\t  :END:";
    let mut g = Graph::of(&format!("- ```\n  x\n  ```\n  :LOGBOOK:\n  :END:\n\t- {record}\n\t  b\n\t  * c\n"));
    let all = blocks(&g, PAGE);
    g.does(What::Join(Join { page: PAGE, upper: Some(all[0].id), lower: all[1].id }));
    let now = &page::in_file(g.pages.get(PAGE).unwrap())[1..];
    let own = page::own_in_file(&now[0], page::Kind::Markdown);
    assert!(own.iter().any(|(_, lines)| now[0].text()[lines.clone()].contains("- Note taken")), "{}", g.text());
}
