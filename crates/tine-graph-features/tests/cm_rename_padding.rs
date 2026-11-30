//! Names step 2 (REG-RENAME-NAME-RUN-PADDING): what a site a rename rewrites
//! is written as, through the store transaction (`pages::rename_page_as`,
//! whose model check P2 refuses a written file that does not read as the
//! model expects). Every past finding of the step's reviews: a TQL literal,
//! an OG token whose edge is an escape and an Org `file:` stem are written as
//! develop writes them (the bare new name; the stem of the file the page
//! moved to), and a splice site keeps its padding. Rename and merge,
//! Markdown and Org; an Org link written opens a file that exists.
use super::*;

/// `(org, referrer line before, after)`, the referrer being `pages/r.*` and
/// the renamed page `pages/Old .*`.
const ROWS: &[(bool, &str, &str)] = &[
    // Review 55b96c275 F1 (a): TQL literals.
    (
        false,
        "{{tine-query @page and name = ' Old '}}",
        "{{tine-query @page and name = 'New'}}",
    ),
    (
        true,
        "{{tine-query @page and name = '\tOld'}}",
        "{{tine-query @page and name = 'New'}}",
    ),
    // 55b96c275 F1 (b) and a6c042915 F2: OG tokens whose edge is an escape.
    (
        false,
        "{{query (page \"Old\\t\")}}",
        "{{query (page \"New\")}}",
    ),
    (
        true,
        "{{query (page \"\\u0020Old\")}}",
        "{{query (page \"New\")}}",
    ),
    (
        false,
        "{{query (page \"\\040Old\")}}",
        "{{query (page \"New\")}}",
    ),
    (
        false,
        "{{query (and \"[[Old\\r]]\" [[Old]])}}",
        "{{query (and \"[[New]]\" [[New]])}}",
    ),
    (
        true,
        "{{query (and \"[[Old\\n]]\" [[Old]])}}",
        "{{query (and \"[[New]]\" [[New]])}}",
    ),
    // 55b96c275 F1 (c) and a6c042915 F1: Org file stems open the moved file.
    (true, "[[file:./Old .org]]", "[[file:./New.org]]"),
    (
        true,
        "[[file:Old%20.org][label]]",
        "[[file:New.org][label]]",
    ),
    (true, "[[file:./%20Old.org]]", "[[file:./New.org]]"),
    // Splice sites keep their padding.
    (false, "[[ Old ]]", "[[ New ]]"),
    (
        false,
        "{{query (page \" Old \")}}",
        "{{query (page \" New \")}}",
    ),
    (true, "[[\tOld ][label]]", "[[\tNew ][label]]"),
];

/// The page file an Org `[[file:…]]` link in `pages/r.org` opens, if any.
fn opened(root: &Path, text: &str) -> Option<PathBuf> {
    let path = text.split_once("[[file:")?.1;
    let path = &path[..path.find(']')?];
    Some(root.join("pages").join(path.replace("%20", " ")))
}

#[test]
fn a_renamed_site_is_written_as_its_kind_reads_and_the_transaction_accepts_it() {
    let _guard = crate::integration_lock();
    let mut failures = Vec::new();
    for &(org, before, after) in ROWS {
        for merge in [false, true] {
            let (ext, bullet) = if org { ("org", "*") } else { ("md", "-") };
            let source_path = format!("pages/Old .{ext}");
            let target_path = format!("pages/New.{ext}");
            let ref_path = format!("pages/r.{ext}");
            let source = if org {
                "#+title: Old\n* source\n".to_owned()
            } else {
                "title:: Old\n\n- source\n".to_owned()
            };
            let referrer = format!("{bullet} {before}\n");
            let target = format!("{bullet} target\n");
            let mut files = vec![
                (source_path.as_str(), source.as_str()),
                (ref_path.as_str(), referrer.as_str()),
            ];
            if merge {
                files.push((target_path.as_str(), target.as_str()));
            }
            let (root, store) = fixture("name-run-padding", &files);
            let app_data = tempfile::tempdir().unwrap();
            let host = tine_store::PageHost::start_for_tests(&store, app_data.path()).unwrap();
            let choice = if merge {
                RenameChoice::MergeInto(&target_path)
            } else {
                RenameChoice::Rename
            };
            let case = format!("org={org}, merge={merge}, {before:?}");
            if let Err(error) = rename_page_as(&store, &host, "Old", "New", None, choice, &[]) {
                failures.push(format!("{case}: refused: {error}"));
                continue;
            }
            let written = fs::read_to_string(root.join(&ref_path)).unwrap();
            if written != format!("{bullet} {after}\n") {
                failures.push(format!("{case}: wrote {written:?}"));
            }
            if let Some(file) = opened(&root, &written).filter(|file| !file.is_file()) {
                failures.push(format!(
                    "{case}: the link opens {file:?}, which does not exist"
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} failing cases:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
