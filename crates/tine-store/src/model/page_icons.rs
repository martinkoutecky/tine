use super::*;

/// Persistent icon slots and name presence. Publication changes only the edited
/// page's rows. Presence lets ordinary missing names skip the resolver.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub(super) struct IconIndex {
    real: SharedMap<String, SharedMap<usize, ()>>,
    icons: SharedMap<String, SharedMap<usize, String>>,
    aliases: SharedMap<String, SharedMap<(PathBuf, String), String>>,
}
impl IconIndex {
    fn update(&mut self, slot: usize, entry: &PageEntry, doc: &Document, added: bool) {
        #[cfg(feature = "test-faults")]
        tine_base::cost_counters::icon_page_probe();
        let key = tine_names::page_key(&entry.name);
        if entry.kind == PageKind::Page {
            let mut real = self.real.get(&key).cloned().unwrap_or_default();
            let mut icons = self.icons.get(&key).cloned().unwrap_or_default();
            if added {
                real.insert(slot, ());
                if let Some(icon) = pre_block_icon(entry, doc) {
                    icons.insert(slot, icon);
                }
            } else {
                real.remove(&slot);
                icons.remove(&slot);
            }
            if real.is_empty() {
                self.real.remove(&key);
            } else {
                self.real.insert(key.clone(), real);
            }
            if icons.is_empty() {
                self.icons.remove(&key);
            } else {
                self.icons.insert(key.clone(), icons);
            }
        }
        for alias in crate::query::document_aliases(doc) {
            let row = (entry.path.clone(), alias.clone());
            let mut owners = self.aliases.get(&alias).cloned().unwrap_or_default();
            if added {
                owners.insert(row, key.clone());
            } else {
                owners.remove(&row);
            }
            if owners.is_empty() {
                self.aliases.remove(&alias);
            } else {
                self.aliases.insert(alias, owners);
            }
        }
    }
    pub(super) fn capture(old: Option<(&Self, &Pages)>, pages: &Pages, paths: &[String]) -> Self {
        if let Some((old, before)) = old {
            let mut next = old.clone();
            for path in paths {
                let was = before
                    .positions
                    .get(path)
                    .and_then(|&slot| before.get(slot).map(|p| (slot, p)));
                let now = pages
                    .positions
                    .get(path)
                    .and_then(|&slot| pages.get(slot).map(|p| (slot, p)));
                if let (Some((_, (a, ad))), Some((_, (b, bd)))) = (was, now) {
                    if a.kind == b.kind
                        && a.name == b.name
                        && pre_block_icon(a, ad) == pre_block_icon(b, bd)
                        && crate::query::document_aliases(ad) == crate::query::document_aliases(bd)
                    {
                        continue;
                    }
                }
                if let Some((slot, (e, d))) = was {
                    next.update(slot, e, d, false);
                }
                if let Some((slot, (e, d))) = now {
                    next.update(slot, e, d, true);
                }
            }
            next
        } else {
            let mut next = Self::default();
            for (slot, (e, d)) in pages.slots() {
                next.update(slot, e, d, true);
            }
            next
        }
    }
    fn get(&self, graph: &ReadSnapshot, path: &str) -> Option<String> {
        if let Some(slot) = graph.pages.positions.get(path) {
            let (entry, _) = graph.pages.get(*slot)?;
            if entry.kind == PageKind::Page {
                return self
                    .icons
                    .get(&tine_names::page_key(&entry.name))?
                    .get(slot)
                    .cloned();
            }
        }
        let (entry, doc) = snapshot_page_by_rel(&graph.physical_pages, None, path)?;
        pre_block_icon(entry, doc)
    }
}
impl ReadSnapshot {
    pub(crate) fn page_icons(
        &self,
        names: &[String],
        format: &tine_config::date::JournalFormat,
        resolve: impl Fn(&str) -> Option<tine_names::PageId>,
    ) -> HashMap<String, String> {
        let icons = self.icon_index.get().expect("icons built at publication");
        names
            .iter()
            .filter_map(|name| {
                let key = tine_names::page_key(name);
                if !icons.real.contains_key(&key)
                    && !icons.aliases.contains_key(&key)
                    && format.parse(name).is_none()
                {
                    return None;
                }
                let path = resolve(name)?;
                Some((name.clone(), icons.get(self, path.as_str())?))
            })
            .collect()
    }

    pub(crate) fn page_icon_at(&self, path: &str) -> Option<String> {
        self.icon_index
            .get()
            .expect("icons built at publication")
            .get(self, path)
    }
}

/// The first nonblank parser-owned icon property for this file's format.
/// O(preblock bytes + AST nodes); no graph scan or I/O.
pub(super) fn pre_block_icon(entry: &PageEntry, doc: &Document) -> Option<String> {
    let org = Format::from_path(&entry.path) == Format::Org;
    let properties =
        crate::query::page_properties::page_property_lines(doc.pre_block.as_deref()?, org);
    include_str!("../../../tine-core/src/page_icon_property.txt")
        .split_whitespace()
        .find_map(|property| {
            properties
                .iter()
                .find(|(key, value)| key.eq_ignore_ascii_case(property) && !value.trim().is_empty())
                .map(|(_, value)| value.clone())
        })
}
