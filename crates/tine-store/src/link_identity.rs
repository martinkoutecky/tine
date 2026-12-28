//! Stable graph identity for external links (GH #181). Browsing reads only;
//! Copy link or `tine page current` creates one 37-byte UUID file through Transaction.
//! A concurrent creator wins via no-replace publication where the file system
//! honours the flag. Crash before rename
//! leaves no identity; crash after rename leaves the complete reusable identity.
use crate::Store;
use std::path::Path;

/// The link identity file, in the graph's meta area.
pub const NAME: &str = "tine-graph-id";

/// Which link target to look for in a known graph before opening it.
pub enum LinkProbe<'a> {
    /// Rule out graphs whose text cannot contain this block UUID.
    Block {
        /// The requested block UUID.
        id: &'a str,
        /// Previously approved external assets directory, as for Store opening.
        approved_external_assets: Option<&'a Path>,
    },
    /// Rule out graphs whose discovered page names cannot match this name.
    Page {
        /// The requested page name.
        name: &'a str,
        /// Previously approved external assets directory, as for Store opening.
        approved_external_assets: Option<&'a Path>,
    },
}

/// The identity the file's `bytes` hold.
pub fn decode(bytes: &[u8]) -> Result<String, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "Graph link identity is not UTF-8")?;
    uuid::Uuid::parse_str(text.trim())
        .map(|id| id.to_string())
        .map_err(|_| "Graph link identity is invalid; existing file was left untouched".into())
}

impl Store {
    /// The id of the graph in the folder `root`: what `logseq/tine-graph-id` holds,
    /// whatever the graph's layout. Whether the graph may be opened is the open's
    /// answer. `None`: there is none. Never writes, and leaves a file it cannot
    /// read as it is. O(path components + 128 bounded bytes).
    pub fn read_link_identity_at(root: &Path) -> Result<Option<String>, String> {
        let root = Store::canonical_root(root).map_err(|e| e.to_string())?;
        let path = root.join("logseq").join(NAME);
        match std::fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.to_string()),
            Ok(meta) if !meta.is_file() || meta.len() > 128 => {
                return Err("Invalid graph link identity file".into())
            }
            Ok(_) => {}
        }
        use std::io::Read;
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .map_err(|e| e.to_string())?
            .take(129)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() > 128 {
            return Err("Graph link identity is too large".into());
        }
        decode(&bytes).map(Some)
    }

    /// Conservative, read-only probe for a link into a closed graph. A false
    /// result rules out its target without starting a Store, watcher or graph
    /// parse. Runtime UUID candidates retain full lookup without scanning.
    /// Other block probes stream graph-text bytes case-insensitively; page
    /// probes reuse parser-owned preamble names and journal naming. Positive
    /// or uncertain probes (including I/O/layout failures) require a full
    /// Store lookup. No persistent index or graph writes. Cost O(graph bytes)
    /// for blocks, O(files + preamble bytes) for pages; bounded per file by the
    /// existing parse-input limit and one 64 KiB streaming buffer for blocks.
    pub fn link_target_possible_at(root: &Path, probe: LinkProbe<'_>) -> bool {
        let (block, page, approved_external_assets) = match probe {
            LinkProbe::Block {
                id,
                approved_external_assets,
            } => {
                if tine_index::projection::may_be_runtime_block_id(id) {
                    return true;
                }
                (Some(id), None, approved_external_assets)
            }
            LinkProbe::Page {
                name,
                approved_external_assets,
            } => (None, Some(name), approved_external_assets),
        };
        Self::canonical_root(root)
            .ok()
            .and_then(|root| {
                let graph = crate::model::Graph::open_checked_with_assets_inner(
                    &root,
                    approved_external_assets,
                )
                .ok()?;
                if graph.config_read_problem.is_some() {
                    return None;
                }
                graph.closed_graph_target_possible(block, page).ok()
            })
            .unwrap_or(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_target_is_ruled_out_or_uncertain_whatever_the_identity_says() {
        let temp = tempfile::tempdir().unwrap();
        std::fs::create_dir(temp.path().join("logseq")).unwrap();
        std::fs::write(temp.path().join("logseq/tine-graph-id"), "torn").unwrap();
        assert!(Store::read_link_identity_at(temp.path()).is_err());
        let missing = Store::link_target_possible_at(
            temp.path(),
            LinkProbe::Block {
                id: "11111111-1111-4111-8111-111111111111",
                approved_external_assets: None,
            },
        );
        assert!(!missing);
        std::fs::write(
            temp.path().join("logseq/config.edn"),
            "{:pages-directory \"../outside\"}",
        )
        .unwrap();
        let uncertain = Store::link_target_possible_at(
            temp.path(),
            LinkProbe::Page {
                name: "Missing",
                approved_external_assets: None,
            },
        );
        assert!(uncertain);
    }

    #[cfg(unix)]
    #[test]
    fn the_identity_read_does_not_ask_whether_the_graph_may_be_opened() {
        use std::os::unix::fs::symlink;
        let id = "7b0e2c1a-5d3f-4e8a-9c41-0123456789ab";
        // Each layout is refused by the open; the copy still names itself.
        let layouts: [(&str, fn(&Path, &Path)); 6] = [
            ("assets -> the graph's parent", |outer, root| {
                symlink(outer, root.join("assets")).unwrap()
            }),
            ("assets -> the graph", |_, root| {
                symlink(".", root.join("assets")).unwrap()
            }),
            ("assets is a file", |_, root| {
                std::fs::write(root.join("assets"), b"x").unwrap()
            }),
            ("assets -> nothing", |outer, root| {
                symlink(outer.join("nowhere"), root.join("assets")).unwrap()
            }),
            ("assets -> itself", |_, root| {
                symlink("assets", root.join("assets")).unwrap()
            }),
            ("logseq -> a folder outside the graph", |outer, root| {
                std::fs::rename(root.join("logseq"), outer.join("moved")).unwrap();
                symlink(outer.join("moved"), root.join("logseq")).unwrap()
            }),
        ];
        for (name, arrange) in layouts {
            let outer = tempfile::tempdir().unwrap();
            let root = outer.path().join("graph");
            std::fs::create_dir_all(root.join("pages")).unwrap();
            std::fs::create_dir_all(root.join("logseq")).unwrap();
            std::fs::write(root.join("logseq/tine-graph-id"), format!("{id}\n")).unwrap();
            arrange(outer.path(), &root);
            assert!(
                Store::open(&root, Default::default()).is_err(),
                "{name}: the open refuses"
            );
            let read = Store::read_link_identity_at(&root);
            assert_eq!(read, Ok(Some(id.to_string())), "{name}");
            let probed = Store::link_target_possible_at(
                &root,
                LinkProbe::Page {
                    name: "Missing",
                    approved_external_assets: Some(outer.path()),
                },
            );
            assert!(probed, "{name}: a refused graph is never ruled out");
        }
    }
}
