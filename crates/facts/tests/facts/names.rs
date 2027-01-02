//! Which names there are, and which fit what was typed (chapters 04 and 07).
use crate::small::{Small, answers, clock, names};
use facts::{Around, Asked, Found, Lists, Name, Question, Whole, answer, ask};
use page::{Day, Icon};

const FILES: &[(&str, &str)] = &[
    ("pages/Garden.md", "alias:: Plot, ML\n\n- see [[Soil]] and [[garden]]\n- #Soil #TODO [[A]]"),
    ("pages/Old garden.md", "- [[Nobody's page]] and [[2026-12-10]]"),
    ("pages/Łódź.md", "title:: Łódź\n\n- x"),
    ("pages/Shed.md", "- [[Shed/Tools/Saw]]"),
    ("pages/Shed___Tools.md", "alias:: Dec 1st, 2026\n\n- [[Plot]] [[plot]] #Plot"),
    ("journals/2026_12_10.md", "- [[Garden]]"),
    ("journals/2026_12_11.md", "- [[ML]]\n- ((65f0c0de-0000-4000-8000-00000000000e))"),
];

/// `name`, `alias -> page`, or `name ?` if it has no page; with the number of links.
fn typed(graph: &Small, typed: &str) -> Vec<String> {
    said(graph, &Question::Names { typed: typed.into() })
}
fn said(graph: &Small, question: &Question) -> Vec<String> {
    let say = |n: Name| match (&n.alias_of, n.page) {
        (Some(page), _) => format!("{} -> {page} {}", n.name, n.links),
        (None, Some(_)) => format!("{} {}", n.name, n.links),
        (None, None) => format!("{} ? {}", n.name, n.links),
    };
    names(graph.ask(&mut Lists::default(), question)).into_iter().map(say).collect()
}

#[test]
fn what_was_typed() {
    let graph = Small::of(FILES);
    assert_eq!(typed(&graph, "garden"), ["Garden 3", "Old garden 0"]);
    assert_eq!(typed(&graph, "gar ol"), ["Old garden 0"]);
    assert_eq!(typed(&graph, "gar"), ["Garden 3", "Old garden 0"]);
    assert_eq!(typed(&graph, "arden"), ["Garden 3", "Old garden 0"]);
    assert_eq!(typed(&graph, "lodz"), ["Łódź 0"]);
    assert_eq!(
        typed(&graph, "plot"),
        ["Plot -> Garden 3"],
        "a block counts once, and by whichever name; its own don't"
    );
    assert_eq!(typed(&graph, "soi"), ["Soil ? 2"], "it exists because it is linked to");
    assert_eq!(typed(&graph, "todo"), [""; 0]);
    assert_eq!(typed(&graph, "nothing like it"), [""; 0]);
    assert_eq!(typed(&graph, "dec 10"), ["Dec 10th, 2026 1"], "a day in whatever spelling");
    assert_eq!(typed(&graph, "tools"), ["Shed/Tools 0", "Shed/Tools/Saw ? 1"]);
}

#[test]
fn a_part_after_a_slash_goes_before_a_word() {
    let graph = Small::of(&[
        ("pages/a.md", "title:: The ip of all\n\n- x"),
        ("pages/b.md", "title:: Projects/ IP survey\n\n- x"),
        ("pages/c.md", "title:: Shipping/zip\n\n- x"),
        ("pages/d.md", "title:: Ipswich\n\n- x"),
    ]);
    assert_eq!(typed(&graph, "ip"), ["Ipswich 0", "Projects/ IP survey 0", "The ip of all 0", "Shipping/zip 0"]);
}

#[test]
fn a_page_goes_before_a_name_only_linked_to() {
    let graph = Small::of(&[("pages/Ferry.md", "- [[Ferr]], [[Fer]] and [[Oferta]]"), ("pages/Transfer.md", "- x")]);
    assert_eq!(
        typed(&graph, "fer"),
        ["Fer ? 1", "Ferry 0", "Ferr ? 1", "Transfer 0", "Oferta ? 1"],
        "the name itself first"
    );
}

