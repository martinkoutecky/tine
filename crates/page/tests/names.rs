//! Names of pages, files and days (P6), by the tables of `fixtures/`.
#![allow(clippy::disallowed_types)] // the tables have as many shapes as files
use page::{Answer, Card, Day, Directory, FileFor, Kind, Settings, card_of, read};
use rules::{BlockId, Page, PageId, Stamp, Stamps};
use serde_json::Value;
use std::path::{Path, PathBuf};

fn fixtures(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures").join(path)
}
fn table(path: &str) -> Value {
    serde_json::from_slice(&std::fs::read(fixtures(path)).unwrap()).unwrap()
}
fn rows(table: &Value) -> impl Iterator<Item = &Value> {
    table.as_array().unwrap().iter()
}
fn text<'a>(row: &'a Value, key: &str) -> &'a str {
    row[key].as_str().unwrap_or_else(|| panic!("{key} in {row}"))
}
fn day(said: &str) -> Day {
    let parts: Vec<u16> = said.split('-').map(|p| p.parse().unwrap()).collect();
    Day::new(parts[0], parts[1] as u8, parts[2] as u8).unwrap()
}
fn in_format(triple_lowbar: bool) -> Settings {
    Settings { triple_lowbar, ..Settings::default() }
}

/// The pages of a graph, read from these files, in a directory.
fn graph(settings: &Settings, files: &[(String, Vec<u8>)]) -> (Directory, Vec<Page>) {
    let mut directory = Directory::new(settings);
    let mut stamps = Stamps::of(1);
    let mut pages = Vec::new();
    for (n, (path, bytes)) in files.iter().filter(|(path, _)| settings.is_page(path)).enumerate() {
        let name = directory.name_of_file(path);
        let row = read(bytes, Kind::of(path).unwrap(), &mut stamps).row;
        pages.push(Page::of(PageId(Stamp::new(0, n as u32)), name, path.as_str(), row));
    }
    pages.iter().for_each(|p| directory.expect(p));
    pages.iter().for_each(|p| directory.read(p, card_of(p)));
    (directory, pages)
}

fn file_of(pages: &[Page], found: Answer<Option<PageId>>) -> Option<String> {
    let Answer::Is(found) = found else { panic!("all pages are read") };
    found.map(|id| pages.iter().find(|p| p.id == id).unwrap().file.clone().unwrap())
}

#[test]
fn the_file_of_a_name() {
    let table = table("names/name-to-file.json");
    let all = rows(&table["rows"]).chain(rows(&table["reserved_on_windows"]["rows"]));
    for row in all {
        for (format, triple_lowbar) in [("triple_lowbar", true), ("legacy", false)] {
            let directory = Directory::new(&in_format(triple_lowbar));
            let path = format!("pages/{}.md", text(row, format));
            assert_eq!(directory.file_for(text(row, "name")), FileFor::Free(path.clone()), "{format}");
            assert_eq!(directory.name_of_file(&path), text(row, "name"), "{format}");
        }
    }
}

#[test]
fn the_name_of_a_file() {
    for row in rows(&table("names/file-to-name.json")) {
        for (format, triple_lowbar) in [("triple_lowbar", true), ("legacy", false)] {
            let directory = Directory::new(&in_format(triple_lowbar));
            assert_eq!(directory.name_of_file(&format!("pages/{}.md", text(row, "stem"))), text(row, format), "{row}");
        }
    }
}

#[test]
fn any_name_comes_back_from_its_file() {
    for name in
        ["a_/b", "a/_b", "_a_", "x___", "/", "a//b", "..", " a ", "%", "%2F", "a.b/c.d", "COM0", "con.x", "é\u{1}"]
    {
        for triple_lowbar in [true, false] {
            let directory = Directory::new(&in_format(triple_lowbar));
            let FileFor::Free(path) = directory.file_for(name) else { panic!() };
            let same = name.trim();
            let without_empty_parts = same.split('/').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("/");
            let wanted = if triple_lowbar { without_empty_parts.as_str() } else { same };
            assert_eq!(directory.name_of_file(&path), wanted, "{path}");
        }
    }
}

