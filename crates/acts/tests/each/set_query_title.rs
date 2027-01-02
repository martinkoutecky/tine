use super::small::*;
use acts::*;

fn set(line: &'static str, title: &str) -> impl Fn(&Graph) -> What {
    move |g| What::SetQueryTitle(SetQueryTitle { page: PAGE, block: g.id(line), title: title.to_owned() })
}

#[test]
fn a_query_gets_a_title_another_and_none() {
    makes("- {{query [[a]]}}\n", set("{{query [[a]]}}", "Work"), "- {{query [[a]] {:title \"Work\"}}}\n");
    let titled = "{{query [[a]] {:title \"Work\"}}}";
    makes("- {{query [[a]] {:title \"Work\"}}}\n", set(titled, "Beds"), "- {{query [[a]] {:title \"Beds\"}}}\n");
    makes("- {{query [[a]] {:title \"Work\"}}}\n", set(titled, ""), "- {{query [[a]]}}\n");
}

#[test]
fn a_long_query_keeps_its_letters() {
    let long = format!("{{{{query (or {})}}}}", "[[a page]] ".repeat(2000));
    let titled = long.replace("}}", " {:title \"Práce \\\"1\\\"\"}}}");
    let what = |g: &Graph| {
        let title = "Práce \"1\"".to_owned();
        What::SetQueryTitle(SetQueryTitle { page: PAGE, block: g.id(&long), title })
    };
    makes(&format!("- {long}\n"), what, &format!("- {titled}\n"));
}
