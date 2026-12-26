//! Reverting a command-line run on one page (CLI slice 3, D-20261019-CL3).
//!
//! A run's agent commits are undone newest first. Each step is a Concord
//! three-way merge with the agent's result as the base, the page as it is now
//! as "mine" and the text before the agent's commit as "theirs":
//!
//! - a row only the agent changed (verdict `TheirsOnly`) takes the old text,
//!   so the agent's edit, insertion or deletion is undone;
//! - a row the user changed since (`MineOnly`) stays as it is;
//! - a row both changed (`BothChanged`), or one the base cannot place, keeps
//!   the user's text and is listed in [`RevertedPage::kept`];
//! - an old block the agent's result has no partner for (Concord pairs only
//!   close texts) is restored only when every block the agent wrote is still
//!   there unchanged. Else the user may have deleted a rewrite of it, so it is
//!   listed as `unclear`, and nothing the run added is removed.
//!
//! The caller saves [`RevertedPage::doc`] through the guarded save once per page.

use std::collections::HashMap;
use std::ptr;

use crate::sync_diff::{self, BasePairs, Diff3Verdict, DiffRow, RowKind};
use tine_base::format::Format;
use tine_index::model::PageDto;
use tine_names::PageId;
use tine_store::Store;
use tine_text::doc::{parse_page, DocBlock, Document};

/// One agent commit's effect on the page: its text before and after.
/// An absent side (the commit created or deleted the file) is empty text.
pub struct RevertStep<'a> {
    pub before: &'a str,
    pub after: &'a str,
}

/// A block the revert left as the user has it, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptBlock {
    /// The block's current first line (or the page properties).
    pub text: String,
    pub reason: KeptReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeptReason {
    /// The agent changed it and the user changed it since.
    ChangedSince,
    /// The merge base could not place the block, or the run added it and an
    /// old block is unclear: the safe choice is to leave the user's page.
    NoBase,
    /// A block from before the agent's commit that the revert did not bring
    /// back: the agent removed or rewrote it beyond recognition, and the
    /// user has since changed or removed a block the agent wrote, so the
    /// revert cannot tell whether the user meant it gone. `text` is the old
    /// block's first line.
    Unclear,
}

impl KeptReason {
    pub fn code(self) -> &'static str {
        match self {
            Self::ChangedSince => "changed-since",
            Self::NoBase => "no-base",
            Self::Unclear => "unclear",
        }
    }
}

pub struct RevertedPage {
    pub doc: PageDto,
    /// True when the revert changes the page at all.
    pub changed: bool,
    pub kept: Vec<KeptBlock>,
}