#[test]
fn which_files_are_pages() {
    let table = table("names/which-files-are-pages.json");
    let hidden = rows(&table["hidden_setting"]).map(|h| format!("{h}")).collect::<Vec<_>>().join(" ");
    let settings = Settings::read(&format!("{{:hidden [{hidden}]}}")).unwrap();
    for row in rows(&table["files"]).filter(|row| row["symbolic_link_to"].is_null()) {
        assert_eq!(settings.is_page(text(row, "path")), row["page"].as_bool().unwrap(), "{row}");
    }
}

#[test]
fn which_file_a_name_opens() {
    for row in rows(&table("names/which-file.json")) {
        let files: Vec<_> =
            row["files"].as_object().unwrap().iter().map(|(p, t)| (p.clone(), t.as_str().unwrap().into())).collect();
        let (directory, pages) = graph(&Settings::default(), &files);
        let opened = file_of(&pages, directory.page_named(text(row, "name")));
        assert_eq!(opened.as_deref(), row["opens"].as_str(), "{row}");
    }
}

#[test]
fn whole_graphs() {
    fn files_in(root: &Path, folder: &Path, found: &mut Vec<(String, Vec<u8>)>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let kind = path.symlink_metadata().unwrap();
            if kind.is_dir() {
                files_in(root, &path, found);
            } else if kind.is_file() {
                let name = path.strip_prefix(root).unwrap().to_str().unwrap().replace(std::path::MAIN_SEPARATOR, "/");
                found.push((name, std::fs::read(&path).unwrap()));
            }
        }
    }
    for name in ["notebook", "odd-files", "old-mixed", "org-notes", "research"] {
        let expected = table(&format!("graphs/{name}.expected.json"));
        let root = fixtures(&format!("graphs/{name}"));
        let settings = std::fs::read_to_string(root.join("logseq/config.edn"))
            .map_or_else(|_| Settings::default(), |c| Settings::read(&c).unwrap());
        let mut files = Vec::new();
        files_in(&root, &root, &mut files);
        let (directory, pages) = graph(&settings, &files);
        assert_eq!(pages.len(), rows(&expected["pages"]).count(), "{name}");
        for wanted in rows(&expected["pages"]) {
            let page = pages
                .iter()
                .find(|p| p.file.as_deref() == wanted["file"].as_str())
                .unwrap_or_else(|| panic!("{wanted}"));
            assert_eq!(directory.name_of(page.id), wanted["name"].as_str());
            if let Some(d) = wanted["day"].as_str() {
                assert_eq!(directory.name_of_day(day(d)), text(wanted, "name"));
            }
            for alias in wanted["aliases"].as_array().into_iter().flatten() {
                assert!(card_of(page).aliases.iter().any(|a| Some(a.as_str()) == alias.as_str()), "{wanted}");
            }
        }
        for (said, reached) in expected["names_reaching_a_page"].as_object().into_iter().flatten() {
            let Answer::Is(Some(page)) = directory.page_named(said) else { panic!("{said}") };
            assert_eq!(directory.name_of(page), reached.as_str());
        }
        let mut all = rules::Pages::default();
        pages.iter().for_each(|p| all.put(std::sync::Arc::new(p.clone())));
        for (id, file) in expected["block_ids"].as_object().into_iter().flatten() {
            let Answer::Is(Some((page, _))) = directory.who_has(&id.to_uppercase().into(), &all) else {
                panic!("{id}")
            };
            assert_eq!(pages.iter().find(|p| p.id == page).unwrap().file.as_deref(), file.as_str());
        }
    }
}

#[test]
fn days_are_written_and_read_after_every_pattern() {
    for row in rows(&table("dates/journal-title-formats.json")) {
        let settings = Settings::read(&format!("{{:journal/page-title-format {}}}", row["format"])).unwrap();
        let directory = Directory::new(&settings);
        for (d, title) in row["titles"].as_object().unwrap() {
            assert_eq!(directory.name_of_day(day(d)), title.as_str().unwrap());
        }
    }
    let endless = format!("{{:journal/page-title-format \"yyyy-MM-dd {}\"}}", "-".repeat(100));
    assert_eq!(Settings::read(&endless).unwrap().day_title, Settings::default().day_title);
    for row in rows(&table("dates/unusable-title-formats.json")) {
        let settings = Settings::read(&format!("{{:journal/page-title-format {}}}", row["format"])).unwrap();
        assert_eq!(settings.day_title, text(row, "used_instead"), "{row}");
    }
}

