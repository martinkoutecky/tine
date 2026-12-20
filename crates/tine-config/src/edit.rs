//! The settings edits on `config.edn` text: whether a settings edit may work
//! on this text, the surgical edit itself (unrelated bytes, comments and
//! nested maps are preserved), and whether its output is whole. Each edit
//! returns the new text or refuses (`InvalidData`); the caller does the file
//! I/O. Cost: one EDN read of the text per edited key.

use std::io;
use tine_base::edn::{read_config_edit, Form, Kind};

/// A settings write must leave a complete EDN map within the config bound.
fn edit_is_complete(source: &str) -> bool {
    tine_base::edn::read(
        source,
        tine_base::edn::MAX_INPUT_BYTES,
        tine_base::edn::Mode::Edn,
    )
    .is_some_and(|form| form.kind == Kind::Map)
}

/// The keyword token and optional value at the effective key among a map's
/// (key, value) pairs: an edited map's ([`pairs`]), or the live read's
/// recovered root entries (`Settings`). The one config-key lookup.
pub(crate) fn edit_entry<'a>(
    mut pairs: impl Iterator<Item = (&'a Form, Option<&'a Form>)>,
    key: &str,
) -> Option<(&'a Form, Option<&'a Form>)> {
    let key = key.strip_prefix(':').unwrap_or(key);
    pairs.find(|(name, _)| name.keyword() == Some(key))
}

/// A map form's (key, value) pairs (the caller has checked it is a map).
pub(crate) fn pairs(map: &Form) -> impl Iterator<Item = (&Form, Option<&Form>)> {
    map.children.chunks(2).map(|pair| (&pair[0], pair.get(1)))
}

/// The range of a value whose replacement preserves authored trivia.
fn editable_value(form: &Form) -> Option<std::ops::Range<usize>> {
    (!form.protected_trivia).then(|| form.span.clone())
}

/// Refusal (external-editor race / sync delivery): a config.edn whose first
/// form is not a balanced map (truncated mid-delivery, half-saved by an
/// editor, not a map at all) is never rewritten by a settings change, and no
/// edit may produce one. A blank or comment-only file is not malformed.
/// Contract: docs/contracts/config-live-reload.md, refusal table.
pub fn check_root(text: &str) -> io::Result<()> {
    if !edit_is_complete(text) {
        return Err(refuse("the top-level form is not a balanced map"));
    }
    Ok(())
}

/// Set the top-level `key` to the scalar `value` (EDN text), replacing a
/// string or keyword value, or inserting the key. Refuses another value shape.
pub fn set_scalar(source: &str, key: &str, value: &str) -> io::Result<String> {
    let mut content = source.to_string();
    set_top_level(&mut content, key, value, true)?;
    Ok(content)
}

/// The `:favorites` (and, when given, `:tine/favorites-page`) edit, shared by
/// the favorites writer and a page rename's config step. The value is replaced
/// whatever its shape (vector, `nil`, …).
pub fn set_favorites(source: &str, names: &[String], page: Option<&str>) -> io::Result<String> {
    let mut content = source.to_string();
    if let Some(page) = page {
        set_top_level(
            &mut content,
            "tine/favorites-page",
            &edn_string(page),
            false,
        )?;
    }
    let names: Vec<String> = names.iter().map(|n| edn_string(n)).collect();
    set_top_level(
        &mut content,
        "favorites",
        &format!("[{}]", names.join(" ")),
        false,
    )?;
    Ok(content)
}

/// The `:default-home {:page …}` edit, shared by the Settings picker and a
/// page rename (OG `rename-page-aux` moves the home page with its page):
/// `None` clears the page. Sibling entries (including `:sidebar`) are kept.
/// Refuses a non-map `:default-home`.
pub fn set_default_home(source: &str, name: Option<&str>) -> io::Result<String> {
    let mut content = source.to_owned();
    let name = name.map(str::trim).filter(|name| !name.is_empty());
    let root = edit_map(source)?;
    let home = root
        .as_ref()
        .and_then(|root| edit_entry(pairs(root), "default-home"))
        .map(|(_, value)| {
            value
                .filter(|form| form.kind == Kind::Map)
                .ok_or_else(|| refuse(":default-home requires a map"))
        })
        .transpose()?;
    match (home, name) {
        (None, Some(name)) => {
            let value = format!("{{:page {}}}", edn_string(name));
            if let Some(root) = root {
                insert_key(&mut content, &root, "default-home", &value, true);
            } else {
                set_top_level(&mut content, "default-home", &value, false)?;
            }
        }
        (Some(map), Some(name)) => set_nested(&mut content, map, "page", &edn_string(name))?,
        (Some(map), None) => remove_entry(&mut content, map, "page")?,
        (None, None) => {}
    }
    Ok(content)
}

