//! Request-local page completion and ephemeral cache measurements.
use super::*;

impl WholeGraph {
    /// Referenced journal days from the published explicit-reference/alias
    /// index, including days without a journal file. Ordinary date-named pages
    /// and their aliases retain ordinary page identity. No document or disk
    /// scan; O(R log D + date-name alias lookups), R indexed reference names,
    /// D distinct referenced dates. Publications update the existing index.
    pub(super) fn referenced_journal_days(&self) -> Vec<Day> {
        let journals = &self.config.config.journals_dir;
        self.graph
            .explicit_reference_names()
            .inspect(|_| {
                #[cfg(feature = "test-faults")]
                tine_base::cost_counters::journal_reference_visit();
            })
            .filter_map(|name| {
                let date = self.journal_format.parse_written(name)?;
                let title = self.journal_format.title(date);
                let spellings =
                    crate::query::journal_spelling_keys(&self.journal_format, date, &title);
                if spellings.iter().any(|spelling| {
                    self._snapshot
                        .names
                        .winner_in_bucket(spelling, PageKind::Page, None)
                        .is_some()
                        || self
                            .graph
                            .alias_owner_paths(tine_names::page_key(spelling).as_str(), None)
                            .is_some_and(|owners| {
                                owners
                                    .iter()
                                    .any(|owner| !tine_config::layout::contains(journals, owner))
                            })
                }) {
                    return None;
                }
                Some(Day::from_date(date))
            })
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    /// Measurement-only count and owned payload bytes of ephemeral name keys.
    /// Includes ownership counts/names; persistent tree nodes and Arc headers
    /// are excluded. Open editor sessions are separate, lifetime-bound state.
    #[cfg(feature = "test-faults")]
    pub fn transliteration_cache_payload(&self) -> (usize, usize) {
        let names = &self.graph.transliteration_names;
        (
            names.len(),
            names
                .iter()
                .map(|(name, keys)| name.capacity() + keys.allocated_bytes())
                .sum::<usize>()
                + self
                    .graph
                    .transliteration_owners
                    .iter()
                    .map(|(name, _)| name.capacity() + std::mem::size_of::<usize>())
                    .sum::<usize>(),
        )
    }

    /// `[[` completion over pages, journals, aliases and referenced names.
    /// A first call can traverse all page blocks and reference text to build
    /// indexes. Query extensions rank only the previous query's full matching
    /// set (not its top `limit`); replacements rebuild the candidate set. Once an
    /// index has been built, a later publication carries it forward by updating
    /// changed pages; the first completion after every save does not rescan B.
    /// An inline editor can supply its (page, block, pre-completion text) to
    /// retain the reference baseline while its live draft autosaves. This
    /// examines that page's blocks in addition to the name candidates above.
    /// `transliteration` enables Mandarin name matching; legacy callers pass false.
    /// Completion evidence stays attached until the UI's final ordering step.
    /// A zero limit releases this editor session's supplemental baseline keys.
    /// Sessions are transient UI lifetimes, never graph/checkpoint state.
    pub fn complete_page_names(
        &self,
        text: &str,
        limit: usize,
        editor: Option<(&str, &str, &str)>,
        transliteration: bool,
        session: Option<&str>,
    ) -> Vec<(PageEntry, tine_core::query_plan::ObjectiveMatchClass)> {
        let identity = editor.map(|(page, block, original)| {
            session
                .map(str::to_owned)
                .unwrap_or_else(|| format!("{page}\0{block}\0{original}"))
        });
        if limit == 0 {
            self.graph.completion_rank.release(
                &editor.map(|(p, b, r)| (p.to_owned(), b.to_owned(), r.to_owned())),
                session,
            );
            if let Some(identity) = identity {
                self.graph
                    .completion_name_keys
                    .lock()
                    .unwrap()
                    .remove(&identity);
            }
            return Vec::new();
        }
        let mut plan = crate::query_plan::QueryPlan::legacy_page_search_with_policy(
            text,
            limit,
            self.graph.config().enable_search_remove_accents,
        )
        .with_transliteration(transliteration);
        if let Some((page, block, original)) = editor {
            plan.editor_reference_baseline =
                Some((page.to_owned(), block.to_owned(), original.to_owned()));
            if transliteration {
                let baseline = {
                    let mut sessions = self.graph.completion_name_keys.lock().unwrap();
                    Arc::clone(sessions.entry(identity.unwrap()).or_insert_with(|| {
                        // Parse the original block once per completion lifetime,
                        // and reuse published keys whenever the name still exists.
                        let mut reference = tine_text::doc::DocBlock::new(original);
                        if let Some((_, doc)) = self
                            .graph
                            .pages
                            .iter()
                            .find(|(entry, _)| entry.name == page)
                        {
                            reference.set_org(doc.org);
                        }
                        // The editor block's names by the collector's own
                        // per-block rule (`visit_block_referenced_names`).
                        let mut names: Vec<String> = Vec::new();
                        crate::model::visit_block_referenced_names(
                            &reference,
                            self.graph.config(),
                            &mut |name| names.push(name.to_owned()),
                        );
                        let mut keys = crate::model::NameKeyMap::new();
                        for name in &names {
                            if let Some(key) = crate::transliteration::cache_identity(name) {
                                let value = self
                                    .graph
                                    .transliteration_names
                                    .get(&key)
                                    .cloned()
                                    .unwrap_or_else(|| {
                                        Arc::new(crate::transliteration::NameKeys::build(&key))
                                    });
                                keys.insert(key, value);
                            }
                        }
                        Arc::new(keys)
                    }))
                };
                let mut keys = self.graph.transliteration_names.as_ref().clone();
                for (name, value) in baseline.iter() {
                    keys.insert(name.clone(), Arc::clone(value));
                }
                plan.name_keys = Some(Arc::new(keys));
            }
        }
        if transliteration && plan.name_keys.is_none() {
            plan.name_keys = Some(Arc::clone(&self.graph.transliteration_names));
        }
        self.graph
            .completion_rank
            .execute(&plan, &self.graph, session)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CheckpointWrite, EditKind};

    /// Name-cache work of one body-only save in a graph of `pages` Han-named
    /// pages, and whether the save kept the key-map container. Work counts
    /// every document the name enumeration visits plus every name it yields.
    fn body_save_name_work(pages: usize, rewalk: bool) -> (usize, bool) {
        use tine_store::test_host_probes as probes;
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("pages")).unwrap();
        for n in 0..pages {
            fs::write(root.path().join(format!("pages/北京{n}.md")), "- body\n").unwrap();
        }
        // The mutant arms for this page's publication alone.
        let edited = if rewalk {
            format!("pages/北京{}.md", probes::REWALK_NAME_OWNERS_PAGE)
        } else {
            "pages/北京0.md".to_owned()
        };
        if rewalk {
            fs::rename(
                root.path().join("pages/北京0.md"),
                root.path().join(&edited),
            )
            .unwrap();
        }
        let store = tine_store::Store::open(root.path(), Default::default())
            .unwrap()
            .0;
        let store = std::sync::Arc::new(store);
        let host_writer = crate::test_host_writer::HostWriter::start(&store);
        let before = store.whole_graph().unwrap();
        let id = PageId::from(edited);
        let read = store.page(&id).unwrap();
        let mut doc = read.doc;
        doc.blocks[0].raw = "changed body".into();
        let saved = host_writer.save(
            tine_store::EditKind::ReplacePage,
            &id,
            tine_store::SaveBase::Existing(read.rev),
            &doc,
        );
        assert!(matches!(saved, Ok(_)));
        let after = store.whole_graph().unwrap();
        let shared = probes::view_transliteration_ptr_eq(&before, &after);
        let work = probes::view_name_cache_work(&after);
        store.close();
        (work, shared)
    }

