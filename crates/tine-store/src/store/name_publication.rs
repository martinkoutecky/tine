use super::*;
use std::collections::BTreeSet;
use tine_names::{page_key, NameDelta, NameEdits, NameSnapshot};

/// Previous and current claims sequence, with no edit list for a reset.
pub(super) type NameChange = (u64, u64, Option<Arc<NameEdits>>);

impl Snapshot {
    pub(super) fn name_changes(
        &mut self,
        graph: &Graph,
        old: Option<&Self>,
        named_paths: &[PathBuf],
        changed_paths: &[String],
        reset: bool,
    ) -> Option<NameChange> {
        let from = self.names_sequence;
        if reset || old.is_none_or(|old| old.from_checkpoint) {
            self.names_sequence += 1;
            return Some((from, self.names_sequence, None));
        }
        let old = old.expect("incremental publication");
        let mut edits = NameEdits::default();
        for path in named_paths {
            edits.physical(&old.names, &self.names, path);
        }
        if !Arc::ptr_eq(&old.graph, &self.graph) {
            let before = old.graph.alias_relation();
            let after = self.graph.alias_relation();
            let mut ordinary = BTreeSet::new();
            let mut days = BTreeSet::new();
            let mut dates = BTreeSet::new();
            for rel in changed_paths {
                let before_name = parsed_name(&old.graph, rel);
                let after_name = parsed_name(&self.graph, rel);
                if before_name != after_name {
                    ordinary.extend(
                        [before_name, after_name]
                            .into_iter()
                            .flatten()
                            .map(page_key),
                    );
                }
                if Arc::ptr_eq(before, after) {
                    continue;
                }
                let path = graph.root.join(rel);
                let (was, now) = (before.row(&path), after.row(&path));
                if was == now {
                    continue;
                }
                let mut keys = BTreeSet::new();
                for row in [was, now].into_iter().flatten() {
                    let (owner_keys, edges) = row.claim_inputs();
                    keys.extend(owner_keys.iter().map(|key| page_key(key).into_string()));
                    days.extend(edges.iter().cloned());
                    dates.extend(edges.iter().map(|(key, _)| key.clone()));
                }
                for key in keys {
                    edits.alias_owner(&old.names, &self.names, key, &path, rel);
                }
            }
            edits.ordinary(
                &old.names,
                &self.names,
                ordinary.into_iter().map(|k| k.into_string()).collect(),
            );
            for (key, day) in days {
                edits.alias_day(&old.names, &self.names, day, key);
            }
            for key in dates {
                edits.alias_date(&old.names, &self.names, key);
            }
        }
        edits.diagnostics(&old.names, &self.names);
        if edits.is_empty() {
            return None;
        }
        self.names_sequence += 1;
        Some((from, self.names_sequence, Some(Arc::new(edits))))
    }
}

fn parsed_name<'a>(graph: &'a ReadSnapshot, rel: &str) -> Option<&'a str> {
    let position = graph.physical_pages.positions.get(rel)?;
    let (entry, _) = graph.physical_pages.get(*position)?;
    Some(entry.name.as_str())
}

impl WholeGraph {
    /// Full captured name inputs for a binding. Cost O(files and declarations).
    pub fn name_snapshot(&self, binding: u64) -> NameSnapshot {
        self._snapshot
            .names
            .snapshot(binding, self._snapshot.names_sequence)
    }
}

