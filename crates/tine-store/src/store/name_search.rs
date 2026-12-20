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
    use crate::CheckpointWrite;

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
    fn pinyin_expansion_never_changes_saved_macro_query_results() {
        use tine_core::query::QueryRows;
        use tine_query::ir::ExecutionContext;
        use tine_query::registry::Registry;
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