#[test]
fn a_link_to_a_day() {
    for row in rows(&table("dates/link-to-day.json")) {
        let settings = Settings { day_title: text(row, "title_format").to_owned(), ..Settings::default() };
        let wanted = match row["day"].as_str() {
            Some(d) => format!("journals/{}.md", d.replace('-', "_")),
            None => format!("pages/{}.md", text(row, "link").replace('/', "___")),
        };
        assert_eq!(Directory::new(&settings).file_for(text(row, "link")), FileFor::Free(wanted), "{row}");
    }
}

#[test]
fn days_later() {
    assert_eq!(day("2026-12-31").plus(1), day("2027-01-01"));
    assert_eq!(day("2028-03-01").plus(-1), day("2028-02-29"));
    let mut at = day("1999-12-28");
    for n in 0..1500 {
        assert_eq!(day("1999-12-28").plus(n), at);
        at = Day::new(at.year, at.month, at.day + 1)
            .or_else(|| Day::new(at.year, at.month + 1, 1))
            .or_else(|| Day::new(at.year + 1, 1, 1))
            .unwrap();
    }
}

#[test]
fn settings_files_in_every_state() {
    for row in rows(&table("graphs/config-states/expected.json")) {
        let found = match row["file"].as_str() {
            Some(file) => {
                Settings::read(&std::fs::read_to_string(fixtures(&format!("graphs/config-states/{file}"))).unwrap())
            }
            None => Some(Settings::default()),
        };
        let wanted = &row["effective"];
        assert_eq!(found.is_some(), wanted.is_object(), "{row}");
        let Some(found) = found else { continue };
        let kind = if found.preferred_kind == Kind::Org { "org" } else { "md" };
        assert_eq!(kind, text(wanted, "preferred_format"));
        assert_eq!(if found.later_now { "now" } else { "todo" }, text(wanted, "preferred_workflow"));
        assert_eq!(found.day_title, text(wanted, "journal_title_format"));
        assert_eq!(found.day_file, text(wanted, "journal_file_format"));
        assert_eq!(if found.triple_lowbar { "triple-lowbar" } else { "legacy" }, text(wanted, "name_format"));
        assert_eq!(found.pages_folder, text(wanted, "pages_directory"));
        assert_eq!(found.journals_folder, text(wanted, "journals_directory"));
        let hidden: Vec<_> = rows(&wanted["hidden"]).map(|h| h.as_str().unwrap().trim_start_matches('/')).collect();
        assert_eq!(found.hidden, hidden);
    }
}

#[test]
fn what_a_page_not_yet_read_could_claim_is_not_known() {
    let mut directory = Directory::new(&Settings::default());
    let page = |n, path: &str| {
        Page::new(PageId(Stamp::new(0, n)), directory_name(path), path, BlockId(Stamp::new(0, 100 + n)))
    };
    fn directory_name(path: &str) -> String {
        Directory::new(&Settings::default()).name_of_file(path)
    }
    let (day_file, other) = (page(1, "journals/2026_12_10.md"), page(2, "pages/a.md"));
    directory.expect(&day_file);
    directory.expect(&other);
    assert_eq!(directory.page_named("a"), Answer::NotYet);
    assert_eq!(directory.page_named("2026-12-10"), Answer::Is(Some(day_file.id)), "a day is certain at once");
    assert_eq!(directory.page_named("2026-12-11"), Answer::Is(None));
    directory.read(&day_file, card_of(&day_file));
    directory.read(&other, card_of(&other));
    assert_eq!(directory.page_named(" A "), Answer::Is(Some(other.id)));
}

#[test]
fn a_page_whose_title_is_a_date_is_that_day() {
    let files = [("pages/x.md".to_owned(), b"title:: 2026-12-10\n\n- a\n".to_vec())];
    let (directory, pages) = graph(&Settings::default(), &files);
    for spelling in ["2026-12-10", "Dec 10th, 2026", "2026_12_10"] {
        assert_eq!(directory.page_named(spelling), Answer::Is(Some(pages[0].id)), "{spelling}");
    }
}

