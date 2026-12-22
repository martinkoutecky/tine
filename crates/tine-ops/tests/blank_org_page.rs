//! A blank Org page (empty, or line breaks only) through rename and merge.
use std::fs;
use std::sync::Arc;
use tine_ops::pages;
use tine_store::Store;

fn owned((name, text): (&str, &str)) -> (String, String) {
    (name.to_owned(), text.to_owned())
}

/// The page files of a graph holding `files` after `run`.
fn after(
    files: &[(&str, &str)],
    run: impl FnOnce(&Store, &tine_pagehost::PageHost) -> std::io::Result<()>,
) -> Vec<(String, String)> {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("pages")).unwrap();
    for (name, text) in files {
        fs::write(root.path().join("pages").join(name), text).unwrap();
    }
    let store = Arc::new(Store::open(root.path(), Default::default()).unwrap().0);
    let host = crate::test_host(&store);
    run(&store, &host).unwrap();
    let mut left: Vec<_> = fs::read_dir(root.path().join("pages"))
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            let name = entry.file_name().to_string_lossy().into_owned();
            (name, fs::read_to_string(entry.path()).unwrap())
        })
        .collect();
    left.sort();
    left
}

#[test]
fn a_blank_org_page_keeps_its_line_breaks_through_rename_and_merge() {
    let _integration_guard = crate::integration_lock();
    for blank in ["", "\n", "\n\n\n", "\r\n", "\r\n\r\n\r\n"] {
        let renamed = after(&[("Old.org", blank), ("Ref.org", "* [[Old]]\n")], |s, h| {
            pages::rename_or_merge_page(s, h, "Old", "New", None, None, &[], None).map(|_| ())
        });
        assert_eq!(
            renamed,
            [("New.org", blank), ("Ref.org", "* [[New]]\n")].map(owned)
        );
        for (source, target, merged) in [
            (blank, "* kept\n", "* kept\n".to_owned()),
            ("* moved\n", blank, format!("{blank}* moved\n")),
            (blank, blank, blank.to_owned()),
        ] {
            let left = after(&[("Src.org", source), ("Dst.org", target)], |s, h| {
                pages::merge_pages(s, h, "pages/Src.org", "pages/Dst.org").map(|_| ())
            });
            assert_eq!(left, [owned(("Dst.org", &merged))], "{source:?} {target:?}");
        }
    }
}
