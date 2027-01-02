//! Wishes from the table in abilities/roundtrip.rs, using the same graph as the acts tests.
#[allow(dead_code)]
#[rustfmt::skip]
#[path = "../../../../crates/acts/tests/each/back.rs"]
mod back;
#[allow(dead_code)]
#[rustfmt::skip]
#[path = "../../../../crates/acts/tests/each/small.rs"]
mod small;

use acts::*;
use conformance::abilities::roundtrip::{Case, Edit};
use page::{DateKind, Kind, Look, Moment, Priority, PropertyName, Settings, State, When};
use rules::{Block, Letters, Spot};
use small::{Graph, PAGE};

fn moment(time: &str) -> Moment {
    let mut at = page::date_in(&time[..16], "").unwrap().0;
    if let Some(seconds) = time.get(17..) {
        at.second = seconds.parse().unwrap();
    }
    at
}

fn replace(g: &mut Graph, b: &Block, from: &str, to: &str) {
    let page = PAGE;
    let block = b.id;
    let start = b.text().find(from).unwrap();
    let spot = Spot { page, block, behind: b.behind(start) };
    let instead_of = Some(Letters { page, block, runs: b.letters(start..start + from.len()) });
    let state = page::meaning(b, g.pages.get(page).unwrap().kind()).state.map(|s| s.0);
    g.does(What::Type(Type { spot, instead_of, text: to.into() }));
    g.does(What::Leave(Leave { page, block, state, astray: 0 }));
}

pub(super) fn repeat(workflow: &str, local: &str, action: &str, before: &str) -> (String, Option<String>) {
    let mut g = Graph::of(&format!("- {}\n", before.replace('\n', "\n  ")));
    g.time = moment(local);
    g.settings.later_now = workflow == "now";
    let b = g.pages.get(PAGE).unwrap().row()[1].clone();
    match action {
        "tick the box" => g.does(What::Tick(Tick { page: PAGE, block: b.id })),
        "write DONE over the state word by hand" => {
            let (_, word) = page::meaning(&b, Kind::Markdown).state.unwrap();
            replace(&mut g, &b, &b.text()[word], "DONE");
        }
        _ => panic!("{action}"),
    }
    let b = &page::opened(g.pages.get(PAGE).unwrap().block(b.id).unwrap(), Kind::Markdown, &mut g.stamps);
    let mut text = b.text().to_owned();
    let record = page::meaning(b, Kind::Markdown).records.into_iter().next().map(|range| {
        let line = b.text()[range.clone()].lines().nth(1).unwrap().to_owned();
        text.replace_range(range, "");
        line
    });
    (text.trim_end_matches('\n').into(), record)
}

pub(super) fn save(format: &str, bytes: &[u8], case: Option<&Case>) -> Vec<u8> {
    let path = format!("pages/a.{format}");
    let mut g = Graph::at(&path, std::str::from_utf8(bytes).unwrap());
    // Graph::text uses a new file's habits. Here we need those of the original file, with these stamps.
    let p = g.pages.get(PAGE).unwrap();
    let look = page::look_of(bytes, p.row(), &Look::new(p.kind()));
    if let Some(case) = case {
        g.settings = Settings::read(&case.config()).unwrap();
        if let Some(time) = case.local_time() {
            g.time = moment(&time);
        }
        edit(&mut g, case);
    }
    page::write(g.pages.get(PAGE).unwrap(), &look, &mut g.stamps).unwrap().bytes
}