    /// The publication cost guard: a body save's name-cache work is the
    /// changed page's old and new documents and names (2 + 2), the same in a
    /// small and a large graph, and keeps the key-map container.
    fn assert_body_save_name_work_is_bounded(rewalk: bool) {
        let small = body_save_name_work(50, rewalk);
        let large = body_save_name_work(5000, rewalk);
        assert!(
            small.1 && large.1,
            "body edit rebuilt the Han cache container"
        );
        assert_eq!(
            small.0, large.0,
            "name-cache work of a body save grew with the graph"
        );
        assert_eq!(
            large.0, 4,
            "only the changed page's old/new document and Han name may be visited"
        );
    }

    #[test]
    fn pinyin_body_save_shares_cache_on_many_han_names() {
        assert_body_save_name_work_is_bounded(false);
    }

    /// Re-review F4 (card hApslk): a semantically correct implementation that
    /// rebuilds prior ownership by walking every old page keeps the same keys
    /// and container, yet the guard above must reject it.
    #[test]
    fn pinyin_cost_guard_rejects_a_graph_wide_ownership_rebuild() {
        let (work, shared) = body_save_name_work(50, true);
        assert!(shared, "the mutant keeps the key-map container");
        assert!(work >= 50, "the mutant's page walk is counted: {work}");
        let caught = std::panic::catch_unwind(|| assert_body_save_name_work_is_bounded(true));
        assert!(caught.is_err(), "the cost guard passed a graph-wide walk");
    }