/// Undo `steps` (newest first) on the page whose current text is `current`.
/// `Err` is a merge the Concord rules refuse; the caller reports it and
/// writes nothing for this page.
pub fn revert_page(
    store: &Store,
    page: &PageId,
    current: &str,
    steps: &[RevertStep<'_>],
) -> Result<RevertedPage, sync_diff::MergeRefused> {
    let fmt = Format::from_path(page.as_str().as_ref());
    let (doc, changed, kept) = revert_doc(current, steps, fmt)?;
    Ok(RevertedPage {
        doc: store.host_seam().page_dto_for_document(page, doc),
        changed,
        kept,
    })
}

/// [`revert_page`] on documents: the merged page, whether it differs from
/// `current`, and the blocks kept as the user has them.
pub(crate) fn revert_doc(
    current: &str,
    steps: &[RevertStep<'_>],
    fmt: Format,
) -> Result<(Document, bool, Vec<KeptBlock>), sync_diff::MergeRefused> {
    let (start, _) = parse_page(fmt, current, false);
    let mut doc = start.clone();
    let mut kept = Vec::new();
    for step in steps {
        let (base, _) = parse_page(fmt, step.after, false);
        let (theirs, _) = parse_page(fmt, step.before, false);
        let diff = sync_diff::diff3_docs(&base, &doc, &theirs, None);
        let partners = Partners::new(&base, &doc, &theirs);
        let (mut decisions, mut added, mark) = (HashMap::new(), Vec::new(), kept.len());
        decide(
            &diff.rows,
            &doc.roots,
            &theirs.roots,
            &partners,
            &mut decisions,
            &mut kept,
            &mut added,
        );
        // With an old block unclear, what the run added in its place stays.
        if kept[mark..].iter().any(|k| k.reason == KeptReason::Unclear) {
            for row in added {
                decisions.insert(row.id.clone(), "mine".into());
                kept.push(kept_row(row, KeptReason::NoBase));
            }
        }
        let roots = sync_diff::merge_blocks3(
            Some(&base.roots),
            &doc.roots,
            &theirs.roots,
            None,
            &decisions,
        )?;
        let pre_block = revert_pre(&base, &doc, &theirs, &mut kept);
        doc = Document {
            pre_block,
            roots,
            org: fmt == Format::Org,
        };
    }
    let changed = !same_doc(&start, &doc);
    Ok((doc, changed, kept))
}

/// Which block is which, told by the block itself and never by its id or text,
/// so that equal blocks stay apart. Concord pairs a block across two versions
/// only when the texts are close, so an agent's edit and a later edit by the
/// user can show up as an unpaired old block plus an unpaired current one. To
/// tell "the agent deleted it" from "the agent changed it", each old ("theirs")
/// block is looked up in the base, and that base block in the current page.
struct Partners<'a> {
    /// Old block -> its base (agent's result) block, if the base kept it.
    base_of_old: BasePairs<'a>,
    /// Current block -> the base block it continues.
    base_of_now: BasePairs<'a>,
    /// Those two turned round: base block -> the old, and the current, one.
    old_of_base: BasePairs<'a>,
    now_of_base: BasePairs<'a>,
    /// A block the agent wrote with no old partner is no longer on the page
    /// as the agent left it.
    agent_block_gone: bool,
}

impl<'a> Partners<'a> {
    fn new(base: &'a Document, now: &'a Document, old: &'a Document) -> Self {
        fn turn<'a>(side: &'a [DocBlock], pairs: &BasePairs<'a>, out: &mut BasePairs<'a>) {
            for block in side {
                if let Some(base) = pairs.get(&ptr::from_ref(block)) {
                    out.insert(ptr::from_ref(*base), block);
                }
                turn(&block.children, pairs, out);
            }
        }
        /// A block with an old partner was paired, so its children were too;
        /// one without is the agent's, and stands or falls as a whole.
        fn gone(blocks: &[DocBlock], old: &BasePairs, now: &BasePairs) -> bool {
            blocks.iter().any(|b| match old.get(&ptr::from_ref(b)) {
                Some(_) => gone(&b.children, old, now),
                None => now.get(&ptr::from_ref(b)) != Some(&b),
            })
        }
        let base_of_old = sync_diff::collect_base_pairs(&base.roots, &old.roots);
        let base_of_now = sync_diff::collect_base_pairs(&base.roots, &now.roots);
        let (mut old_of_base, mut now_of_base) = (BasePairs::new(), BasePairs::new());
        turn(&old.roots, &base_of_old, &mut old_of_base);
        turn(&now.roots, &base_of_now, &mut now_of_base);
        Partners {
            agent_block_gone: gone(&base.roots, &old_of_base, &now_of_base),
            base_of_old,
            base_of_now,
            old_of_base,
            now_of_base,
        }
    }

    /// The user changed, since the commit, a block the commit wrote.
    fn user_changed_agent_block(&self, now: &DocBlock) -> bool {
        self.base_of_now
            .get(&ptr::from_ref(now))
            .is_some_and(|&base| self.old_of_base.get(&ptr::from_ref(base)) != Some(&base))
    }
}

