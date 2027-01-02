use super::small::*;
use acts::*;

#[test]
fn a_hidden_line_never_gets_other_words() {
    let mut g = Graph::of("- a\n  collapsed:: true\n  bc\n  d\n");
    let block = g.found("a").1;
    let end = block.letters(1..2); // the line end before `bc`
    g.does(What::Erase(Erase { letters: rules::Letters { page: PAGE, block: block.id, runs: end.clone() } }));
    assert_eq!(g.text(), "- abc\n  collapsed:: true\n  d\n");
    let mut g = Graph::of("- a\n  collapsed:: true\n  bc\n  d\n");
    let instead_of = Some(rules::Letters { page: PAGE, block: block.id, runs: end });
    g.does(What::Type(Type { spot: g.spot("a|"), text: "xy".into(), instead_of }));
    assert_eq!(g.with_cursor(), "- axy|bc\n  collapsed:: true\n  d\n");
}

/// From one line into another, over two hidden ones: what is left of the last line stood behind the `id::` that nobody sees.
#[test]
fn a_selection_over_several_hidden_lines_leaves_them_as_they_are() {
    let text = with_ids("- ab\n  id:: A\n  cd\n  ef\n  collapsed:: true\n  gh\n  i\n");
    let selected = |g: &Graph| {
        let block = g.found("ab").1;
        let said = block.text();
        let at = |words: &str| said.find(words).unwrap();
        let mut runs = block.letters(1..2);
        runs.extend(block.letters(at("\ncd")..at("h\n")));
        rules::Letters { page: PAGE, block: block.id, runs }
    };
    let mut g = Graph::of(&text);
    g.does(What::Erase(Erase { letters: selected(&g) }));
    assert_eq!(g.text(), with_ids("- ah\n  id:: A\n  collapsed:: true\n  i\n"));
    let mut g = Graph::of(&text);
    g.does(What::Type(Type { spot: g.spot("a|b"), text: "x".into(), instead_of: Some(selected(&g)) }));
    assert_eq!(g.with_cursor(), with_ids("- ax|h\n  id:: A\n  collapsed:: true\n  i\n"));
}

/// Every selection in every mixture of two hidden lines and up to three lines of words: what is left of the words one sees
/// reads on as if nothing stood between, and the hidden lines are what they were.
#[test]
fn whatever_is_selected_the_hidden_lines_stay_as_they_are() {
    const HIDDEN: [&str; 3] = [
        "collapsed:: true",
        "id:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001",
        ":LOGBOOK:\n  CLOCK: [2026-07-07 Tue 14:30:05]\n  :END:",
    ];
    let said = |block: &std::sync::Arc<rules::Block>| {
        let whole = page::opened(block, page::Kind::Markdown, &mut rules::Stamps::of(77));
        let hidden = page::meaning(&whole, page::Kind::Markdown).hidden(whole.text());
        let lines = hidden.into_iter().flat_map(|part| whole.text()[part].split('\n'));
        let mut unseen: Vec<_> = lines.filter(|l| !l.is_empty()).map(str::to_owned).collect();
        unseen.sort();
        (block.text().to_owned(), unseen)
    };
    let mut tried = 0;
    for (one, two) in [(0, 1), (1, 2), (2, 0)] {
        for (first, second) in (1..=3).flat_map(|first| (first..=3).map(move |second| (first, second))) {
            let mut lines = vec!["ab", "cd", "ef"];
            lines.insert(second, HIDDEN[two]);
            lines.insert(first, HIDDEN[one]);
            let source = format!("- {}\n", lines.join("\n  "));
            let g = Graph::of(&source);
            let block = g.found("ab").1;
            let (words, unseen) = said(&block);
            for (from, to) in (0..words.len()).flat_map(|from| (from + 1..=words.len()).map(move |to| (from, to))) {
                let mut g = Graph::of(&source);
                let block = g.found("ab").1;
                let runs = block.letters(from..to);
                g.does(What::Erase(Erase { letters: rules::Letters { page: PAGE, block: block.id, runs } }));
                let now = said(g.pages.get(PAGE).unwrap().block(block.id).unwrap());
                let left = [&words[..from], &words[to..]].concat();
                assert_eq!(now, (left, unseen.clone()), "{source:?} without {:?}", &words[from..to]);
                tried += 1;
            }
        }
    }
    assert_eq!(tried, 3 * 6 * 36);
}

/// In Org the lines of a drawer that one sees hold one that one doesn't see.
#[test]
fn without_all_that_one_sees_the_block_keeps_its_id_in_org() {
    const ID: &str = ":id: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001";
    const RECORD: &str = ":LOGBOOK:\nCLOCK: [2026-07-07 Tue 14:30:05]\n:END:";
    let source = format!("* ab\n:PROPERTIES:\n{ID}\n:b: 2\n:END:\n{RECORD}\ncd ef\n");
    for (from, to, left) in [("ab", "", ""), ("b\n:P", "", "a"), ("b\n:P", " ef", "a ef"), ("\n:PROP", "\ncd", "ab")] {
        let mut g = Graph::at("pages/a.org", &source);
        let block = g.found("ab").1;
        let text = block.text();
        let hidden = page::meaning(&block, page::Kind::Org).hidden(text);
        let end = if to.is_empty() { text.len() } else { text.find(to).unwrap() };
        let seen = (text.find(from).unwrap()..end).filter(|at| !hidden.iter().any(|h| h.contains(at)));
        let runs = seen.flat_map(|at| block.letters(at..at + 1)).collect();
        g.does(What::Erase(Erase { letters: rules::Letters { page: PAGE, block: block.id, runs } }));
        let below = if to == "\ncd" { "cd ef\n" } else { "" };
        assert_eq!(g.text(), format!("* {left}\n:PROPERTIES:\n{ID}\n:END:\n{RECORD}\n{below}"), "{from:?} to {to:?}");
    }
}