#[test]
fn days_stand_behind_pages() {
    let day = |date: &str| (format!("journals/{date}.md"), "- x".to_owned());
    let mut files = ["2026_04_10", "2026_04_11", "2025_08_12"].map(day).to_vec();
    files.extend(["Apple", "Banana", "11 things"].map(|name| (format!("pages/{name}.md"), "- [[Avocado]]".to_owned())));
    let files: Vec<_> = files.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect();
    let graph = Small::of(&files);
    let days = ["Apr 11th, 2026 0", "Apr 10th, 2026 0", "Aug 12th, 2025 0"];
    assert_eq!(
        typed(&graph, "a"),
        [&["Apple 0", "Avocado ? 3", "Banana 0"][..], &days].concat(),
        "letters mean no day"
    );
    assert_eq!(typed(&graph, "11"), ["11 things 0", "Apr 11th, 2026 0"], "a number may");
    assert_eq!(typed(&graph, "apr 1"), days[..2], "the newest first");
}

#[test]
fn accents_may_count() {
    let settings = page::Settings { accents_count: true, ..page::Settings::default() };
    let graph = Small::with(settings, FILES);
    assert_eq!(typed(&graph, "lodz"), [""; 0]);
    assert_eq!(typed(&graph, "ŁÓ"), ["Łódź 0"]);
}

#[test]
fn all_pages() {
    let graph = Small::of(FILES);
    let wanted = [
        "Dec 11th, 2026 0",
        "Dec 10th, 2026 1",
        "Garden 3",
        "Nobody's page ? 1",
        "Old garden 0",
        "Shed 0",
        "Shed/Tools 0",
        "Shed/Tools/Saw ? 1",
        "Soil ? 2",
        "Łódź 0",
    ];
    assert_eq!(said(&graph, &Question::Pages { under: None }), wanted);
    for under in ["Shed", "shed/"] {
        let under = Question::Pages { under: Some(under.into()) };
        assert_eq!(said(&graph, &under), ["Shed/Tools 0", "Shed/Tools/Saw ? 1"]);
    }
}

#[test]
fn the_days_of_the_journal() {
    let mut graph = Small::of(&[
        ("journals/2026_12_07.md", "- to [[Dec 9th, 2026]] and [[2026-12-20]]"),
        ("journals/2026_12_01.md", "- written"),
        ("pages/2026-12-03.md", "- a day among the pages"),
        ("pages/Trip.md", "title:: Dec 4th, 2026\n\n- titled with a day"),
        ("pages/Plan.md", "- [[2026_12_09]] [[Dec 24th, 2026]] [[2027-01-02]]"),
        ("journals/2026_12_15.md", "- ahead of its time"),
        ("journals/notes.md", "- no day"),
    ]);
    let days = |n, ahead| Question::Days { today: Day::new(2026, 12, n).unwrap(), ahead };
    let before = ["Dec 7th, 2026 0", "Dec 4th, 2026 0", "Dec 3rd, 2026 0", "Dec 1st, 2026 0"];
    let past = |more: &[&str]| more.iter().chain(&before).map(|d| (*d).to_owned()).collect::<Vec<_>>();
    assert_eq!(said(&graph, &days(10, false)), past(&["Dec 10th, 2026 ? 0", "Dec 9th, 2026 ? 2"]));
    assert_eq!(said(&graph, &days(9, false)), past(&["Dec 9th, 2026 ? 2"]), "today once");
    let ahead = ["Dec 15th, 2026 0", "Dec 20th, 2026 ? 1", "Dec 24th, 2026 ? 1", "Jan 2nd, 2027 ? 1"];
    assert_eq!(said(&graph, &days(10, true)), ahead);
    assert_eq!(said(&graph, &days(15, true)), ahead[1..]);

    let mut lists = Lists::default();
    assert_eq!(names(graph.ask(&mut lists, &days(10, false))).len(), 6);
    graph.write("journals/2026_12_07.md", "- ");
    graph.write("pages/Plan.md", "- ");
    assert_eq!(names(graph.ask(&mut lists, &days(10, false))).len(), 5, "nobody mentions the 9th any more");
    assert_eq!(names(graph.ask(&mut lists, &days(10, true))).len(), 1);
}

