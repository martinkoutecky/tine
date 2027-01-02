use super::small::*;
use acts::*;

fn join_of(g: &Graph, upper: &str, lower: &str) -> What {
    What::Join(Join { page: PAGE, upper: Some(g.id(upper)), lower: g.id(lower) })
}

#[test]
fn joining() {
    let cases = [
        ("- ab\n- cd\n", "- ab|cd\n"),
        ("- ab\n- cd\n\t- x\n", "- ab|cd\n\t- x\n"),
        ("- ab\n\t- cd\n\t\t- x\n\t- y\n", "- ab|cd\n\t- x\n\t- y\n"),
        ("- ab\n  price:: 5\n- cd\n  more\n", "- ab|cd\n  more\n  price:: 5\n"),
        ("- ab\n  price:: 5\n- cd\n  size:: 2\n", "- ab|cd\n  price:: 5\n  size:: 2\n"),
        ("- ab\n  price:: 5\n- cd\n  price:: 5\n", "- ab|cd\n  price:: 5\n"),
        ("- ab\n- TODO cd\n", "- TODO ab|cd\n"),
        ("- TODO ab\n- TODO [#A] cd\n", "- TODO [#A] ab|cd\n"),
        ("- ab\n- TODO\n", "- TODO ab|\n"),
        ("- ab\n- TODO \n", "- TODO ab|\n"),
        ("- ab\n- [#A]\n\t- x\n", "- [#A] ab|\n\t- x\n"),
        ("- TODO\n- ab\n", "- TODO| ab\n"),
        ("- TODO \n- [#A]\n", "- TODO |[#A] \n"),
        ("- TODO\n- [#A] ab\n", "- TODO| [#A] ab\n"),
        ("- [#A]\n- TODO ab\n", "- TODO [#A]| ab\n"),
        ("- ## ab\n- # cd\n  collapsed:: true\n\t- x\n", "- ## ab|cd\n\t- x\n"),
        (
            "- ab\n- cd\n  DEADLINE: <2026-07-07 Tue>\n  size:: 2\n",
            "- ab|cd\n  DEADLINE: <2026-07-07 Tue>\n  size:: 2\n",
        ),
    ];
    for (before, after) in cases {
        let mut g = Graph::of(before);
        let ids: Vec<_> = g.pages.get(PAGE).unwrap().blocks().map(|b| b.id).collect();
        g.does(What::Join(Join { page: PAGE, upper: Some(ids[0]), lower: ids[1] }));
        assert_eq!(g.with_cursor(), after, "{before:?}");
        assert_eq!(
            g.pages.get(PAGE).unwrap().blocks().next().unwrap().id,
            ids[0],
            "the upper one stays the block it was"
        );
    }
}

#[test]
fn an_empty_block_simply_goes() {
    let mut g = Graph::of("- ab\n-\n\t- x\n");
    g.does(join_of(&g, "ab", ""));
    assert_eq!(g.with_cursor(), "- ab|\n\t- x\n");
    let mut g = Graph::of("-\n\t- cd\n\t- x\n");
    let stays = g.id("cd");
    g.does(join_of(&g, "", "cd"));
    assert_eq!(g.with_cursor(), "- |cd\n\t- x\n");
    assert_eq!(g.id("cd"), stays);
    let mut g = Graph::of("- ab\n- ```\n  ```\n");
    g.does(join_of(&g, "ab", "```"));
    assert_eq!(g.text(), "- ab\n");
}