/// S089, and a page that was only looked at before another one took its name as an alias.
#[test]
fn a_page_without_a_file_gives_way_to_an_alias() {
    let files = [("pages/Machine Learning.md".to_owned(), b"alias:: ML\n\n- nets\n".to_vec())];
    let (mut directory, pages) = graph(&Settings::default(), &files);
    let id = PageId(Stamp::new(7, 1));
    let mut own = Page::new(id, "ML".into(), "pages/ML.md", BlockId(Stamp::new(7, 2)));
    directory.read(&own, Card::default());
    assert_eq!(directory.page_named("ml"), Answer::Is(Some(id)), "its own file goes first");
    own.file = None;
    directory.read(&own, Card::default());
    assert_eq!(directory.page_named("ml"), Answer::Is(Some(pages[0].id)));
    assert_eq!(directory.whose_own("ml"), Some(id));
}

#[test]
fn an_edit_changes_what_the_directory_knows() {
    use rules::{Block, Change, Edit, Pages, apply};
    use std::sync::Arc;
    let source = b"title:: One\n\n- a\n  id:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001\n- see ((6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001))\n";
    let (mut directory, pages) = graph(&Settings::default(), &[("pages/x.md".to_owned(), source.to_vec())]);
    let before = pages[0].clone();
    let ids: Vec<BlockId> = before.row().iter().map(|b: &Arc<Block>| b.id).collect();
    let id = "6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001";
    let mut all = Pages::default();
    all.put(Arc::new(before.clone()));
    assert_eq!(directory.who_has(&id.into(), &all), Answer::Is(Some((before.id, ids[1]))));
    assert_eq!(directory.who_refers(&id.into()), Answer::Is(vec![(before.id, ids[2])]));
    let gone = Edit(vec![Change::Remove { page: before.id, blocks: vec![ids[1], ids[2]] }]);
    let after = apply(&all, &gone);
    directory.change(&before, after.get(before.id).unwrap());
    assert_eq!(
        (directory.who_has(&id.into(), &after), directory.who_refers(&id.into())),
        (Answer::Is(None), Answer::Is(vec![]))
    );
    let head = before.head();
    let letters = rules::Letters { page: before.id, block: head.id, runs: head.letters(7..10) };
    let untitled = apply(&all, &Edit(vec![Change::Erase { letters }]));
    directory.change(&before, untitled.get(before.id).unwrap());
    assert_eq!(directory.page_named("one"), Answer::Is(None));
    assert_eq!(directory.page_named("x"), Answer::Is(Some(before.id)));
}

#[test]
fn a_second_file_of_a_name_is_called_with_its_file() {
    let settings = Settings::default();
    let files = |second: &str| {
        let of = |path: &str, text: &str| (path.to_owned(), text.as_bytes().to_vec());
        [of("pages/Pine.md", "- theirs"), of("pages/Tx.md", second), of("pages/Under.md", "title:: Tx/Under\n\n- x")]
    };
    let (mut directory, pages) = graph(&settings, &files("title:: Pine\nalias:: Fir\n\n- mine"));
    let [first, second] = [&pages[0], &pages[1]];
    let beside = "Pine (pages\u{2215}Tx.md)";
    assert_eq!(directory.name_of(first.id), Some("Pine"));
    assert_eq!(directory.name_of(second.id), Some(beside));
    assert_eq!(directory.page_named("pine"), Answer::Is(Some(first.id)));
    assert_eq!(directory.page_named(beside), Answer::Is(Some(second.id)));
    assert_eq!(directory.page_named("Fir"), Answer::Is(Some(second.id)));
    assert_eq!(directory.names_of(beside), [beside, "Pine", "Fir"]);
    assert_eq!(directory.others_of_name(first.id), [second.id]);
    assert_eq!(directory.unmistakable(first.id).as_deref(), Some("Pine (pages/Pine.md)"));
    assert_eq!(directory.unmistakable(second.id), Some(beside.replace('\u{2215}', "/")));
    assert_eq!(directory.page_named("pine (pages/Pine.md)"), Answer::Is(Some(first.id)), "as one can type it");
    assert_eq!(directory.page_named("Oak (pages/Pine.md)"), Answer::Is(None));
    assert_eq!(directory.page_named("pages/Pine.md"), Answer::Is(None), "a path is no name");
    assert_eq!(directory.file_meant("pages/Tx.md"), Some(second.id));
    assert_eq!(directory.file_meant("Pine (pages/Tx.md)"), Some(second.id));
    assert_eq!(directory.file_meant("Pine"), None);
    assert!(directory.called_anew().is_empty(), "as they were read");

    // the first gets another name: now the name leads to the second
    let (_, other) = graph(&settings, &[("pages/Pine.md".to_owned(), b"title:: Oak\n\n- theirs".to_vec())]);
    let renamed = first.with_row(other[0].row().to_vec());
    directory.change(first, &renamed);
    assert_eq!(directory.name_of(second.id), Some("Pine"));
    assert_eq!(directory.page_named("Pine"), Answer::Is(Some(second.id)));
    assert_eq!(directory.page_named(beside), Answer::Is(None));
    assert_eq!(directory.unmistakable(second.id).as_deref(), Some("Pine"));
    let anew = [(first.id, "Pine".to_owned(), true), (second.id, beside.to_owned(), false)];
    assert_eq!(directory.called_anew(), anew);
    // and back
    directory.change(&renamed, first);
    directory.change(first, &renamed);
    assert!(directory.called_anew().is_empty(), "as before");
    directory.change(&renamed, first);
    assert_eq!(directory.name_of(second.id), Some(beside));
}

