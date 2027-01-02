use super::small::*;
use acts::*;

fn set(path: &str, before: &str, first: &str, language: &str) -> String {
    let sign = if path.ends_with("org") { "* " } else { "- " };
    let mut g = Graph::at(path, &format!("{sign}{}\n", before.replace('\n', "\n  ")));
    let (page, block) = g.found(before.lines().next().unwrap());
    let from = before.find(first).unwrap();
    let letters = rules::Letters { page, block: block.id, runs: block.letters(from..from + first.len()) };
    g.does(What::SetLanguage(SetLanguage { letters, language: language.into() }));
    g.pages.get(PAGE).unwrap().block(block.id).unwrap().text().to_owned()
}

/// Chapter 03: the language alone changes, whatever else stands behind it.
#[test]
fn a_code_block_gets_another_language() {
    for (path, before, first, language, after) in [
        ("a.md", "```js\nx\n```", "```js", "rust", "```rust\nx\n```"),
        ("a.md", "```\nx\n```", "```", "rust", "```rust\nx\n```"),
        ("a.md", "```js\nx\n```", "```js", "", "```\nx\n```"),
        ("a.md", "``` js {1,2} a\n\tx  \n```", "``` js {1,2} a", "c++", "``` c++ {1,2} a\n\tx  \n```"),
        ("a.md", "~~~js\n```\nx\n```\n~~~", "~~~js", "md", "~~~md\n```\nx\n```\n~~~"),
        ("a.md", "~~~js{3}\nx\n~~~", "~~~js{3}", "py", "~~~py{3}\nx\n~~~"),
        ("a.md", "see\n> ```js\n> x\n> ```", "```js", "py", "see\n> ```py\n> x\n> ```"),
        (
            "a.org",
            "#+BEGIN_SRC js :r x\nx\n#+END_SRC",
            "#+BEGIN_SRC js :r x",
            "py",
            "#+BEGIN_SRC py :r x\n  x\n  #+END_SRC",
        ),
        ("a.org", "#+begin_src\nx\n#+end_src", "#+begin_src", "py", "#+begin_src py\n  x\n  #+end_src"),
    ] {
        assert_eq!(set(path, before, first, language), after, "{before}");
    }
}

/// Of two that begin alike the one that was pressed.
#[test]
fn the_other_code_block_stays() {
    let mut g = Graph::of("- a\n  ```js\n  x\n  ```\n  ```js\n  y\n  ```\n");
    let (page, block) = g.found("a");
    let from = block.text().rfind("```js").unwrap();
    let letters = rules::Letters { page, block: block.id, runs: block.letters(from..from + 5) };
    g.does(What::SetLanguage(SetLanguage { letters: letters.clone(), language: "py".into() }));
    assert_eq!(g.text(), "- a\n  ```js\n  x\n  ```\n  ```py\n  y\n  ```\n");
    let words = rules::Letters { runs: block.letters(0..1), ..letters.clone() };
    g.refuses(What::SetLanguage(SetLanguage { letters: words, language: "py".into() }));
    g.refuses(What::SetLanguage(SetLanguage { letters, language: "a\nb".into() }));
}
