use page::{Field, InCell, Kind, Patch, PropertyName, Settings, set_tags, set_words, written};
use rules::{Block, BlockId, Stamp};

fn block(text: &str) -> Block {
    Block::new(BlockId(Stamp::new(0, 1)), 0, text.to_owned(), Stamp::new(1, 1))
}
fn says(text: &str, field: &Field) -> InCell {
    written(&block(text), Kind::Markdown, field, &Settings::default().properties).unwrap()
}
fn with(text: &str, patches: Vec<Patch>) -> String {
    let mut text = text.to_owned();
    for Patch { part, text: new } in patches.into_iter().rev() {
        text.replace_range(part, &new);
    }
    text
}
fn property(name: &str) -> Field {
    Field::Property(PropertyName::of(name))
}

#[test]
fn what_one_writes_in_each_field() {
    let text = "TODO [#A] paint\nSCHEDULED: <2026-03-02 Mon>\nowner:: [[Ivo]]\nid:: 6a1f3c2e-1111-4222-8333-444455556666\nmore #red";
    let said = |field| says(text, &field).text;
    assert_eq!(said(Field::Title), "paint\nmore #red");
    assert_eq!((said(Field::State), said(Field::Priority)), ("TODO".into(), "A".into()));
    assert_eq!((said(Field::Scheduled), said(Field::Deadline)), ("2026-03-02 Mon".into(), String::new()));
    assert_eq!((said(property("owner")), said(property("cost"))), ("[[Ivo]]".into(), String::new()));
    assert_eq!(said(Field::Tags), "red");
    for field in [Field::Page, property("id"), property("collapsed"), property("tine.view"), Field::Formula("x".into())]
    {
        assert_eq!(written(&block(text), Kind::Markdown, &field, &Settings::default().properties), None, "{field:?}");
    }
}

/// Also a line that doesn't count, but would be written over.
#[test]
fn every_line_of_the_field_counts() {
    let field = property("due-date");
    let was = says("a\nDue-Date:: private\ndue_date:: Fri", &field);
    assert_eq!(was.text, "Fri");
    assert_ne!(was.was, says("a\nDue-Date:: urgent\ndue_date:: Fri", &field).was);
    assert_eq!(was.was, says("b\nDue-Date:: private\nx:: 1\ndue_date:: Fri", &field).was, "the rest is no matter");
}

#[test]
fn other_words_and_all_beside_them_stays() {
    let becomes = |text: &str, to: &str| with(text, set_words(&block(text), Kind::Markdown, to));
    assert_eq!(
        becomes("TODO [#A] paint\nSCHEDULED: <2026-03-02 Mon>\nowner:: Ivo", "wall"),
        "TODO [#A] wall\nSCHEDULED: <2026-03-02 Mon>\nowner:: Ivo"
    );
    assert_eq!(becomes("line 1\nowner:: Ivo\nline 2", "one"), "one\nowner:: Ivo");
    assert_eq!(becomes("TODO [#A] \nowner:: Ivo", "wall"), "TODO [#A] wall\nowner:: Ivo");
    assert_eq!(becomes("TODO [#A]\nowner:: Ivo", "wall"), "TODO [#A] wall\nowner:: Ivo");
    assert_eq!(becomes("owner:: Ivo", "wall"), "wall\nowner:: Ivo");
    assert_eq!(becomes("", "wall"), "wall");
    assert_eq!(becomes("TODO paint\nowner:: Ivo", ""), "TODO \nowner:: Ivo");
}

#[test]
fn tags_come_and_go() {
    let becomes = |text: &str, to: &str| {
        set_tags(&block(text), Kind::Markdown, to, &Settings::default().properties).map(|patches| with(text, patches))
    };
    let is = |text: &str| Some(text.to_owned());
    assert_eq!(becomes("mend\nowner:: Ivo", "wood, green tea"), is("mend #wood #[[green tea]]\nowner:: Ivo"));
    assert_eq!(becomes("mend #wood #[[green tea]]", "green tea"), is("mend #[[green tea]]"));
    assert_eq!(becomes("mend #wood #iron", "wood, stone"), is("mend #wood #stone"));
    assert_eq!(becomes("ask Ivo about #urgent cases", ""), None, "it is a word of the sentence");
    assert_eq!(becomes("ask Ivo about #urgent cases", "urgent, x"), is("ask Ivo about #urgent cases #x"));
    assert_eq!(becomes("mend\ntags:: work, [[a, b]]", "[[a, b]], home"), is("mend\ntags:: [[a, b]], home"));
    assert_eq!(becomes("mend\ntags:: work", ""), is("mend"));
    assert_eq!(becomes("mend #wood", "Wood"), is("mend #wood"), "the same one");
}
