//! A theme made by others, one file `theme.json` (chapter 17): what of it this device keeps and a window wears. Its colours are Logseq's
//! names with plain colours, so it can say nothing else, above all no address and no rule of CSS; what it leaves out is Tine's own.
use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;

/// The names it may colour; to which of Tine's own each belongs says `ui/public-names.ts`.
const NAMES: [&str; 21] = [
    "--ls-a-chosen-bg",
    "--ls-active-primary-color",
    "--ls-block-bullet-color",
    "--ls-block-highlight-color",
    "--ls-border-color",
    "--ls-guideline-color",
    "--ls-link-text-color",
    "--ls-link-text-hover-color",
    "--ls-page-inline-code-bg-color",
    "--ls-page-inline-code-color",
    "--ls-page-mark-bg-color",
    "--ls-page-mark-color",
    "--ls-primary-background-color",
    "--ls-primary-text-color",
    "--ls-quaternary-background-color",
    "--ls-secondary-background-color",
    "--ls-secondary-text-color",
    "--ls-selection-background-color",
    "--ls-tag-text-color",
    "--ls-tertiary-background-color",
    "--ls-title-text-color",
];
/// More than any has; a larger file is none.
const LARGEST: usize = 1 << 20;

/// As it was written, but for what this Tine doesn't use.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct MadeTheme {
    pub id: String,
    pub name: String,
    pub author: String,
    pub light: BTreeMap<String, String>,
    pub dark: BTreeMap<String, String>,
    /// Letters with feet for the text.
    pub has_serifs: bool,
    /// Days larger, today in the middle, without the calendar sign.
    pub has_large_days: bool,
    /// Under today, how many of its tasks are open and how many in progress.
    #[serde(default)]
    pub has_task_line: bool,
    /// Names of fonts, the best first.
    pub text_font: Option<String>,
    pub title_font: Option<String>,
    pub code_font: Option<String>,
    /// How high a line of the text is, in pixels at the usual size.
    pub line: Option<u16>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum NoTheme {
    /// It is another kind of file, or broken: this is missing or wrong in it.
    NotOne(String),
    /// Made for a Tine that knows more.
    Newer(String),
    /// This is in it, which no theme may have.
    NotAllowed(String),
}

/// What a name has beside it, as far as any of a theme may have it.
#[derive(Clone, Deserialize)]
#[serde(untagged)]
enum Said {
    Text(String),
    Whole(u64),
    Names(Parts),
    Else(IgnoredAny),
}
type Parts = BTreeMap<String, Said>;

impl Said {
    fn text(&self) -> Option<&str> {
        if let Said::Text(text) = self { Some(text) } else { None }
    }
}

/// What `presentation` may say: each name with the word for as it is without one, and the one that asks for something.
const PRESENTATION: [(&str, &str, &str); 3] = [
    ("contentTypography", "default", "editorial-serif"),
    ("journalHeader", "default", "editorial"),
    ("todayTaskSummary", "hidden", "compact"),
];
const MODES: [&str; 2] = ["light", "dark"];
const TYPOGRAPHY: [&str; 4] = ["bodyFont", "monoFont", "titleFont", "blockLineHeight"];

