//! What stands in the box for captures goes to the end of a page (15, S055). The box is `a`; today is the 7th of July 2026, 14:30.
use super::small::*;
use acts::*;
use page::Settings;

const TODAY: &str = "journals/2026_07_07.md";

fn captures(to: &str) -> What {
    What::Capture(Capture { page: PAGE, to: to.into() })
}
fn both(typed: &str, there: &str) -> Graph {
    let mut g = Graph::of(typed);
    g.and(OTHER, TODAY, there);
    g
}
/// What the day says then, and the box.
fn filed(typed: &str, there: &str, settings: &str) -> [String; 2] {
    let mut g = both(typed, there);
    g.settings = Settings::read(settings).unwrap();
    g.does(captures(""));
    [g.text_of(OTHER), g.text()]
}

#[test]
fn it_goes_to_the_end_and_the_box_is_empty() {
    let table = [
        ("- milk\n", "- there\n", "- there\n- milk\n"),
        ("- a\n\t- b\n- c\n", "- there\n\t- under\n", "- there\n\t- under\n- a\n\t- b\n- c\n"),
        ("- milk\n", "", "- milk\n"),
        // an empty bullet that waits is filled, a filled one is not
        ("- milk\n", "- there\n-\n", "- there\n- milk\n"),
        ("- milk\n", "- there\n\t-\n", "- there\n\t-\n- milk\n"),
        // empty rows around it stay behind, those within are his
        ("-\n- a\n-\n- b\n-\n-\n", "", "- a\n-\n- b\n"),
        ("- TODO call\n  who:: Jan\n", "- there\n", "- there\n- TODO call\n  who:: Jan\n"),
    ];
    for (typed, there, then) in table {
        assert_eq!(filed(typed, there, "{}"), [then, ""], "{typed:?} to {there:?}");
    }
}

#[test]
fn what_the_box_says_as_a_page_is_its_first_block() {
    let [day, slip] = filed("mood:: good\n\n- a\n", "- there\n", "{}");
    assert_eq!((day.as_str(), slip.as_str()), ("- there\n- mood:: good\n- a\n", ""));
}

#[test]
fn without_words_nothing_happens() {
    for typed in ["", "-\n", "-\n-\n"] {
        let mut g = both(typed, "- there\n");
        g.does(captures(""));
        assert_eq!((g.text_of(OTHER), g.text(), g.told), ("- there\n".into(), typed.into(), vec![]));
    }
}

#[test]
fn the_template_stands_around_the_first_block() {
    let with = |text: &str| format!("{{:quick-capture-templates {{:text \"{text}\"}}}}");
    let table = [
        ("**{time}** [[quick capture]]: {text} {url}", "- milk\n", "- **14:30** [[quick capture]]: milk\n"),
        ("{date}: {text}", "- a\n\t- b\n- c\n", "- Jul 7th, 2026: a\n\t- b\n- c\n"),
        ("{text} #in", "- a\n  who:: Jan\n", "- a #in\n  who:: Jan\n"),
        ("at {time}", "- a\n", "- at 14:30 a\n"),
        ("TODO {text}", "- a\n", "- TODO a\n"),
        ("{time} {text}", "- TODO a\n", "- TODO 14:30 a\n"),
        ("{time} {text} #in", "- ## a\n  b\n  who:: Jan\n", "- ## 14:30 a\n  b #in\n  who:: Jan\n"),
        ("{time} {text} #in", "- ```js\n  let a\n  ```\n", "- 14:30 #in\n  ```js\n  let a\n  ```\n"),
        // what is made of whole lines stays whole
        (
            "{text} #in",
            "- see\n  ```js\n  let a\n  ```\n  who:: Jan\n",
            "- see\n  ```js\n  let a\n  ```\n  #in\n  who:: Jan\n",
        ),
        ("{time} {text} #in", "- see\n  | a |\n  | b |\n", "- 14:30 see\n  | a |\n  | b |\n  #in\n"),
        ("{time} {text} #in", "- | a |\n  | b |\n", "- 14:30 #in\n  | a |\n  | b |\n"),
        (
            "{text} #in",
            "- see\n  #+BEGIN_QUOTE\n  a\n  #+END_QUOTE\n",
            "- see\n  #+BEGIN_QUOTE\n  a\n  #+END_QUOTE\n  #in\n",
        ),
        ("{text} {url}", "- see\n  ```js\n  let a\n  ```\n", "- see\n  ```js\n  let a\n  ```\n"),
        ("{time} {text} #in", "- who:: Jan\n", "- 14:30 #in\n  who:: Jan\n"),
    ];
    for (template, typed, then) in table {
        assert_eq!(filed(typed, "", &with(template)), [then, ""], "{template}");
    }
}

