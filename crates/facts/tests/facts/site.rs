//! A website (chapter 15, row 89): which pages are in it, and that no word of another one is, in whatever way it might get out.
use crate::print::labels;
use crate::small::{Small, clock};
use facts::{AllOfIt, Attachment, Attachments, Drawn, NotPublished, Publication, Selected, Site, SiteWords};
use page::{GivenId, Settings, Snapshot};
use std::collections::{BTreeMap, BTreeSet};

const ID: &str = "6a3f0c1e-9901-4c2b-9d5a-7e10b2c49901";
const OPEN_ID: &str = "6a3f0c1e-9902-4c2b-9d5a-7e10b2c49902";

/// Every file with what stands in it.
type Files = BTreeMap<String, String>;

struct There<'a>(&'a [&'a str]);

impl Attachments for There<'_> {
    fn of(&self, file: &str) -> Attachment {
        match file {
            _ if !self.0.contains(&file) => Attachment::Missing,
            _ if file.ends_with(".svg") => Attachment::Drawn("data:image/svg+xml;base64,AAAA".into()),
            _ => Attachment::Copied,
        }
    }
}

fn words() -> SiteWords {
    SiteWords {
        print: labels(),
        favourites: "Favourites".into(),
        journals: "Journals".into(),
        pages: "All pages".into(),
        links_back: "Links to this page".into(),
        query: "Found by".into(),
        too_large: "too large".into(),
        answer_there: "there".into(),
        live: "Live".into(),
        live_waits: "It opens soon.".into(),
        plain: "Plain pages".into(),
    }
}

fn settings(text: &str) -> Settings {
    Settings::read(text).expect("it can be read")
}

fn of(graph: &Snapshot, selected: &Selected, comments: bool) -> Result<Publication, NotPublished> {
    AllOfIt { graph, no_text: &BTreeSet::new() }.publication(selected, comments)
}

fn published(small: &Small) -> Publication {
    of(&small.graph, &Selected::AsMarked, true).expect("something is public")
}

fn drawn(publication: &Publication, there: &[&str]) -> (Files, Drawn) {
    let words = words();
    let site = Site {
        publication,
        name: "My site",
        clock: clock(),
        words: &words,
        comments: true,
        query: None,
        has_own_style: false,
        live: None,
    };
    let mut files = Files::new();
    let drawn = site.draw(&There(there), &mut |way, text| {
        assert!(files.insert(way.to_owned(), text).is_none(), "{way} came twice");
        Ok::<(), ()>(())
    });
    let drawn = drawn.unwrap();
    // whatever is said of the files holds for it as well
    files.insert("material".into(), serde_json::to_string_pretty(&drawn.material).unwrap());
    (files, drawn)
}

fn site(small: &Small) -> Files {
    drawn(&published(small), &[]).0
}

/// As a browser or a search engine would read it: signs of HTML, of addresses and of scripts turned back, twice.
fn decoded(text: &str) -> String {
    let mut text = text.to_owned();
    for _ in 0..2 {
        for (sign, letter) in [("&quot;", "\""), ("&#39;", "'"), ("&lt;", "<"), ("&gt;", ">"), ("&amp;", "&")] {
            text = text.replace(sign, letter);
        }
        let (mut bytes, mut at) = (Vec::new(), 0);
        while at < text.len() {
            let hex =
                text.as_bytes()[at..].strip_prefix(b"%").and_then(|rest| std::str::from_utf8(rest.get(..2)?).ok());
            match hex.and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
                Some(byte) => (bytes.push(byte), at += 3).1,
                None => (bytes.push(text.as_bytes()[at]), at += 1).1,
            }
        }
        text = String::from_utf8_lossy(&bytes).into_owned();
    }
    text
}

fn leaks(files: &Files, canary: &str) -> Vec<String> {
    let has = |text: &str| decoded(text).to_lowercase().contains(canary) || text.to_lowercase().contains(canary);
    files.iter().filter(|(way, text)| has(way) || has(text)).map(|(way, _)| way.clone()).collect()
}

/// One private word for each way out of a page that isn't published. The public page asks for all of them.
#[test]
fn no_word_of_a_private_page_gets_out() {
    let ways: &[(&str, &str, &str)] = &[
        // the name of the way, the public page's line, and what the private page `Hidden` says
        ("text", "see [[Hidden]]", "- kanarek"),
        ("embedded page", "{{embed [[Hidden]]}}", "- kanarek"),
        ("embedded block", "{{embed ((ID))}}", "- kanarek\n  id:: ID"),
        ("reference", "before ((ID)) after", "- kanarek\n  id:: ID"),
        ("link to a block", "[words](((ID)))", "- kanarek\n  id:: ID"),
        ("link back", "nothing", "- kanarek [[Open]]"),
        ("link back under", "nothing", "- [[Open]]\n\t- kanarek"),
        ("link back above", "nothing", "- kanarek\n\t- [[Open]]"),
        ("link back by property", "nothing", "about:: [[Open]], kanarek"),
        ("query", "{{query (task TODO)}}", "- TODO kanarek"),
        ("query for the link", "{{query [[Open]]}}", "- kanarek [[Open]]"),
        ("query table", "{{query (property price)}}\n  query-table:: true", "- kanarek\n  price:: 7777001"),
        ("query of pages", "{{query (page-property kind)}}", "title:: kanarek\nkind:: x"),
        ("query of a namespace", "{{query (namespace Hidden)}}", "- kanarek"),
        ("alias", "see [[Other]]", "alias:: Other, kanarek"),
        ("title", "see [[Hidden]]", "title:: kanarek"),
        ("icon", "see [[Hidden]]", "icon:: kanarek"),
        ("tag", "#Hidden", "tags:: kanarek"),
        ("namespace", "{{namespace Hidden}}", "- kanarek"),
        ("picture", "{{embed [[Hidden]]}}", "- ![](../assets/kanarek.png)"),
        ("comment", "nothing", "- <!-- kanarek --> [[Open]]"),
        ("value as read", "nothing", "- kanarek\n  id:: ID"),
    ];
    let mut out = Vec::new();
    for (way, asks, says) in ways {
        let (asks, says) = (asks.replace("ID", ID), says.replace("ID", ID));
        for marking in ["", "public:: false\n"] {
            let head =
                if says.starts_with("- ") { format!("{marking}\n{says}\n") } else { format!("{marking}{says}\n") };
            let mut open = format!("public:: true\n\n- {asks}\n");
            if *way == "value as read" {
                open = format!("public:: true\nof:: (({ID}))\n\n- a\n");
            }
            let private =
                [("pages/Open.md", &*open), ("pages/Hidden.md", &*head), ("pages/Hidden___kanarek.md", "- a")];
            let small = Small::of(&private);
            out.extend(leaks(&site(&small), "kanarek").into_iter().map(|file| format!("{way}, `{marking}`: {file}")));
        }
    }
    assert!(out.is_empty(), "{out:#?}");
}