/// What is wrong is said by the name that it has in the file, and the place, or the value there.
pub(crate) fn read(text: &str) -> Result<MadeTheme, NoTheme> {
    if text.len() > LARGEST {
        return Err(NoTheme::NotOne(format!("{} MB", text.len() >> 20)));
    }
    let all: Parts = serde_json::from_str(text).map_err(|e| NoTheme::NotOne(format!("line {}", e.line())))?;
    // by this alone one knows a theme, also one of a later kind
    match all.get("schemaVersion") {
        Some(Said::Whole(1)) => {}
        Some(Said::Whole(other)) => return Err(NoTheme::Newer(format!("schemaVersion {other}"))),
        _ => return Err(NoTheme::NotOne("schemaVersion".into())),
    }
    let text = |name: &str| all.get(name).and_then(Said::text).ok_or_else(|| NoTheme::NotOne(name.into()));
    let version = text("apiVersion")?;
    let Some(version) = ["0.1", "0.2", "0.3"].iter().position(|known| *known == version) else {
        return Err(NoTheme::Newer(format!("apiVersion {version}")));
    };
    let part = |name: &str, since: usize, known: &[&str]| -> Result<Parts, NoTheme> {
        let Some(part) = all.get(name) else { return Ok(Parts::new()) };
        let Said::Names(part) = part else { return Err(NoTheme::NotAllowed(name.into())) };
        if version < since {
            return Err(NoTheme::NotAllowed(name.into()));
        }
        match part.keys().find(|key| !known.contains(&key.as_str())) {
            Some(other) => Err(NoTheme::NotAllowed(format!("{name}: {other}"))),
            None => Ok(part.clone()),
        }
    };
    let modes = part("modes", 0, &MODES)?;
    if modes.is_empty() {
        return Err(NoTheme::NotOne("modes".into()));
    }
    let presentation = part("presentation", 1, &PRESENTATION.map(|(name, ..)| name))?;
    let mut asks = [false; PRESENTATION.len()];
    for (asks, (name, usual, other)) in asks.iter_mut().zip(PRESENTATION) {
        *asks = match presentation.get(name) {
            None => false,
            Some(said) if said.text() == Some(usual) => false,
            Some(said) if said.text() == Some(other) => true,
            Some(said) => return Err(not_allowed(name, said)),
        };
    }
    let [has_serifs, has_large_days, has_task_line] = asks;
    let letters = part("typography", 2, &TYPOGRAPHY)?;
    let line = match letters.get("blockLineHeight") {
        None => None,
        Some(Said::Whole(high)) if (20..=48).contains(high) && high % 2 == 0 => u16::try_from(*high).ok(),
        Some(said) => return Err(not_allowed("blockLineHeight", said)),
    };
    Ok(MadeTheme {
        id: text("id")?.into(),
        name: text("name")?.into(),
        author: text("author").unwrap_or_default().into(),
        light: colours("light", modes.get("light"))?,
        dark: colours("dark", modes.get("dark"))?,
        has_serifs,
        has_large_days,
        has_task_line,
        text_font: fonts("bodyFont", &letters)?,
        title_font: fonts("titleFont", &letters)?,
        code_font: fonts("monoFont", &letters)?,
        line,
    })
}

fn not_allowed(name: &str, said: &Said) -> NoTheme {
    NoTheme::NotAllowed(match said {
        Said::Text(text) => format!("{name}: {text}"),
        Said::Whole(number) => format!("{name}: {number}"),
        Said::Names(_) | Said::Else(_) => name.into(),
    })
}

fn colours(mode: &str, given: Option<&Said>) -> Result<BTreeMap<String, String>, NoTheme> {
    let Some(given) = given else { return Ok(BTreeMap::new()) };
    let mut all = BTreeMap::new();
    let Said::Names(given) = given else { return Err(not_allowed(mode, given)) };
    for (name, said) in given {
        let colour = said.text().filter(|colour| name.starts_with("--ls-") && is_colour(colour));
        let colour = colour.ok_or_else(|| not_allowed(name, said))?;
        if NAMES.contains(&name.as_str()) {
            all.insert(name.clone(), colour.to_owned());
        }
    }
    Ok(all)
}

/// `#…`, `rgb()` or `rgba()`, with nothing but numbers in them.
fn is_colour(written: &str) -> bool {
    if let Some(digits) = written.strip_prefix('#') {
        return [3, 4, 6, 8].contains(&digits.len()) && digits.chars().all(|c| c.is_ascii_hexdigit());
    }
    let inner =
        written.strip_prefix("rgba(").or_else(|| written.strip_prefix("rgb(")).and_then(|w| w.strip_suffix(')'));
    inner.is_some_and(|inner| {
        let parts = inner.split([',', '/', ' ']).filter(|part| !part.is_empty());
        let numbers = parts
            .clone()
            .filter(|part| part.strip_suffix('%').unwrap_or(part).parse::<f64>().is_ok_and(f64::is_finite));
        (3..=4).contains(&numbers.count()) && parts.count() <= 4
    })
}