#[test]
fn a_page_in_another_language_gets_it_in_its_own() {
    let mut g = Graph::of("- see [a](https://a.example) and **b**\n");
    g.and(OTHER, "pages/there.org", "* there\n");
    g.does(captures("There"));
    assert_eq!(g.text_of(OTHER), "* there\n* see [[https://a.example][a]] and *b*\n");
    assert_eq!(g.told, [Told::Captured { page: OTHER, name: "there".into() }]);
}

#[test]
fn it_goes_where_the_field_says_and_else_where_the_settings_say() {
    let table = [
        ("", "{}", "Jul 7th, 2026"),
        (" Shopping ", "{:quick-capture-options {:default-page \"Inbox\"}}", "Shopping"),
        ("", "{:quick-capture-options {:default-page \"Inbox\"}}", "Inbox"),
        ("", "{:quick-capture-options {:default-page \"Inbox\" :insert-today? true}}", "Jul 7th, 2026"),
        ("", "{:feature/enable-journals? false}", "quick capture"),
        (
            "",
            "{:feature/enable-journals? false :quick-capture-options {:default-page \"Inbox\" :insert-today? true}}",
            "Inbox",
        ),
    ];
    for (typed, settings, page) in table {
        let settings = Settings::read(settings).unwrap();
        let day = page::Day::new(2026, 7, 7).unwrap();
        assert_eq!(page::Captures::goes_to(typed, day, &settings), page, "{typed:?} {settings:?}");
    }
}

#[test]
fn landed_template_does_not_turn_closing_fence_into_code() {
    let [day, _] =
        filed("- Example\n  ```py\n  print(42)\n  ```\n", "", r#"{:quick-capture-templates {:text "{text} #in"}}"#);
    assert!(day.contains("  ```\n") && day.contains("#in"), "{day}");
}

/// A heading line that was typed in the first block is a block beside it in an Org file, and goes along.
#[test]
fn what_the_first_block_becomes_goes_along() {
    let mut g = Graph::at("journals/2026_07_06.org", "* a\n* c\n");
    g.and(OTHER, TODAY, "- there\n");
    g.does(What::Type(Type { spot: g.spot("a|"), text: "\n* b".into(), instead_of: None }));
    g.does(captures(""));
    assert_eq!([g.text_of(OTHER), g.text()], ["- there\n- a\n- b\n- c\n", ""]);
}

/// Two lines of one name, of which only the last counts, both go along, whatever form they had at the top of the page.
#[test]
fn lines_of_one_name_all_go_along() {
    for (path, box_says, there) in [
        ("pages/box.org", ":PROPERTIES:\n:my_p: a\n:My-p: b\n:END:\n", "- there\n- my-p:: a\n  my-p:: b\n"),
        ("pages/box.org", "#+p: a\n#+p: b\n\nwords\n", "- there\n- words\n  p:: a\n  p:: b\n"),
        ("pages/box.md", "---\np: a\np: b\n---\n\nwords\n", "- there\n- words\n  p:: a\n  p:: b\n"),
    ] {
        let mut g = Graph::at(path, box_says);
        g.and(OTHER, TODAY, "- there\n");
        g.does(captures(""));
        assert_eq!(g.text_of(OTHER), there, "{box_says:?}");
    }
}