#[test]
fn days_with_a_file_are_there_before_the_links_are_read() {
    let graph = Small::of(&[("journals/2026_12_07.md", "- [[Dec 9th, 2026]]")]);
    let mut asked = Asked::new(Question::Days { today: Day::new(2026, 12, 10).unwrap(), ahead: false }, 9);
    let mut lists = Lists::default();
    for early in [Some(2), None] {
        asked.is_told_anew();
        let mut told = Vec::new();
        answer(&graph.graph, clock(), &mut lists, &mut [&mut asked], |_, answer| {
            told.push((answer.whole, names(answer).len()));
        });
        let early = early.map(|n| (Whole::StillLooking, n));
        assert_eq!(told, early.into_iter().chain([(Whole::Yes, 3)]).collect::<Vec<_>>());
    }
}

#[test]
fn an_answer_says_what_it_leaves_out() {
    let mut graph = Small::of(FILES);
    let all = Question::Pages { under: None };
    let answer = ask(&graph.graph, clock(), &mut Lists::default(), &all, 3);
    assert_eq!((answer.more, answer.whole, answer.revision), (7, Whole::Yes, graph.graph.revision));
    assert_eq!(names(answer).len(), 3);
    graph.graph.reading = true;
    assert_eq!(graph.ask(&mut Lists::default(), &all).whole, Whole::StillReading);
}

#[test]
fn an_answer_says_which_pages_could_not_be_read() {
    let mut graph = Small::of(FILES);
    let page = |path: &str| graph.page(path).unwrap().id;
    graph.graph.not_read = ["pages/Shed.md", "pages/Garden.md"].map(|p| (page(p), "no permission".to_owned())).to_vec();
    for question in
        [Question::Names { typed: "old".into() }, Question::Words { typed: "nothing like it".into(), on: None }]
    {
        let said = graph.ask(&mut Lists::default(), &question).not_read;
        let said: Vec<_> = said.iter().map(|n| (n.name.as_str(), n.why.as_str())).collect();
        assert_eq!(said, [("Garden", "no permission"), ("Shed", "no permission")]);
    }
}

#[test]
fn where_names_lead() {
    let mut graph = Small::of(FILES);
    let named = |graph: &Small| {
        let asked = ["garden", "ml", "2026-12-10", "Soil", "no one", "Dec 9th, 2026"];
        said(graph, &Question::Named { names: asked.map(str::to_owned).to_vec() })
    };
    let there = ["garden 3", "ml -> Garden 3", "2026-12-10 -> Dec 10th, 2026 1"];
    assert_eq!(named(&graph)[..3], there);
    assert_eq!(named(&graph)[3..], ["Soil ? 2", "no one ? 0", "Dec 9th, 2026 ? 0"]);
    graph.write("pages/No One.md", "- somebody");
    assert_eq!(named(&graph)[3..], ["Soil ? 2", "no one 0", "Dec 9th, 2026 ? 0"]);
}

/// What the calendar tells apart (06): days with notes, and days that are only mentioned, if by an emptied page.
#[test]
fn a_page_with_nothing_on_it_is_empty() {
    let mut graph = Small::of(&[
        ("journals/2026_03_01.md", "- see [[Mar 2nd, 2026]], [[2026-03-03]] and [[2026_03_04]]"),
        ("journals/2026_03_02.md", "- wet"),
        ("journals/2026_03_03.md", "- \n"),
        ("journals/2026_03_05.md", ""),
    ]);
    let days = |graph: &Small| {
        let asked = Question::Named { names: (1..=6).map(|n| format!("2026-03-0{n}")).collect() };
        let of = |n: Name| (n.page.is_some(), n.is_empty, n.links);
        names(graph.ask(&mut Lists::default(), &asked)).into_iter().map(of).collect::<Vec<_>>()
    };
    let (mentioned, nothing) = ((false, false, 1), (false, false, 0));
    let read = [(true, false, 0), (true, false, 1), (true, true, 1), mentioned, (true, true, 0), nothing];
    assert_eq!(days(&graph), read);
    let third = graph.page("journals/2026_03_03.md").unwrap().id;
    graph.graph.not_read = vec![(third, "no permission".into())];
    assert_eq!(days(&graph)[2], (true, false, 1), "nobody knows what it says");
    graph.graph.reading = true;
    assert_eq!(days(&graph)[4], (true, false, 0), "it may still come");
}