/// Of an empty block and the one below it the same becomes as of two with words: what stood under either stands under the one
/// that is left, in the order of the page, and keeps what stands under it.
#[test]
fn what_stands_under_an_empty_block_that_goes_keeps_its_parent() {
    let cases = [
        ("\n\t- q\n\t\t- a\n\t\t- b\n\t- z\n- end\n", "\n\t- a\n\t- b\n\t- z\n- end\n"),
        ("\n\t- q\n\t\t- a\n\t\t\t- a1\n\t\t\t- a2\n\t\t- b\n", "\n\t- a\n\t\t- a1\n\t\t- a2\n\t- b\n"),
        ("\n\t- q\n\t- y\n\t\t- y1\n\t- z\n", "\n\t- y\n\t\t- y1\n\t- z\n"),
        ("\n- q\n\t- a\n\t- b\n", "\n\t- a\n\t- b\n"),
        // folded, so that the next row is the sister: what is hidden under it goes with neither the one nor the one above
        ("\n  collapsed:: true\n\t- k\n\t- l\n- q\n\t- a\n", "\n\t- k\n\t- l\n\t- a\n"),
        // what was to be seen is not folded away
        ("\n\t- q\n\t  collapsed:: true\n\t\t- a\n\t- z\n", "\n\t- a\n\t- z\n"),
    ];
    for above in ["", "- p\n\t- p1\n"] {
        for (before, after) in cases {
            for words in ["", "ab"] {
                let space = if words.is_empty() { "" } else { " " };
                let before = format!("{above}-{space}{words}{before}");
                let mut g = Graph::of(&before);
                let was = g.pages.clone();
                let upper = g
                    .pages
                    .get(PAGE)
                    .unwrap()
                    .blocks()
                    .find(|b| b.text().starts_with(words) && !b.text().starts_with('p'));
                let what = Join { page: PAGE, upper: Some(upper.unwrap().id), lower: g.id("q") };
                let wish = g.wish(What::Join(what));
                let Outcome::Edited(done) = g.outcome(&wish) else { panic!("{before}") };
                let back = Back::of(&was, &done.edit);
                g.make(done);
                assert_eq!(g.text(), format!("{above}- {words}q{after}"), "{before}");
                let undone = rules::apply(&g.pages, &back.reverse(&g.pages));
                let row = |pages: &rules::Pages| {
                    pages.get(PAGE).unwrap().blocks().map(|b| (b.id, b.depth, b.text().to_owned())).collect::<Vec<_>>()
                };
                assert_eq!(row(&undone), row(&was), "{before}");
            }
        }
    }
}

#[test]
fn fences_are_not_eaten() {
    let mut g = Graph::of("- ```\n  x\n  ```\n- cd\n");
    g.does(join_of(&g, "```", "cd"));
    // behind the fence the next letter would open the code again
    assert_eq!(g.with_cursor(), "- ```\n  x\n  ```\n  |cd\n");
    let mut g = Graph::of("- ab\n- ```\n  x\n  ```\n");
    g.does(join_of(&g, "ab", "```"));
    assert_eq!(g.text(), "- ab\n  ```\n  x\n  ```\n");
    let mut g = Graph::of("- ```\n  x\n  ```\n- TODO cd\n  price:: 5\n");
    g.does(join_of(&g, "```", "TODO cd"));
    assert_eq!(g.text(), "- TODO \n  price:: 5\n  ```\n  x\n  ```\n  cd\n");
}

#[test]
fn joining_and_links() {
    // the vanished one's id is carried, and it is told
    let mut g = Graph::of(&with_ids("- ab\n- cd\n  id:: A\n- see ((A))\n"));
    g.does(join_of(&g, "ab", "cd"));
    assert_eq!(g.text(), with_ids("- abcd\n  id:: A\n- see ((A))\n"));
    assert_eq!(g.told, [Told::LinksLeadTo { block: g.id("abcd"), links: 1 }]);
    // of two the one that links need
    let mut g = Graph::of(&with_ids("- ab\n  id:: B\n- cd\n  id:: A\n- see ((A))\n"));
    g.does(join_of(&g, "ab", "cd"));
    assert_eq!(g.text(), with_ids("- abcd\n  id:: A\n- see ((A))\n"));
    let mut g = Graph::of(&with_ids("- ab\n  id:: B\n- cd\n  id:: A\n- see ((B))\n"));
    g.does(join_of(&g, "ab", "cd"));
    assert_eq!(g.text(), with_ids("- abcd\n  id:: B\n- see ((B))\n"));
    let mut g = Graph::of(&with_ids("- ab\n  id:: B\n- cd\n  id:: A\n- see ((A)) ((B))\n"));
    assert_eq!(g.refuses(join_of(&g, "ab", "cd")), Reason::CannotJoin(Clash::LinksToBoth));
    // an empty one that links need gives its id away
    let mut g = Graph::of(&with_ids("-\n  id:: A\n- cd\n- see ((A))\n"));
    g.does(join_of(&g, "", "cd"));
    assert_eq!(g.text(), with_ids("- cd\n  id:: A\n- see ((A))\n"));
    // above code it is the first line: what is typed next must not go into it
    let mut g = Graph::of(&with_ids("-\n  id:: A\n- ```\n  cd\n  ```\n- see ((A))\n"));
    let ids: Vec<_> = g.pages.get(PAGE).unwrap().blocks().map(|b| b.id).collect();
    g.does(What::Join(Join { page: PAGE, upper: Some(ids[0]), lower: ids[1] }));
    assert_eq!(g.with_cursor(), with_ids("- id:: A\n  |```\n  cd\n  ```\n- see ((A))\n"));
}

