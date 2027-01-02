//! Reuse the Subject implementations that also run as individual crate tests.
#[allow(dead_code, unused_imports)]
#[rustfmt::skip]
#[path = "../../../../crates/queries/tests/advanced.rs"]
mod advanced;
#[allow(dead_code, unused_imports)]
#[rustfmt::skip]
#[path = "../../../../crates/page/tests/clip.rs"]
mod clip;
#[allow(dead_code, unused_imports)]
#[rustfmt::skip]
#[path = "../../../../crates/facts/tests/facts/queries.rs"]
mod examples;
#[allow(dead_code, unused_imports)]
#[rustfmt::skip]
#[path = "../../../../crates/queries/tests/simple.rs"]
mod simple;

mod edits;
mod formulas;
mod outside;
pub(crate) use outside::in_window;

use conformance::abilities::{queries, roundtrip::Case, Calc, Formula, Row, Subject, Target};
use page::{Day, Directory, FileFor, Kept, Kind, Settings};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

pub(crate) struct Program;

fn names(legacy: bool) -> Directory {
    Directory::new(&Settings { triple_lowbar: !legacy, ..Settings::default() })
}

fn titles(format: &str) -> Settings {
    Settings::read(&format!("{{:journal/page-title-format {}}}", json!(format))).unwrap()
}

impl Subject for Program {
    fn file_stem(&mut self, name: &str, legacy: bool) -> Option<String> {
        let FileFor::Free(path) = names(legacy).file_for(name) else { panic!("empty directory") };
        Some(path.strip_prefix("pages/").unwrap().strip_suffix(".md").unwrap().into())
    }

    fn page_name(&mut self, stem: &str, legacy: bool) -> Option<String> {
        Some(names(legacy).name_of_file(&format!("pages/{stem}.md")))
    }

    fn which_file(&mut self, files: &BTreeMap<String, String>, name: &str) -> Option<Option<String>> {
        let files = files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect::<Vec<_>>();
        let graph = crate::small::Small::of(&files).graph;
        let page::Answer::Is(id) = graph.directory.page_named(name) else { panic!("all files read") };
        Some(id.and_then(|id| graph.pages.get(id).unwrap().file.clone()))
    }

    fn is_page(&mut self, path: &str, hidden: &[String], link: Option<&str>) -> Option<bool> {
        let settings = Settings::read(&format!("{{:hidden {}}}", json!(hidden))).unwrap();
        Some(settings.is_page(path) && link.is_none_or(|target| outside::listed(path, target)))
    }

    fn link_and_tag(&mut self, name: &str) -> Option<(String, String)> {
        Some((page::link_to(name), page::tag_to(name)))
    }

    fn config_in_force(&mut self, config: Option<&[u8]>) -> Option<Value> {
        let s = match config {
            None => Settings::default(),
            Some(bytes) => match std::str::from_utf8(bytes).ok().and_then(Settings::read) {
                Some(settings) => settings,
                None => return Some(Value::Null),
            },
        };
        let favorites: Vec<_> = s
            .favorites
            .iter()
            .map(|f| match f {
                Kept::Page(p) => p.clone(),
                Kept::Block(id) => id.to_string(),
                Kept::Heading(_) => f.written(),
            })
            .collect();
        Some(json!({
            "preferred_format": if s.preferred_kind == Kind::Org { "org" } else { "md" },
            "preferred_workflow": if s.later_now { "now" } else { "todo" },
            "journal_title_format": s.day_title,
            "journal_file_format": s.day_file,
            "name_format": if s.triple_lowbar { "triple-lowbar" } else { "legacy" },
            "pages_directory": s.pages_folder,
            "journals_directory": s.journals_folder,
            "hidden": s.hidden,
            "start_of_week": s.first_weekday,
            "favorites": favorites,
        }))
    }

    fn journal_title(&mut self, format: &str, day: &str) -> Option<String> {
        Some(Directory::new(&titles(format)).name_of_day(Day::read(day, "yyyy-MM-dd").unwrap()))
    }

    fn day_of_link(&mut self, format: &str, link: &str) -> Option<Option<String>> {
        Some(Day::named(link, &titles(format).day_title).map(|d| d.as_said("yyyy-MM-dd")))
    }

    fn title_format_used(&mut self, format: &str) -> Option<String> {
        Some(titles(format).day_title)
    }

