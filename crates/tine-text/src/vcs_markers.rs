//! Format-aware VCS conflict marker detection for graph text.

use tine_base::format::Format;

/// Distinct VCS merge-conflict marker kinds present in `content`, in order of
/// first appearance — empty when the file is not merge-conflicted.
///
/// Recognizes the column-0 markers git writes (`<<<<<<< ours`, diff3
/// `||||||| base`, `=======`, `>>>>>>> theirs`) and Fossil's verbose variants
/// (`<<<<<<< BEGIN MERGE CONFLICT: …`, `####### SUGGESTED CONFLICT RESOLUTION
/// follows …`, `||||||| COMMON ANCESTOR content follows …`, `======= MERGED IN
/// content follows …`, `>>>>>>> END MERGE CONFLICT …` — the `mergeMarker` table
/// in fossil's `src/merge3.c`). Both tools write markers at column 0 only, so
/// indented lines never count.
///
/// Two guards keep a page that merely DOCUMENTS merge conflicts from being
/// flagged:
/// - lsdoc literal regions in the actual file format (Markdown fences, Org
///   source/example/export blocks and other opaque syntax) are ignored;
/// - the file counts as conflicted only if an anchor line (`<<<<<<< ` or
///   `>>>>>>> `) is present — a lone `=======` (e.g. a setext-style divider)
///   never quarantines a page.
pub fn vcs_conflict_markers(content: &str, format: Format) -> Vec<&'static str> {
    if !has_vcs_anchor(content.as_bytes()) {
        return Vec::new();
    }
    let scan = scan_vcs_conflict_markers(content, format);
    if !scan
        .iter()
        .any(|(_, kind)| matches!(kind, ConflictMarkerKind::Ours | ConflictMarkerKind::Theirs))
    {
        // The anchor lines are all literal.
        return Vec::new();
    }
    let mut seen: Vec<&'static str> = Vec::new();
    for (_, kind) in scan {
        let token = kind.token();
        if !seen.contains(&token) {
            seen.push(token);
        }
    }
    seen
}

/// Whether `bytes` contain a column-0 anchor marker line (`<<<<<<< ` or
/// `>>>>>>> `): the byte prefilter of [`vcs_conflict_markers`], which only
/// reports a file whose scan finds such a line. A file for which this is false
/// can never be marker-bearing, so one pass over the bytes at load time (or at
/// each save) answers "might this page carry markers" without a later read.
/// A SUPERSET of marker-bearing files (an anchor inside a fence or an
/// unreadable-as-UTF-8 file still answers true); never a subset. Cost O(bytes),
/// vectorized substring search, no allocation.
pub fn has_vcs_anchor(bytes: &[u8]) -> bool {
    use memchr::memmem;
    [&b"<<<<<<< "[..], &b">>>>>>> "[..]]
        .into_iter()
        .any(|needle| memmem::find_iter(bytes, needle).any(|at| at == 0 || bytes[at - 1] == b'\n'))
}

/// One recognized column-0 VCS merge-conflict marker line.
///
/// Ordering inside a git/Fossil conflict region is
/// `Ours` → [`Suggested` (Fossil only)] → [`Base`] → `Divider` → `Theirs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictMarkerKind {
    /// `<<<<<<< ours` — opens the region; our/local side follows.
    Ours,
    /// `||||||| base` (git diff3) / `||||||| COMMON ANCESTOR …` (Fossil).
    Base,
    /// `=======` / `======= MERGED IN …` — their side follows.
    Divider,
    /// `####### SUGGESTED CONFLICT RESOLUTION follows …` (Fossil only).
    Suggested,
    /// `>>>>>>> theirs` — closes the region.
    Theirs,
}

impl ConflictMarkerKind {
    /// The bare marker token, as reported to the user.
    pub fn token(self) -> &'static str {
        match self {
            ConflictMarkerKind::Ours => "<<<<<<<",
            ConflictMarkerKind::Base => "|||||||",
            ConflictMarkerKind::Divider => "=======",
            ConflictMarkerKind::Suggested => "#######",
            ConflictMarkerKind::Theirs => ">>>>>>>",
        }
    }
}