#[test]
fn what_cannot_be_joined() {
    let clash = |before: &str| {
        let mut g = Graph::of(before);
        let ids: Vec<_> = g.pages.get(PAGE).unwrap().blocks().map(|b| b.id).collect();
        g.refuses(What::Join(Join { page: PAGE, upper: Some(ids[0]), lower: ids[1] }))
    };
    assert_eq!(clash("- a\n  price:: 5\n- b\n  price:: 6\n"), Reason::CannotJoin(Clash::Property("price".into())));
    assert_eq!(clash("- TODO a\n- DONE b\n"), Reason::CannotJoin(Clash::State));
    let mut g = Graph::of("title:: T\n\n- a\n");
    let head = g.pages.get(PAGE).unwrap().head().id;
    assert_eq!(g.refuses(What::Join(Join { page: PAGE, upper: Some(head), lower: g.id("a") })), Reason::NothingAbove);
    assert_eq!(g.refuses(What::Join(Join { page: PAGE, upper: None, lower: g.id("a") })), Reason::NothingAbove);
}

#[test]
fn no_time_record_is_lost_in_a_join() {
    let record = |hour: u32| {
        format!(
            "  :LOGBOOK:\n  CLOCK: [2026-07-07 Tue {hour}:00:00]--[2026-07-07 Tue {hour}:30:00] =>  00:30:00\n  :END:\n"
        )
    };
    let mut g = Graph::of(&format!("- ab\n{}- cd\n{}", record(10), record(11)));
    g.does(join_of(&g, "ab", "cd"));
    let text = g.text();
    assert!(
        text.starts_with("- abcd\n  :LOGBOOK:\n") && text.contains("Tue 10:00") && text.contains("Tue 11:00"),
        "{text}"
    );
    assert_eq!(text.matches(":END:").count(), 1);
    let mut g = Graph::of(&format!("- ab\n- cd\n{}", record(11)));
    g.does(join_of(&g, "ab", "cd"));
    assert_eq!(g.text(), format!("- abcd\n{}", record(11)));
}

#[test]
fn a_state_made_of_two_halves_starts_its_hours() {
    let hours = "  :LOGBOOK:\n  CLOCK: [2026-07-07 Tue 14:30:05]\n  :END:\n";
    makes("- NO\n- W b\n", |g| join_of(g, "NO", "W b"), &format!("- NOW b\n{hours}"));
    makes("- a\n- NOW b\n", |g| join_of(g, "a", "NOW b"), "- NOW ab\n");
}

