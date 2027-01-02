//! Applying is allowed here, looking into texts is not.
use rules::apply;

const OPEN: &str = "[["; //~ syntax
const STATE: &str = "TODO";
const STATES: [&str; 2] = ["TODO", "DONE"]; //~ syntax

fn asks(text: &str, words: &[&str]) -> bool {
    text.starts_with("TODO") //~ syntax
        || text.starts_with(STATE) //~ syntax
        || text == "- " //~ syntax
        || matches!(text, "TODO" | "x") //~ syntax
        || words.iter().any(|w| *w == "DOING ") //~ syntax
        || text.split("id:: ").count() > 1 //~ syntax
        || text.starts_with("- [") // no: a bullet with more
        || text.starts_with("http://")
        || text.contains('-')
}

fn state(text: &str) -> u8 {
    match text {
        "TODO" => 1, //~ syntax
        "today" => 2,
        _ => 0,
    }
}

fn says(n: u32) -> String {
    let help = "Type [[ to link to a page, or TODO in front of a task";
    log("TODO");
    format!("{help} {{{n}}} {{")
}

fn log(_: &str) {}

#[cfg(test)]
mod tests {
    #[test]
    fn a_test_may_write_and_look_for_anything() {
        std::fs::write("x", "TODO").unwrap();
        assert!("[[a]]".starts_with("[["));
    }
}

#[cfg(test)]
mod more;

#[cfg(not(test))]
fn not_a_test() {
    let _ = std::fs::read("x"); //~ only
}