#[test]
fn who_refers_in_each_writing() {
    let id = "6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001";
    let org = format!(
        "* see (({id}))\n* see [[id:{id}]]\n* see [[id:{id}][so]] now\n* see [[(({id}))][so]]\n* id:{id} [[so]]\n"
    );
    let markdown = format!("- [so]((({id})))\n- {{{{embed (({id}))}}}}\n- `(({id}))`\n");
    let files = [("pages/o.org".to_owned(), org.into_bytes()), ("pages/m.md".to_owned(), markdown.into_bytes())];
    let (directory, pages) = graph(&Settings::default(), &files);
    let Answer::Is(who) = directory.who_refers(&id.into()) else { panic!() };
    let in_page = |n: usize| who.iter().filter(|(page, _)| *page == pages[n].id).count();
    assert_eq!((in_page(0), in_page(1)), (4, 2));
}

/// Of two that say the same the one above counts, also if it came later: so it is after a restart.
#[test]
fn of_two_the_one_above_counts() {
    use rules::{Change, Edit, Fresh, Pages, Place, apply};
    let said = "template:: Card\nid:: 6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001";
    let source = format!("- a\n- {}\n", said.replace('\n', "\n  "));
    let (mut directory, pages) = graph(&Settings::default(), &[("pages/x.md".to_owned(), source.into_bytes())]);
    let mut all = Pages::default();
    all.put(std::sync::Arc::new(pages[0].clone()));
    let later = Stamp::new(9, 0);
    let new = Fresh { id: BlockId(later), depth: 0, text: said.to_owned(), first: later.plus(1) };
    let place = Place { page: pages[0].id, under: None, after: None };
    let after = apply(&all, &Edit(vec![Change::Put { place, blocks: vec![new] }]));
    directory.change(&pages[0], after.get(pages[0].id).unwrap());
    let above = Answer::Is(Some((pages[0].id, BlockId(later))));
    assert_eq!(directory.template_named("card", &after), above);
    assert_eq!(directory.who_has(&"6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001".into(), &after), above);
}

/// Whatever file a page gets, whoever reads the graph takes it for a page.
#[test]
fn no_page_gets_a_file_that_is_left_out() {
    for name in ["Private", "Private/Diary", "Plan (conflicted copy 2026-03-02)", "Plan"] {
        for hidden in ["", "/pages/Private"] {
            let settings = Settings::read(&format!("{{:hidden [\"{hidden}\"]}}")).unwrap();
            let directory = Directory::new(&settings);
            let is_left_out = name.contains("copy") || name.starts_with("Private") && !hidden.is_empty();
            let beside = directory.file_beside("pages/a.md", name);
            assert_eq!(beside.is_none(), is_left_out, "{name}");
            assert_eq!(beside.map_or(FileFor::LeftOut, FileFor::Free), directory.file_for(name), "{name}");
        }
    }
}

/// What Nextcloud's own client writes beside a page that was changed on both sides.
#[test]
fn a_copy_by_nextcloud_is_no_page() {
    let is_page = |path| Settings::default().is_page(path);
    assert!(
        !is_page("pages/Secret_conflict-20260101-120000.md") && !is_page("pages/Secret_conflict-20260101-120000-1.md")
    );
    assert!(
        is_page("pages/Secret_conflict-.md")
            && is_page("pages/the_conflict-2026.md")
            && is_page("pages/Sync.Conflict.md")
    );
}