/// Whatever stands in a drawer: a round of a repeating task, a note, a span that Tine can't read, a blank line.
#[test]
fn every_line_of_both_drawers_is_kept_in_a_join() {
    let upper = "CLOCK: [2026-07-07 Tue 10:00:00]--[2026-07-07 Tue 10:30:00] =>  00:30:00\n- Note taken on [2026-07-07 Tue 10:31] \\\\\n  of one";
    let lower = "* State \"DONE\" from \"TODO\" [2026-07-07 Tue 14:30]\nCLOCK: [2026-07-06 Mon 11:00:00]--[2026-07-06 Mon 11:30:00] =>  00:30:00\n- Note taken on [2026-07-07 Tue 14:31] \\\\\n  of two\nCLOCK: [yesterday]\n\nCLOCK: [2026-07-05 Sun 11:00:00]--[2026-07-05 Sun 11:30:00] =>  00:30:00";
    let logbook = |lines: &str| {
        if lines.is_empty() { ":LOGBOOK:\n:END:".to_owned() } else { format!(":LOGBOOK:\n{lines}\n:END:") }
    };
    let both = format!("{upper}\n{lower}");
    // in Org a line that begins with a star would be a heading
    let org = |text: &str| text.replace("* State", "- State");
    let markdown = |text: &str| text.replace('\n', "\n  ").replace("  \n", "\n");
    for (one, two, all) in [(upper, lower, both.as_str()), ("", lower, lower), (upper, "", upper)] {
        let (one, two, all) = (logbook(one), logbook(two), logbook(all));
        let mut g = Graph::of(&format!("- one\n  {}\n- two\n  {}\n", markdown(&one), markdown(&two)));
        g.does(join_of(&g, "one", "two"));
        assert_eq!(g.text(), format!("- onetwo\n  {}\n", markdown(&all)));
        let mut g = Graph::at("pages/a.org", &format!("* one\n{}\n* two\n{}\n", org(&one), org(&two)));
        g.does(join_of(&g, "one", "two"));
        assert_eq!(g.text(), format!("* onetwo\n{}\n", org(&all)));
    }
}

#[test]
fn a_block_without_words_leaves_its_record() {
    let record = "  :LOGBOOK:\n  * State \"DONE\" from \"TODO\" [2026-07-07 Tue 14:30]\n  :END:\n";
    makes(&format!("- one\n-\n{record}"), |g| join_of(g, "one", ""), &format!("- one\n{record}"));
    makes(&format!("-\n{record}- two\n"), |g| join_of(g, "", "two"), &format!("- two\n{record}"));
    let other = record.replace("TODO", "DOING");
    let both = record.replace("  :END:\n", &other.replace("  :LOGBOOK:\n", ""));
    makes(&format!("- one\n{record}-\n{other}"), |g| join_of(g, "one", ""), &format!("- one\n{both}"));
    makes(&format!("-\n{record}- two\n{other}"), |g| join_of(g, "", "two"), &format!("- two\n{both}"));
}

#[test]
fn in_org_a_property_stays_one() {
    let drawer = |lines: &str| format!(":PROPERTIES:\n{lines}\n:END:\n");
    let cases = [
        (String::new(), drawer(":price: 5\n:size: 2"), drawer(":price: 5\n:size: 2")),
        (drawer(":price: 5"), drawer(":size: 2"), drawer(":price: 5\n:size: 2")),
        (
            format!("{}:LOGBOOK:\nCLOCK: x\n:END:\n", drawer(":price: 5")),
            drawer(":id: 7"),
            format!("{}:LOGBOOK:\nCLOCK: x\n:END:\n", drawer(":price: 5\n:id: 7")),
        ),
    ];
    for (upper, lower, both) in cases {
        let mut g = Graph::at("pages/a.org", &format!("* ab\n{upper}* cd\n{lower}"));
        g.does(join_of(&g, "ab", "cd"));
        assert_eq!(g.text(), format!("* abcd\n{both}"));
    }
}