fn edit(g: &mut Graph, case: &Case) {
    use Edit::*;
    let page = PAGE;
    let p = g.pages.get(page).unwrap().clone();
    let get = |at: &str| {
        let mut i = 0;
        for n in at.split('.') {
            i += 1;
            for _ in 1..n.parse::<usize>().unwrap() {
                i = p.sister_below(i).unwrap();
            }
        }
        &p.row()[i]
    };
    let id = |at| get(at).id;
    let spot = |at, offset| Spot { page, block: id(at), behind: get(at).behind(offset) };
    let property = |block, key: &str, value: Option<&str>| {
        What::SetProperty(acts::SetProperty {
            page,
            block,
            name: PropertyName::of(key),
            value: value.map(String::from),
            sent: None,
        })
    };
    let wish = match case.edit {
        CopyReference { at } => What::GiveId(GiveId { page, ids: vec![(id(at), small::A.into())] }),
        Delete { at } => {
            let i = p.position(id(at)).unwrap();
            let blocks = p.row()[i..p.end_of(i)]
                .iter()
                .map(|b| Seen { block: b.id, print: page::print_of(b, p.kind()) })
                .collect();
            What::Delete(acts::Delete { page, blocks, unseen: false })
        }
        Replace { at, from, to } => return replace(g, get(at), from, to),
        ReplaceBeforeFirstBlock { from, to } => return replace(g, p.head(), from, to),
        Rewrite { at, .. } => {
            let blocks = vec![id(at)];
            match case.name.as_str() {
                "task-make" => What::SetState(SetState { page, blocks, state: Some(State::Todo) }),
                "task-remove-state" => What::SetState(SetState { page, blocks, state: None }),
                "task-priority" => What::SetPriority(SetPriority { page, blocks, priority: Some(Priority::A) }),
                "task-reopen" => What::Tick(acts::Tick { page, block: id(at) }),
                name => panic!("{name}"),
            }
        }
        Fold { at } | Unfold { at } => What::Fold(acts::Fold::one(page, id(at), matches!(case.edit, Fold { .. }))),
        Indent { at } => What::Indent(acts::Indent { page, blocks: vec![id(at)] }),
        Outdent { at, .. } => What::Outdent(acts::Outdent { page, blocks: vec![id(at)] }),
        MoveUp { at } | MoveDown { at } => {
            What::Shift(Shift { page, blocks: vec![id(at)], down: matches!(case.edit, MoveDown { .. }), day: None })
        }
        EnterAtEnd { at, .. } => {
            let b = get(at);
            let end = page::meaning(b, p.kind()).end_seen(b.text(), page::Quiet::USUAL);
            What::Enter(Enter { spot: spot(at, end) })
        }
        BlockAfter { at, .. } => What::NewBlock(NewBlock { page, blocks: vec![id(at)], at: NewAt::Behind }),
        Split { at, head } => What::Enter(Enter { spot: spot(at, head.len()) }),
        SetProperty { at, key, value: "number" } if PropertyName::of(key) == PropertyName::NUMBERED => {
            What::Number(Number { page, blocks: vec![id(at)], on: Some(true) })
        }
        SetProperty { at, key, value } => property(Some(id(at)), key, Some(value)),
        RemoveProperty { at, key } => property(Some(id(at)), key, None),
        PageProperty { key, value } => property(None, key, Some(value)),
        Schedule { at, day } => What::SetDate(SetDate {
            page,
            blocks: vec![id(at)],
            which: DateKind::Scheduled,
            to: NewDate::When(When::typed(day).unwrap()),
        }),
        Deadline { at, day, time } => What::SetDate(SetDate {
            page,
            blocks: vec![id(at)],
            which: DateKind::Deadline,
            to: NewDate::When(When::typed(&format!("{day} {time}")).unwrap()),
        }),
        ClickState { at } => What::Switch(Switch { page, block: id(at) }),
        Tick { at } => What::Tick(acts::Tick { page, block: id(at) }),
    };
    g.does(wish);
    if let EnterAtEnd { typed, .. } | BlockAfter { typed, .. } = case.edit {
        let Cursor::At(spot) = g.cursor else { panic!("no insertion point") };
        g.does(What::Type(Type { spot, text: typed.into(), instead_of: None }));
    }
}

/// What stands on the day after this was typed in the box and filed.
pub(crate) fn captured(template: Option<&str>, typed: &str) -> String {
    let mut g = small::Graph::of(&format!("- {typed}\n"));
    g.and(small::OTHER, "journals/2026_07_07.md", "");
    g.settings.captures.template = template.map(str::to_owned);
    g.does(What::Capture(Capture { page: small::PAGE, to: String::new() }));
    g.text_of(small::OTHER)
}
