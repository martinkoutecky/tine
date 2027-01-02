//! Where a capture goes, and what stands around its words (chapter 15): what `logseq/config.edn` says of it, as Logseq reads it.
use crate::edn::Edn;
use crate::{Day, Moment, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Captures {
    /// Where one goes for which no page is named, instead of today.
    #[ts(as = "Option<crate::PageName>")]
    pub page: Option<String>,
    /// It goes to today all the same.
    pub today: bool,
    /// The page is opened after each capture.
    pub opens: bool,
    /// What is written, with `{text}` for the words of the first block.
    pub template: Option<String>,
}

/// Where Logseq puts captures while there are no journals.
const WITHOUT_JOURNALS: &str = "quick capture";

impl Captures {
    pub(crate) fn read(all: &Edn) -> Self {
        let said = |key| all.get("quick-capture-options").and_then(|options| options.get(key));
        let named = |text: &&str| !text.trim().is_empty();
        let template = all.get("quick-capture-templates").and_then(|all| all.get("text")).and_then(Edn::text);
        Captures {
            page: said("default-page").and_then(Edn::text).filter(named).map(str::to_owned),
            today: said("insert-today?").and_then(Edn::yes) == Some(true),
            opens: said("redirect-page?").and_then(Edn::yes) == Some(true),
            template: template.filter(named).map(str::to_owned),
        }
    }

    /// The name of the page. `named`: what stands in the field for it.
    pub fn goes_to(named: &str, day: Day, settings: &Settings) -> String {
        let Captures { page, today, .. } = &*settings.captures;
        match (named.trim(), page) {
            ("", Some(page)) if !(*today && settings.journals) => page.clone(),
            ("", _) if settings.journals => day.name(settings),
            ("", _) => WITHOUT_JOURNALS.to_owned(),
            (named, _) => named.to_owned(),
        }
    }

    /// What comes before the words of the first block, and behind them. A template that forgets them has them at its end.
    pub fn around(settings: &Settings, now: Moment) -> (String, String) {
        let Some(template) = &settings.captures.template else { return Default::default() };
        let (before, behind) = match template.split_once("{text}") {
            Some((before, behind)) => (before.to_owned(), behind),
            None => (format!("{} ", template.trim_end()), ""),
        };
        let filled = |text: &str| {
            let time = format!("{:02}:{:02}", now.hour, now.minute);
            let text = text.replace("{date}", &now.day.name(settings)).replace("{time}", &time);
            text.replace("{url}", "").replace("{text}", "")
        };
        (filled(&before), filled(behind).trim_end().to_owned())
    }
}
