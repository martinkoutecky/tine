//! Which pages a text links to (P6, chapters 04 and 05).
use page::{How, Kind, Link, PropertyLinks, PropertyName, Settings};
use std::path::{Path, PathBuf};

fn block(text: &str) -> rules::Block {
    let id = rules::BlockId(rules::Stamp::new(0, 0));
    rules::Block::new(id, 0, text.to_owned(), id.0)
}
fn links_in(text: &str, kind: Kind) -> Vec<Link> {
    page::links_in(&block(text), kind, &Settings::default().properties)
}

/// `how name` of each, and that the name stands where it is said to.
fn said(text: &str, kind: Kind) -> Vec<String> {
    let say = |link: &Link| {
        let there = &text[link.at.clone()];
        let there =
            if link.how == How::Key { PropertyName::of(there).as_page().to_owned() } else { there.trim().to_owned() };
        assert_eq!(there, link.name, "{text}");
        format!("{:?} {}", link.how, link.name)
    };
    links_in(text, kind).iter().map(say).collect()
}

#[test]
fn markdown() {
    let table: &[(&str, &[&str])] = &[
        ("see [[Garden]] and #soil, #[[two words]].", &["Link Garden", "Tag soil", "Tag two words"]),
        ("# [[Head]]", &["Link Head"]),
        ("TODO [#A] **[[Bold]]**", &["Link Bold"]),
        ("read [#A] the book [#Ab] #A", &["Tag Ab]", "Tag A"]),
        ("[Garden]([[Garden]]) [Soil](Soil) [x](a.md) ![p](Picture)", &["Link Garden", "Link Soil", "File a.md"]),
        ("{{query (and [[A]] (property b c))}} {{m [[D]]}}", &["Query D"]),
        ("[[Notes on [[Ada]]]]", &["Link Notes on [[Ada]]", "Link Ada"]),
        ("`[[no]]` and $$[[no]]$$", &[]),
        ("```\n[[no]]\n```", &[]),
        ("{{embed [[Page]]}} {{embed ((65f0c0de-0000-4000-8000-00000000000e))}}", &["Embed Page"]),
        ("x\nstatus:: open, [[Čaj]] #a", &["Key status", "Link Čaj", "Tag a"]),
        ("x\ntags:: one two, [[a, b]]， #c", &["InTags one two", "InTags a, b", "InTags c"]),
        ("x\nTags:: \"one, two\"", &[]),
        ("x\nDue_Date:: \"[[no]]\"\nid:: 1\ntine.type:: date\nlogseq.table.version:: 2", &["Key due-date"]),
        ("alias:: ML, Čaj", &["Alias ML", "Alias Čaj"]),
        ("a [[b]]\n> c [[d]]\n\n| [[e]] | f |\n|---|---|\n| g | #h |", &["Link b", "Link d", "Link e", "Tag h"]),
        ("((65f0c0de-0000-4000-8000-00000000000e)) https://a.b/#c [y](https://a.b)", &[]),
        ("Čaj [[Čaj]] [Čaj]([[Čaj]])", &["Link Čaj", "Link Čaj"]),
    ];
    for (text, wanted) in table {
        assert_eq!(said(text, Kind::Markdown), *wanted, "{text}");
    }
    let labelled = "[Garden]([[Garden]])";
    assert_eq!(links_in(labelled, Kind::Markdown)[0].at, 11..17, "the target, not the label");
}

#[test]
fn as_the_settings_say() {
    let text = "x\nstatus:: [[Open]]\nWith_Whom:: Ada, Łódź\nauthor:: [[Eva]]";
    let said = |properties: &PropertyLinks| {
        let all = page::links_in(&block(text), Kind::Markdown, properties).into_iter();
        all.map(|link| format!("{:?} {}", link.how, link.name)).collect::<Vec<_>>()
    };
    let read = |config: &str| Settings::read(config).unwrap().properties;
    assert_eq!(said(&read("{}")), ["Key status", "Link Open", "Key with-whom", "Key author", "Link Eva"]);
    let config = "{:property-pages/excludelist #{:status} :property/separated-by-commas #{:with-whom} :ignored-page-references-keywords #{:author}}";
    assert_eq!(said(&read(config)), ["Link Open", "Key with-whom", "InTags Ada", "InTags Łódź", "Key author"]);
    assert_eq!(said(&read("{:property-pages/enabled? false}")), ["Link Open", "Link Eva"]);
}

/// Such a text is drawn as it is, but a rename carries its links along (chapter 04).
#[test]
fn a_very_long_text() {
    let long = format!("{}[[Garden]] {}#soil", "word ".repeat(200_000), "[[ `x ".repeat(20_000));
    let links = links_in(&long, Kind::Markdown);
    assert!(links.iter().any(|link| link.name == "Garden"), "{}", links.len());
}

#[test]
fn org() {
    let table: &[(&str, &[&str])] = &[
        ("see [[Garden]] and #soil [[Garden][my garden]]", &["Link Garden", "Tag soil", "Link Garden"]),
        ("Head :one:two:", &["Tag one", "Tag two"]),
        ("x\n:PROPERTIES:\n:tags: one, [[two]]\n:END:", &["InTags one", "InTags two"]),
        ("[[id:65f0c0de-0000-4000-8000-00000000000e][x]]", &[]),
    ];
    for (text, wanted) in table {
        assert_eq!(said(text, Kind::Org), *wanted, "{text}");
    }
}

/// Every link that lsdoc finds in the graphs of `fixtures/` is found, but for what is no page (chapter 04).
#[test]
fn as_the_parser_says() {
    fn files(folder: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.symlink_metadata().unwrap().is_dir() {
                files(&path, found);
            } else {
                found.push(path);
            }
        }
    }
    let mut all = vec![];
    files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures"), &mut all);
    let mut seen = 0;
    for path in all {
        let (Some(kind), Ok(bytes)) = (path.to_str().and_then(page::Kind::of), std::fs::read(&path)) else { continue };
        let row = page::read(&bytes, kind, &mut rules::Stamps::of(1)).row;
        for block in &row {
            let (bullet, format) = if kind == Kind::Org { ("* ", "org") } else { ("- ", "md") };
            let links = links_in(block.text(), kind);
            // lsdoc reads a query as if it were text
            let is_query = block.text().contains("#+BEGIN_QUERY");
            for name in lsdoc::refs(&format!("{bullet}{}", block.text()), format).page {
                // `[#A]` is a priority to us, or mere text
                let is_priority = ["A]", "B]", "C]"].contains(&name.as_str());
                let is_none = is_priority
                    || name.starts_with("id:")
                    || name.trim().is_empty()
                    || name.contains("assets/")
                    || page::GivenId::of(&name).is_usual();
                let is_found = links.iter().any(|l| l.name == name.trim());
                assert!(is_none || is_query || is_found, "{}: {name} in {}", path.display(), block.text());
                seen += 1;
            }
            for link in links {
                let there = &block.text()[link.at.clone()];
                let is_there = there.contains(&link.name)
                    || link.how == How::Key && PropertyName::of(there).as_page() == link.name;
                assert!(is_there, "{}: {link:?} at {there}", path.display());
            }
        }
    }
    assert!(seen >= 50, "only {seen} were compared: does it still read the fixtures?");
}
