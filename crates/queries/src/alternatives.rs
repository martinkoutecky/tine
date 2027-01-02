//! Explicit previews of a different question. Never patch a note from a warning excerpt.
use crate::reader::{Form, Part, Reader};
use page::{Language, SearchFor, State, edn};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, TS)]
pub enum Alternative {
    OpenTasks,
    AnyTask,
    Priorities,
    Dates,
    WithoutTransform,
}

pub fn alternatives(text: &str, refused: bool) -> Vec<(Alternative, SearchFor)> {
    let mut offers = Vec::new();
    let map = text.trim_start().starts_with('{');
    if refused {
        if map
            && edn::value(text, "result-transform").is_some()
            && let Some(text) = edn::with(text, "result-transform", None)
        {
            offers.push((Alternative::WithoutTransform, SearchFor::of(&text, Language::Logseq)));
        }
        return offers;
    }
    let body = if map { edn::value(text, "query").unwrap_or_default() } else { text };
    let Ok(Some(root)) = (Reader { text: body, at: 0 }).part() else { return offers };
    let mut dates = false;
    visit(&root, &mut |part, head, args| {
        let mut offer = |action, change: &str| {
            if offers.iter().any(|(a, _)| *a == action) {
                return;
            }
            let mut query = body.to_owned();
            query.replace_range(part.at.clone(), change);
            if map {
                let Some(whole) = edn::with(text, "query", Some(&query)) else { return };
                query = whole;
            }
            offers.push((action, SearchFor::of(&query, Language::Logseq)));
        };
        match head {
            "task" | "todo" if args.is_empty() => {
                let tasks = |all| {
                    let words: Vec<_> = State::ALL.iter().filter(|s| all || s.is_open()).map(|s| s.word()).collect();
                    format!("(task {})", words.join(" "))
                };
                offer(Alternative::OpenTasks, &tasks(false));
                offer(Alternative::AnyTask, &tasks(true));
            }
            "priority" if args.is_empty() => offer(Alternative::Priorities, "(priority A B C)"),
            "between" if args.len() == 3 && date(&args[0]).is_some() => dates = true,
            _ => {}
        }
    });
    let sorts = map && edn::value(text, "result-transform").is_some();
    if dates
        && !sorts
        && let Some(condition) = converted(&root)
    {
        offers.push((Alternative::Dates, SearchFor::of(&format!("@block and {condition}"), Language::Tine)));
    }
    offers
}

fn visit(part: &Part, see: &mut impl FnMut(&Part, &str, &[Part])) {
    let Form::List(parts) = &part.form else { return };
    let [Part { form: Form::Word(head), .. }, args @ ..] = &parts[..] else { return };
    let head = head.to_lowercase();
    if matches!(head.as_str(), "and" | "or" | "not") {
        args.iter().for_each(|p| visit(p, see));
    } else {
        see(part, &head, crate::simple::chosen_of(args));
    }
}

fn word(part: &Part) -> Option<&str> {
    match &part.form {
        Form::Name(s) | Form::Text(s) => Some(s),
        Form::Word(s) => Some(s.trim_start_matches(':')),
        _ => None,
    }
}

fn date(part: &Part) -> Option<String> {
    Some(word(part)?.to_lowercase()).filter(|s| matches!(s.as_str(), "scheduled" | "deadline"))
}

/// Only offer a conversion when every condition can be carried across.
fn converted(part: &Part) -> Option<String> {
    let quote = |s: &str| format!("'{}'", s.replace('\'', "''"));
    let arg = |p: &Part| word(p).map(quote);
    if let Form::Name(name) = &part.form {
        return Some(format!("ref({})", quote(name)));
    }
    let Form::List(parts) = &part.form else { return None };
    let (head, args) = parts.split_first()?;
    let head = word(head)?.to_lowercase();
    Some(match (head.as_str(), args) {
        ("and" | "or" | "not", _) => {
            let parts = args.iter().map(converted).collect::<Option<Vec<_>>>().filter(|parts| !parts.is_empty())?;
            let inner = parts.join(if head == "or" { " or " } else { " and " });
            if head == "not" { format!("not ({inner})") } else { format!("({inner})") }
        }
        ("task" | "todo" | "priority", _) => {
            let names = crate::simple::chosen_of(args).iter().map(arg).collect::<Option<Vec<_>>>()?;
            let field = if head == "priority" { "priority" } else { "task" };
            if names.is_empty() {
                return None;
            }
            format!("{field} in ({})", names.join(", "))
        }
        ("between", [field, a, b]) => format!("{} between {} and {}", date(field)?, arg(a)?, arg(b)?),
        ("page", [name]) => format!("page.name = {}", arg(name)?),
        ("tag" | "page-ref", [name]) => format!("ref({})", arg(name)?),
        ("property", [key]) => format!("prop({})", arg(key)?),
        ("property", [key, value]) => format!("prop({}) = {}", arg(key)?, arg(value)?),
        ("search", [words]) => format!("content match {}", arg(words)?),
        ("content-regex", [words]) => format!("content regexp {}", arg(words)?),
        _ => return None,
    })
}