#[test]
fn a_join_loses_no_word_behind_a_date_and_no_second_value() {
    let cases = [
        // the same date, and words behind it
        ("- a\n  S\n- b\n  S call Bob\n", "- ab\n  call Bob\n  S\n"),
        ("- a\n- b\n  S call Bob\n", "- ab\n  S call Bob\n"),
        ("- a\n  S\n- b\n  S D x\n", "- ab\n  S\n  D x\n"),
        ("- a\n- b\n  S D\n", "- ab\n  S D\n"),
        ("- a\n  S\n- b\n  S D\n", "- ab\n  S\n  D\n"),
        ("- ```\n  x\n  ```\n- b\n  S\n", "-\n  S\n  ```\n  x\n  ```\n  b\n"),
        // when they were closed
        ("- DONE a\n  C\n- b\n", "- DONE ab\n  C\n"),
        ("- a\n- DONE b\n  C\n", "- DONE ab\n  C\n"),
        ("- DONE a\n  C\n- DONE b\n  C\n", "- DONE ab\n  C\n"),
        ("- DONE a\n  C\n- DONE b\n  E\n", "- DONE ab\n  C\n  E\n"),
        ("- a\n- b\n  p:: 1\n  p:: 2\n", "- ab\n  p:: 1\n  p:: 2\n"),
        ("- a\n  my_p:: 1\n- b\n  my-p:: 1\n", "- ab\n  my_p:: 1\n"),
    ];
    let said = |text: &str| {
        let dates = [("S", "SCHEDULED: <2026-07-07 Tue>"), ("D", "DEADLINE: <2026-07-09 Thu>")];
        let closed = [("C", "CLOSED: [2026-07-07 Tue 14:00]"), ("E", "CLOSED: [2026-07-08 Wed 14:00]")];
        let words = text.split_inclusive([' ', '\n']).map(|word| {
            let of = dates.iter().chain(&closed).find(|(sign, _)| *sign == word.trim());
            of.map_or(word.to_owned(), |(sign, date)| word.replace(sign, date))
        });
        words.collect::<String>()
    };
    for (before, after) in cases {
        let mut g = Graph::of(&said(before));
        let ids: Vec<_> = g.pages.get(PAGE).unwrap().blocks().map(|b| b.id).collect();
        g.does(What::Join(Join { page: PAGE, upper: Some(ids[0]), lower: ids[1] }));
        assert_eq!(g.text(), said(after), "{before:?}");
    }
    let mut g = Graph::of("- a\n  p:: 2\n- b\n  p:: 1\n  p:: 2\n");
    assert_eq!(g.refuses(join_of(&g, "a", "b")), Reason::CannotJoin(Clash::Property("p".into())), "1 would go unseen");
}

fn lines(g: &Graph, lines: &[&str]) -> What {
    What::JoinLines(JoinLines { page: PAGE, blocks: lines.iter().map(|l| g.id(l)).collect() })
}

#[test]
fn several_become_the_lines_of_the_first() {
    makes(
        "- a\n\t- x\n- b\n\t- y\n\t\t- z\n- c\n",
        |g| lines(g, &["a", "b", "c"]),
        "- a\n  b\n  c\n\t- x\n\t- y\n\t\t- z\n",
    );
    makes(
        "- a\n  p:: 1\n- b\n  q:: 2\n  more\n- c\n",
        |g| lines(g, &["a", "b", "c"]),
        "- a\n  p:: 1\n  q:: 2\n  b\n  more\n  c\n",
    );
    makes("- a\n- \n- c\n", |g| lines(g, &["a", "", "c"]), "- a\n  c\n");
    makes("- \n\t- x\n- b\n- c\n", |g| lines(g, &["", "b", "c"]), "- b\n  c\n\t- x\n");
    // as with Backspace, whichever of the two blocks stays
    makes("- \n- q\n\t- a\n\t- b\n- z\n", |g| lines(g, &["", "q"]), "- q\n\t- a\n\t- b\n- z\n");
    makes(
        "- a\n- ## b\n- ```\n  x\n  ```\n- c\n",
        |g| lines(g, &["a", "## b", "```", "c"]),
        "- a\n  b\n  ```\n  x\n  ```\n  c\n",
    );
    makes("- TODO a\n- TODO b\n", |g| lines(g, &["TODO a", "TODO b"]), "- TODO a\n  b\n");
    cannot("- a\n\t- b\n", |g| lines(g, &["a", "b"]), Reason::CannotJoin(Clash::OnlyOne));
}