/// The `:default-templates {:journals "Name"}` edit: `Some` sets or replaces
/// the `:journals` entry, `None` removes it. Other keys of
/// `:default-templates` are kept. A non-map `:default-templates` value
/// (`nil`) is replaced by a map on `Some` and left alone on `None`.
pub fn set_default_journal_template(source: &str, name: Option<&str>) -> io::Result<String> {
    let mut content = source.to_owned();
    let root = edit_map(source)?;
    let existing = root
        .as_ref()
        .and_then(|root| edit_entry(pairs(root), "default-templates"));
    let map = existing.and_then(|(_, form)| form.filter(|form| form.kind == Kind::Map));
    match (map, name) {
        (Some(map), Some(name)) => set_nested(&mut content, map, "journals", &edn_string(name))?,
        (Some(map), None) => remove_entry(&mut content, map, "journals")?,
        (None, Some(name)) => {
            let value = format!("{{:journals {}}}", edn_string(name));
            match (root.as_ref(), existing) {
                (_, Some((key, old))) => replace_entry_value(&mut content, key, old, &value, true)?,
                (Some(root), None) => {
                    insert_key(&mut content, root, "default-templates", &value, true)
                }
                (None, None) => set_top_level(&mut content, "default-templates", &value, false)?,
            }
        }
        (None, None) => {}
    }
    Ok(content)
}

fn edit_map(source: &str) -> io::Result<Option<Form>> {
    read_config_edit(source).ok_or_else(|| refuse("the top-level form is not an editable map"))
}

fn map_open(source: &str, map: &Form) -> usize {
    map.span.start + source[map.span.clone()].find('{').unwrap()
}

fn insert_key(content: &mut String, map: &Form, key: &str, value: &str, top_level: bool) {
    let open = map_open(content, map);
    let key = if content.as_bytes()[map.span.start] == b'#' && !key.contains('/') {
        format!(":_/{key}")
    } else {
        format!(":{key}")
    };
    let text = if top_level {
        format!("\n {key} {value}\n")
    } else {
        let space = if content[open + 1..map.span.end - 1].trim().is_empty() {
            ""
        } else {
            " "
        };
        format!("{key} {value}{space}")
    };
    content.insert_str(open + 1, &text);
}

fn remove_entry(content: &mut String, map: &Form, key: &str) -> io::Result<()> {
    let Some((token, value)) = edit_entry(pairs(map), key) else {
        return Ok(());
    };
    if let Some(value) = value {
        let span =
            editable_value(value).ok_or_else(|| refuse("the setting contains authored trivia"))?;
        content.replace_range(span, "");
    }
    content.replace_range(token.span.clone(), "");
    Ok(())
}

fn set_nested(content: &mut String, map: &Form, key: &str, value: &str) -> io::Result<()> {
    if let Some((token, existing)) = edit_entry(pairs(map), key) {
        replace_entry_value(content, token, existing, value, false)
    } else {
        insert_key(content, map, key, value, false);
        Ok(())
    }
}

fn edn_string(value: &str) -> String {
    tine_base::edn::quote(value)
}

fn refuse(what: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("config.edn: {what}; not editing it"),
    )
}

fn replace_entry_value(
    content: &mut String,
    token: &Form,
    existing: Option<&Form>,
    value: &str,
    compact_gap: bool,
) -> io::Result<()> {
    let end = token.span.end;
    if let Some(existing) = existing {
        let span = editable_value(existing)
            .ok_or_else(|| refuse("the setting contains authored trivia"))?;
        if compact_gap && content[end..span.start].chars().all(char::is_whitespace) {
            content.replace_range(end..span.end, &format!(" {value}"));
        } else {
            content.replace_range(span, value);
        }
    } else {
        content.insert_str(end, &format!(" {value}"));
    }
    Ok(())
}