/// Names alone: no sign by which a style sheet would go on.
fn fonts(name: &str, letters: &Parts) -> Result<Option<String>, NoTheme> {
    let is_name = |c: char| c.is_alphanumeric() || " -_.,'\"".contains(c);
    let Some(said) = letters.get(name) else { return Ok(None) };
    let names = said.text().filter(|all| all.chars().all(is_name) && all.chars().any(char::is_alphanumeric));
    names.map(|names| Some(names.to_owned())).ok_or_else(|| not_allowed(name, said))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(version: &str, more: &str) -> Result<MadeTheme, NoTheme> {
        read(&format!(
            r##"{{"schemaVersion": 1, "id": "a.b", "name": "B", "apiVersion": "{version}", "license": "MIT", "modes": {{"light": {{"--ls-border-color": "#abc", "--ls-tag-text-color": "rgba(1, 2, 3, .5)"}}}}{more}}}"##
        ))
    }

    #[test]
    fn what_it_says_is_kept_as_written() {
        let theme = with("0.1", "").unwrap();
        assert_eq!((&*theme.id, &*theme.name), ("a.b", "B"));
        assert_eq!(theme.light["--ls-tag-text-color"], "rgba(1, 2, 3, .5)");
        assert!(theme.dark.is_empty(), "the other mode is Tine's");
        let theme = with("0.3", r#", "presentation": {"journalHeader": "editorial", "todayTaskSummary": "compact"}, "typography": {"bodyFont": "Iowan Old Style, serif", "blockLineHeight": 28}"#).unwrap();
        assert!(theme.has_large_days && theme.has_task_line && !theme.has_serifs);
        assert_eq!((theme.text_font.as_deref(), theme.line), (Some("Iowan Old Style, serif"), Some(28)));
    }

    #[test]
    fn what_no_theme_may_have() {
        for (version, more, named) in [
            ("0.1", r#", "presentation": {}"#, "presentation"),
            ("0.2", r#", "typography": {}"#, "typography"),
            ("0.2", r#", "presentation": {"journalHeader": "huge"}"#, "journalHeader: huge"),
            ("0.2", r#", "presentation": {"journalHeader": 1}"#, "journalHeader: 1"),
            ("0.3", r#", "presentation": {"css": "a {}"}"#, "presentation: css"),
            ("0.3", r#", "typography": {"bodyFont": "url(https://a.b/c)"}"#, "bodyFont: url(https://a.b/c)"),
            ("0.3", r#", "typography": {"monoFont": "a; } b { c: d"}"#, "monoFont: a; } b { c: d"),
            ("0.3", r#", "typography": {"blockLineHeight": 21}"#, "blockLineHeight: 21"),
        ] {
            let refused = with(version, more);
            assert!(matches!(&refused, Err(NoTheme::NotAllowed(why)) if why.contains(named)), "{refused:?}");
        }
        assert_eq!(with("0.9", ""), Err(NoTheme::Newer("apiVersion 0.9".into())));
        assert_eq!(read("{}"), Err(NoTheme::NotOne("schemaVersion".into())));
        assert_eq!(read("{\n\"a\": }"), Err(NoTheme::NotOne("line 2".into())));
        for colour in
            ["url(https://a)", "var(--x)", "red", "#12", "rgb(1, 2)", "rgb(1, 2, 3); x", "rgb(calc(1), 2, 3)", ""]
        {
            assert!(!is_colour(colour), "{colour}");
        }
        for colour in ["#fff", "#12345678", "rgb(1,2,3)", "rgba(1, 2, 3, 0.5)", "rgb(10% 20% 30% / 50%)"] {
            assert!(is_colour(colour), "{colour}");
        }
    }
}
