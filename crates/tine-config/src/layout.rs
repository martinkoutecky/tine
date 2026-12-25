use std::io;
use std::path::{Component, Path};

/// Check authored directory spellings in caller order. The source supplies a
/// spelling-aware kind lookup and whether the name stays at its own location
/// inside the graph. A missing entry or bare exact file is allowed by the
/// kind check. The cost is at most one lookup and one containment check per
/// directory.
pub fn validate_directories<const N: usize>(
    directories: [(&str, &str); N],
    lookup: impl Fn(&str) -> io::Result<()>,
    stays_managed: impl Fn(&str) -> bool,
) -> io::Result<()> {
    for (raw, label) in directories {
        let why = if raw.is_empty()
            || raw.bytes().any(|byte| matches!(byte, b'\\' | 0))
            || Path::new(raw)
                .components()
                .any(|c| !matches!(c, Component::Normal(_)))
        {
            "must be a safe relative path"
        } else {
            match lookup(raw).err().map(|error| error.kind()) {
                Some(io::ErrorKind::NotADirectory) => "is not a directory or is under a file",
                Some(io::ErrorKind::InvalidFilename) => "has a name too long",
                Some(io::ErrorKind::InvalidInput) => {
                    "has a name with `:`, which Windows reads as a drive or a stream"
                }
                _ if !stays_managed(raw) => "escapes graph root",
                _ => continue,
            }
        };
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{label} directory {why}: {raw:?}"),
        ));
    }
    Ok(())
}

/// A folder setting as every reader of the config sees it: `pages/`,
/// `./pages` and `pages//` are `pages`, as Logseq's `path-join` reads them. A
/// spelling that names no folder below the graph (empty, `.`, absolute) stays
/// as written, for [`validate_directories`] to refuse by its own text.
pub(crate) fn folder(raw: String) -> String {
    let parts = raw.split('/').filter(|part| !matches!(*part, "" | "."));
    let clean = parts.collect::<Vec<_>>().join("/");
    if clean.is_empty() || raw.starts_with('/') {
        raw
    } else {
        clean
    }
}

/// Inclusive membership for slash-separated graph IDs, without allocating.
/// `dir` is a configured folder, already clean ([`folder`]).
pub fn contains(dir: &str, id: &str) -> bool {
    !dir.is_empty()
        && id
            .strip_prefix(dir)
            .is_some_and(|tail| tail.is_empty() || tail.starts_with('/'))
}

/// Native paths retain the platform's component comparison used on open.
pub fn contains_at(dir: &str, root: &Path, path: &Path) -> bool {
    path.strip_prefix(root)
        .is_ok_and(|relative| relative.starts_with(dir))
}