impl Change {
    /// Claim inputs changed by this publication, when it advanced the sequence.
    pub fn name_delta(&self, binding: u64) -> Option<NameDelta> {
        let (from, to, edits) = self.answers.5.as_ref()?;
        Some(NameDelta::new(binding, *from, *to, edits.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tine_names::{Install, NameIndex, ResolvedWire};

    fn graph(files: &[(&str, &[u8])]) -> WholeGraph {
        WholeGraph::from_files(
            files
                .iter()
                .map(|(path, bytes)| (path.to_string(), bytes.to_vec()))
                .collect(),
            Vec::new(),
            true,
        )
        .unwrap()
        .0
    }

    fn snapshot(view: &WholeGraph) -> NameSnapshot {
        serde_json::from_slice(&serde_json::to_vec(&view.name_snapshot(7)).unwrap()).unwrap()
    }

    fn resolve(view: &WholeGraph, name: &str, journal: bool) -> ResolvedWire {
        view._snapshot.names.resolve_wire(name, journal)
    }

    #[test]
    fn written_snapshot_matches_the_selected_file_or_requested_proposal() {
        use tine_names::{IndexedEntries, Inventory};
        for (title, stem) in [
            ("MMM do, yyyy", "yyyy_MM_dd"),
            ("yyyy-MM-dd", "yyyy_MM_dd"),
            ("dd-MM-yyyy", "dd-MM-yyyy"),
            ("yyyy_dd_MM", "yyyy_MM_dd"),
            ("EEEE, dd.MM.yyyy", "yyyy_MM_dd"),
            ("yyyy-MM", "yyyy_MM_dd"),
        ] {
            let config = format!(
                r#"{{:journal/page-title-format "{title}" :journal/file-name-format "{stem}"}}"#
            );
            let format = JournalFormat::new(Some(stem), Some(title));
            let date = JournalDate::from_file_stem("2026_11_04").unwrap();
            let file = format.file_stem(date);
            let label = format.title(date);
            let sixth = format.title(date.add_days(2));
            let journal = format!("journals/{file}.md");
            let duplicate = format!("journals/{file}.org");
            for copies in 0..=2 {
                let mut files: Vec<(&str, &[u8])> = vec![
                    ("logseq/config.edn", config.as_bytes()),
                    ("pages/Foo.md", b"- Foo"),
                    ("pages/Owner.md", b"alias:: Al, [[2026-11-07]]\n\n- Owner"),
                    ("pages/A.md", b"- Parent"),
                    ("pages/A%2FB.md", b"- Child"),
                    ("pages/Über.md", b"- Case"),
                    ("pages/Café.md", b"- Unicode"),
                    ("pages/Date title.md", b"title:: 2026-11-06\n\n- Date"),
                    ("journals/Exports.md", b"- Undated"),
                ];
                if copies > 0 {
                    files.push((&journal, b"alias:: Journal Alias\n\n- Journal"));
                }
                if copies == 2 {
                    files.push((&duplicate, b"* Duplicate"));
                }
                let view = graph(&files);
                let native = &*view._snapshot;
                let mut index = NameIndex::new(7);
                assert_eq!(index.resolve_written("Foo"), None);
                assert_eq!(index.load(snapshot(&view)), Install::Applied);
                for name in [
                    "Foo",
                    "Owner",
                    "Exports",
                    "Missing",
                    "über",
                    "Café",
                    "Cafe\u{301}",
                    "Al",
                    "Journal Alias",
                    "2026-11-07",
                    "A/B",
                    "A",
                    &label,
                    &file,
                    "2026-11-04",
                    "Nov 4th, 2026",
                    "2026-11-4",
                    "Date title",
                    "2026-11-06",
                    "Nov 6th, 2026",
                    "2026-11-6",
                    &sixth,
                    "yyyy-MM",
                ] {
                    for text in [
                        name.to_owned(),
                        name.to_lowercase(),
                        format!(" {name} "),
                        format!("/{name}/"),
                    ] {
                        let answer =
                            Inventory::new(&native.names).resolve(&tine_names::written(&text));
                        let requested = answer.day().map(|d| d.ordinal());
                        let before = tine_base::cost_counters::name_work().0;
                        let result = index.resolve_written(&text).unwrap();
                        assert_eq!(tine_base::cost_counters::name_work().0 - before, 1);
                        let (expected, kind, day) = if let Some(proposal) = answer.proposal() {
                            assert!(!result.existing);
                            assert_eq!(&result.path, proposal.path());
                            let name = requested.map_or_else(
                                || text.trim().to_owned(),
                                |d| native.journal_format.title(JournalDate::from_ordinal(d)),
                            );
                            (name, PageKind::from_journal(requested.is_some()), requested)
                        } else {
                            let id = answer.file().unwrap();
                            assert!(result.existing);
                            assert_eq!(&result.path, id);
                            let entry = native.by_file(id).unwrap();
                            (entry.name.clone(), entry.kind, entry.date_key)
                        };
                        let identity = day.map_or_else(
                            || format!("page:{}", page_key(&expected)),
                            |d| format!("day:{d}"),
                        );
                        assert_eq!(
                            (result.title, result.kind, result.day, result.identity),
                            (expected, kind, day, identity),
                            "{text:?} / {title}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn published_name_inputs_match_the_held_resolver_after_edits() {
        let probes = [
            "Alpha",
            "alpha",
            "journal-only",
            "Nick",
            "Shared",
            "Solo",
            "Missing",
            "Ref only",
            "Team",
            "Team/Child",
            "Actual Title",
            "old-stem",
            "2026_11_02",
            "2026-11-02",
            "2026-11-03",
            "2026-11-09",
            "2026-11-04",
            "2026-11",
            "2026-11-3",
            "Nov 3rd, 2026",
            "Café",
            "Cafe\u{301}",
            "/Café/",
        ];
        let verify = |view: &WholeGraph, index: &NameIndex| {
            let mut fresh = NameIndex::new(7);
            assert_eq!(fresh.load(snapshot(view)), Install::Applied);
            for name in probes {
                for journal in [false, true] {
                    let native = resolve(view, name, journal);
                    assert_eq!(index.resolve(name, journal), native, "{name}/{journal}");
                    assert_eq!(
                        fresh.resolve(name, journal),
                        native,
                        "fresh {name}/{journal}"
                    );
                }
            }
        };
        for (title, file) in [
            ("MMM do, yyyy", "yyyy_MM_dd"),
            ("yyyy-MM-dd", "yyyy-MM-dd"),
            ("yyyy-MM", "yyyy_MM_dd"),
            ("yyyy-M-d", "yyyy_MM_d"),
            ("yyyy-dd-MM", "yyyy_MM_dd"),
            ("yyyy-MM-dd", "yyyy-dd-MM"),
        ] {
            let config = format!(
                "{{:journal/page-title-format \"{title}\" :journal/file-name-format \"{file}\"}}"
            );
            let mut view = graph(&[
                ("logseq/config.edn", config.as_bytes()),
                ("pages/Alpha.md", b"- alpha"),
                ("pages/alpha.org", b"* alpha org"),
                ("journals/journal-only.md", b"- journal"),
                ("journals/2026_11_04.md", &[0xff]),
                ("pages/A.md", b"alias:: Nick, 2026-11-02\n\n- first"),
                ("pages/B.md", b"alias:: 2026-11-09\n\n- second"),
                ("pages/z.md", b"title:: Shared\nalias:: Solo\n\n- third"),
                ("pages/Café.md", b"- cafe"),
                ("pages/Team%2FChild.md", b"- [[Ref only]]"),
                ("pages/old-stem.md", b"title:: Actual Title\n\n- body"),
            ]);
            let mut index = NameIndex::new(7);
            assert_eq!(index.load(snapshot(&view)), Install::Applied);
            verify(&view, &index);
            if title == "yyyy-MM" {
                let month = serde_json::to_value(index.resolve("2026-11", false)).unwrap();
                assert_eq!(month["kind"], "absent");
                let day = serde_json::to_value(index.resolve("Nov 9th, 2026", false)).unwrap();
                assert_eq!(day["owners"], serde_json::json!(["pages/B.md"]));
            }
            let unreadable = serde_json::to_value(index.resolve("2026_11_04", true)).unwrap();
            assert_eq!(unreadable["kind"], "existing");
            assert!(unreadable["destination"]["diagnostic"].is_string());
            let mut random = 543u32;
            let mut alpha_path = "pages/Alpha.md";
            for round in 0..48 {
                random ^= random << 13;
                random ^= random >> 17;
                random ^= random << 5;
                let delta = match round {
                    0 => vec![("pages/B.md", Some("- alias removed"))],
                    1 => vec![("pages/a.md", Some("title:: SHARED\n\n- twin"))],
                    2 => vec![("pages/a.md", None)],
                    3 => vec![("pages/Team%2FChild.md", Some("- [[Brand new]]"))],
                    4 => vec![("journals/2026_11_04.md", Some("- repaired"))],
                    5 => vec![(
                        "logseq/config.edn",
                        Some("{:preferred-format :org :journal/page-title-format \"yyyy-MM\"}"),
                    )],
                    _ => match random % 6 {
                        0 | 1 => {
                            let next = if alpha_path == "pages/Alpha.md" {
                                "pages/other.md"
                            } else {
                                "pages/Alpha.md"
                            };
                            let before = std::mem::replace(&mut alpha_path, next);
                            vec![(before, None), (next, Some("title:: Alpha\n\n- renamed"))]
                        }
                        2 => vec![("pages/A.md", Some("alias:: Nick, 2026-11-09\n\n- aliases"))],
                        3 => vec![(
                            "pages/A.md",
                            Some("alias:: Solo, 2026-11-02\n\n- different aliases"),
                        )],
                        4 => vec![("pages/2026-11.md", Some("title:: 2026-11-09\n\n- journal"))],
                        _ => vec![("pages/2026-11.md", Some("- ordinary"))],
                    },
                };
                let change = view
                    .replace_files(
                        delta
                            .into_iter()
                            .map(|(path, body)| {
                                (path.to_owned(), body.map(|text| text.as_bytes().to_vec()))
                            })
                            .collect(),
                    )
                    .unwrap();
                if round == 3 {
                    assert!(change.name_delta(7).is_none());
                }
                if let Some(delta) = change.name_delta(7) {
                    let bytes = serde_json::to_vec(&delta).unwrap();
                    match index.apply(serde_json::from_slice(&bytes).unwrap()) {
                        Install::SnapshotRequired => {
                            assert_eq!(index.load(snapshot(&view)), Install::Applied)
                        }
                        Install::Applied => {}
                        Install::Ignored => panic!("a new delta must advance claims"),
                    }
                }
                verify(&view, &index);
                if round == 0 && title == "yyyy-MM" {
                    let month = serde_json::to_value(index.resolve("2026-11", false)).unwrap();
                    assert_eq!(month["kind"], "absent");
                }
            }
        }
    }

    #[test]
    fn a_retitle_delta_preserves_the_held_ordinary_alias_mask() {
        let files: [(&str, &[u8]); 4] = [
            (
                "logseq/config.edn",
                b"{:journal/page-title-format \"yMMdd\"}",
            ),
            ("pages/A.md", b"alias:: 260902\n\n- first"),
            ("pages/B.md", b"alias:: 0026-09-02\n\n- second"),
            // Removing the authored date changes kind while keeping its displayed name.
            ("pages/260902.md", b"title:: 0026-09-02\n\n- journal"),
        ];
        let mut view = graph(&files);
        let mut index = NameIndex::new(7);
        assert_eq!(index.load(snapshot(&view)), Install::Applied);
        let change = view
            .replace_files(vec![(
                "pages/260902.md".into(),
                Some(b"- ordinary".to_vec()),
            )])
            .unwrap();
        assert_eq!(index.apply(change.name_delta(7).unwrap()), Install::Applied);
        let window = index.resolve("0026-09-02", false);
        assert_eq!(window, resolve(&view, "0026-09-02", false));
        assert_eq!(
            serde_json::to_value(window).unwrap()["owners"],
            serde_json::json!(["pages/A.md", "pages/B.md"])
        );
        let mut rebuilt = files;
        rebuilt[3].1 = b"- ordinary";
        assert_eq!(
            serde_json::to_value(resolve(&graph(&rebuilt), "0026-09-02", false)).unwrap()["owners"],
            serde_json::json!(["pages/B.md"]),
        );
    }

    #[test]
    fn a_future_delta_invalidates_the_copy_until_a_current_snapshot_arrives() {
        let mut view = graph(&[("pages/A.md", b"- a")]);
        let mut index = NameIndex::new(7);
        assert_eq!(index.resolve("Nick", false), ResolvedWire::Unknown);
        assert_eq!(index.load(snapshot(&view)), Install::Applied);
        view.replace_files(vec![(
            "pages/A.md".into(),
            Some(b"alias:: Nick\n\n- a".to_vec()),
        )])
        .unwrap();
        let stale = snapshot(&view);
        let change = view
            .replace_files(vec![("pages/B.md".into(), Some(b"- b".to_vec()))])
            .unwrap();
        assert_eq!(index.apply(change.name_delta(8).unwrap()), Install::Ignored);
        assert_eq!(
            index.apply(change.name_delta(7).unwrap()),
            Install::SnapshotRequired
        );
        assert_eq!(index.resolve("Nick", false), ResolvedWire::Unknown);
        assert_eq!(index.load(stale), Install::Ignored);
        assert_eq!(index.load(snapshot(&view)), Install::Applied);
        assert_eq!(index.resolve("Nick", false), resolve(&view, "Nick", false));
        assert_eq!(index.apply(change.name_delta(7).unwrap()), Install::Ignored);
    }
}
