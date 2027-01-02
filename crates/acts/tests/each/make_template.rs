use super::small::*;
use acts::*;

fn make(g: &Graph, block: &str, name: Option<&str>, with_parent: bool) -> What {
    What::MakeTemplate(MakeTemplate { page: PAGE, block: g.id(block), name: name.map(str::to_owned), with_parent })
}

#[test]
fn a_block_gets_its_name_and_loses_it() {
    let named = "- a\n  template:: Weekly plan\n\t- b\n";
    let children = "- a\n  template:: Weekly plan\n  template-including-parent:: false\n\t- b\n";
    makes("- a\n\t- b\n", |g| make(g, "a", Some(" Weekly plan "), true), named);
    makes("- a\n\t- b\n", |g| make(g, "a", Some("Weekly plan"), false), children);
    makes(children, |g| make(g, "a", Some("Weekly plan"), true), named);
    makes(children, |g| make(g, "a", None, true), "- a\n\t- b\n");
    cannot("- a\n", |g| make(g, "a", Some(" "), true), Reason::NoName);
}

#[test]
fn a_name_that_is_taken_is_refused() {
    let two = "- a\n- b\n  template:: Weekly Plan\n";
    let refused = |what: &dyn Fn(&Graph) -> What| {
        let mut g = Graph::of(two);
        let taken = Reason::TemplateIsTaken { name: "weekly plan".into(), page: "a".into(), block: g.id("b") };
        assert_eq!(g.refuses(what(&g)), taken);
    };
    refused(&|g| make(g, "a", Some("weekly plan"), true));
    let property = |g: &Graph| {
        let (name, value) = (page::PropertyName::of("Template"), Some("weekly plan".to_owned()));
        What::SetProperty(SetProperty { page: PAGE, block: Some(g.id("a")), name, value, sent: None })
    };
    refused(&property);
    makes(two, |g| make(g, "b", Some("weekly plan"), true), "- a\n- b\n  template:: weekly plan\n");
    // of two that came from elsewhere each can be changed
    let both = "- a\n  template:: x\n- b\n  template:: x\n";
    let after = "- a\n  template:: x\n- b\n  template:: x\n  template-including-parent:: false\n";
    makes(both, |g| make(g, "b", Some("x"), false), after);
}

#[test]
fn in_org() {
    let mut g = Graph::at("pages/a.org", "* a\n** b\n");
    g.does(make(&g, "a", Some("Plan"), false));
    assert_eq!(g.text(), "* a\n:PROPERTIES:\n:template: Plan\n:template-including-parent: false\n:END:\n** b\n");
}
