//! K33 header member union and alias-line release edits.
//! Compares parsed header members by [`PageKey`], keeps survivor tokens in
//! order, appends unseen source tokens in source order, and validates the
//! candidate line by reading it back through the same header reader.

use std::collections::HashSet;

use tine_base::key_fold::{page_key, PageKey};
use tine_text::doc::native::{NativeAlias, NativeDocument};

/// The tag union a merge's helper performs before the merge:
/// `united` replaces the kept page's `tags::` value `survivor`, and the
/// source's `tags::` line (value `source`) is removed.
/// The values are the files' own text, so the window checks the loaded pages
/// still read them before editing (a cheap comparison, no re-read).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TagUnion {
    pub survivor: String,
    pub source: String,
    pub united: String,
}

/// The pure line-level edit that drops one alias from a page's alias header
/// line, validated by read-back before being offered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AliasLineEdit {
    pub key: String,
    pub before: String,
    pub after: Option<String>,
}

#[cfg(test)]
thread_local! {
    /// Header reads, bytes read and members keyed on this thread.
    static READS: std::cell::Cell<[usize; 3]> = const { std::cell::Cell::new([0; 3]) };
}

/// A file's editable member line of one key family, read by [`NativeDocument`]:
/// exactly one line of the family, whose key occurs once, all members with
/// source coordinates, and no other text besides members and commas.
struct EditableMemberLine {
    key: String,
    value: String,
    /// `(PageKey, authored token text)` in source order.
    members: Vec<(PageKey, String)>,
}

fn read_editable_members(
    text: &str,
    org: bool,
    pick: impl Fn(&tine_text::doc::native::NativeLine) -> Option<&NativeAlias>,
) -> Option<EditableMemberLine> {
    let header = NativeDocument::read_with_tags(text, org);
    let mut picked = header
        .lines
        .iter()
        .filter_map(|line| pick(line).map(|members| (line, members)));
    let (line, members) = picked.next()?;
    if picked.next().is_some() || !members.movable {
        return None;
    }
    let key = text[line.key.clone()].to_owned();
    let same_key = header
        .lines
        .iter()
        .filter(|o| o.property.is_some() && text[o.key.clone()].eq_ignore_ascii_case(&key))
        .count();
    if same_key != 1 {
        return None;
    }
    let value = text[line.value.clone()].to_owned();
    // Nothing but the members and their separators: removing or adding a
    // member then loses no other text.
    let mut at = line.value.start;
    for gap in members
        .tokens
        .iter()
        .map(|token| (token.start, token.end))
        .chain([(line.value.end, line.value.end)])
    {
        if gap.0 < at
            || text[at..gap.0]
                .chars()
                .any(|c| c != ',' && !c.is_whitespace())
        {
            return None;
        }
        at = gap.1;
    }
    #[cfg(test)]
    READS.with(|n| {
        let [reads, bytes, keyed] = n.get();
        n.set([reads + 1, bytes + text.len(), keyed + members.names.len()]);
    });
    let members = members
        .names
        .iter()
        .zip(&members.tokens)
        .map(|((name, _), token)| (page_key(name), text[token.clone()].to_owned()))
        .collect();
    Some(EditableMemberLine {
        key,
        value,
        members,
    })
}

/// Whether `value` on a `key` line reads back as exactly `expected` [`PageKey`]s
/// in order. O(value bytes).
fn reads_as(key: &str, value: &str, org: bool, expected: &[PageKey]) -> bool {
    let line = if org {
        format!("#+{key}: {value}\n")
    } else {
        format!("{key}:: {value}\n")
    };
    let is_tags = key.eq_ignore_ascii_case("tags");
    read_editable_members(&line, org, |l| {
        if is_tags {
            l.tags.as_ref()
        } else {
            l.alias.as_ref()
        }
    })
    .is_some_and(|read| read.members.iter().map(|(k, _)| k).eq(expected.iter()))
}