#[test]
fn nor_in_org() {
    let ways: &[(&str, &str)] = &[
        ("[[Hidden]]", "* kanarek"),
        ("{{embed [[Hidden]]}}", "* kanarek"),
        ("((ID))", "* kanarek\n:PROPERTIES:\n:id: ID\n:END:"),
        ("{{embed ((ID))}}", "* kanarek\n:PROPERTIES:\n:id: ID\n:END:"),
        ("a", "* kanarek [[Open]]"),
        ("{{query (task TODO)}}", "* TODO kanarek"),
        ("[[Other]]", "#+ALIAS: Other, kanarek"),
        ("[[Hidden]]", "#+TITLE: kanarek"),
    ];
    for (asks, says) in ways {
        let open = format!("#+PUBLIC: true\n\n* {}\n", asks.replace("ID", ID));
        let small = Small::of(&[("pages/Open.org", &*open), ("pages/Hidden.org", &*says.replace("ID", ID))]);
        assert_eq!(leaks(&site(&small), "kanarek"), Vec::<String>::new(), "{asks} | {says}");
    }
}

/// Tine doesn't guess what somebody may have meant: it shows him what goes out, and on top what he may have meant to keep.
#[test]
fn what_is_no_mark_is_shown_before_it_goes() {
    let doubtful = |file, text: &str| {
        let small = Small::of(&[(file, text), ("pages/Z.md", "public:: true\n\n- z")]);
        let publication = of(&small.graph, &Selected::All, true).unwrap();
        assert_eq!(publication.pages.len(), 2, "{text:?}");
        assert_eq!(published(&small).pages.len(), 1, "{text:?}");
        publication.doubtful
    };
    for (file, text) in [
        ("pages/A.md", "public: false\n\n- a"),
        ("pages/A.md", "---\npublic: false\nwhat is this\n---\n- a"),
        ("pages/A.md", "- a\n  public:: false"),
        ("pages/A.md", "\u{200b}Public：：false\n\n- a"),
        ("pages/A.org", "#+PROPERTY: public false\n\n* a"),
    ] {
        assert_eq!(doubtful(file, text), ["A"], "{text:?}");
    }
    for text in ["- a\n- public: false", "- of the republic, its publications", "- \u{fffd}"] {
        assert!(doubtful("pages/A.md", text).is_empty(), "{text:?}");
    }
    let marked = Small::of(&[("pages/A.md", "public:: true\n\nPublic: overview\n\n- a")]);
    assert!(published(&marked).doubtful.is_empty());
}

/// It asks the same of a name that leads nowhere and of one that is private, so nobody can tell which it is.
#[test]
fn a_private_name_is_as_one_under_which_nobody_has_written() {
    let asks =
        format!("public:: true\n\n- [[Hidden]] #Hidden (({ID})) {{{{embed [[Hidden]]}}}} {{{{query [[Hidden]]}}}}\n");
    let with = Small::of(&[("pages/Open.md", &*asks), ("pages/Hidden.md", &format!("- a [[Open]]\n  id:: {ID}"))]);
    let without = Small::of(&[("pages/Open.md", &*asks)]);
    assert_eq!(site(&with), site(&without));
}

#[test]
fn what_the_settings_say_of_others_stays_at_home() {
    let set = settings(
        r#"{:favorites ["Hidden kanarek" "Open"] :default-home {:page "Hidden kanarek"}
            :hidden ["/kanarek"] :default-templates {:journals "kanarek"}}"#,
    );
    let small = Small::with(set, &[("pages/Open.md", "public:: true\n\n- a"), ("pages/Hidden kanarek.md", "- b")]);
    let publication = published(&small);
    assert_eq!((publication.favourites.len(), publication.home), (1, None));
    assert_eq!(leaks(&drawn(&publication, &[]).0, "kanarek"), Vec::<String>::new());
}

#[test]
fn what_was_hidden_since_the_start_is_not_published() {
    let files = [("pages/Open.md", "public:: true\n\n- a [[Kanarek]]"), ("priv/Kanarek.md", "public:: true\n\n- b")];
    let small = Small::with(settings("{:hidden [\"priv\"]}"), &files);
    assert_eq!(published(&small).pages.len(), 1);
}

#[test]
fn which_pages_are_public() {
    let public = |config: &str, head: &str| {
        let small = Small::with(settings(config), &[("pages/A.md", head), ("pages/Z.md", "public:: true\n\n- z")]);
        published(&small).pages.iter().any(|(_, name)| name == "A")
    };
    const ALL: &str = "{:publishing/all-pages-public? true}";
    for (head, marked, all) in [
        ("public:: true\n\n- a", true, true),
        ("Public:: TRUE\n\n- a", true, true),
        ("- a", false, true),
        ("public:: false\n\n- a", false, false),
        // one that isn't `true` is enough
        ("public:: true\npublic:: false\n\n- a", false, false),
        ("public:: no\n\n- a", false, false),
        ("public::\n\n- a", false, false),
        ("- a\n  public:: false", false, true), // a property of the block
        ("- a\n\t- b\n\t  public:: true", false, true),
    ] {
        assert_eq!((public("{}", head), public(ALL, head)), (marked, all), "{head:?}");
    }
    assert!(!public("{:publishing/all-pages-public? false}", "- a"));
}