#[test]
fn a_name_goes_with_its_last_link() {
    let mut graph = Small::of(FILES);
    let mut lists = Lists::default();
    let ask = |graph: &Small, lists: &mut Lists| {
        names(graph.ask(lists, &Question::Names { typed: "soil".into() }))
            .into_iter()
            .map(|n| n.links)
            .collect::<Vec<_>>()
    };
    assert_eq!(ask(&graph, &mut lists), [2]);
    graph.write("pages/Garden.md", "- #Soil");
    assert_eq!(ask(&graph, &mut lists), [1]);
    graph.write("pages/Garden.md", "- ");
    assert_eq!(ask(&graph, &mut lists), [0; 0]);
    let shed = graph.page("pages/Shed.md").unwrap().id;
    graph.remove(shed);
    assert_eq!(names(graph.ask(&mut lists, &Question::Names { typed: "saw".into() })), []);
}

#[test]
fn a_property_leads_to_the_page_of_its_name() {
    let files = [(
        "pages/a.md",
        "icon:: x\n\n- x\n  Due_Date:: 3\n- y\n  due-date:: 4\n  id:: 65f0c0de-0000-4000-8000-00000000000e",
    )];
    let all = Question::Pages { under: None };
    assert_eq!(said(&Small::of(&files), &all), ["a 0", "due-date ? 2"], "not what Logseq or Tine reads itself");
    let without = |config: &str| Small::with(page::Settings::read(config).unwrap(), &files);
    assert_eq!(said(&without("{:property-pages/enabled? false}"), &all), ["a 0"]);
    assert_eq!(said(&without("{:property-pages/excludelist #{:due-date}}"), &all), ["a 0"]);
}

#[test]
fn favorites_mention_nobody() {
    let mut graph =
        Small::of(&[("pages/a.md", "- see [[b]]"), ("pages/b.md", "- x"), ("pages/f.md", "- [[b]]\n- [[a]]")]);
    let mut lists = Lists::default();
    let ask = |graph: &Small, lists: &mut Lists| {
        names(graph.ask(lists, &Question::Pages { under: None })).iter().map(|n| n.links).collect::<Vec<_>>()
    };
    assert_eq!(ask(&graph, &mut lists), [1, 2, 0]);
    graph.write("pages/f.md", "tine.favorites:: true\n\n- [[b]]\n- [[a]]");
    assert_eq!(ask(&graph, &mut lists), [0, 1, 0]);
    let refs = Question::LinksTo { page: "b".into(), words: String::new(), filters: None };
    let facts::Found::Blocks(pages) = graph.ask(&mut lists, &refs).rows else { panic!() };
    assert_eq!(pages.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["a"]);
    graph.write("pages/f.md", "- [[b]]\n- [[a]]");
    assert_eq!(ask(&graph, &mut lists), [1, 2, 0]);
}

#[test]
fn what_is_often_chosen_comes_first_among_equals() {
    let graph =
        Small::of(&[("pages/Oak.md", "alias:: Oar\n\n- x"), ("pages/Oat.md", "- [[Oaf]]"), ("pages/Boat.md", "- x")]);
    let order = |typed: &str, habits: &[&str]| {
        let mut asked = [Asked::new(Question::Names { typed: typed.into() }, 50)];
        asked[0].liking.habits = habits.iter().map(|&name| name.into()).collect();
        let answers = answers(&graph.graph, clock(), &mut Lists::default(), &mut asked).unwrap();
        answers.into_iter().flat_map(names).map(|n| n.name).collect::<Vec<_>>()
    };
    assert_eq!(order("oa", &[]), ["Oak", "Oar", "Oat", "Oaf", "Boat"]);
    assert_eq!(order("oa", &["oat", "OAF", "Gone"]), ["Oat", "Oaf", "Oak", "Oar", "Boat"]);
    assert_eq!(order("oa", &["Boat"]), ["Oak", "Oar", "Oat", "Oaf", "Boat"], "never before a better fit");
    assert_eq!(order("oak", &["Oat"]), ["Oak"]);
}