    fn repeat(&mut self, workflow: &str, local: &str, action: &str, before: &str) -> Option<(String, Option<String>)> {
        Some(edits::repeat(workflow, local, action, before))
    }

    fn relative_day(&mut self, today: &str, text: &str, input: bool) -> Option<String> {
        let date = if input {
            advanced::Mine.relative_day(today, text, true)
        } else {
            simple::Mine.relative_day(today, text, false)
        };
        Some(date.expect("a day in the query"))
    }

    fn query(&mut self, graph: &Path, today: &str, here: Option<&str>, text: &str) -> Option<queries::Answer> {
        examples::Mine.query(graph, today, here, text)
    }

    fn formula(&mut self, text: &str, named: &BTreeMap<String, String>, row: &Row, today: &str) -> Option<Formula> {
        Some(formulas::evaluate(text, named, row, today))
    }

    fn stored_formula(&mut self, text: &str) -> Option<(String, String)> {
        let stored = page::formula::to_stored(text);
        let read = page::formula::from_stored(&stored);
        Some((stored, read))
    }

    fn filter(&mut self, filter: &str, rows: &[Row]) -> Option<Vec<usize>> {
        Some(formulas::filter(filter, rows))
    }

    fn column_total(&mut self, function: &str, cells: &[String]) -> Option<Formula> {
        Some(formulas::total(function, cells))
    }

    fn calculate(&mut self, lines: &[String]) -> Option<Vec<Option<Calc>>> {
        let code: String = lines.iter().map(|s| format!("{s}\n")).collect();
        Some(
            page::calculate(&code)
                .into_iter()
                .map(|line| match line {
                    page::Beside::Nothing => None,
                    page::Beside::Result(v) => Some(Calc::Value(v)),
                    page::Beside::Marked(_) => Some(Calc::Error),
                })
                .collect(),
        )
    }

    fn copy_blocks(&mut self, format: &str, text: &str, select: &[String]) -> Option<String> {
        clip::Mine.copy_blocks(format, text, select)
    }

    fn copy_reference(&mut self, id: &str, embed: bool) -> Option<String> {
        clip::Mine.copy_reference(id, embed)
    }

    fn paste_over(&mut self, format: &str, selected: &str, pasted: &str) -> Option<String> {
        Some(clip::Mine.paste_over(format, selected, pasted).expect("a link"))
    }

    fn capture_typed(&mut self, template: Option<&str>, typed: &str) -> Option<String> {
        Some(edits::captured(template, typed))
    }

    fn capture_target(&mut self, options: &Value, journals_on: bool, typed_page: Option<&str>) -> Option<Target> {
        let options =
            options.as_object().unwrap().iter().map(|(key, value)| format!(":{key} {value} ")).collect::<String>();
        let config = format!("{{:feature/enable-journals? {journals_on} :quick-capture-options {{{options}}}}}");
        let (settings, today) = (Settings::read(&config).unwrap(), Day::new(2026, 12, 10).unwrap());
        let page = page::Captures::goes_to(typed_page.unwrap_or_default(), today, &settings);
        Some(if page == today.name(&settings) { Target::TodaysJournal } else { Target::Page(page) })
    }

    fn set_aside_name(&mut self, file: &str, _: &str, deleted: bool) -> Option<String> {
        deleted.then(|| outside::deleted(file))
    }

    fn tine_link(&mut self, what: &str, name: &str, graph: Option<&str>) -> Option<String> {
        let link = match what {
            "page" => doors::TineLink::Page { name: name.into(), graph: graph.map(page::GivenId::of) },
            "block" => doors::TineLink::Block(page::GivenId::of(name)),
            "graph" => doors::TineLink::Graph(page::GivenId::of(name)),
            "today" => doors::TineLink::Today,
            "capture" => doors::TineLink::Capture,
            "search" => doors::TineLink::Search(name.into()),
            _ => return None,
        };
        let url = link.to_string();
        assert_eq!(doors::TineLink::parse(&url), Some(link), "round-trip {what} {name:?} -> {url}");
        if matches!(what, "page" | "block") {
            assert_eq!(outside::link(what, name, graph), url, "page current matches doors::TineLink");
        }
        Some(url)
    }

    fn open_and_save(&mut self, format: &str, content: &[u8]) -> Option<Vec<u8>> {
        Some(edits::save(format, content, None))
    }

    fn edit(&mut self, case: &Case) -> Option<Vec<u8>> {
        Some(edits::save(&case.format, &case.before, Some(case)))
    }
}