/// Split a strict descendant into (is journal, builder input), pages first.
pub fn file_id_parts<'id>(pages: &str, journals: &str, id: &'id str) -> Option<(bool, &'id str)> {
    [(false, pages), (true, journals)]
        .into_iter()
        .find_map(|(journal, dir)| {
            let relative = id.strip_prefix(dir)?.strip_prefix('/')?;
            (!dir.is_empty() && !relative.is_empty()).then_some((journal, relative))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configured_directory_validation_uses_spelling_kind_and_containment() {
        let spelling = "must be a safe relative path";
        let kind = "is not a directory or is under a file";
        let under_file = Err(io::ErrorKind::NotADirectory);
        let too_long = Err(io::ErrorKind::InvalidFilename);
        let colon = Err(io::ErrorKind::InvalidInput);
        let windows_colon = "has a name with `:`, which Windows reads as a drive or a stream";
        for (pages, journals, lookup, managed, refusal) in [
            ("pages", "journals", Ok(()), true, None),
            ("notes", "diary", Ok(()), true, None),
            ("a/b", "journals", Ok(()), true, None),
            ("x/", "journals", Ok(()), true, None),
            ("x//", "journals", Ok(()), true, None),
            ("x/.", "journals", Ok(()), true, None),
            ("./x", "journals", Ok(()), true, Some(spelling)),
            ("..", "journals", Ok(()), true, Some(spelling)),
            ("x/../y", "journals", Ok(()), true, Some(spelling)),
            ("/x", "journals", Ok(()), true, Some(spelling)),
            ("", "journals", Ok(()), true, Some(spelling)),
            ("x", "x", Ok(()), true, None),
            ("x", "x/y", Ok(()), true, None),
            ("x", "journals", Ok(()), true, None), // An exact bare file.
            ("x/", "journals", under_file, true, Some(kind)),
            ("x//", "journals", under_file, true, Some(kind)),
            ("x/.", "journals", under_file, true, Some(kind)),
            ("x/y", "journals", under_file, true, Some(kind)),
            ("assets", "logseq", Ok(()), true, None),
            ("draws", "publish", Ok(()), true, None),
            (".tine-trash", ".git", Ok(()), true, None),
            ("Pages", "JOURNALS", Ok(()), true, None),
            ("笔记", "日记", Ok(()), true, None),
            ("x\\y", "journals", Ok(()), true, Some(spelling)),
            ("child\0name", "journals", Ok(()), true, Some(spelling)),
            ("x", "journals", Err(io::ErrorKind::NotFound), true, None),
            ("x", "journals", Ok(()), false, Some("escapes graph root")),
            ("x", "journals", too_long, true, Some("has a name too long")),
            ("a/b:c", "journals", colon, true, Some(windows_colon)),
        ] {
            let result = validate_directories(
                [(journals, "journals"), (pages, "pages")],
                |raw| {
                    if raw == pages {
                        lookup.map_err(io::Error::from)
                    } else {
                        Ok(())
                    }
                },
                |raw| raw != pages || managed,
            );
            if let Some(reason) = refusal {
                let error = result.unwrap_err();
                assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
                assert_eq!(
                    error.to_string(),
                    format!("pages directory {reason}: {pages:?}")
                );
            } else {
                assert!(result.is_ok(), "{pages:?}, {journals:?}: {result:?}");
            }
        }
    }

    #[test]
    fn configured_directory_membership_is_inclusive_and_component_wide() {
        for (raw, dir) in [
            ("pages", "pages"),
            ("notes", "notes"),
            ("x/", "x"),
            ("x//", "x"),
            ("x/.", "x"),
            ("./x", "x"),
            ("./x/", "x"),
            ("a/b", "a/b"),
            ("a//b", "a/b"),
            ("a/./b/", "a/b"),
            ("pages2", "pages2"),
            ("Notes", "Notes"),
            ("笔记/", "笔记"),
        ] {
            let source = format!("{{:pages-directory {raw:?} :journals-directory {raw:?}}}");
            let config = crate::Config::parse(&source);
            assert_eq!(config.pages_dir, dir, "{raw:?}");
            assert_eq!(config.journals_dir, dir, "{raw:?}");
            let spelling = format!("{dir}/File.md");
            for (path, member) in [
                (spelling.clone(), true),
                (format!("{dir}/sub/File.md"), true),
                (format!("{dir}2/File.md"), false),
                (dir.to_owned(), true),
                (
                    format!("{}/File.md", dir.to_uppercase()),
                    dir == dir.to_uppercase(),
                ),
            ] {
                assert_eq!(
                    contains(&config.pages_dir, &path),
                    member,
                    "{raw:?}, {path}"
                );
            }
            let relative = Some((false, "File.md"));
            assert_eq!(file_id_parts(dir, "journals", &spelling), relative);
            let windows = spelling.replace('/', "\\");
            assert!(!contains(&config.pages_dir, &windows));
        }
        // A setting that names no folder below the graph keeps its text, for
        // the refusal to quote.
        for raw in ["", ".", "/", "/x/", "..", "x/../y", "x\\y"] {
            let config = crate::Config::parse(&format!("{{:pages-directory {raw:?}}}"));
            assert_eq!(config.pages_dir, raw);
        }

        for raw in ["x/", "x//", "x/."] {
            assert!(contains_at(raw, Path::new("graph"), Path::new("graph/x")));
            assert!(contains_at(
                raw,
                Path::new("graph"),
                Path::new("graph/x/File.md")
            ));
            assert!(!contains_at(
                raw,
                Path::new("graph"),
                Path::new("graph/x2/File.md")
            ));
        }
        let config = crate::Config::parse(r#"{:pages-directory "a" :journals-directory "a/b"}"#);
        assert!(contains(&config.pages_dir, "a/b/File.md"));
        assert!(contains(&config.journals_dir, "a/b/File.md"));
        let config = crate::Config::parse(r#"{:pages-directory "a" :journals-directory "a"}"#);
        assert!(contains(&config.pages_dir, "a/File.md"));
        assert!(contains(&config.journals_dir, "a/File.md"));
    }
}