/// `now` and `old` are the sibling lists `rows` align: each row takes the next
/// block of every side it shows, since the rows keep both sides in page order.
fn decide<'r>(
    rows: &'r [DiffRow],
    now: &[DocBlock],
    old: &[DocBlock],
    partners: &Partners,
    decisions: &mut HashMap<String, String>,
    kept: &mut Vec<KeptBlock>,
    added: &mut Vec<&'r DiffRow>,
) {
    let (mut now, mut old) = (now.iter(), old.iter());
    for row in rows {
        let now = row.mine.as_ref().and_then(|_| now.next());
        let old = row.theirs.as_ref().and_then(|_| old.next());
        if row.kind != RowKind::Unchanged {
            // Revert's policy is explicit; ordinary omitted choices keep both (L9-03).
            decisions.insert(row.id.clone(), "mine".into());
            match row.verdict {
                Some(Diff3Verdict::TheirsOnly) if row.kind == RowKind::Removed => {
                    // An old block missing from the page now. Restore it if the
                    // agent deleted it, or changed it and the user has left the
                    // agent's version alone; otherwise the user's state wins.
                    match old.and_then(|o| partners.base_of_old.get(&ptr::from_ref(o))) {
                        None if partners.agent_block_gone => {
                            kept.push(kept_row(row, KeptReason::Unclear))
                        }
                        None => {
                            decisions.insert(row.id.clone(), "theirs".into());
                        }
                        Some(&base) => match partners.now_of_base.get(&ptr::from_ref(base)) {
                            Some(&now) if now == base => {
                                decisions.insert(row.id.clone(), "theirs".into());
                            }
                            Some(now) => kept.push(KeptBlock {
                                text: first_line(now.raw()),
                                reason: KeptReason::ChangedSince,
                            }),
                            None => kept.push(kept_row(row, KeptReason::ChangedSince)),
                        },
                    }
                }
                Some(Diff3Verdict::TheirsOnly) => {
                    added.extend((row.kind == RowKind::Added).then_some(row));
                    decisions.insert(row.id.clone(), "theirs".into());
                }
                Some(Diff3Verdict::MineOnly) => {
                    if now.is_some_and(|now| partners.user_changed_agent_block(now)) {
                        kept.push(kept_row(row, KeptReason::ChangedSince));
                    }
                }
                Some(Diff3Verdict::BothChanged) => {
                    kept.push(kept_row(row, KeptReason::ChangedSince))
                }
                None => kept.push(kept_row(row, KeptReason::NoBase)),
            }
        }
        decide(
            &row.children,
            now.map_or(&[], |b| &b.children),
            old.map_or(&[], |b| &b.children),
            partners,
            decisions,
            kept,
            added,
        );
    }
}

fn first_line(text: &str) -> String {
    text.lines().next().unwrap_or("").to_string()
}

fn kept_row(row: &DiffRow, reason: KeptReason) -> KeptBlock {
    let view = row.mine.as_ref().or(row.theirs.as_ref());
    let text = view.map(|v| first_line(&v.text)).unwrap_or_default();
    KeptBlock { text, reason }
}

fn norm_pre(pre: Option<&str>) -> &str {
    pre.map(str::trim_end).unwrap_or("")
}

/// Page properties follow the same rule as a row, as one unit.
fn revert_pre(
    base: &Document,
    mine: &Document,
    theirs: &Document,
    kept: &mut Vec<KeptBlock>,
) -> Option<String> {
    let (b, m, t) = (
        norm_pre(base.pre_block.as_deref()),
        norm_pre(mine.pre_block.as_deref()),
        norm_pre(theirs.pre_block.as_deref()),
    );
    if b == t || m == t {
        return mine.pre_block.clone();
    }
    if m == b {
        return theirs.pre_block.clone();
    }
    kept.push(KeptBlock {
        text: "page properties".into(),
        reason: KeptReason::ChangedSince,
    });
    mine.pre_block.clone()
}

