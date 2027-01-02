use super::small::*;
use acts::*;
use page::Formatting;

fn over(words: &str, how: Formatting) -> impl Fn(&Graph) -> What {
    move |g| {
        let at = g.spot(&words.replace('[', "").replace(']', "|"));
        What::Format(Format { at, letters: Some(g.letters(words)), how: how.clone() })
    }
}
fn at(line: &str, how: Formatting) -> impl Fn(&Graph) -> What {
    move |g| What::Format(Format { at: g.spot(line), letters: None, how: how.clone() })
}

#[test]
fn selected_words() {
    makes("- one two\n", over("one [two]", Formatting::Bold), "- one **two**\n");
    makes("- one **two**\n", over("one **[two]**", Formatting::Bold), "- one two\n");
    let to = Formatting::Link(Some("https://x.org".to_owned()));
    makes("- one two\n", over("one [two]", to), "- one [two](https://x.org)\n");
    makes(
        "- ```\n  a\n  ```\n",
        |g| What::Format(Format { at: g.spot("|```"), letters: None, how: Formatting::Bold }),
        "- ```\n  a\n  ```\n",
    );
}

#[test]
fn hidden_lines_are_left_alone() {
    let id = format!("- one\n  id:: {A}\n  two\n");
    let mut g = Graph::of(&id);
    let (page, block) = g.found("one");
    let letters = rules::Letters { page, block: block.id, runs: block.letters(0..block.text().len()) };
    g.does(What::Format(Format { at: g.spot("|one"), letters: Some(letters), how: Formatting::Bold }));
    assert_eq!(g.text(), format!("- **one**\n  id:: {A}\n  **two**\n"));
}

#[test]
fn where_the_cursor_is() {
    let mut g = Graph::of("- one two\n");
    g.does(at("one |two", Formatting::Bold)(&g));
    assert_eq!(g.with_cursor(), "- one **|**two\n");
    g.does(What::Type(Type { spot: g.spot("one **|**two"), text: "x".into(), instead_of: None }));
    g.does(at("one **x|**two", Formatting::Bold)(&g));
    assert_eq!(g.with_cursor(), "- one **x**|two\n");
}

#[test]
fn coloured_words() {
    let red = || Formatting::Colour(Some("red".to_owned()));
    let tag = "<mark style=\"background-color: var(--ls-highlight-color-red, #fdc5c0)\">";
    let coloured = format!("- one {tag}two</mark> three\n");
    // part of a word: the whole word
    makes("- one two three\n", over("one [tw]o three", red()), &coloured);
    let blue = Formatting::Colour(Some("blue".to_owned()));
    let inside = coloured.trim_end().replace("two", "[two]");
    let inside = inside.strip_prefix("- ").unwrap();
    makes(&coloured, over(inside, blue), &coloured.replace("red, #fdc5c0", "blue, #bfdefc"));
    // one that another program wrote
    let other = coloured.replace("#fdc5c0", "#ff0000");
    makes(&other, over(&inside.replace("#fdc5c0", "#ff0000"), Formatting::Colour(None)), "- one two three\n");
    makes(&coloured, over(inside, red()), "- one two three\n");
    makes(&coloured, over(inside, Formatting::Colour(None)), "- one two three\n");
    let mut g = Graph::at("pages/a.org", "* one two\n");
    g.does(over("one [two]", red())(&g));
    assert_eq!(g.text(), format!("* one {tag}two</mark>\n"));
}