fn by_sound(graph: &Small, typed: &str) -> Vec<(String, Option<facts::BySound>)> {
    let mut asked = Asked::new(Question::Names { typed: typed.into() }, 20);
    asked.liking.by_sound = true;
    let answers = answers(&graph.graph, clock(), &mut Lists::default(), &mut [asked]).unwrap();
    names(answers.into_iter().next().unwrap()).into_iter().map(|n| (n.name, n.by_sound)).collect()
}

#[test]
fn letters_of_a_day_come_before_sound() {
    let graph = Small::of(&[("journals/2027_01_03.md", "- x"), ("pages/静安.md", "- x")]);
    let found = by_sound(&graph, "jan");
    assert_eq!(found[0], ("Jan 3rd, 2027".into(), None));
    assert_eq!(found[1].0, "静安");
}

#[test]
fn words_in_any_order_can_mix_letters_and_sound() {
    let graph = Small::of(&[("pages/中国历史 2026.md", "- x")]);
    for query in ["lishi zhongguo", "zhongguo 2026", "2026 zgls"] {
        assert_eq!(by_sound(&graph, query), [("中国历史 2026".into(), Some(facts::BySound::Holds))], "{query}");
        assert!(typed(&graph, query).is_empty());
    }
}

#[test]
fn what_is_ruled_out_is_ruled_out_by_sound_too() {
    let graph = Small::of(&[("pages/中国历史.md", "- x"), ("pages/中国地图.md", "- x")]);
    let found = |typed| by_sound(&graph, typed).into_iter().map(|n| n.0).collect::<Vec<_>>();
    assert_eq!(found("zhongguo -lishi"), ["中国地图"]);
    assert_eq!(found("zhongguo -历史"), ["中国地图"]);
    assert_eq!(found("lishi OR ditu").len(), 2);
    assert_eq!(found("\"zhongguo lishi\""), ["中国历史"]);
}

#[test]
fn an_any_order_literal_match_beats_a_sound_prefix() {
    let graph = Small::of(&[("pages/中国历史.md", "- x"), ("pages/lishi and zhongguo.md", "- x")]);
    let found = by_sound(&graph, "zhongguo lishi");
    assert_eq!(found[0], ("lishi and zhongguo".into(), None));
    assert_eq!(found[1], ("中国历史".into(), Some(facts::BySound::Begins)));
}

#[test]
fn chinese_names_by_their_sound_stand_behind_the_letters() {
    use facts::BySound::{Begins, Holds};
    let graph = Small::of(&[
        ("pages/a.md", "title:: 中国历史\n\n- x"),
        ("pages/b.md", "title:: 我的中国\n\n- x"),
        ("pages/c.md", "title:: A zhong thing\n\n- x"),
        ("pages/d.md", "title:: 书/中国\n\n- x"),
        ("pages/e.md", "title:: Zebra\nalias:: 中文\n\n- x"),
    ]);
    let found = by_sound(&graph, "zhong");
    assert_eq!(found[0], ("A zhong thing".to_owned(), None));
    assert_eq!(found[4], ("我的中国".to_owned(), Some(Holds)));
    let mut between: Vec<&str> = found[1..4].iter().filter(|f| f.1 == Some(Begins)).map(|f| f.0.as_str()).collect();
    between.sort_unstable();
    assert_eq!(between, ["中国历史", "中文", "书/中国"]);
    assert_eq!(by_sound(&graph, "zgls"), [("中国历史".to_owned(), Some(Begins))]);
    assert_eq!(typed(&graph, "zgls"), [""; 0], "only for who wants it");
}

/// Of a date the year may be left out, also if nobody has written on that day yet.
#[test]
fn a_day_without_its_year() {
    let graph = Small::of(&[("pages/a.md", "title:: Plan\n\n- x"), ("journals/2025_12_31.md", "- x")]);
    let now = clock().now.day;
    let later = now.plus(40).as_said("MMM do, yyyy");
    let (date, _) = later.split_once(',').unwrap();
    let found = names(graph.ask(&mut Lists::default(), &Question::Names { typed: date.to_lowercase() }));
    assert_eq!((found[0].name.as_str(), found[0].is_day, found[0].page), (later.as_str(), true, None));
    assert_eq!(typed(&graph, "2"), ["Dec 31st, 2025 0"], "that may be many a day");
}