fn same_doc(a: &Document, b: &Document) -> bool {
    norm_pre(a.pre_block.as_deref()) == norm_pre(b.pre_block.as_deref())
        && sync_diff::diff_blocks(&a.roots, &b.roots)
            .iter()
            .all(|row| row.kind == RowKind::Unchanged)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(doc: &Document) -> Vec<String> {
        fn walk(blocks: &[tine_text::doc::DocBlock], depth: usize, out: &mut Vec<String>) {
            for b in blocks {
                out.push(format!("{}{}", "  ".repeat(depth), b.raw().trim_end()));
                walk(&b.children, depth + 1, out);
            }
        }
        let mut out = Vec::new();
        walk(&doc.roots, 0, &mut out);
        out
    }

    fn revert(current: &str, steps: &[(&str, &str)]) -> (Vec<String>, bool, Vec<KeptBlock>) {
        let steps: Vec<RevertStep<'_>> = steps
            .iter()
            .map(|(before, after)| RevertStep { before, after })
            .collect();
        let (doc, changed, kept) = revert_doc(current, &steps, Format::Md).unwrap();
        (texts(&doc), changed, kept)
    }

    #[test]
    fn an_untouched_agent_edit_is_undone() {
        let before = "- alpha\n- beta\n- gamma\n";
        let after = "- alpha\n- BETA by agent\n- gamma\n";
        let (rows, changed, kept) = revert(after, &[(before, after)]);
        assert_eq!(rows, ["alpha", "beta", "gamma"]);
        assert!(changed);
        assert!(kept.is_empty());
    }

    #[test]
    fn an_agent_insertion_is_removed_and_a_deletion_restored() {
        let before = "- alpha\n- beta\n";
        let after = "- alpha\n- new from agent\n";
        let (rows, _, kept) = revert(after, &[(before, after)]);
        assert_eq!(rows, ["alpha", "beta"]);
        assert!(kept.is_empty());
    }

    #[test]
    fn the_users_later_edits_elsewhere_survive() {
        let before = "- alpha\n- beta\n- gamma\n";
        let after = "- alpha\n- BETA by agent\n- gamma\n";
        let current = "- alpha typed by you\n- BETA by agent\n- gamma\n- added by you\n";
        let (rows, _, kept) = revert(current, &[(before, after)]);
        assert_eq!(
            rows,
            ["alpha typed by you", "beta", "gamma", "added by you"]
        );
        assert!(kept.is_empty());
    }

    #[test]
    fn an_unpaired_block_both_changed_loses_nothing() {
        let before = "- alpha\n- beta\n";
        let after = "- alpha\n- beta, agent\n";
        let current = "- alpha\n- beta, agent, and then you\n";
        let (rows, _, kept) = revert(current, &[(before, after)]);
        // Short texts this far apart are not paired by Concord, so "the agent
        // deleted beta" cannot be told from "the agent rewrote beta and you
        // rewrote that": your text stays, beta is not brought back, and it is
        // listed so nothing disappears silently.
        assert_eq!(rows, ["alpha", "beta, agent, and then you"]);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].text, "beta");
        assert_eq!(kept[0].reason, KeptReason::Unclear);
    }

    #[test]
    fn a_paired_block_both_changed_keeps_only_the_users_text() {
        let before = "- alpha\n- the quick brown fox jumps over the lazy dog\n";
        let after = "- alpha\n- the quick brown fox jumps over the lazy cat\n";
        let current = "- alpha\n- the quick brown fox leaps over the lazy cat\n";
        let (rows, changed, kept) = revert(current, &[(before, after)]);
        assert_eq!(
            rows,
            ["alpha", "the quick brown fox leaps over the lazy cat"]
        );
        assert!(!changed);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].text, "the quick brown fox leaps over the lazy cat");
    }

    #[test]
    fn an_unpaired_agent_rewrite_is_undone() {
        let before = "- alpha\n- short\n";
        let after = "- alpha\n- an entirely different sentence by the agent\n";
        let (rows, _, kept) = revert(after, &[(before, after)]);
        assert_eq!(rows, ["alpha", "short"]);
        assert!(kept.is_empty());
    }

    #[test]
    fn a_block_the_user_deleted_since_is_not_brought_back() {
        let before = "- alpha\n- beta\n";
        let after = "- alpha\n- beta, agent\n";
        let current = "- alpha\n";
        let (rows, _, kept) = revert(current, &[(before, after)]);
        // Unpaired (see above): the user deleted the agent's version, so the
        // old text is not restored; it is listed instead.
        assert_eq!(rows, ["alpha"]);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].text, "beta");
        assert_eq!(kept[0].reason, KeptReason::Unclear);
    }

    #[test]
    fn a_pure_agent_deletion_is_restored_when_the_users_edits_are_elsewhere() {
        let before = "- alpha\n- beta\n- gamma\n";
        let after = "- alpha\n- gamma\n";
        let current = "- alpha typed by you\n- gamma\n";
        let (rows, _, kept) = revert(current, &[(before, after)]);
        assert_eq!(rows, ["alpha typed by you", "beta", "gamma"]);
        assert!(kept.is_empty());
    }

    #[test]
    fn an_unpaired_rewrite_the_user_edited_is_kept_and_listed() {
        let before = "- alpha\n- short\n";
        let after = "- alpha\n- an entirely different sentence by the agent\n";
        let current = "- alpha\n- you replaced the agent's sentence completely\n";
        let (rows, _, kept) = revert(current, &[(before, after)]);
        assert_eq!(
            rows,
            ["alpha", "you replaced the agent's sentence completely"]
        );
        assert!(kept
            .iter()
            .any(|k| k.text == "short" && k.reason == KeptReason::Unclear));
    }

    /// Two equal old blocks, the agent rewrote the second and the user rewrote
    /// that since. The old second `x` must not be taken for the first,
    /// unchanged one and put back.
    #[test]
    fn equal_old_blocks_each_find_their_own_partner() {
        let before = "- x\n- x\n";
        let after = "- x\n- an entirely different sentence by the agent\n";
        let current = "- x\n- you replaced the agent's sentence completely\n";
        let (rows, _, kept) = revert(current, &[(before, after)]);
        assert_eq!(
            rows,
            ["x", "you replaced the agent's sentence completely"],
            "{kept:?}"
        );
        assert!(
            kept.iter().any(|k| k.text == "x"
                && matches!(k.reason, KeptReason::Unclear | KeptReason::ChangedSince)),
            "{kept:?}"
        );
    }

    /// The user left the agent's rewrite alone, so the old second `x` comes
    /// back.
    #[test]
    fn an_untouched_rewrite_of_an_equal_block_is_undone() {
        let before = "- x\n- x\n";
        let after = "- x\n- an entirely different sentence by the agent\n";
        let (rows, _, kept) = revert(after, &[(before, after)]);
        assert_eq!(rows, ["x", "x"], "{kept:?}");
        assert!(kept.is_empty(), "{kept:?}");
    }

    /// Three equal blocks, the agent rewrote the third, the user rewrote that:
    /// the report must not go missing.
    #[test]
    fn of_three_equal_blocks_the_rewritten_one_is_reported() {
        let before = "- x\n- x\n- x\n";
        let after = "- x\n- x\n- an entirely different sentence by the agent\n";
        let current = "- x\n- x\n- you replaced the agent's sentence completely\n";
        let (rows, _, kept) = revert(current, &[(before, after)]);
        assert_eq!(
            rows,
            ["x", "x", "you replaced the agent's sentence completely"],
            "{kept:?}"
        );
        assert_eq!(kept.len(), 1, "{kept:?}");
    }

    /// A block inside a parent the run did not otherwise change is still where
    /// it was: an untouched rewrite under it is undone, and the user's edit of a
    /// sibling the run never wrote is not reported.
    #[test]
    fn blocks_below_an_unchanged_parent_are_known_too() {
        let before = "- p\n\t- short\n\t- c\n";
        let after = "- p\n\t- an entirely different sentence by the agent\n\t- c\n";
        let (rows, _, kept) = revert(after, &[(before, after)]);
        assert_eq!(rows, ["p", "  short", "  c"], "{kept:?}");
        // (`p` itself is listed because a child of it differs.)
        assert!(kept.iter().all(|k| k.text == "p"), "{kept:?}");

        let before = "- p\n\t- c\n- q\n";
        let after = "- p\n\t- c\n- q by the agent\n";
        let current = "- p\n\t- c typed by you\n- q by the agent\n";
        let (rows, _, kept) = revert(current, &[(before, after)]);
        assert_eq!(rows, ["p", "  c typed by you", "q"], "{kept:?}");
        assert!(kept.iter().all(|k| k.text == "p"), "{kept:?}");
    }

    /// Every way of rewriting one of several equal blocks: the run changes one,
    /// the user leaves, rewrites or deletes what the run wrote.
    #[test]
    fn equal_blocks_are_told_apart_whichever_was_rewritten() {
        const AGENT: &str = "an entirely different sentence by the agent";
        const USER: &str = "you replaced the agent's sentence completely";
        let page = |rows: &[&str]| rows.iter().map(|r| format!("- {r}\n")).collect::<String>();
        for n in 2..=5 {
            for at in 0..n {
                let before = vec!["x"; n];
                let mut after = before.clone();
                after[at] = AGENT;
                let run =
                    |current: &[&str]| revert(&page(current), &[(&page(&before), &page(&after))]);

                let (rows, _, kept) = run(&after);
                assert_eq!(rows, before, "untouched {n}/{at}: {kept:?}");
                assert!(kept.is_empty(), "untouched {n}/{at}: {kept:?}");

                let mut mine = after.clone();
                mine[at] = USER;
                let (rows, _, kept) = run(&mine);
                assert_eq!(rows, mine, "rewritten {n}/{at}: {kept:?}");
                assert_eq!(kept.len(), 1, "rewritten {n}/{at}: {kept:?}");

                mine.remove(at);
                let (rows, _, kept) = run(&mine);
                assert_eq!(rows, mine, "deleted {n}/{at}: {kept:?}");
            }
        }
    }

    /// Where an old block is unclear, nothing the run wrote in its place is
    /// taken away: the user deleted or edited another of the run's blocks.
    #[test]
    fn no_rewrite_leaves_while_an_old_block_is_unclear() {
        const NEW: &str = "a completely different sentence";
        for [first, second] in [["x", "x"], ["x", "y"]] {
            for child in ["", "\t- child\n"] {
                let before = format!("- {first}\n- separator\n- {second}\n{child}");
                let after = format!("- {first}\n- separator\n- {NEW}\n- agent note\n");
                for note in ["", "- you edited that note yourself, at length\n"] {
                    let current = format!("- {first}\n- separator\n- {NEW}\n{note}");
                    let (rows, _, kept) = revert(&current, &[(&before, &after)]);
                    assert_eq!(rows, texts(&parse_page(Format::Md, &current, false).0));
                    let listed = |text: &str| kept.iter().any(|k| k.text == text);
                    assert!(listed(second) && listed(NEW), "{kept:?}");
                }
            }
        }
    }

    /// Random pages of equal and different blocks: the run rewrites some and
    /// adds notes, the user deletes or edits some of those. A rewrite that is
    /// gone from the page has its original back.
    #[test]
    fn no_random_rewrite_leaves_without_its_original() {
        const OLD: [&str; 3] = ["x", "short", "separator"];
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut pick = move |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        let page = |rows: &[String]| rows.iter().map(|r| format!("- {r}\n")).collect::<String>();
        for round in 0..3_000 {
            let before: Vec<String> = (0..1 + pick(5))
                .map(|_| OLD[pick(OLD.len())].into())
                .collect();
            let (mut after, mut current) = (Vec::new(), Vec::new());
            let mut rewrites = Vec::new();
            for (i, old) in before.iter().enumerate() {
                // The run leaves the block (0), leaves it and adds a note (1),
                // rewrites it (2) or deletes it (3).
                let action = pick(4);
                if action < 2 {
                    after.push(old.clone());
                    current.push(old.clone());
                }
                if action == 0 || action == 3 {
                    continue;
                }
                // Far enough apart that nothing pairs by closeness.
                let new = char::from(b'A' + i as u8).to_string().repeat(30);
                if action == 2 {
                    rewrites.push((new.clone(), old.clone()));
                }
                after.push(new.clone());
                // The user leaves it, edits it or deletes it.
                match pick(3) {
                    0 => current.push(new),
                    1 => current.push(format!("{} {new}", "9".repeat(40))),
                    _ => {}
                }
            }
            let (rows, _, kept) = revert(&page(&current), &[(&page(&before), &page(&after))]);
            let count = |rows: &[String], text: &str| rows.iter().filter(|r| *r == text).count();
            for (new, old) in &rewrites {
                if current.contains(new) && !rows.contains(new) {
                    let gone = rewrites
                        .iter()
                        .filter(|(n, o)| o == old && !rows.contains(n));
                    assert!(
                        count(&rows, old) >= count(&current, old) + gone.count(),
                        "round {round}: {before:?} -> {after:?}, now {current:?} -> {rows:?}, {kept:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn with_no_unclear_block_the_runs_untouched_additions_go() {
        let before = "- x\n";
        let after = "- x\n- first note from the run\n- and something else entirely\n";
        let current = "- x\n- and something else entirely\n";
        let (rows, _, kept) = revert(current, &[(before, after)]);
        assert_eq!(rows, ["x"]);
        assert!(kept.is_empty(), "{kept:?}");
    }

    #[test]
    fn steps_apply_newest_first() {
        let v0 = "- alpha\n";
        let v1 = "- alpha\n- one\n";
        let v2 = "- alpha\n- one\n- two\n";
        let (rows, _, kept) = revert(v2, &[(v1, v2), (v0, v1)]);
        assert_eq!(rows, ["alpha"]);
        assert!(kept.is_empty());
    }

    #[test]
    fn a_page_the_run_created_ends_empty() {
        let after = "- made by the agent\n";
        let (rows, changed, _) = revert(after, &[("", after)]);
        assert!(rows.is_empty());
        assert!(changed);
    }

    #[test]
    fn page_properties_follow_the_same_rule() {
        let before = "tags:: a\n\n- x\n";
        let after = "tags:: a, agent\n\n- x\n";
        let steps = [RevertStep { before, after }];
        let (doc, _, kept) = revert_doc(after, &steps, Format::Md).unwrap();
        assert_eq!(
            doc.pre_block.as_deref().map(str::trim_end),
            Some("tags:: a")
        );
        assert!(kept.is_empty());
        let current = "tags:: mine\n\n- x\n";
        let (doc, _, kept) = revert_doc(current, &steps, Format::Md).unwrap();
        assert_eq!(
            doc.pre_block.as_deref().map(str::trim_end),
            Some("tags:: mine")
        );
        assert_eq!(kept.len(), 1);
    }
}
