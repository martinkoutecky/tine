//! `round-trip/`: what each `edit.md` says, as data, and the comparing.

use super::{connected, Subject};
use crate::fixtures;
use crate::report::{Check, Fail, Report};

/// One edit. `at` is the block's place in the outline before the edit (`2.1`).
#[derive(Debug, Clone, PartialEq)]
pub enum Edit {
    CopyReference {
        at: &'static str,
    },
    /// With everything under it.
    Delete {
        at: &'static str,
    },
    /// In the block's words, `from` becomes `to`.
    Replace {
        at: &'static str,
        from: &'static str,
        to: &'static str,
    },
    /// The same in the text before the first block.
    ReplaceBeforeFirstBlock {
        from: &'static str,
        to: &'static str,
    },
    /// The block's first line becomes `words`: a state or priority set or taken off. `dated`: it has date lines.
    Rewrite {
        at: &'static str,
        words: &'static str,
        dated: bool,
    },
    Fold {
        at: &'static str,
    },
    Unfold {
        at: &'static str,
    },
    Indent {
        at: &'static str,
    },
    Outdent {
        at: &'static str,
        logical: bool,
    },
    MoveUp {
        at: &'static str,
    },
    MoveDown {
        at: &'static str,
    },
    /// Enter at the end of the block, then typing.
    EnterAtEnd {
        at: &'static str,
        typed: &'static str,
    },
    /// An empty block after it, then typing.
    BlockAfter {
        at: &'static str,
        typed: &'static str,
    },
    /// Enter with the cursor after `head`.
    Split {
        at: &'static str,
        head: &'static str,
    },
    SetProperty {
        at: &'static str,
        key: &'static str,
        value: &'static str,
    },
    RemoveProperty {
        at: &'static str,
        key: &'static str,
    },
    PageProperty {
        key: &'static str,
        value: &'static str,
    },
    Schedule {
        at: &'static str,
        day: &'static str,
    },
    Deadline {
        at: &'static str,
        day: &'static str,
        time: &'static str,
    },
    /// Click the state word.
    ClickState {
        at: &'static str,
    },
    /// Tick the box.
    Tick {
        at: &'static str,
    },
}

fn edit_of(name: &str) -> Option<Edit> {
    use Edit::*;
    Some(match name {
        "copy-block-reference" => CopyReference { at: "1" },
        "delete-block" => Delete { at: "1.2" },
        "edit-continuation-line" => Replace { at: "1", from: "second line", to: "a better second line" },
        "edit-line-bom" => Replace { at: "2", from: "two", to: "2" },
        "edit-line-crlf" => Replace { at: "2", from: "two", to: "two and a half" },
        "edit-line-mixed-endings" => Replace { at: "3", from: "c", to: "C" },
        "edit-line-no-final-newline" => Replace { at: "1", from: "one", to: "1" },
        "edit-one-line" => Replace { at: "1.2", from: "Lay the paths", to: "Lay the gravel paths" },
        "edit-text-before-first-block" => ReplaceBeforeFirstBlock { from: "above", to: "over" },
        "fold" => Fold { at: "1" },
        "unfold" => Unfold { at: "1" },
        "indent" => Indent { at: "1.3" },
        "indent-org" => Indent { at: "2" },
        "indent-spaces-file" => Indent { at: "1.2" },
        "indent-with-children" => Indent { at: "1.2" },
        "move-down" => MoveDown { at: "1" },
        "move-up" => MoveUp { at: "1.2" },
        "new-block-after-folded-parent" => EnterAtEnd { at: "1", typed: "Fence" },
        "new-block-after-leaf" => EnterAtEnd { at: "1.2.1", typed: "sand" },
        "new-block-crlf" => EnterAtEnd { at: "1", typed: "b" },
        "new-block-org" => BlockAfter { at: "1", typed: "b" },
        "new-block-spaces-file" => EnterAtEnd { at: "1.1", typed: "b2" },
        "new-block-under-open-parent" => EnterAtEnd { at: "1.2", typed: "mark them out" },
        "number-a-block" => SetProperty { at: "2", key: "logseq.order-list-type", value: "number" },
        "outdent-default" => Outdent { at: "1.2", logical: false },
        "outdent-logical" => Outdent { at: "1.2", logical: true },
        "property-add-first" => SetProperty { at: "1", key: "status", value: "open" },
        "property-add-org" => SetProperty { at: "1", key: "status", value: "open" },
        "property-add-second" => SetProperty { at: "1", key: "cost", value: "120" },
        "property-change" => SetProperty { at: "1", key: "status", value: "done" },
        "property-page" => PageProperty { key: "alias", value: "Work, Ongoing" },
        "property-page-org-drawer" => PageProperty { key: "status", value: "open" },
        "property-remove" => RemoveProperty { at: "1", key: "status" },
        "split-block" => Split { at: "1", head: "black" },
        "task-deadline-after-scheduled" => Deadline { at: "1", day: "2026-12-19", time: "17:00" },
        "task-make" => Rewrite { at: "1", words: "TODO Paint the fence", dated: false },
        "task-priority" => Rewrite { at: "1", words: "TODO [#A] Paint the fence", dated: false },
        "task-remove-state" => Rewrite { at: "1", words: "Paint the fence", dated: false },
        "task-reopen" => Rewrite { at: "1", words: "TODO Paint the fence", dated: false },
        "task-schedule" => Schedule { at: "1", day: "2026-12-12" },
        "task-start" | "task-start-org" | "task-start-without-seconds" => ClickState { at: "1" },
        "task-stop" | "task-tick" => Tick { at: "1" },
        _ => return None,
    })
}