/// THE scanner for VCS merge-conflict marker lines: `(line index, kind)` for
/// every column-0 marker outside parser-owned literal regions, in file order.
/// Cost O(file bytes + AST nodes); format is the actual graph-file format.
///
/// Single source of truth — [`vcs_conflict_markers`] (detection/quarantine) and
/// the page host’s `parse_vcs_marker_sides` both derive from it, so
/// "what counts as a marker" can never diverge between the code that REFUSES to
/// rewrite a file and the code that RESOLVES it. See [`vcs_conflict_markers`]
/// for the recognized dialects and the two false-positive guards.
pub fn scan_vcs_conflict_markers(
    content: &str,
    format: Format,
) -> Vec<(usize, ConflictMarkerKind)> {
    let regions = crate::block_regions::parse_document(content, format == Format::Org);
    let mut literals = regions.literals.iter().peekable();
    let mut out = Vec::new();
    let mut offset = 0;
    // These are VCS protocol tokens, not Logseq structure. Only lsdoc decides
    // which source bytes are literal (I-12), in the actual file format.
    for (index, chunk) in content.split_inclusive('\n').enumerate() {
        let at = offset;
        offset += chunk.len();
        while literals.peek().is_some_and(|r| r.1 <= at) {
            literals.next();
        }
        if literals.peek().is_some_and(|r| r.contains(at)) {
            continue;
        }
        let line = chunk.trim_end_matches(['\r', '\n']);
        let kind = if line.starts_with("<<<<<<< ") {
            Some(ConflictMarkerKind::Ours)
        } else if line.starts_with(">>>>>>> ") {
            Some(ConflictMarkerKind::Theirs)
        } else if line.starts_with("||||||| ") {
            Some(ConflictMarkerKind::Base)
        } else if line == "=======" || line.starts_with("======= ") {
            Some(ConflictMarkerKind::Divider)
        } else if line.starts_with("####### ") {
            Some(ConflictMarkerKind::Suggested)
        } else {
            None
        };
        if let Some(kind) = kind {
            out.push((index, kind));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vcs_marker_detection_matches_real_markers_only() {
        // git (merge and diff3 styles).
        assert_eq!(
                vcs_conflict_markers(
                    "<<<<<<< HEAD\n- mine\n||||||| merged common ancestors\n- old\n=======\n- theirs\n>>>>>>> feature\n",
                    Format::Md,
                ),
                vec!["<<<<<<<", "|||||||", "=======", ">>>>>>>"]
            );
        // Fossil's verbose variants (mergeMarker table in fossil src/merge3.c).
        assert_eq!(
            vcs_conflict_markers(
                concat!(
                    "<<<<<<< BEGIN MERGE CONFLICT: local copy shown first <<<<<<<<<<<<\n",
                    "- mine\n",
                    "####### SUGGESTED CONFLICT RESOLUTION follows ###################\n",
                    "- suggestion\n",
                    "||||||| COMMON ANCESTOR content follows |||||||||||||||||||||||||\n",
                    "- old\n",
                    "======= MERGED IN content follows ===============================\n",
                    "- theirs\n",
                    ">>>>>>> END MERGE CONFLICT >>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>> (line 3)\n"
                ),
                Format::Md
            ),
            vec!["<<<<<<<", "#######", "|||||||", "=======", ">>>>>>>"]
        );
        // Markers quoted inside a column-0 fenced code block (someone
        // DOCUMENTING git) must not flag the page.
        assert!(vcs_conflict_markers(
            "```\n<<<<<<< HEAD\n=======\n>>>>>>> feature\n```\n- notes about git\n",
            Format::Md
        )
        .is_empty());
        assert!(
            vcs_conflict_markers("~~~text\n<<<<<<< HEAD\n>>>>>>> feature\n~~~\n", Format::Md)
                .is_empty()
        );
        // Markers quoted in an indented fence inside a bullet are not at
        // column 0 at all.
        assert!(vcs_conflict_markers(
            "- how git conflicts look:\n  ```\n  <<<<<<< HEAD\n  =======\n  >>>>>>> theirs\n  ```\n",
            Format::Md,
        )
        .is_empty());
        // A lone `=======` (setext-style divider) never quarantines a page —
        // an anchor marker must be present.
        assert!(vcs_conflict_markers("Heading\n=======\n- content\n", Format::Md).is_empty());
        // Markers must start at column 0 with their trailing space/shape.
        assert!(vcs_conflict_markers("- <<<<<<< HEAD\n- >>>>>>> x\n", Format::Md).is_empty());
        // A real conflict below a closed fence is still detected.
        assert_eq!(
            vcs_conflict_markers(
                "```\nexample\n```\n<<<<<<< HEAD\n- mine\n=======\n- theirs\n>>>>>>> feature\n",
                Format::Md
            ),
            vec!["<<<<<<<", "=======", ">>>>>>>"]
        );
    }
}