#[test]
fn several_keep_every_line_of_their_records() {
    let line = |day: u8| format!("  - Note taken on [2026-07-0{day} Tue 10:31]\n");
    let record = |lines: &str| format!("  :LOGBOOK:\n{lines}  :END:\n");
    let (one, two) = (record(&line(1)), record(&line(2)));
    let both = record(&(line(1) + &line(2)));
    let joins = |g: &Graph| lines(g, &["a", "b"]);
    makes(&format!("- a\n{one}- b\n{two}"), joins, &format!("- a\n{both}  b\n"));
    makes(&format!("- a\n- b\n{two}"), joins, &format!("- a\n{two}  b\n"));
    makes(&format!("- a\n{one}-\n{two}- c\n"), |g| lines(g, &["a", "", "c"]), &format!("- a\n{both}  c\n"));
}

#[test]
fn several_are_joined_whole_or_not_at_all() {
    cannot(
        "- a\n- b\n- TODO c\n- DONE d\n",
        |g| lines(g, &["a", "b", "TODO c", "DONE d"]),
        Reason::CannotJoin(Clash::State),
    );
    let not = Reason::CannotJoin(Clash::NotOnlyWords);
    for special in [
        "{{query (task TODO)}}",
        "{{tine-query from blocks}}",
        "x {{embed [[p]]}}",
        "x\n  tine.view:: grid",
        "x\n  ls-type:: annotation",
        "#+BEGIN_QUERY\n  {}\n  #+END_QUERY",
    ] {
        let first = special.lines().next().unwrap();
        cannot(&format!("- a\n- {special}\n"), |g| lines(g, &["a", first]), not.clone());
        cannot(&format!("- {special}\n- a\n"), |g| lines(g, &[first, "a"]), not.clone());
    }
    let code = "- a\n- `{{query x}}`\n- ```\n  #+BEGIN_QUERY\n  ```\n";
    makes(code, |g| lines(g, &["a", "`{{query x}}`", "```"]), "- a\n  `{{query x}}`\n  ```\n  #+BEGIN_QUERY\n  ```\n");
    let two = with_ids("- a\n  id:: A\n- b\n  id:: B\n- ((A)) ((B))\n");
    cannot(&two, |g| lines(g, &["a", "b"]), Reason::CannotJoin(Clash::LinksToBoth));
    let one = with_ids("- a\n- b\n  id:: B\n- ((B))\n");
    makes(&one, |g| lines(g, &["a", "b"]), &with_ids("- a\n  id:: B\n  b\n- ((B))\n"));
}

/// 02: what belonged to the vanished block alone goes, also how it was shown. Nobody sees the others in the row, so they come, or
/// it is refused.
#[test]
fn what_the_programs_keep_with_a_block_comes_too() {
    let join = |g: &Graph| What::Join(Join { page: PAGE, upper: Some(g.id("a")), lower: g.id("b") });
    let shown = "  background-color:: red\n  filters:: {}\n  tine.view:: grid\n  tine.block-sort:: page\n";
    let kept = "  hl-page:: 3\n  tine.formula.x:: 1\n";
    makes(&format!("- a\n- b\n{shown}{kept}  card-repeats:: 3\n  heading:: 2\n"), join, &format!("- ab\n{kept}"));
    let colour = "  background-color:: green\n";
    makes(&format!("- a\n{colour}- b\n{shown}"), join, &format!("- ab\n{colour}"));
    makes("- a\n  heading:: 1\n- b\n  heading:: 2\n", join, "- ab\n  heading:: 1\n");
    let mut g = Graph::of("- a\n  hl-page:: 1\n- b\n  hl-page:: 2\n");
    let both = join(&g);
    assert_eq!(g.refuses(both), Reason::CannotJoin(Clash::Property("hl-page".into())));
    let onto = |g: &Graph| {
        let all: Vec<_> = g.pages.get(PAGE).unwrap().blocks().map(|b| b.id).collect();
        What::Join(Join { page: PAGE, upper: Some(all[0]), lower: all[1] })
    };
    makes("- a\n-\n  hl-page:: 3\n", onto, "- a\n  hl-page:: 3\n");
    makes("- a\n-\n  tine.view:: grid\n", onto, "- a\n");
}

#[test]
fn a_code_block_is_none_in_a_quote_behind_a_state() {
    let mut g = Graph::of("- TODO > a\n- ```\n  x\n  ```\n");
    g.does(join_of(&g, "TODO > a", "```"));
    assert_eq!(g.text(), "- TODO > a\n\n  ```\n  x\n  ```\n");
}

