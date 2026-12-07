use std::path::Path;

fn graph_id_prefix(dir: &str) -> &str {
    dir.strip_suffix('/')
        .filter(|prefix| !prefix.ends_with('/'))
        .unwrap_or(dir)
}

/// Inclusive membership for slash-separated graph IDs, without allocating.
pub fn contains(dir: &str, id: &str) -> bool {
    let prefix = graph_id_prefix(dir);
    !prefix.is_empty()
        && id
            .strip_prefix(prefix)
            .is_some_and(|tail| tail.is_empty() || tail.starts_with('/'))
}

/// Native paths retain the platform's component comparison used on open.
pub fn contains_at(dir: &str, root: &Path, path: &Path) -> bool {
    path.strip_prefix(root)
        .is_ok_and(|relative| relative.starts_with(dir))
}

/// Split a strict descendant into (is journal, builder input), pages first.
/// The returned input rebuilds the ID using the authored directory spelling.
pub fn file_id_parts<'id>(pages: &str, journals: &str, id: &'id str) -> Option<(bool, &'id str)> {
    [(false, pages), (true, journals)]
        .into_iter()
        .find_map(|(journal, dir)| {
            let relative = id.strip_prefix(dir)?.strip_prefix('/')?;
            (!dir.is_empty() && graph_id_prefix(dir).len() == dir.len() && !relative.is_empty())
                .then_some((journal, relative))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configured_directory_membership_is_inclusive_and_component_wide() {
        for (raw, canonical) in [
            ("pages", Some("pages")),
            ("journals", Some("journals")),
            ("notes", Some("notes")),
            ("daily", Some("daily")),
            ("x/", Some("x")),
            ("x//", None),
            ("x/.", None),
            ("./x", None),
            ("a/b", Some("a/b")),
            ("a//b", None),
            ("a/./b", None),
            ("journal", Some("journal")),
            ("pages2", Some("pages2")),
            ("Notes", Some("Notes")),
            ("笔记", Some("笔记")),
            ("", None),
        ] {
            let config = crate::Config::parse(&format!("{{:pages-directory {raw:?}}}"));
            assert_eq!(config.pages_dir, raw);
            let dir = canonical.unwrap_or(match raw {
                "a//b" | "a/./b" => "a/b",
                _ => "x",
            });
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
                    member && canonical.is_some(),
                    "{raw:?}, {path}"
                );
            }
            let windows = spelling.replace('/', "\\");
            assert!(!contains(&config.pages_dir, &windows));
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