fn set_top_level(content: &mut String, key: &str, value: &str, scalar: bool) -> io::Result<()> {
    let key = key.trim_start_matches(':');
    let Some(map) = edit_map(content)? else {
        if !content.is_empty() && !content.ends_with('\n') {
            content.push('\n');
        }
        content.push_str(&format!("{{:{key} {value}}}\n"));
        return Ok(());
    };
    let Some((token, existing)) = edit_entry(pairs(&map), key) else {
        insert_key(content, &map, key, value, true);
        return Ok(());
    };
    let supported = |kind| {
        matches!(kind, Kind::String | Kind::Atom)
            || !scalar && matches!(kind, Kind::Vector | Kind::Map | Kind::Set)
    };
    if existing.is_some_and(|form| !supported(form.kind)) {
        return Err(refuse(&format!(
            ":{key} has a value shape Tine does not edit"
        )));
    }
    replace_entry_value(content, token, existing, value, !scalar)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Config;

    fn find_top_level_keyword(source: &str, key: &str) -> Option<usize> {
        let map = edit_map(source).ok()??;
        edit_entry(pairs(&map), key).map(|(key, _)| key.span.start)
    }

    fn at(body: &str, key: &str) -> Option<usize> {
        find_top_level_keyword(&format!("{{{body}}}"), key).map(|at| at - 1)
    }

    /// C5 L01-S1: a keyword VALUE spelling the key is not the key, in every
    /// shape a value (and so a key) can take.
    #[test]
    fn a_key_is_found_only_at_a_key_position() {
        assert_eq!(at(":a :k 1", ":k"), None, "value of :a");
        assert_eq!(at(":a :k :k 2", ":k"), Some(6), "key after the value");
        assert_eq!(at(":a [1 2] :k 1", ":k"), Some(9));
        assert_eq!(at(":a {:x :k} :b #{:k} :c (:k) :d \"k\"", ":k"), None);
        assert_eq!(
            at(":a #inst \"2020\" :k 1", ":k"),
            Some(16),
            "a tag and its value are one form"
        );
        assert_eq!(
            at(":a 1 #_ :x :k 1", ":k"),
            Some(11),
            "a discarded form is not an entry"
        );
        assert_eq!(
            at(":a #_ :k :k 1", ":k"),
            None,
            "the discarded :k is not the value"
        );
        assert_eq!(at("\"a\" :k :k 1", ":k"), Some(7), "string key");
        assert_eq!(
            at(":k", ":k"),
            Some(0),
            "a bare key without a value is still the key"
        );
        assert_eq!(at(":kk 1 :k 2", ":k"), Some(6), "token boundary");
        assert_eq!(at(":a 1 ; :k 2\n :b 3", ":k"), None, "comment");
        assert_eq!(
            at(":shadow {:k {:x 1}} :k 2", ":k"),
            Some(20),
            "a nested map's key is not the top-level key"
        );
    }

    /// I-22: every scanner indexes bytes, and a non-ASCII character anywhere in
    /// config.edn (outside strings and comments too) must never panic a reader.
    #[test]
    fn non_ascii_anywhere_never_panics_the_scanners() {
        let base = r#"{:journals-directory "j" :pages-directory "p" :hidden ["a"]
 :preferred-workflow :todo :shortcuts {:a "b" :c false} :start-of-week 2
 :block-hidden-properties #{:x} :default-templates {:journals "T"}
 :default-home {:page "H"} :favorites ["F"] :logbook/settings {:with-second-support? false}
 :macros {"m" "v"} :ui/show-brackets? false :file/name-format :triple-lowbar}"#;
        let keys = [
            ":journals-directory",
            ":hidden",
            ":favorites",
            ":ui/show-brackets?",
        ];
        for insert in ["é", "日本", "🙂"] {
            for at in (0..=base.len()).filter(|at| base.is_char_boundary(*at)) {
                let edn = format!("{}{insert}{}", &base[..at], &base[at..]);
                let _ = Config::parse(&edn);
                for key in keys {
                    let _ = find_top_level_keyword(&edn, key);
                }
            }
        }
    }
}
