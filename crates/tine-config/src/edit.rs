//! The settings edits on `config.edn` text: whether a settings edit may work
//! on this text, the surgical edit itself (unrelated bytes, comments and
//! nested maps are preserved), and whether its output is whole. Each edit
//! returns the new text or refuses (`InvalidData`); the caller does the file
//! I/O. Cost: one EDN read of the text per edited key.

use std::io;
use tine_base::edn::{Form, Kind};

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

/// `:favorites` and `:tine/favorites-page` as values: what a save sends, or
/// what the window believes the file holds. `page: None` leaves the pointer
/// unwritten and unchecked.
#[derive(Debug, Clone, Copy)]
pub struct Favorites<'a> {
    pub names: &'a [String],
    pub page: Option<&'a str>,
}

/// What a favorites save does to the text.
#[derive(Debug, PartialEq, Eq)]
pub enum FavoritesEdit {
    /// The new text.
    Write(String),
    /// The file already holds the sent values: nothing to write.
    Unchanged,
    /// The file no longer holds the expected values: not written; these are
    /// the file's.
    Changed {
        names: Vec<String>,
        page: Option<String>,
    },
}

/// What `:favorites` and `:tine/favorites-page` denote, from their value
/// forms: the strings of a vector, and a pointer that is not blank. The one
/// reading [`crate::Config::parse`] publishes and a favorites save compares.
pub(crate) fn favorites_of(
    names: Option<&Form>,
    page: Option<&Form>,
) -> (Vec<String>, Option<String>) {
    let page = page.and_then(|form| match form.leaf.as_ref()? {
        tine_base::edn::Edn::Str(page) if !page.trim().is_empty() => Some(page.clone()),
        _ => None,
    });
    (tine_base::edn::strings_in_vector(names), page)
}

/// The favorites save, shared by the favorites writer and a page rename's
/// config step. In order: a root the edit cannot read is refused; a file that
/// already holds `sent` is `Unchanged`; a written value whose text is not what
/// Tine writes for what it denotes (anything but absent, `nil`, or quoted
/// strings separated by whitespace and commas) is refused (`InvalidData`), so
/// a write never drops text it cannot read back; a file that does not hold
/// `expected` (or no `expected`) is `Changed`; else the new text. The pointer
/// is compared and checked only when `sent.page` is given. Cost: one EDN read
/// of the text, one more when the pointer is written.
pub fn set_favorites(
    source: &str,
    sent: Favorites,
    expected: Option<Favorites>,
) -> io::Result<FavoritesEdit> {
    let root = edit_map(source)?;
    let value = |key| root.as_ref().and_then(|map| edit_entry(map, key)?.1);
    let (names_form, page_form) = (value("favorites"), value("tine/favorites-page"));
    let (names, page) = favorites_of(names_form, page_form);
    let holds = |values: &Favorites| {
        values.names == names && (sent.page.is_none() || values.page == page.as_deref())
    };
    if holds(&sent) {
        return Ok(FavoritesEdit::Unchanged);
    }
    let pointer = page.as_deref().map(edn_string);
    if !written_as(source, names_form, &names)
        || (sent.page.is_some() && !page_form.is_none_or(|form| text_is(source, form, pointer)))
    {
        return Err(refuse(
            "the favorites hold text Tine cannot write back unchanged",
        ));
    }
    if !expected.is_some_and(|expected| holds(&expected)) {
        return Ok(FavoritesEdit::Changed { names, page });
    }
    let mut content = source.to_string();
    let mut root = root;
    if let Some(page) = sent.page {
        set_top_level_in(
            &mut content,
            root,
            "tine/favorites-page",
            &edn_string(page),
            false,
        )?;
        root = edit_map(&content)?;
    }
    let names: Vec<String> = sent.names.iter().map(|n| edn_string(n)).collect();
    let names = format!("[{}]", names.join(" "));
    set_top_level_in(&mut content, root, "favorites", &names, false)?;
    Ok(FavoritesEdit::Write(content))
}

/// Whether a value's authored text is `nil` or `text`.
fn text_is(source: &str, form: &Form, text: Option<String>) -> bool {
    let authored = &source[form.authored_span()];
    authored == "nil" || text.is_some_and(|text| authored == text)
}

/// Whether `:favorites`' text is what Tine writes for `names`: absent, `nil`,
/// or a plain vector of exactly the quoted names with only whitespace and
/// commas between them.
fn written_as(source: &str, form: Option<&Form>, names: &[String]) -> bool {
    let Some(form) = form else { return true };
    if text_is(source, form, None) {
        return true;
    }
    let gap = |range: std::ops::Range<usize>| {
        source[range]
            .chars()
            .all(|c| matches!(c, ' ' | '\t' | '\n' | '\r' | ','))
    };
    let mut at = form.span.start + 1;
    form.kind == Kind::Vector
        && form.authored_span().start == form.span.start
        && form.children.len() == names.len()
        && form.children.iter().zip(names).all(|(child, name)| {
            let ok = gap(at..child.authored_span().start)
                && source[child.authored_span()] == edn_string(name);
            at = child.span.end;
            ok
        })
        && gap(at..form.span.end - 1)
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
    let map = edit_map(content)?;
    set_top_level_in(content, map, key, value, scalar)
}

/// [`set_top_level`] on `content`'s root as already read.
fn set_top_level_in(
    content: &mut String,
    map: Option<Form>,
    key: &str,
    value: &str,
    scalar: bool,
) -> io::Result<()> {
    let key = key.trim_start_matches(':');
    let Some(map) = map else {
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

#[cfg(test)]
#[path = "favorites_tests.rs"]
mod favorites_tests;
