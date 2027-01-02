use super::small::*;
use acts::*;
use page::{Moment, PropertyName};
use rules::BlockId;

fn set(block: Option<BlockId>, name: &str, value: Option<&str>) -> What {
    let sent = Moment { day: page::Day::new(2026, 11, 7).unwrap(), hour: 13, minute: 37, second: 5 };
    let (name, value) = (PropertyName::of(name), value.map(str::to_owned));
    What::SetProperty(SetProperty { page: PAGE, block, name, value, sent: Some(sent) })
}
fn on_block(name: &'static str, value: Option<&'static str>) -> impl Fn(&Graph) -> What {
    move |g| set(Some(g.id("a")), name, value)
}
fn on_page(name: &'static str, value: Option<&'static str>) -> impl Fn(&Graph) -> What {
    move |_| set(None, name, value)
}

#[test]
fn of_a_block() {
    makes("- a\n", on_block("status", Some("ready")), "- a\n  status:: ready\n");
    makes("- a\n  Due_Date:: x\n  b:: 1\n", on_block("due-date", Some("y")), "- a\n  Due_Date:: y\n  b:: 1\n");
    makes("- a\n  status:: x\n  b:: 1\n", on_block("status", None), "- a\n  b:: 1\n");
    makes("- a\n", on_block("status", None), "- a\n");
    makes("- a\n", on_block("status", Some(" two \n\n  lines  here")), "- a\n  status:: two lines  here\n");
    let scheduled = "- a\n  SCHEDULED: <2026-12-10 Thu>\n";
    makes("- a\n", on_block("Scheduled", Some("2026-12-10")), scheduled);
    makes(scheduled, on_block("scheduled", None), "- a\n");
    cannot("- a\n", on_block("deadline", Some("soon")), Reason::NoDate);
}

#[test]
fn of_a_page() {
    makes("- a\n", on_page("status", Some("open")), "status:: open\n\n- a\n");
    makes("status:: open\n\n- a\n", on_page("status", None), "- a\n");
    makes("- status:: open\n- a\n", on_page("status", Some("shut")), "status:: shut\n\n- a\n");
    // under prose a first bullet is a block; what the page says stands above its prose, where Logseq reads `title` too
    makes("Prose.\n\n- alias:: x\n- a\n", on_page("icon", Some("y")), "icon:: y\nProse.\n\n- alias:: x\n- a\n");
    cannot("- a\n", on_page("title", Some("Other")), Reason::RenamesPage);
    cannot("title:: Other\n\n- a\n", on_page("title", None), Reason::RenamesPage);
}

#[test]
fn an_id_to_which_links_lead_stays() {
    let mut g = Graph::of(&with_ids("- a\n  id:: A\n- see ((A))\n"));
    let block = g.id("a");
    assert_eq!(g.refuses(set(Some(block), "id", None)), Reason::IsReferredTo(block));
    assert_eq!(g.refuses(set(Some(block), "id", Some(B))), Reason::IsReferredTo(block));
    g.does(set(Some(block), "id", Some(A)));
    makes(&with_ids("- a\n  id:: A\n"), on_block("id", None), "- a\n");
    let mut g = Graph::of(&with_ids("id:: A\n\n- see ((A))\n"));
    assert!(matches!(g.refuses(set(None, "id", None)), Reason::IsReferredTo(_)));
}

#[test]
fn another_block_keeps_its_id() {
    let mut g = Graph::of(&with_ids("- a\n- b\n  id:: A\n"));
    let block = g.id("a");
    assert_eq!(g.refuses(set(Some(block), "id", Some(A))), Reason::NoFreeId);
}

#[test]
fn a_comment_and_the_messages_under_it_are_dated() {
    let mut g = Graph::of("- a\n\t- why?\n");
    let comment = g.id("why?");
    g.does(set(Some(comment), "tine.quote", Some("a")));
    let with_date = "- a\n\t- why?\n\t  tine.quote:: a\n\t  tine.date:: 2026-11-07T13:37Z\n";
    assert_eq!(g.text(), with_date);
    let sent = Moment { day: page::Day::new(2026, 11, 8).unwrap(), hour: 0, minute: 5, second: 0 };
    let text = "- because\n\t- of that".to_owned();
    g.does(What::Add(Add {
        page: PAGE,
        place: Some(place(Some(comment), None)),
        text,
        author: None,
        sent: Some(sent),
    }));
    let reply = "\t\t- because\n\t\t  tine.date:: 2026-11-08T00:05Z\n\t\t\t- of that\n";
    assert_eq!(g.text(), format!("{with_date}{reply}"));
}

/// 05: "the file says `Due Date::` and you set `due-date`. The existing line changes; no second line for the same property appears."
#[test]
fn markdown_property_name_with_a_space_updates_in_place() {
    // Logseq reads no property there, so the name is written anew, "it uses hyphens for spaces"
    makes("- a\n  Due Date:: x\n  b:: 1\n", on_block("due-date", Some("y")), "- a\n  due-date:: y\n  b:: 1\n");
    let code = "- a\n  ```\n  Due Date:: x\n  ```\n";
    makes(code, on_block("due-date", Some("y")), "- a\n  due-date:: y\n  ```\n  Due Date:: x\n  ```\n");
}