#[test]
fn nothing_is_published_where_one_cannot_tell() {
    let why = |small: &Small| of(&small.graph, &Selected::All, true).map(|_| ()).unwrap_err();
    let open = [("pages/Open.md", "public:: true\n\n- a")];
    for (config, entry) in [
        ("{:publishing/all-pages-public? maybe}", ":publishing/all-pages-public?"),
        ("{:hidden \"/private\"}", ":hidden"),
        ("{:hidden [private]}", ":hidden"),
        // cut off, or two written into each other
        ("", "config.edn"),
        (" ; nothing\n", "config.edn"),
        ("{:a 1}\n:hidden [\"/priv\"]}", "config.edn"),
        ("{:a 1} {:hidden [\"/priv\"]}", "config.edn"),
        ("{:hidden [\"/a\"] :hidden [\"/b\"]}", ":hidden"),
        // signs that aren't known here: what is a value of what?
        ("{:a ##Inf :hidden [\"/priv\"] :b ##NaN :c 1}", "config.edn"),
        ("{:a ^:k :v :hidden [\"/priv\"] :b ^:k :w}", "config.edn"),
        ("{:a ^:k :v :hidden ^:k [\"/priv\"]}", "config.edn"),
        ("{:a @(b) :hidden [\"/priv\"] :c @(d)}", "config.edn"),
    ] {
        assert_eq!(why(&Small::with(settings(config), &open)), NotPublished::SettingUnclear(entry.into()), "{config}");
    }
    let mut small = Small::of(&open);
    let page = small.page("pages/Open.md").unwrap().id;
    small.graph.settings_broken = true;
    assert_eq!(why(&small), NotPublished::SettingsBroken);
    small.graph.settings_broken = false;
    small.graph.not_read = vec![(page, "why".into())];
    assert_eq!(why(&small), NotPublished::NotRead(vec!["Open".into()]));
    small.graph.reading = true;
    assert_eq!(why(&small), NotPublished::StillReading);

    let small = Small::of(&[("pages/A.md", "- a"), ("pages/B.md", "public:: false\n\n- b")]);
    let nothing = of(&small.graph, &Selected::AsMarked, true).unwrap_err();
    assert_eq!(nothing, NotPublished::Nothing { private: 0 });
    let named = Selected::These(small.graph.pages.iter().map(|p| p.id).collect::<BTreeSet<_>>());
    let publication = of(&small.graph, &named, true).unwrap();
    assert_eq!((publication.pages.len(), publication.private), (1, vec!["B".to_owned()]));
}

