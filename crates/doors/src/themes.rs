//! A theme made by others, one file `theme.json` (chapter 17): what of it this device keeps and a window wears. Its colours are Logseq's
//! names with plain colours, so it can say nothing else, above all no address and no rule of CSS; what it leaves out is Tine's own.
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

/// By this alone one knows a theme, also one of a later kind.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Kind {
    schema_version: u32,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Head {
    api_version: String,
    id: String,
    name: String,
}
#[derive(Deserialize)]
struct Body {
    #[serde(default)]
    author: String,
    modes: Modes,
    presentation: Option<Presentation>,
    typography: Option<Typography>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Modes {
    light: Option<BTreeMap<String, String>>,
    dark: Option<BTreeMap<String, String>>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Presentation {
    #[serde(default)]
    content_typography: Letters,
    #[serde(default)]
    journal_header: Days,
    /// Not built: questions/Q-THEME-TASKS.md.
    #[serde(default, rename = "todayTaskSummary")]
    _today_task_summary: Tasks,
}
#[derive(Default, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Letters {
    #[default]
    Default,
    EditorialSerif,
}
#[derive(Default, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Days {
    #[default]
    Default,
    Editorial,
}
#[derive(Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Tasks {
    #[default]
    Hidden,
    Compact,
}
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Typography {
    body_font: Option<String>,
    mono_font: Option<String>,
    title_font: Option<String>,
    block_line_height: Option<u16>,
}

pub(crate) fn read(text: &str) -> Result<MadeTheme, NoTheme> {
    if text.len() > LARGEST {
        return Err(NoTheme::NotOne(format!("{} MB", text.len() >> 20)));
    }
    let not_one = |e: serde_json::Error| NoTheme::NotOne(e.to_string());
    let Kind { schema_version } = serde_json::from_str(text).map_err(not_one)?;
    if schema_version != 1 {
        return Err(NoTheme::Newer(format!("schemaVersion {schema_version}")));
    }
    let head: Head = serde_json::from_str(text).map_err(not_one)?;
    let Some(version) = ["0.1", "0.2", "0.3"].iter().position(|known| *known == head.api_version) else {
        return Err(NoTheme::Newer(format!("apiVersion {}", head.api_version)));
    };
    let body: Body = serde_json::from_str(text).map_err(|e| NoTheme::NotAllowed(e.to_string()))?;
    if body.modes.light.is_none() && body.modes.dark.is_none() {
        return Err(NoTheme::NotOne("modes".into()));
    }
    for (is_there, since, name) in
        [(body.presentation.is_some(), 1, "presentation"), (body.typography.is_some(), 2, "typography")]
    {
        if is_there && version < since {
            return Err(NoTheme::NotAllowed(name.into()));
        }
    }
    let letters = body.typography.unwrap_or_default();
    let line = letters.block_line_height;
    if let Some(high) = line.filter(|high| !(20..=48).contains(high) || high % 2 == 1) {
        return Err(NoTheme::NotAllowed(format!("blockLineHeight: {high}")));
    }
    Ok(MadeTheme {
        id: head.id,
        name: head.name,
        author: body.author,
        light: colours(body.modes.light)?,
        dark: colours(body.modes.dark)?,
        has_serifs: body.presentation.as_ref().is_some_and(|p| p.content_typography == Letters::EditorialSerif),
        has_large_days: body.presentation.as_ref().is_some_and(|p| p.journal_header == Days::Editorial),
        text_font: fonts("bodyFont", letters.body_font)?,
        title_font: fonts("titleFont", letters.title_font)?,
        code_font: fonts("monoFont", letters.mono_font)?,
        line,
    })
}

fn colours(given: Option<BTreeMap<String, String>>) -> Result<BTreeMap<String, String>, NoTheme> {
    let given = given.unwrap_or_default();
    if let Some((name, colour)) = given.iter().find(|(name, colour)| !name.starts_with("--ls-") || !is_colour(colour)) {
        return Err(NoTheme::NotAllowed(format!("{name}: {colour}")));
    }
    Ok(given.into_iter().filter(|(name, _)| NAMES.contains(&name.as_str())).collect())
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
fn fonts(name: &str, given: Option<String>) -> Result<Option<String>, NoTheme> {
    let is_name = |c: char| c.is_alphanumeric() || " -_.,'\"".contains(c);
    match given {
        Some(names) if !names.chars().all(is_name) || !names.chars().any(char::is_alphanumeric) => {
            Err(NoTheme::NotAllowed(format!("{name}: {names}")))
        }
        other => Ok(other),
    }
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
        assert!(theme.has_large_days && !theme.has_serifs);
        assert_eq!((theme.text_font.as_deref(), theme.line), (Some("Iowan Old Style, serif"), Some(28)));
    }

    #[test]
    fn what_no_theme_may_have() {
        for (version, more, named) in [
            ("0.1", r#", "presentation": {}"#, "presentation"),
            ("0.2", r#", "typography": {}"#, "typography"),
            ("0.2", r#", "presentation": {"journalHeader": "huge"}"#, "huge"),
            ("0.3", r#", "presentation": {"css": "a {}"}"#, "css"),
            ("0.3", r#", "typography": {"bodyFont": "url(https://a.b/c)"}"#, "bodyFont: url(https://a.b/c)"),
            ("0.3", r#", "typography": {"monoFont": "a; } b { c: d"}"#, "monoFont: a; } b { c: d"),
            ("0.3", r#", "typography": {"blockLineHeight": 21}"#, "blockLineHeight: 21"),
        ] {
            let refused = with(version, more);
            assert!(matches!(&refused, Err(NoTheme::NotAllowed(why)) if why.contains(named)), "{refused:?}");
        }
        assert_eq!(with("0.9", ""), Err(NoTheme::Newer("apiVersion 0.9".into())));
        assert!(matches!(read("{}"), Err(NoTheme::NotOne(_))));
        assert!(matches!(read("no"), Err(NoTheme::NotOne(_))));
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
