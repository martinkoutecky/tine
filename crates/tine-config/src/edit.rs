//! The settings edits on `config.edn` text: whether a settings edit may work
//! on this text, the surgical edit itself (unrelated bytes, comments and
//! nested maps are preserved), and whether its output is whole. Each edit
//! returns the new text or refuses (`InvalidData`); the caller does the file
//! I/O. Cost: one EDN read of the text per edited key.

use std::io;
use tine_base::edn::{Edn, Form, Kind};

/// Byte index of `key` among the DIRECT entries of the root map, never inside
/// a nested map, vector, comment or string. Every top-level config setter
/// locates its key here: the depth-blind keyword search returned a nested
/// shadow first and the setter spliced over it (master DUP-3, 4ae2f6f4f).
/// `None` when the key is absent or there is no balanced root map.
pub(crate) fn find_top_level_keyword(s: &str, key: &str) -> Option<usize> {
    let map = read_for_edit(s)??;
    edit_entry(&map, key).map(|(key, _)| key.span.start)
}

/// Config edit spans from the shared reader. Missing final values in a closed
/// map are visible for repair. Blank input is valid without a map.
fn read_for_edit(source: &str) -> Option<Option<Form>> {
    tine_base::edn::read_config_edit(source)
}

/// A settings write must leave a complete EDN map within the config bound.
fn edit_is_complete(source: &str) -> bool {
    tine_base::edn::read(
        source,
        tine_base::edn::MAX_INPUT_BYTES,
        tine_base::edn::Mode::Edn,
    )
    .is_some_and(|form| form.kind == Kind::Map)
}

/// The keyword token and optional value at the effective key in this map.
fn edit_entry<'a>(map: &'a Form, key: &str) -> Option<(&'a Form, Option<&'a Form>)> {
    let key = key.strip_prefix(':').unwrap_or(key);
    (map.kind == Kind::Map).then_some(())?;
    map.children
        .chunks(2)
        .find_map(|pair| (pair[0].keyword() == Some(key)).then(|| (&pair[0], pair.get(1))))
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

/// The one answer to "may a favorites save replace these values": only what
/// [`crate::Config::parse`] reads losslessly, a `:favorites` vector of strings
/// and, when `page` is set, a `:tine/favorites-page` string (each decodable),
/// `nil` or absent. Anything else (`42`, `:C`, `["C"]`, a set, an unpaired
/// surrogate) is refused: the read drops it, so a write would erase text Tine
/// never saw.
pub fn check_favorites_shape(source: &str, page: bool) -> io::Result<()> {
    let root = edit_map(source)?;
    let value = |key| root.as_ref().and_then(|map| edit_entry(map, key)?.1);
    let text = |form: &Form| matches!(form.leaf, Some(Edn::Str(_)));
    let held = |form: Option<&Form>, ok: &dyn Fn(&Form) -> bool| {
        form.is_none_or(|form| matches!(form.leaf, Some(Edn::Nil)) || ok(form))
    };
    let names = |form: &Form| form.kind == Kind::Vector && form.children.iter().all(text);
    if !held(value("favorites"), &names) || page && !held(value("tine/favorites-page"), &text) {
        return Err(refuse(
            "the favorites have a value Tine does not read whole",
        ));
    }
    Ok(())
}

/// The `:favorites` (and, when given, `:tine/favorites-page`) edit, shared by
/// the favorites writer and a page rename's config step. A value shape
/// [`check_favorites_shape`] refuses is refused.
pub fn set_favorites(source: &str, names: &[String], page: Option<&str>) -> io::Result<String> {
    check_favorites_shape(source, page.is_some())?;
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
        .and_then(|root| edit_entry(root, "default-home"))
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
        .and_then(|root| edit_entry(root, "default-templates"));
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
    read_for_edit(source).ok_or_else(|| refuse("the top-level form is not an editable map"))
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
    let Some((token, value)) = edit_entry(map, key) else {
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
    if let Some((token, existing)) = edit_entry(map, key) {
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
    let Some((token, existing)) = edit_entry(&map, key) else {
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