#[test]
fn links_lead_from_page_to_page_and_back() {
    let small = Small::with(
        settings(r#"{:favorites ["Second"]}"#),
        &[
            (
                "pages/First.md",
                &format!("public:: true\n\n- to [[Second]], [[second|so]] and ((({OPEN_ID})))\n- (({OPEN_ID}))\n"),
            ),
            ("pages/Second.md", &format!("public:: true\n\n- hello\n  id:: {OPEN_ID}\n\t- under it\n")),
            ("journals/2026_12_09.md", "public:: true\n\n- a day of [[First]]\n"),
        ],
    );
    let files = site(&small);
    let first = &files["pages/First.html"];
    assert!(first.contains("href=\"../pages/Second.html\""), "{first}");
    assert!(first.contains(&format!("href=\"../pages/Second.html#{OPEN_ID}\"")), "{first}");
    assert!(first.contains("a day of"), "what links to it: {first}");
    let second = &files["pages/Second.html"];
    assert!(
        second.contains(&format!("id=\"{OPEN_ID}\"")) && second.contains("href=\"../pages/First.html\""),
        "{second}"
    );
    assert!(files["index.html"].contains("href=\"pages/Second.html\""));
    assert!(files["journals.html"].contains("pages/") && files["pages.html"].contains("First"));
    for (way, text) in files.iter().filter(|(way, _)| *way != "material") {
        assert!(text.contains("script-src 'none'") && !text.contains("<script"), "{way}");
        assert!(!text.contains("href=\"/") && !text.contains("file:"), "{way}");
        assert!(!text.contains("public"), "{way}: whoever reads it sees that");
    }
}

#[test]
fn each_page_has_a_file_of_its_own() {
    let mut small = Small::of(&[]);
    let names = ["a%2Fb", "A%2FB c", "a-b", "what%3F", "100%25", "con", "con%3A", "%2E%2E%2Fup", "ž%22x", "Ž%22y"];
    for name in names {
        small.write(&format!("pages/{name}.md"), "public:: true\n\n- x");
    }
    small.write("pages/deep/a-b.md", "public:: true\n\n- the second of this name");
    let files = site(&small);
    let pages: BTreeSet<String> =
        files.keys().filter(|way| way.starts_with("pages/")).map(|way| way.to_lowercase()).collect();
    assert_eq!(pages.len(), names.len() + 1, "{pages:#?}");
    for way in &pages {
        assert!(!way[6..].contains(['/', '?', '%', ':', '"', '\\']) && !way[6..].starts_with('.'), "{way}");
    }
    let mut linked = BTreeSet::new();
    for href in files["pages.html"].split("href=\"pages/").skip(1) {
        linked.insert(decoded(&format!("pages/{}", href.split('"').next().unwrap())).to_lowercase());
    }
    assert_eq!(linked, pages);
}

/// In which folder another file of the same name lies is no reader's business.
#[test]
fn two_pages_of_one_name_dont_tell_their_folders() {
    let small = Small::of(&[("pages/a/X.md", "public:: true\n\n- 1"), ("pages/kanarek/X.md", "public:: true\n\n- 2")]);
    let files = site(&small);
    assert_eq!(files.keys().filter(|way| way.starts_with("pages/")).count(), 2);
    assert_eq!(leaks(&files, "kanarek"), Vec::<String>::new());
}

#[test]
fn files_beside_the_notes_go_along_if_a_page_shows_them() {
    let small = Small::of(&[
        (
            "pages/A.md",
            "public:: true\n\n- ![one](../assets/a.png) ![gone](../assets/gone.png)\n- ![](../assets/d.svg)\n- [paper](../assets/p.pdf) [bad](../assets/x.html) [up](../assets/../pages/B.md)",
        ),
        ("pages/B.md", "- ![](../assets/kanarek.png)"),
    ]);
    let there = ["assets/a.png", "assets/d.svg", "assets/p.pdf", "assets/x.html", "assets/kanarek.png"];
    let (files, drawn) = drawn(&published(&small), &there);
    let copied: Vec<&str> = drawn.attachments.iter().map(|(file, _)| file.as_str()).collect();
    assert_eq!(copied, ["assets/a.png", "assets/p.pdf"]);
    assert_eq!(drawn.missing, ["assets/gone.png"]);
    let page = &files["pages/A.html"];
    assert!(page.contains("src=\"../assets/a.png\"") && page.contains("src=\"data:image/svg+xml"), "{page}");
    assert!(page.contains("href=\"../assets/p.pdf\"") && !page.contains("href=\"../assets/x.html"), "{page}");
}

/// Nothing that somebody wrote or pasted runs.
#[test]
fn nothing_runs() {
    let small = Small::of(&[(
        "pages/A.md",
        "public:: true\nof:: [x](javascript:alert(1)) <script>a</script>\n\n- <script>alert(1)</script>\n- [x](javascript:alert(1))\n\
         - <img src=x onerror=alert(1)>\n- ![\" onerror=\"alert(1)](../assets/a.png)\n- <iframe src=\"https://example.org\"></iframe>\n",
    )]);
    let (files, _) = drawn(&published(&small), &["assets/a.png"]);
    // in the material it is a text like any other, and the window reads it as it reads all texts
    for (way, text) in files.into_iter().filter(|(way, _)| way != "material") {
        for bad in ["<script", "<iframe", "href=\"javascript", "<img src=x", "\" onerror=\""] {
            assert!(!text.contains(bad), "{way} has {bad}: {text}");
        }
    }
}

#[test]
fn html_for_publishing_is_shown() {
    let small = Small::of(&[
        (
            "pages/A.md",
            "public:: true\n\n- before @@html: <kbd>K</kbd><script>x</script>@@ behind\n- <table>\n  <tr><td>cell</td></tr>\n  </table>\n",
        ),
        (
            "pages/B.org",
            "#+PUBLIC: true\n\n* a\n#+BEGIN_EXPORT html\n<svg viewBox=\"0 0 1 1\"><path d=\"M0 0\"/></svg>\n#+END_EXPORT\n* @@latex: no@@ b\n",
        ),
    ]);
    let files = site(&small);
    let (a, b) = (&files["pages/A.html"], &files["pages/B.html"]);
    assert!(a.contains("<kbd>K</kbd>") && a.contains("<td>cell</td>") && !a.contains("@@"), "{a}");
    assert!(b.contains("<svg viewbox=\"0 0 1 1\"><path d=\"M0 0\"></path></svg>") && !b.contains("latex"), "{b}");
    assert!(!a.contains("&lt;table"), "{a}");
}

#[test]
fn comments_stay_at_home_if_so_wished() {
    let small = Small::of(&[("pages/A.md", "public:: true\n\n- a\n- kanarek\n  tine.quote:: b\n\t- kanarek too\n- c")]);
    let with = of(&small.graph, &Selected::AsMarked, true).unwrap();
    let without = of(&small.graph, &Selected::AsMarked, false).unwrap();
    assert!(!leaks(&drawn(&with, &[]).0, "kanarek").is_empty());
    assert_eq!(leaks(&drawn(&without, &[]).0, "kanarek"), Vec::<String>::new());
}

#[test]
fn a_covered_word_can_be_uncovered() {
    let small = Small::of(&[("pages/Open.md", "public:: true\n\n- the capital is {{cloze Prague}}\n")]);
    let page = &site(&small)["pages/Open.html"];
    assert!(page.contains("<span class=\"mark Cloze\" tabindex=\"0\">Prague</span>"), "{page}");
}

/// Whatever the settings name is looked up among the published pages alone: a private one of the same name takes nothing away.
#[test]
fn no_private_page_stands_before_a_published_one() {
    let open = [
        ("pages/Z.md", "public:: true\ntitle:: Home\n\n- welcome"),
        ("pages/Y.md", &*format!("public:: true\n\n- y\n  id:: {ID}")),
    ];
    let private = [
        ("pages/A.md", "public:: false\ntitle:: Home\n\n- kanarek"),
        ("pages/Fav.md", "- kanarek\n- [[Y]]\n"),
        ("pages/E.md", "public:: false\ntitle:: Fav\n\n- kanarek"),
        ("pages/B.md", &*format!("public:: false\nalias:: Fav, Y\n\n- kanarek\n  id:: {ID}")),
    ];
    for config in [
        r#"{:default-home {:page "Home"}}"#.to_owned(),
        r#"{:favorites ["Home" "Y"]}"#.to_owned(),
        format!(r#"{{:favorites ["(({ID}))"]}}"#),
        r#"{:tine/favorites-page "Fav" :favorites ["Home"]}"#.to_owned(),
    ] {
        let all_of = |files: &[(&str, &str)]| {
            let small = Small::with(settings(&config), files);
            let all = of(&small.graph, &Selected::All, true).unwrap();
            (site(&small), drawn(&all, &[]).0)
        };
        let without = all_of(&open);
        for n in 1..1 << private.len() {
            let some = private.iter().enumerate().filter(|(i, _)| n >> i & 1 == 1).map(|(_, file)| *file);
            let all: Vec<_> = some.chain(open).collect();
            let with = all_of(&all);
            assert!(with.0 == without.0, "{config}, {n:b}");
            // `Fav` isn't marked: it goes with all the others, if it isn't how he has arranged Tine
            let is_arrangement = config.contains("favorites-page");
            assert!(with.1 == without.1 || n & 2 == 2 && !is_arrangement, "{config}, {n:b}");
        }
    }
}

/// By a name, or the `id::` of a query.
#[test]
fn what_he_names_is_looked_for_among_what_may_be_published() {
    let open = format!("public:: true\ntitle:: Home\n\n- {{{{query [[a]]}}}}\n  id:: {ID}");
    let private = format!("public:: false\ntitle:: Home\n\n- {{{{query [[kanarek]]}}}}\n  id:: {ID}");
    let named = |files: &[(&str, &str)]| {
        let small = Small::of(files);
        let all = AllOfIt { graph: &small.graph, no_text: &BTreeSet::new() };
        let file = |page| small.graph.pages.get(page).unwrap().file.clone().unwrap();
        let query = all.query_at(&GivenId::of(ID)).unwrap().unwrap().unwrap();
        (file(all.page_named("Home").unwrap().unwrap()), file(query.page), query.name, query.query.text)
    };
    let without = named(&[("pages/Z.md", &open)]);
    assert_eq!(without.2.as_deref(), Some("Home"));
    assert_eq!(named(&[("pages/A.md", &private), ("pages/Z.md", &open)]), without);
    // a private one is found if there is no other, and without its name; that it is private is said when it comes to publishing
    assert_eq!(named(&[("pages/A.md", &private)]).2, None);
}

/// Resilio's copies have no date, so only the page beside it tells.
#[test]
fn a_copy_from_a_sync_service_is_not_published() {
    let copy = ("pages/Diary.Conflict.md", "public:: true\n\n- kanarek");
    let small = Small::of(&[copy, ("pages/Diary.md", "public:: false\n\n- a"), ("pages/Z.md", "public:: true\n\n- z")]);
    let not = of(&small.graph, &Selected::AsMarked, true).map(|p| p.pages);
    assert_eq!(format!("{not:?}"), r#"Err(Copies(["Diary.Conflict"]))"#);
    assert_eq!(published(&Small::of(&[copy])).pages.len(), 1, "a page of this name");
    for (file, other) in [
        ("pages/Diary.Conflict1.md", "pages/Diary.md"),
        ("pages/Diary.Conflict.md", "pages/diary.md"),
        ("pages/A.Conflict.md", "pages/Z.md"),
    ] {
        let small = Small::of(&[(file, "- kanarek"), (other, "public:: false\n\n- a"), ("pages/Y.md", "- y")]);
        let not = of(&small.graph, &Selected::All, true).map(|p| p.pages);
        assert!(matches!(not, Err(NotPublished::Copies(_))), "{file}: {not:?}");
    }
    // and what the refusal advises helps
    let other = ("pages/Diary.md", "public:: true\n\n- a");
    for mended in [("pages/Diary.Conflict.md", "public:: false\n\n- kanarek"), ("pages/Diary old.md", copy.1)] {
        assert!(of(&Small::of(&[mended, other]).graph, &Selected::AsMarked, true).is_ok(), "{mended:?}");
    }
}

/// Its answer may be what he who reads is to find himself.
#[test]
fn what_is_folded_comes_folded_and_can_be_opened() {
    let small = Small::of(&[
        (
            "pages/A.md",
            "public:: true\n\n- question\n  collapsed:: true\n\t- answer\n\t  collapsed:: true\n\t\t- deeper [[B]]\n\t- second\n- after\n- alone\n  collapsed:: true\n- {{query (task TODO)}}\n  collapsed:: true\n- last",
        ),
        ("pages/B.md", "public:: true\n\n- {{embed [[A]]}}\n- TODO x\n  collapsed:: true\n\t- [[A]]"),
    ]);
    let files = site(&small);
    for way in ["pages/A.html", "pages/B.html"] {
        let text = &files[way];
        assert_eq!(text.matches("<details").count(), text.matches("</details>").count(), "{way}");
        assert!(!text.contains("<details class=\"fold\" open"), "{text}");
    }
    let page = files["pages/A.html"].split("links-back").next().unwrap();
    let depth = |words: &str| {
        let before = &page[..page.find(words).unwrap_or_else(|| panic!("{words}: {page}"))];
        before.matches("<details").count() - before.matches("</details>").count()
    };
    assert_eq!(["question", "answer", "deeper", "second", "after", "alone", "last"].map(depth), [1, 2, 2, 1, 0, 0, 0]);
    // what is folded stands in the line that opens it
    for line in ["question", "print-query-head"] {
        let before = &page[..page.find(line).unwrap()];
        assert!(before.rfind("<summary>") > before.rfind("</summary>"), "{line}: {page}");
    }
}

#[test]
fn readers_see_the_query_if_so_wished() {
    let small = Small::of(&[("pages/A.md", "public:: true\n\n- a"), ("pages/B.md", "public:: true\n\n- b")]);
    let (publication, words) = (published(&small), words());
    let mut site = Site {
        publication: &publication,
        name: "s",
        clock: clock(),
        words: &words,
        comments: true,
        query: None,
        has_own_style: false,
        live: None,
    };
    for (query, holds) in [(None, 0), (Some("(and [[A]] <b>)"), 1)] {
        site.query = query;
        let mut found = vec![];
        let put = &mut |way: &str, text: String| {
            found.extend(text.contains("(and [[A]] &lt;b&gt;)").then(|| way.to_owned()));
            Ok::<(), ()>(())
        };
        site.draw(&There(&[]), put).unwrap();
        assert_eq!(found, vec!["index.html"; holds]);
    }
}

#[test]
fn a_date_looks_as_in_the_window() {
    let page =
        &site(&Small::of(&[("pages/A.md", "public:: true\n\n- TODO a\n  DEADLINE: <2027-02-22 Mon>")]))["pages/A.html"];
    assert!(page.contains("date-chip Deadline") && page.contains(">2027-02-22 Mon<"), "{page}");
}

/// `LARGE=FOLDER cargo test --release -p facts --test facts -- --ignored --nocapture a_large_site`
#[test]
#[ignore = "a measurement"]
fn a_large_site() {
    let top = std::path::PathBuf::from(std::env::var("LARGE").expect("LARGE: the folder of a graph"));
    let mut files = vec![];
    for folder in ["pages", "journals"] {
        for file in std::fs::read_dir(top.join(folder)).unwrap() {
            let name = file.unwrap().file_name().into_string().unwrap();
            files.push((format!("{folder}/{name}"), std::fs::read_to_string(top.join(folder).join(&name)).unwrap()));
        }
    }
    let files: Vec<_> = files.iter().map(|(way, text)| (way.as_str(), text.as_str())).collect();
    let small = Small::of(&files);
    let mut since = std::time::Instant::now();
    let mut took =
        |what: &str| println!("{what}: {:?}", std::mem::replace(&mut since, std::time::Instant::now()).elapsed());
    let publication = of(&small.graph, &Selected::All, true).unwrap();
    took("chosen");
    let words = words();
    let site = Site {
        publication: &publication,
        name: "My site",
        clock: clock(),
        words: &words,
        comments: true,
        query: None,
        has_own_style: false,
        live: None,
    };
    let (mut all, mut slowest) = (0, (std::time::Duration::ZERO, 0, String::new()));
    let mut before = std::time::Instant::now();
    site.draw(&There(&[]), &mut |way, text| {
        all += text.len();
        slowest = slowest.clone().max((before.elapsed(), text.len(), way.to_owned()));
        before = std::time::Instant::now();
        Ok::<(), ()>(())
    })
    .unwrap();
    took("drawn");
    println!("{} MB; the slowest: {slowest:?}", all >> 20);
}

/// Wherever they stand, and whoever draws that.
#[test]
fn what_he_wrote_for_himself_stays_at_home() {
    let long = format!("- {}<!-- kanarek -->", "a ".repeat(60_000));
    let quoted = format!("- seen <!-- kanarek -->\n  id:: {ID}\n- (({ID})) {{{{embed (({ID}))}}}}");
    let mut out = Vec::new();
    for (file, text) in [
        ("pages/A.md", "about:: a <!-- kanarek -->\n\n- b"),
        ("pages/A.md", "title:: a <!-- kanarek -->\n\n- b"),
        ("pages/A.md", "- b\n  about:: a <!-- kanarek -->"),
        ("pages/A.md", "- {{m}} {{one a <!-- kanarek -->}}"),
        ("pages/A.md", "- TODO a <!-- kanarek -->\n  price:: 1\n- {{query (task TODO)}}\n  query-table:: true"),
        ("pages/A.md", &*long),
        ("pages/A.md", &*quoted),
        ("pages/A.md", "- a\n  #+BEGIN_COMMENT\n  kanarek\n  #+END_COMMENT"),
        (
            "pages/A.org",
            "# kanarek\n#+COMMENT: kanarek\n\n* a\n# kanarek\n- # kanarek\n#+BEGIN_COMMENT\nkanarek\n#+END_COMMENT",
        ),
        ("pages/A.org", "* a\n- b\n  # kanarek\n  #+BEGIN_COMMENT\n  kanarek\n  #+END_COMMENT\n- c"),
        ("pages/A.org", "* COMMENT kanarek\n** kanarek\n* TODO COMMENT kanarek\n* b"),
    ] {
        let small = Small::with(settings("{:macros {\"m\" \"b <!-- kanarek -->\" \"one\" \"$1\"}}"), &[(file, text)]);
        let all = of(&small.graph, &Selected::All, true).unwrap();
        out.extend(
            leaks(&drawn(&all, &[]).0, "kanarek")
                .into_iter()
                .map(|way| format!("{way}: {}", &text[..text.len().min(99)])),
        );
    }
    assert!(out.is_empty(), "{out:#?}");
    let code = Small::of(&[("pages/A.md", "public:: true\n\n- `<!-- seen -->`")]);
    assert!(!leaks(&site(&code), "<!-- seen").is_empty(), "code says what it says");
}

#[test]
fn how_tine_is_arranged_is_no_page_for_readers() {
    let small = Small::of(&[
        ("pages/A.md", "tine.journal-sections:: true\n\n- a"),
        ("pages/B.md", "tine/exports:: true\n\n- a"),
        ("pages/C.md", "- tine.favorites:: true\n- [[Z]]"),
        ("pages/Y.md", "tine.exports:: true\npublic:: true\n\n- marked"),
        ("pages/Z.md", "tine.icon:: x\n\n- z"),
    ]);
    let all = of(&small.graph, &Selected::All, true).unwrap();
    assert_eq!(all.pages.iter().map(|(_, name)| &**name).collect::<Vec<_>>(), ["Y", "Z"]);
}

/// A setting whose place isn't clear keeps everything at home: a file as Logseq writes it is always clear.
#[test]
fn settings_as_logseq_writes_them_are_clear() {
    for config in [
        include_str!("../../../../fixtures/cli/graph/logseq/config.edn"),
        include_str!("../../../../fixtures/cli/graph-org/logseq/config.edn"),
        include_str!("../../../../fixtures/graphs/notebook/logseq/config.edn"),
        include_str!("../../../../fixtures/graphs/old-mixed/logseq/config.edn"),
        include_str!("../../../../fixtures/graphs/org-notes/logseq/config.edn"),
        include_str!("../../../../fixtures/graphs/odd-files/logseq/config.edn"),
        include_str!("../../../../fixtures/graphs/research/logseq/config.edn"),
        include_str!("../../../../fixtures/queries/graph/logseq/config.edn"),
    ] {
        let small = Small::with(settings(config), &[("pages/A.md", "public:: true\n\n- a")]);
        assert_eq!(of(&small.graph, &Selected::AsMarked, true).map(|p| p.pages.len()), Ok(1), "{config}");
    }
}

/// What the page hides of a block and draws by stays, whatever goes from its words.
#[test]
fn a_block_stays_what_it_is_without_its_comment() {
    let first = format!("public:: true\n\n- big <!-- kanarek -->\n  heading:: 2\n  id:: {ID}\n- (({ID}))");
    let files = site(&Small::of(&[("pages/A.md", &*first)]));
    let page = &files["pages/A.html"];
    assert!(page.contains(&format!("id=\"{ID}\"")) && page.contains(&format!("#{ID}\"")), "{page}");
    assert!(page.contains("print-heading") && leaks(&files, "kanarek").is_empty(), "{page}");
}

/// Nor in a line that the page hides, nor as a title, which then is none.
#[test]
fn a_remark_goes_from_where_nobody_looks() {
    let hidden = "public:: true\n\n- hi\n  tine.author:: Alice <!-- kanarek -->";
    let org = "#+public: true\n\n* hi\n:PROPERTIES:\n:tine.author: Alice <!-- kanarek -->\n:END:";
    let untitled = "public:: true\ntitle:: <!-- kanarek -->\n\n- two";
    let small = Small::of(&[
        ("pages/Hidden.md", hidden),
        ("pages/Org.org", org),
        ("pages/a/Hello.md", "public:: true\n\n- one"),
        ("pages/kanarek/Hello.md", untitled),
    ]);
    for comments in [true, false] {
        let publication = of(&small.graph, &Selected::AsMarked, comments).unwrap();
        let (files, _) = drawn(&publication, &[]);
        assert!(leaks(&files, "kanarek").is_empty(), "{:?}", leaks(&files, "kanarek"));
        assert_eq!(files.keys().filter(|way| way.contains("Hello")).count(), 2, "{:?}", files.keys());
    }
}

/// Of a page that is published: what its plain page doesn't show doesn't stand in the material of the live site either, and what
/// it does show is there.
/// Properties whose lines his own rows don't show, by `:block-hidden-properties`. That they say a word which is also seen changes nothing.
#[test]
fn a_property_that_he_hides_is_not_told() {
    let set = settings("{:block-hidden-properties #{:kanarek :mood}}");
    let small = Small::with(
        set,
        &[
            (
                "pages/Open.md",
                "public:: true\nkanarek:: a\nmood:: kanarek\n\n- hi\n  kanarek:: hi\n  mood:: kanarek\n- two",
            ),
            ("pages/Front.md", "---\npublic: true\nkanarek: a\nmood: kanarek\n---\n- hi"),
            (
                "pages/Org.org",
                "#+public: true\n#+kanarek: a\n\n* hi\n:PROPERTIES:\n:kanarek: hi\n:mood: kanarek\n:END:",
            ),
        ],
    );
    let files = site(&small);
    assert!(files.keys().filter(|way| way.starts_with("pages/")).count() > 1, "{:?}", files.keys());
    assert_eq!((leaks(&files, "kanarek"), leaks(&files, "mood")), (vec![], vec![]));
}

#[test]
fn the_live_site_says_no_more_than_the_plain_one() {
    let hidden: &[(&str, &str)] = &[
        ("a comment", "- seen <!-- kanarek said so -->"),
        ("a comment over lines", "- seen\n  <!-- one\n  kanarek\n  -->"),
        ("a line kept by a program", "- seen\n  last-modified-at:: kanarek"),
        ("a line of Tine's that is not known", "- seen\n  tine.kanarek:: 1\n  tine.other:: kanarek"),
        ("columns", "- {{query (task TODO)}}\n  query-properties:: [:kanarek]"),
        ("an id", "- seen\n  id:: kanarek"),
        (
            "a time record",
            "- DONE seen\n  :LOGBOOK:\n  CLOCK: [2026-01-02 Fri 10:00:07]--[2026-01-02 Fri 11:00:07] => 01:00:00 kanarek\n  :END:",
        ),
        ("a link's page", "- [seen]([[kanarek]])"),
        ("a link's file", "- [seen](../assets/kanarek/a.pdf)"),
        ("a link's folder", "- [seen](../assets/kanarek/there.pdf)"),
        ("a link's place", "- [seen](file:///home/kanarek/a.pdf)"),
        ("a link's words for the mouse", "- [seen](https://example.org \"kanarek\")"),
        ("a picture's folder", "- ![seen](../assets/kanarek/there.png)"),
        ("what stands behind a picture", "- ![seen](../assets/there.png){:width 300 :kanarek 1}"),
        ("a drawing's folder", "- ![seen](../assets/kanarek/there.svg)"),
        ("a macro", "- {{mine 1}}"),
        ("a macro nobody uses", "- seen"),
        ("a macro's argument", "- {{one seen, kanarek}}"),
        ("code for a program", "- ```python kanarek\n  seen\n  ```"),
        ("html", "- seen <span title=\"a\" data-x=\"kanarek\" onclick=\"kanarek()\">x</span>"),
        ("a script", "- seen <script>kanarek()</script>"),
        ("a query for a name", "- {{query [[kanarek]]}}"),
        ("a query for a page", "- {{query (page \"kanarek\")}}"),
        ("a query for a word", "- {{query \"kanarek\"}}"),
        (
            "a remark in a query",
            "- #+BEGIN_QUERY\n  {:query [:find (pull ?b [*]) :where [?b :block/marker \"TODO\"]] ;; kanarek\n  }\n  #+END_QUERY",
        ),
        ("an embedded page", "- {{embed [[kanarek]]}}"),
        ("a drawing that only a link leads to", "- [seen](../assets/kanarek/there.svg)"),
        ("a drawing in html", "- seen <a href=\"../assets/kanarek/there.svg\">x</a>"),
        (
            "what a table leaves out",
            "- seen\n  tine.view:: table\n\t- [u](https://kanarek.example) ![a](../assets/kanarek.png) <i title=\"kanarek\">b</i>\n\t\t- $kanarek$ <b>kanarek &kanarek;</b>\n\t\t- [d](../assets/kanarek.pdf) {{youtube-timestamp 7391}}",
        ),
        (
            "a row that a filter leaves out",
            "- seen\n  tine.view:: table\n  tine.filter:: false\n\t- kanarek <b>kanarek</b>",
        ),
        ("words of a reference", "- seen\n  id:: ID\n- [[((ID))][kanarek]]"),
        (
            "a file of a row that is only brought in",
            "- ((ID))\n- x\n  tine.view:: table\n\t- [seen](../assets/kanarek.pdf)\n\t  id:: ID",
        ),
        ("a part of a query that isn't asked", "- {{query (task TODO) [[kanarek]]}}"),
        (
            "a part that is switched off",
            "- TODO seen\n- {{tine-query @block and task = 'TODO' and off(page.name = 'kanarek')}}",
        ),
        ("a font", "- seen <span style=\"color:red; font-family:kanarek\" class=\"kanarek\" lang=\"kanarek\">x</span>"),
        ("a day", "- {{query [[kanarek 2026-01-01]]}}"),
        ("a word of a line that one doesn't see", "- seen\n  tine.kanarek:: 1\n- {{query [[kanarek]]}}"),
        ("an unknown macro's name", "- seen {{renderer :todo}}\n  <!--kanarek-->"),
    ];
    let config = "{:journal/page-title-format \"kanarek yyyy-MM-dd\" :macros {\"mine\" \"seen [b]([[kanarek]])\" \"one\" \"$1\" \"other\" \"kanarek\"} \
                  :property/separated-by-commas #{:kanarek} :ignored-page-references-keywords #{:kanarek}}";
    let mut out = Vec::new();
    for (what, text) in hidden {
        let page = format!("public:: true\nlast-modified-at:: kanarek\n\n{text}\n").replace("ID", ID);
        let small = Small::with(settings(config), &[("pages/Open.md", &*page), ("pages/Kanarek.md", "- x")]);
        let there = ["kanarek/there.png", "kanarek/there.pdf", "kanarek/there.svg", "kanarek.png", "kanarek.pdf"];
        let (files, drawn) =
            drawn(&published(&small), &there.map(|file| ["assets/", file].concat()).each_ref().map(|f| &**f));
        if !what.contains("folder") {
            let gone = drawn.attachments.iter().map(|(file, _)| file).filter(|file| file.contains("kanarek"));
            out.extend(gone.map(|file| format!("{what}: {file} goes along")));
        }
        out.extend(leaks(&files, "kanarek").into_iter().map(|file| format!("{what}: {file}: {}", files[&file])));
    }
    assert!(out.is_empty(), "{}", out.join("\n"));
}

/// The drawing is seen, its name isn't.
#[test]
fn a_drawing_goes_without_its_name() {
    let open = "public:: true\nicon:: ../assets/kanarek.svg\n\n- ![seen](../assets/kanarek.svg)";
    let (files, drawn) = drawn(&published(&Small::of(&[("pages/Open.md", open)])), &["assets/kanarek.svg"]);
    assert!(leaks(&files, "kanarek").is_empty(), "{}", files["material"]);
    assert_eq!(drawn.material.files.keys().collect::<Vec<_>>(), ["assets/drawing.svg"]);
}

/// Nor does it help that a page is called as a word of queries is.
#[test]
fn a_query_names_no_page_that_stays_at_home() {
    for query in [
        "{{query [[Group]]}}",
        "{{query (and [[Done]] (task DONE))}}",
        "{{query (page \"Group\")}}",
        "{{query (property p 1why)}}",
        "hello tine {{tine-query @block and page.name = 'hello group'}}",
        "{{tine-query @block and page.name = 'Group'}}",
        "i {{query [[İ]]}}",
        "ai b {{query [[aİb]]}}",
    ] {
        let open = format!("public:: true\n\n- {query}");
        let small = Small::of(&[("pages/Open.md", &*open), ("pages/Group.md", "- x"), ("pages/Done.md", "- x")]);
        let (files, _) = drawn(&published(&small), &[]);
        assert!(!files["material"].contains("query"), "{}", files["material"]);
    }
}

/// As it is written, as long as the plain page shows all of it.
#[test]
fn what_is_seen_goes_along_as_it_is_written() {
    let same: &[&str] = &[
        "**bold** _it_ ~~no~~ ^^high^^ `code` H~2~O -> there",
        "TODO [#A] call\nSCHEDULED: <2026-11-02 Mon .+1w>",
        "see [[Other]] #Other [words]([[Other]]) [out](https://example.org/a%20b?c=d) <https://example.org>",
        "((ID)) [that](((ID)))",
        "$a^2$ and $$\\frac{a}{b}$$",
        "```rust\nlet a = 1;\n```",
        "> a quote\n\n1. one\n2. two",
        "| a | b |\n|---|---|\n| 1 | 2 |",
        "#+BEGIN_NOTE\nlook\n#+END_NOTE",
        "a \\alpha b",
        "kind:: book\nheading:: true\ncollapsed:: true\nbackground-color:: red",
        "![a name](../assets/there.png){:width 300}",
        "![](../assets/there.png){:width \"50%\"}",
        "![](../assets/there.png){:height 20}",
        "{{query (and (task TODO DOING) [[Other]])}}\nquery-table:: true",
        "{{query (and (property kind book) (between -7d +7d))}}",
        "{{embed [[Other]]}}",
        "{{embed ((ID))}}",
        "{{cloze covered}}",
    ];
    for text in same {
        let text = text.replace("ID", ID);
        let page = format!("public:: true\n\n- {}\n- kind:: book\n", text.replace('\n', "\n  "));
        let other = format!("public:: true\n\n- o\n  id:: {ID}");
        let small = Small::of(&[("pages/Open.md", &*page), ("pages/Other.md", &*other)]);
        let (_, drawn) = drawn(&published(&small), &["assets/there.png"]);
        let page = drawn.material.pages.iter().find(|page| page.name == "Open").unwrap();
        assert_eq!(page.rows[1].1, text);
    }
}

/// What the plain page passes over, and what it is made of, unlock nothing.
#[test]
fn what_only_the_browser_reads_is_not_seen() {
    for (text, private) in [
        ("![seen](../assets/there.png){:width 300, :height 9876}", "9876"),
        ("![seen](../assets/there.png){:width -9876}", "9876"),
        ("[seen](https://example.org){:width 9876}", "9876"),
        ("<span title=\"depth\" class=\"b1\">seen</span>", "depth"),
        ("> [!kanarek] Title\n- a\n  tine.view:: table\n  tine.filter:: false\n\t- kanarek", "kanarek"),
        ("> [!kanarek] Title\n- {{query [[kanarek]]}}", "kanarek"),
    ] {
        let small = Small::of(&[("pages/Open.md", &*format!("public:: true\n\n- {text}"))]);
        let (files, _) = drawn(&published(&small), &["assets/there.png"]);
        assert!(!files["material"].contains(private), "{text}: {}", files["material"]);
    }
}

/// Another name of a page is seen only where that says it, and a page that brings in too much says nothing.
#[test]
fn another_name_of_a_page_is_not_told() {
    let many = |text: &str| format!("- {text}\n").repeat(40);
    let other = format!("public:: true\nalias:: Kanarek\n\n{}", many("{{embed [[E1]]}}"));
    let (first, second) = (many("{{embed [[E2]]}}"), many("x"));
    let small = Small::of(&[
        ("pages/Open.md", "public:: true\n\n- [seen]([[Kanarek]])"),
        ("pages/Other.md", &*other),
        ("pages/E1.md", &*format!("public:: true\n\n{first}")),
        ("pages/E2.md", &*format!("public:: true\n\n{second}")),
    ]);
    let (files, drawn) = drawn(&published(&small), &[]);
    assert!(drawn.too_large.contains(&"Other".to_owned()), "{:?}", drawn.too_large);
    assert!(leaks(&files, "kanarek").is_empty(), "{}", files["material"]);
    assert!(files["material"].contains("[seen]([[Other]])"), "{}", files["material"]);
}

/// Of two that claim one name each has it; where a file lies, is nobody's business.
#[test]
fn no_folder_is_told_for_a_title() {
    for (one, other) in [
        ("title:: 2026-01-01 <!-- x -->", "title:: 2026-01-01"),
        ("title:: <!-- x --> Hello", "title:: Hello"),
        ("title:: Hello", "title:: Hello"),
        ("title:: [[Hello]] <!-- x -->", "title:: Hello"),
    ] {
        for is_other_private in [true, false] {
            let other = format!("public:: {}\n{other}\n\n- two", !is_other_private);
            let small = Small::of(&[
                ("pages/kanarek/File.md", &*format!("public:: true\n{one}\n\n- one")),
                ("pages/a/Other.md", &*other),
            ]);
            let (files, _) = drawn(&published(&small), &[]);
            assert!(leaks(&files, "kanarek").is_empty(), "{one}: {:?}", files.keys());
        }
    }
}

/// Else no page has one, and nothing else may run even there.
#[test]
fn only_what_draws_formulas_runs_beside_a_live_site() {
    let (formula, none) = ("public:: true\n\n- $x^2$ <script>a()</script>", "public:: true\n\n- `data-tex=\"` [[F]]");
    let small = Small::of(&[("pages/F.md", formula), ("pages/N.md", none)]);
    let (publication, words) = (published(&small), words());
    for live in [None, Some("live/index.html")] {
        let site = Site {
            publication: &publication,
            name: "My site",
            clock: clock(),
            words: &words,
            comments: true,
            query: None,
            has_own_style: false,
            live,
        };
        let mut files = Files::new();
        let put = &mut |way: &str, text| Ok::<_, ()>(_ = files.insert(way.to_owned(), text));
        assert!(site.draw(&There(&[]), put).unwrap().has_formulas);
        for (way, text) in &files {
            let runs = usize::from(live.is_some() && way == "pages/F.html");
            assert_eq!(text.matches("<script").count(), runs, "{way}");
            assert_eq!(text.contains("script-src 'none'"), runs == 0, "{way}");
            assert_eq!(text.contains("live/index.html#"), live.is_some(), "{way}");
        }
        if live.is_some() {
            assert!(files["pages/F.html"].contains("href=\"../live/index.html#pages/F.html\""));
        }
    }
}