pub struct Case {
    pub name: String,
    /// `md` or `org`.
    pub format: String,
    pub before: Vec<u8>,
    pub after: Vec<u8>,
    pub edit: Edit,
}

impl Case {
    /// The graph's `config.edn`: what `edit.md` says of the settings.
    pub fn config(&self) -> String {
        let extra = match self.name.as_str() {
            "task-reopen" => " :preferred-workflow :todo",
            "outdent-logical" => " :editor/logical-outdenting? true",
            "task-start-without-seconds" => " :logbook/settings {:with-second-support? false}",
            _ => "",
        };
        format!("{{:file/name-format :triple-lowbar{extra}}}\n")
    }

    /// The local time `edit.md` names.
    pub fn local_time(&self) -> Option<String> {
        let text = fixtures::text(&format!("round-trip/{}/edit.md", self.name));
        let time = text.split("The local time is ").nth(1)?;
        Some(time[..19].to_string())
    }

    /// Byte for byte; `<UUID>` stands for any new one.
    pub fn compare(&self, given: &[u8]) -> Check {
        if matches_uuid(&self.after, given) {
            return Ok(());
        }
        Err(Fail::Wrong(format!(
            "the whole file\nwanted: {:?}\ngiven:  {:?}",
            String::from_utf8_lossy(&self.after),
            String::from_utf8_lossy(given)
        )))
    }
}

fn is_uuid(b: &[u8]) -> bool {
    b.len() == 36
        && b.iter()
            .enumerate()
            .all(|(i, c)| if matches!(i, 8 | 13 | 18 | 23) { *c == b'-' } else { c.is_ascii_hexdigit() })
}

pub fn matches_uuid(wanted: &[u8], given: &[u8]) -> bool {
    const MARK: &[u8] = b"<UUID>";
    match wanted.windows(MARK.len()).position(|w| w == MARK) {
        None => wanted == given,
        Some(i) => {
            given.len() >= i + 36
                && given[..i] == wanted[..i]
                && is_uuid(&given[i..i + 36])
                && matches_uuid(&wanted[i + MARK.len()..], &given[i + 36..])
        }
    }
}

/// Every edit folder. A folder this table does not know stops the run.
pub fn cases() -> Vec<Case> {
    fixtures::list("round-trip")
        .into_iter()
        .filter(|n| n != "unchanged" && !n.ends_with(".md"))
        .map(|name| {
            let format =
                if fixtures::dir().join(format!("round-trip/{name}/before.org")).exists() { "org" } else { "md" };
            Case {
                before: fixtures::bytes(&format!("round-trip/{name}/before.{format}")),
                after: fixtures::bytes(&format!("round-trip/{name}/after.{format}")),
                edit: edit_of(&name).unwrap_or_else(|| panic!("round-trip/{name}: not in the table of edits")),
                format: format.into(),
                name,
            }
        })
        .collect()
}

pub fn run(s: &mut dyn Subject, report: &mut Report) {
    for name in fixtures::list("round-trip/unchanged") {
        report.case(format!("round-trip/unchanged/{name}"), || {
            let before = fixtures::bytes(&format!("round-trip/unchanged/{name}"));
            let format = name.rsplit_once('.').unwrap().1;
            let after = connected(s.open_and_save(format, &before), "open_and_save")?;
            crate::report::same("bytes", String::from_utf8_lossy(&before), String::from_utf8_lossy(&after))
        });
    }
    for case in cases() {
        report.case(format!("round-trip/{}", case.name), || {
            let after = connected(s.edit(&case), "edit")?;
            case.compare(&after)
        });
    }
}