#[test]
fn code_further_below_is_none_in_a_quote_either() {
    let mut g = Graph::of("- > a\n- b\n  ```\n  x\n  ```\n");
    g.does(join_of(&g, "> a", "b"));
    assert_eq!(g.text(), "- > a\n\n  b\n  ```\n  x\n  ```\n");
}

/// An empty block with a property gets the words of the next one below it: the cursor is at these words, and not before the
/// property, whose name the next letter would change.
#[test]
fn the_cursor_is_never_before_a_property() {
    for (before, after) in [
        ("- a\n-\n  there:: x\n- > b\n", "- a\n- there:: x\n  |> b\n"),
        ("- a\n-\n  my-p:: x\n- b\n", "- a\n- |b\n  my-p:: x\n"),
    ] {
        let mut g = Graph::of(before);
        let blocks: Vec<_> = g.pages.get(PAGE).unwrap().blocks().map(|b| b.id).collect();
        g.does(What::Join(Join { page: PAGE, upper: Some(blocks[1]), lower: blocks[2] }));
        assert_eq!(g.with_cursor(), after, "{before:?}");
    }
}

/// The page's properties may stand in its first bullet, and are no block's there (chapter 05).
#[test]
fn the_properties_of_the_page_join_with_nothing() {
    for head in ["- title:: X\n", "title:: X\n\n"] {
        let before = format!("{head}- a\n- b\n");
        let mut g = Graph::of(&before);
        let before = g.text();
        let (top, a) = (g.pages.get(PAGE).unwrap().row()[0].id, g.id("a"));
        let upper = g.pages.get(PAGE).unwrap().blocks().next().unwrap().id;
        let upper = if upper == a { top } else { upper };
        assert_eq!(g.refuses(What::Join(Join { page: PAGE, upper: Some(upper), lower: a })), Reason::NothingAbove);
        assert_eq!(g.text(), before);
    }
    // what comes to stand first is a block still
    let mut g = Graph::of("- \n- x:: 1\n- a\n");
    let blocks: Vec<_> = g.pages.get(PAGE).unwrap().blocks().map(|b| b.id).collect();
    g.does(What::Join(Join { page: PAGE, upper: Some(blocks[0]), lower: blocks[1] }));
    assert_eq!(g.text(), "-\n- x:: 1\n- a\n");
}

/// What is written behind the signs of a code block without an end is words, and what is behind the language, too.
#[test]
fn only_code_without_words_goes_as_an_empty_block_does() {
    for (row, is) in [
        ("```foo```", "- ab\n  ```foo```\n"),
        ("```foo", "- ab\n  ```foo\n"),
        ("~~~foo~~~", "- ab\n  ~~~foo~~~\n"),
        ("```two words\n  ```", "- ab\n  ```two words\n  ```\n"),
        ("```foo```\n  ```", "- ab\n  ```foo```\n  ```\n"),
        ("```", "- ab\n"),
        ("```\n  ```", "- ab\n"),
        ("```rust\n  ```", "- ab\n"),
        ("```rust\n\n  ```", "- ab\n"),
        ("#+BEGIN_SRC rust\n  #+END_SRC", "- ab\n"),
    ] {
        let mut g = Graph::of(&format!("- ab\n- {row}\n"));
        let ids: Vec<_> = g.pages.get(PAGE).unwrap().blocks().map(|b| b.id).collect();
        g.does(What::Join(Join { page: PAGE, upper: Some(ids[0]), lower: ids[1] }));
        assert_eq!(g.text(), is, "{row:?} came to the row above");
        // and the same where it stands above
        let mut g = Graph::of(&format!("- {row}\n- cd\n"));
        let ids: Vec<_> = g.pages.get(PAGE).unwrap().blocks().map(|b| b.id).collect();
        g.does(What::Join(Join { page: PAGE, upper: Some(ids[0]), lower: ids[1] }));
        assert_eq!(
            g.text().contains("foo") || g.text().contains("two words"),
            is != "- ab\n",
            "{row:?}: {:?}",
            g.text()
        );
    }
}
