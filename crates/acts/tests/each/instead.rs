use super::small::*;
use acts::*;
use page::{Boxed, Chosen, Formatting, Priority, Signs, State};
use rules::{Letters, Spot};

/// `{` and `}` stand round what was typed to find it; `then` acts behind that, on the block as it is still.
fn instead(line: &'static str, then: impl Fn(&Graph, Spot) -> What) -> impl Fn(&Graph) -> What {
    move |g| {
        let plain = line.replace(['{', '}'], "");
        let (page, block) = g.found(plain.lines().next().unwrap());
        let part = line.find('{').unwrap()..line.find('}').unwrap() - 1;
        let spot = Spot { page, block: block.id, behind: block.behind(part.end) };
        let letters = Letters { page, block: block.id, runs: block.letters(part) };
        What::Instead(Instead { letters, then: Box::new(then(g, spot)) })
    }
}

fn inserts(into: Chosen) -> impl Fn(&Graph, Spot) -> What {
    move |_, at| {
        let letters = Letters { page: at.page, block: at.block, runs: vec![] };
        What::Complete(Complete { at, letters, into: into.clone(), with_blank: false })
    }
}

/// The cursor too, which was behind what was typed.
#[track_caller]
fn becomes(before: &str, line: &'static str, then: impl Fn(&Graph, Spot) -> What, after: &str) {
    let mut g = Graph::of(before);
    let what = instead(line, then)(&g);
    if let What::Instead(Instead { letters, .. }) = &what {
        let behind = letters.runs.last().map(|r| r.last());
        g.cursor = Cursor::At(Spot { page: letters.page, block: letters.block, behind });
    }
    g.does(what);
    assert_eq!(g.with_cursor(), after);
}

#[test]
fn what_is_done_to_the_block() {
    let block = |at: Spot| (at.page, at.block);
    let state = |_: &Graph, at: Spot| {
        What::SetState(SetState { page: block(at).0, blocks: vec![block(at).1], state: Some(State::Todo) })
    };
    makes("- buy milk /to\n", instead("buy milk {/to}", state), "- TODO buy milk \n");
    makes("- /to\n", instead("{/to}", state), "- TODO \n");
    let priority = |_: &Graph, at: Spot| {
        What::SetPriority(SetPriority { page: at.page, blocks: vec![at.block], priority: Some(Priority::A) })
    };
    makes("- buy /a milk\n", instead("buy {/a} milk", priority), "- [#A] buy  milk\n");
    let bold = |_: &Graph, at: Spot| What::Format(Format { at, letters: None, how: Formatting::Bold });
    becomes("- buy /bo\n", "buy {/bo}", bold, "- buy **|**\n");
}

#[test]
fn what_is_written_there() {
    let signs = |signs| inserts(Chosen::Signs(signs));
    becomes("- see /li\n", "see {/li}", signs(Signs::PageLink), "- see [[|]]\n");
    becomes("- see /li now\n", "see {/li} now", signs(Signs::BlockLink), "- see ((|)) now\n");
    becomes("- /em\n", "{/em}", signs(Signs::EmbedPage), "- {{embed [[|]]}}\n");
    becomes("- /qu\n", "{/qu}", signs(Signs::Query), "- {{query |}}\n");
    becomes("- a /pr\n", "a {/pr}", signs(Signs::Property), "- a \n  ::|\n");
}

/// What needs lines for itself gets them, also in the middle of a sentence.
#[test]
fn what_has_lines_of_its_own() {
    let code = || inserts(Chosen::Language("calc".into()));
    becomes("- /ca\n", "{/ca}", code(), "- ```calc\n  |\n  ```\n");
    becomes("- sum:/ca\n", "sum:{/ca}", code(), "- sum:\n  ```calc\n  |\n  ```\n");
    let quote = || inserts(Chosen::Box(Boxed::Quote));
    becomes("- one/qu two\n", "one{/qu} two", quote(), "- one\n  #+BEGIN_QUOTE\n  |\n  #+END_QUOTE\n   two\n");
    let signs = |signs| inserts(Chosen::Signs(signs));
    becomes("- /fo\n", "{/fo}", signs(Signs::FormulaBlock), "- $$\n  |\n  $$\n");
    becomes("- /ta\n", "{/ta}", signs(Signs::Table), "- | | |  |\n  | --- | --- |\n  |  |  |\n");
}
