use super::small::*;
use acts::*;
use page::InItsPlace;

fn turns(g: &Graph, line: &str, into: InItsPlace) -> What {
    What::TurnReference(TurnReference { letters: g.letters(line), into })
}

/// What comes there exactly: `page/tests/quoted.rs`.
#[test]
fn something_else_comes_in_its_place() {
    let block = "- TODO buy milk\n  id:: A\n  price:: 5\n\t- under\n";
    let is = |line: &str, into: InItsPlace, after: &str| {
        let [before, after] = [line, after].map(with_ids);
        let mut g = Graph::of(&with_ids(&format!("- {}\n{block}", before.replace(['[', ']'], ""))));
        g.does(turns(&g, &before, into));
        assert_eq!(g.text(), with_ids(&format!("- {after}\n{block}")), "and the block stays as it is");
    };
    is("see [((A))] now", InItsPlace::Words, "see buy milk now");
    is("see [((A))] now", InItsPlace::Embed, "see {{embed ((A))}} now");
    is("see [((A))] now", InItsPlace::Nothing, "see now");
}

#[test]
fn between_languages_and_pages() {
    let mut g = Graph::of(&with_ids("- see ((A))\n"));
    g.and(OTHER, "pages/o.org", &with_ids("* *milk*\n:PROPERTIES:\n:id: A\n:END:\n"));
    let what = turns(&g, &with_ids("see [((A))]"), InItsPlace::Words);
    let mut wish = g.wish(what);
    wish.given.cursor = Cursor::At(g.spot(&with_ids("see |((A))")));
    g.takes(&wish);
    assert_eq!(g.with_cursor(), "- see **milk**|\n");
    let mut g = Graph::of(&with_ids("- a\n- see ((A)) now\n- TODO milk\n  id:: A\n"));
    let mut wish = g.wish(turns(&g, &with_ids("see [((A))] now"), InItsPlace::Label));
    wish.given.cursor = Cursor::At(g.spot("a|"));
    g.takes(&wish);
    assert_eq!(g.text(), with_ids("- a\n- see [milk](((A))) now\n- TODO milk\n  id:: A\n"));
    assert_eq!(
        g.with_cursor(),
        with_ids("- a\n- see [milk|](((A))) now\n- TODO milk\n  id:: A\n"),
        "he goes on in its words"
    );
}

#[test]
fn it_is_not_there_any_more() {
    let (see, before) = (with_ids("see [((A))]"), with_ids("- see ((A))\n"));
    cannot(&before, |g| turns(g, &see, InItsPlace::Words), Reason::LeadsNowhere);
    cannot(
        &before,
        |g| turns(g, &with_ids("[see] ((A))"), InItsPlace::Nothing),
        Reason::ChangedSince(Graph::of(&before).id(&with_ids("see ((A))"))),
    );
    let mut g = Graph::of(&before);
    let what = turns(&g, &see, InItsPlace::Nothing);
    g.does(what); // a broken one can be taken away
    assert_eq!(g.text(), "- see \n");
}
