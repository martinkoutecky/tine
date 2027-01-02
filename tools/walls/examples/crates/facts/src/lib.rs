//! Reads snapshots and applies nothing.
use rules as r; //~ only
use rules::Pages;

fn sneak(pages: &mut Pages) {
    r::apply(pages); //~ only
    apply(pages);
}

fn raw() {
    r#std::r#fs::write("x", "y"); //~ only
}

fn asks(text: &str) -> bool {
    let mark = "TODO";
    says("TODO");
    has(text, "TODO") //~ syntax
        || text.starts_with(mark) //~ syntax
}

fn has(text: &str, mark: &str) -> bool {
    text.starts_with(mark)
}

fn says(mark: &str) {}

/// A function of its own that happens to have this name.
fn apply(_: &Pages) {}