/// K33: unite two pages' `tags::` / `#+tags:` header lines by [`PageKey`].
/// Keeps survivor tokens in order, appends unseen source tokens in source
/// order, and validates read-back. Linear in the tags: O(header bytes).
pub fn merge_members(kept: &str, gone: &str, org: bool) -> Option<TagUnion> {
    let tags = |text: &str| read_editable_members(text, org, |line| line.tags.as_ref());
    let (Some(kept), Some(gone)) = (tags(kept), tags(gone)) else {
        return None;
    };
    let mut keys: Vec<PageKey> = kept.members.iter().map(|(k, _)| k.clone()).collect();
    let mut seen: HashSet<PageKey> = keys.iter().cloned().collect();
    let mut united = kept.value.trim_end().to_owned();
    for (key, token) in &gone.members {
        if !seen.insert(key.clone()) {
            continue;
        }
        keys.push(key.clone());
        if !united.trim().is_empty() {
            united.push_str(", ");
        }
        united.push_str(token);
    }
    reads_as(&kept.key, &united, org, &keys).then(|| TagUnion {
        survivor: kept.value,
        source: gone.value,
        united,
    })
}

/// Drop `alias` from a page's single editable alias header line, validating
/// the remaining members by read-back. O(header bytes).
pub fn release_alias_line(text: &str, org: bool, alias: &str) -> Option<AliasLineEdit> {
    let key = page_key(alias);
    let holds = |members: &&NativeAlias| members.names.iter().any(|(n, _)| page_key(n) == key);
    let line = read_editable_members(text, org, |line| line.alias.as_ref().filter(holds))?;
    let kept: Vec<&(PageKey, String)> = line.members.iter().filter(|(k, _)| *k != key).collect();
    let after = (!kept.is_empty()).then(|| {
        kept.iter()
            .map(|(_, t)| t.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    });
    if let Some(after) = &after {
        let keys: Vec<PageKey> = kept.iter().map(|(k, _)| k.clone()).collect();
        if !reads_as(&line.key, after, org, &keys) {
            return None;
        }
    }
    Some(AliasLineEdit {
        key: line.key,
        before: line.value,
        after,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// PC-1: the union and its line checks are linear in the tags: each input
    /// line and the united line is read once, and each of its members keyed
    /// once. One read's own work is counted in `tine-text`
    /// (`a_header_read_is_linear_in_drawers_and_tags`).
    #[test]
    fn the_tag_union_is_linear_in_the_tags() {
        let n = 16_384;
        let line = |prefix: &str| {
            (0..n)
                .map(|i| format!("{prefix}{i}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let kept = format!("tags:: {}, shared\n\n- kept\n", line("k"));
        let gone = format!("tags:: shared, {}\n\n- gone\n", line("g"));
        READS.with(|n| n.set([0; 3]));
        let united = merge_members(&kept, &gone, false).expect("a union").united;
        assert_eq!(united.matches(", ").count(), 2 * n);
        let united_line = format!("tags:: {united}\n");
        assert_eq!(
            READS.with(|n| n.get()),
            [
                3,
                kept.len() + gone.len() + united_line.len(),
                2 * (n + 1) + (2 * n + 1)
            ],
            "header reads, bytes read, members keyed"
        );
    }

    /// N1 K33: Café (NFC) vs Cafe + U+0301 (NFD) and bracketed slash variants
    /// compare by PageKey in both Markdown and Org, keeping survivor order and
    /// appending unseen source tokens verbatim.
    #[test]
    fn merge_members_compares_by_page_key_for_nfc_nfd_and_bracketed_slashes() {
        // Markdown: NFC vs NFD deduplicates, bracketed slash stays intact.
        let md_kept = "tags:: Café, [[a/b]]\n\n- kept\n";
        let md_gone = "tags:: Cafe\u{0301}, [[A/B]], [[c/d]]\n\n- gone\n";
        let md = merge_members(md_kept, md_gone, false).expect("md union");
        assert_eq!(md.survivor, "Café, [[a/b]]");
        assert_eq!(md.source, "Cafe\u{0301}, [[A/B]], [[c/d]]");
        assert_eq!(md.united, "Café, [[a/b]], [[c/d]]");

        // Org: same PageKey equivalence for #+tags: directives.
        let org_kept = "#+tags: Café, [[a/b]]\n* kept\n";
        let org_gone = "#+tags: Cafe\u{0301}, [[A/B]], [[c/d]]\n* gone\n";
        let org = merge_members(org_kept, org_gone, true).expect("org union");
        assert_eq!(org.survivor, "Café, [[a/b]]");
        assert_eq!(org.source, "Cafe\u{0301}, [[A/B]], [[c/d]]");
        assert_eq!(org.united, "Café, [[a/b]], [[c/d]]");
    }
}
