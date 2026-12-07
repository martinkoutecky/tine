use std::path::Path;

/// Configured graph directories. The two areas may overlap.
#[derive(Clone, Debug)]
pub struct Layout {
    /// Directory for ordinary page files.
    pub pages: Directory,
    /// Directory for journal files.
    pub journals: Directory,
}

/// A graph directory, retaining its authored spelling for builders and validators.
#[derive(Clone, Debug)]
pub struct Directory {
    raw: String,
    prefix_len: usize,
}

impl Directory {
    pub(crate) fn new(raw: String) -> Self {
        let prefix_len = raw
            .strip_suffix('/')
            .filter(|prefix| !prefix.ends_with('/'))
            .map_or(raw.len(), str::len);
        Self { raw, prefix_len }
    }

    /// The spelling used by the file builders and config serializers.
    pub fn as_str(&self) -> &str {
        &self.raw
    }

    /// Inclusive membership for slash-separated graph IDs, without allocating.
    pub fn contains(&self, path: &str) -> bool {
        self.tail(path)
            .is_some_and(|tail| tail.is_empty() || tail.starts_with('/'))
    }

    fn tail<'path>(&self, path: &'path str) -> Option<&'path str> {
        let prefix = &self.raw[..self.prefix_len];
        path.strip_prefix(prefix).filter(|_| !prefix.is_empty())
    }

    /// Native paths retain the platform's component comparison used on open.
    pub fn contains_at(&self, root: &Path, path: &Path) -> bool {
        path.strip_prefix(root)
            .is_ok_and(|relative| relative.starts_with(&self.raw))
    }
}

impl Layout {
    /// Select a file ID builder's area and relative input, in pages-first order.
    /// The area labels are supplied by the caller in pages, journals order.
    pub fn file_id_parts<'path, Area>(
        &self,
        path: &'path str,
        areas: [Area; 2],
    ) -> Option<(Area, &'path str)> {
        [&self.pages, &self.journals]
            .into_iter()
            .zip(areas)
            .find_map(|(dir, area)| {
                let relative = dir.tail(path)?.strip_prefix('/')?;
                (dir.prefix_len == dir.raw.len() && !relative.is_empty())
                    .then_some((area, relative))
            })
    }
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
            let directory = Directory::new(raw.into());
            assert_eq!(directory.as_str(), raw);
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
                    directory.contains(&path),
                    member && canonical.is_some(),
                    "{raw:?}, {path}"
                );
            }
            let windows = spelling.replace('/', "\\");
            assert!(!directory.contains(&windows));
        }

        for raw in ["x/", "x//", "x/."] {
            let directory = Directory::new(raw.into());
            assert!(directory.contains_at(Path::new("graph"), Path::new("graph/x")));
            assert!(directory.contains_at(Path::new("graph"), Path::new("graph/x/File.md")));
            assert!(!directory.contains_at(Path::new("graph"), Path::new("graph/x2/File.md")));
        }
        let config = crate::Config::default().with_directories("a".into(), "a/b".into());
        assert!(config.layout.pages.contains("a/b/File.md"));
        assert!(config.layout.journals.contains("a/b/File.md"));
        let config = crate::Config::default().with_directories("a".into(), "a".into());
        assert!(config.layout.pages.contains("a/File.md"));
        assert!(config.layout.journals.contains("a/File.md"));
    }
}