    #[test]
    fn pinyin_editor_baseline_survives_autosave() {
        use tine_store::test_host_probes as probes;
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("pages")).unwrap();
        fs::write(root.path().join("pages/Owner.md"), "- [[北京]]\n").unwrap();
        let store = tine_store::Store::open(root.path(), Default::default())
            .unwrap()
            .0;
        let store = std::sync::Arc::new(store);
        let host_writer = crate::test_host_writer::HostWriter::start(&store);
        let id = PageId::from("pages/Owner.md");
        let read = store.page(&id).unwrap();
        let mut doc = read.doc;
        let block = doc.blocks[0].id.clone();
        let original = doc.blocks[0].raw.clone();
        let editor = Some(("Owner", block.as_str(), original.as_str()));
        assert_eq!(
            store
                .whole_graph()
                .unwrap()
                .complete_page_names("bj", 8, editor, true, None)
                .into_iter()
                .map(|(page, _)| page)
                .collect::<Vec<_>>()[0]
                .name,
            "北京"
        );
        doc.blocks[0].raw = "[[b".into();
        host_writer
            .save(
                tine_store::EditKind::ReplacePage,
                &id,
                tine_store::SaveBase::Existing(read.rev),
                &doc,
            )
            .unwrap();
        let after = store.whole_graph().unwrap();
        assert!(after
            .complete_page_names("bj", 8, editor, true, None)
            .into_iter()
            .map(|(page, _)| page)
            .collect::<Vec<_>>()
            .iter()
            .any(|p| p.name == "北京"));
        assert!(after
            .complete_page_names("bj", 8, None, true, None)
            .into_iter()
            .map(|(page, _)| page)
            .collect::<Vec<_>>()
            .is_empty());
        let builds = probes::transliteration_builds();
        for query in ["b", "be", "bei", "beij", "bj"] {
            assert!(after
                .complete_page_names(query, 8, editor, true, None)
                .into_iter()
                .map(|(page, _)| page)
                .collect::<Vec<_>>()
                .iter()
                .any(|p| p.name == "北京"));
        }
        assert_eq!(
            probes::transliteration_builds(),
            builds,
            "unchanged live baseline must not call the dictionary per keystroke"
        );
        after
            .complete_page_names("", 0, editor, false, None)
            .into_iter()
            .map(|(page, _)| page)
            .collect::<Vec<_>>();
        assert_eq!(
            probes::view_completion_name_keys_len(&after),
            0,
            "closing completion releases obsolete names"
        );
        assert!(!probes::view_transliteration_contains(&after, "北京"));
        store.close();
    }

    /// GH #151 re-review F3 (card hApslk): config and full (Rescan)
    /// publications rebuild the evaluator without its predecessor. A completion
    /// session acquired in a held older view and closed in the current one must
    /// release everywhere: the session registry has one owner, the graph.
    #[test]
    fn pinyin_completion_session_releases_across_config_and_rescan_publications() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("pages")).unwrap();
        fs::create_dir(root.path().join("logseq")).unwrap();
        fs::write(root.path().join("pages/Owner.md"), "- [[北京]]\n").unwrap();
        let store = Store::open(root.path(), Default::default()).unwrap().0;
        let read = store.page(&PageId::from("pages/Owner.md")).unwrap();
        let editor = Some(("Owner", read.doc.blocks[0].id.as_str(), "[[北京]]"));
        let sessions = |view: &WholeGraph| view.graph.completion_name_keys.lock().unwrap().len();
        let publications: [&dyn Fn(); 2] = [
            &|| {
                fs::write(
                    root.path().join("logseq/config.edn"),
                    "{:preferred-format :org}\n",
                )
                .unwrap();
                store.refresh(crate::Depth::Bytes).unwrap();
                assert_eq!(store.config().preferred_format.ext(), "org");
            },
            &|| {
                store.refresh(crate::Depth::Rebuild).unwrap();
            },
        ];
        for publish in publications {
            let held = store.whole_graph().unwrap();
            held.complete_page_names("bj", 8, editor, true, Some("session"));
            assert_eq!(sessions(&held), 1);
            publish();
            let current = store.whole_graph().unwrap();
            assert!(!Arc::ptr_eq(&held.graph, &current.graph));
            current.complete_page_names("bj", 8, editor, true, Some("session"));
            current.complete_page_names("", 0, editor, false, Some("session"));
            assert_eq!(sessions(&current), 0);
            assert_eq!(
                sessions(&held),
                0,
                "I-21: a closed session must not stay in a held pre-rebuild view"
            );
        }
        store.close();
    }

    #[test]
    fn pinyin_name_ownership_keeps_keys_until_the_last_alias_or_reference_disappears() {
        use tine_store::test_host_probes as probes;
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("pages")).unwrap();
        fs::write(root.path().join("pages/A.md"), "alias:: 北京\n- [[北京]]\n").unwrap();
        fs::write(root.path().join("pages/B.md"), "- [[北京]]\n").unwrap();
        let store = tine_store::Store::open(root.path(), Default::default())
            .unwrap()
            .0;
        let store = std::sync::Arc::new(store);
        let host_writer = crate::test_host_writer::HostWriter::start(&store);
        let before = store.whole_graph().unwrap();
        let keys = probes::view_transliteration_key_ptr(&before, "北京").unwrap();
        for page in ["A", "B"] {
            let id = PageId::from(format!("pages/{page}.md"));
            let read = store.page(&id).unwrap();
            let mut doc = read.doc;
            doc.pre_block = None;
            doc.blocks[0].raw = "body".into();
            host_writer
                .save(
                    tine_store::EditKind::ReplacePage,
                    &id,
                    tine_store::SaveBase::Existing(read.rev),
                    &doc,
                )
                .unwrap();
            let view = store.whole_graph().unwrap();
            if page == "A" {
                assert_eq!(
                    Some(keys),
                    probes::view_transliteration_key_ptr(&view, "北京")
                );
            } else {
                assert!(!probes::view_transliteration_contains(&view, "北京"));
            }
        }
        assert_eq!(
            before
                .complete_page_names("bj", 8, None, true, None)
                .into_iter()
                .map(|(page, _)| page)
                .collect::<Vec<_>>()[0]
                .name,
            "北京"
        );
        store.close();
    }

    #[test]
    fn pinyin_expansion_never_changes_saved_macro_query_results() {
        use tine_core::query::registry::Registry;
        use tine_core::query::QueryRows;
        use tine_query::ir::ExecutionContext;
        use tine_query::{parse_query_input, QueryInput};
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("pages")).unwrap();
        fs::write(root.path().join("pages/北京.md"), "- 北京\n").unwrap();
        let store = Store::open(root.path(), Default::default()).unwrap().0;
        let graph = store.whole_graph().unwrap();
        let saved = |source: &str| {
            let (query, view) = parse_query_input(
                source,
                QueryInput::MacroQuery,
                tine_config::date::JournalDate::today(),
                Registry::none(),
            );
            let IrAnswer::Result(result) = graph
                .query_ir(
                    IrRequest::Run {
                        query: &query,
                        view: &view,
                        context: &ExecutionContext::default(),
                    },
                    &crate::Cancel::default(),
                )
                .map(|answer| answer.expect("never cancelled"))
                .unwrap()
            else {
                panic!("saved evaluator result")
            };
            let QueryRows::Block { groups } = result.rows else {
                panic!("block query")
            };
            groups.len()
        };
        assert_eq!(saved(r#"(search "beijing")"#), 0);
        assert_eq!(
            saved(r#"(search "北京")"#),
            1,
            "positive saved-query control"
        );
        assert_eq!(
            graph
                .complete_page_names("beijing", 8, None, true, None)
                .into_iter()
                .map(|(page, _)| page)
                .collect::<Vec<_>>()[0]
                .name,
            "北京"
        );
        assert_eq!(
            saved(r#"(search "beijing")"#),
            0,
            "live expansion must not affect subsequent saved evaluation"
        );
        store.close();
    }

    #[test]
    fn pinyin_empty_cache_is_shared_until_a_changed_name_contains_han() {
        use tine_store::test_host_probes as probes;
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("pages")).unwrap();
        fs::write(root.path().join("pages/Notes.md"), "- 北京 body only\n").unwrap();
        let store = tine_store::Store::open(root.path(), Default::default())
            .unwrap()
            .0;
        let store = std::sync::Arc::new(store);
        let host_writer = crate::test_host_writer::HostWriter::start(&store);
        let before = store.whole_graph().unwrap();
        assert_eq!(probes::view_transliteration_len(&before), 0);
        let id = PageId::from("pages/Notes.md");
        let read = store.page(&id).unwrap();
        let mut doc = read.doc;
        doc.blocks[0].raw = "new body".into();
        host_writer
            .save(
                tine_store::EditKind::ReplacePage,
                &id,
                tine_store::SaveBase::Existing(read.rev),
                &doc,
            )
            .unwrap();
        let after = store.whole_graph().unwrap();
        assert!(probes::view_transliteration_ptr_eq(&before, &after));
        let read = store.page(&id).unwrap();
        let mut doc = read.doc;
        doc.pre_block = Some("alias:: 北京".into());
        host_writer
            .save(
                tine_store::EditKind::ReplacePage,
                &id,
                tine_store::SaveBase::Existing(read.rev),
                &doc,
            )
            .unwrap();
        let changed = store.whole_graph().unwrap();
        assert_eq!(
            changed
                .complete_page_names("bj", 8, None, true, None)
                .into_iter()
                .map(|(page, _)| page)
                .collect::<Vec<_>>()[0]
                .name,
            "北京"
        );
        assert_eq!(probes::view_transliteration_len(&changed), 1);
        store.close();
    }

    #[test]
    fn pinyin_cache_follows_guarded_alias_save_and_keeps_old_snapshot() {
        use tine_store::test_host_probes as probes;
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("pages")).unwrap();
        fs::write(root.path().join("pages/北京.md"), "alias:: 南京\n- body\n").unwrap();
        let store = tine_store::Store::open(root.path(), Default::default())
            .unwrap()
            .0;
        let store = std::sync::Arc::new(store);
        let host_writer = crate::test_host_writer::HostWriter::start(&store);
        let before = store.whole_graph().unwrap();
        assert_eq!(
            before
                .complete_page_names("nanjing", 8, None, true, None)
                .into_iter()
                .map(|(page, _)| page)
                .collect::<Vec<_>>()[0]
                .name,
            "南京"
        );
        assert!(before
            .complete_page_names("nanjing", 8, None, false, None)
            .into_iter()
            .map(|(page, _)| page)
            .collect::<Vec<_>>()
            .is_empty());
        let old_keys = probes::view_transliteration_key_ptr(&before, "北京").unwrap();
        let id = PageId::from("pages/北京.md");
        let read = store.page(&id).unwrap();
        let mut doc = read.doc;
        doc.pre_block = Some("alias:: 上海".into());
        host_writer
            .save(
                tine_store::EditKind::ReplacePage,
                &id,
                tine_store::SaveBase::Existing(read.rev),
                &doc,
            )
            .unwrap();
        let after = store.whole_graph().unwrap();
        assert!(after
            .complete_page_names("nanjing", 8, None, true, None)
            .into_iter()
            .map(|(page, _)| page)
            .collect::<Vec<_>>()
            .is_empty());
        assert_eq!(
            after
                .complete_page_names("shanghai", 8, None, true, None)
                .into_iter()
                .map(|(page, _)| page)
                .collect::<Vec<_>>()[0]
                .name,
            "上海"
        );
        assert_eq!(
            before
                .complete_page_names("nanjing", 8, None, true, None)
                .into_iter()
                .map(|(page, _)| page)
                .collect::<Vec<_>>()[0]
                .name,
            "南京"
        );
        assert!(!probes::view_transliteration_contains(&after, "南京"));
        assert_eq!(
            Some(old_keys),
            probes::view_transliteration_key_ptr(&after, "北京")
        );
        store.close();
    }

    #[test]
    fn pinyin_cache_rebuilds_from_checkpoint_without_changing_its_shape() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("pages")).unwrap();
        let page = root.path().join("pages/北京.md");
        fs::write(&page, "alias:: 南京\n- [[上海]]\n").unwrap();
        fs::File::options()
            .write(true)
            .open(&page)
            .unwrap()
            .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(3600))
            .unwrap();
        let cp = root.path().join("launch.bin");
        let open = || {
            Store::open(
                root.path(),
                OpenOptions {
                    launch_checkpoint: Some(cp.clone()),
                    ..Default::default()
                },
            )
            .unwrap()
            .0
        };
        let store = open();
        let view = store.whole_graph().unwrap();
        assert_eq!(
            view.complete_page_names("bj", 8, None, true, None)
                .into_iter()
                .map(|(page, _)| page)
                .collect::<Vec<_>>()[0]
                .name,
            "北京"
        );
        assert!(matches!(
            store.write_checkpoint_now(),
            Some(CheckpointWrite::Written { .. })
        ));
        drop(view);
        store.close();
        let reopened = open();
        let view = reopened.whole_graph().unwrap();
        assert_eq!(
            view.complete_page_names("bj", 8, None, true, None)
                .into_iter()
                .map(|(page, _)| page)
                .collect::<Vec<_>>()[0]
                .name,
            "北京"
        );
        assert_eq!(
            view.complete_page_names("nj", 8, None, true, None)
                .into_iter()
                .map(|(page, _)| page)
                .collect::<Vec<_>>()[0]
                .name,
            "南京"
        );
        assert_eq!(
            view.complete_page_names("shanghai", 8, None, true, None)
                .into_iter()
                .map(|(page, _)| page)
                .collect::<Vec<_>>()[0]
                .name,
            "上海"
        );
        assert_eq!(
            reopened.diagnostics()["checkpoint"]["load"]["outcome"],
            "loaded"
        );
        reopened.close();
    }
}