#[test]
fn what_stands_round_a_page() {
    let graph = Small::of(&[
        ("pages/Shed.md", "alias:: Hut, Barn\n\n- x"),
        ("pages/Barn.md", "- its own page, though the shed claims the name"),
        ("pages/Shed___Tools.md", "icon:: 🔨\nalias:: Kit\n\n- x"),
        ("pages/a.md", "- [[Shed/Tools/Saw]] #Shed"),
        ("pages/Oak.md", "tags:: Hut, wood\n\n- x"),
        ("pages/Ash.md", "- tags:: [[Shed]]\n- x"),
        ("pages/Elm.md", "- not the page's\n  tags:: Shed"),
        ("journals/2026_12_10.md", "tags:: shed\n\n- x"),
        ("pages/Sheds.md", "- x"),
        ("pages/Fir.md", "alias:: Tree\n\n- x"),
        ("pages/Tx.md", "title:: Fir\n\n- x"),
    ]);
    let around = |page: &str| {
        let Found::Around(around) = graph.ask(&mut Lists::default(), &Question::Around { page: page.into() }).rows
        else {
            panic!("it was not asked for")
        };
        around
    };
    let called = |names: &[facts::Name]| {
        names.iter().map(|n| format!("{}{}", n.name, if n.page.is_none() { " ?" } else { "" })).collect::<Vec<_>>()
    };
    for name in ["Shed", "hut"] {
        let Around { aliases, others, same_name, above, below, tagged } = around(name);
        assert_eq!(same_name, [""; 0]);
        assert_eq!(aliases, ["Hut"]);
        assert_eq!(called(&others), ["Barn"], "a page of its own is no other name");
        assert_eq!(called(&above), [""; 0]);
        assert_eq!(called(&below), ["Shed/Tools", "Shed/Tools/Saw ?"]);
        assert_eq!(below[0].icon, Some(Icon::Words("🔨".into())));
        assert_eq!(called(&tagged), ["Dec 10th, 2026", "Ash", "Oak"], "under any of its names");
    }
    let beside = "Fir (pages\u{2215}Tx.md)";
    for (name, other) in [("Fir", beside), ("Tree", beside), (beside, "Fir")] {
        assert_eq!(around(name).same_name, [other], "{name}");
        assert!(around(name).others.is_empty());
    }
    assert_eq!(around("Fir").aliases, ["Tree"]);
    let saw = around("Shed/Tools/Saw");
    assert_eq!(called(&saw.above), ["Shed", "Shed/Tools"]);
    assert_eq!(called(&around("https://a.b/c").above), [""; 0], "an address is one name (S097)");
    assert_eq!(called(&around("Shed/Tools").below), ["Shed/Tools/Saw ?"]);
    let kit = names(graph.ask(&mut Lists::default(), &Question::Named { names: vec!["Kit".into(), "Nobody".into()] }));
    assert_eq!(kit[0].icon, Some(Icon::Words("🔨".into())), "under another name too");
    assert_eq!(kit[1].icon, None);
}

/// A search that is kept finds by the names what the box had shown.
#[test]
fn a_kept_search_hears_them_too() {
    let graph =
        Small::of(&[("pages/a.md", "title:: 中国历史\n\n- x"), ("pages/e.md", "title:: Zebra\nalias:: 中文\n\n- x")]);
    let found = |by_sound: bool, typed: &str| {
        let mut question = super::looks::asked(&format!(
            "{{{{tine-query @block and content match '{typed}'}}}}\ntine.result-kinds:: pages-and-blocks"
        ));
        question.half = Some(queries::Half::Pages);
        let mut asked = Asked::new(Question::Query(question), 20);
        asked.liking.by_sound = by_sound;
        let answers = answers(&graph.graph, clock(), &mut Lists::default(), &mut [asked]).unwrap();
        names(answers.into_iter().next().unwrap()).into_iter().map(|n| n.name).collect::<Vec<_>>()
    };
    assert_eq!(found(true, "zgls"), ["中国历史"]);
    assert_eq!(found(true, "lishi zhongguo"), ["中国历史"]);
    assert_eq!(found(true, "zhongwen zebra"), ["Zebra"]);
    assert_eq!(found(true, "zhongwen"), ["Zebra"], "by another name of it");
    assert_eq!(found(false, "zgls"), [""; 0]);
}
