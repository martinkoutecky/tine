use crate::{page_key, PageId};
use std::path::{Path, PathBuf};
use tine_base::persistent::Map;
use tine_config::date::JournalDate;

/// The indexed declarations and date edges held by one publication.
#[derive(Clone, Default)]
pub struct AliasClaims {
    pub(crate) owners: Map<String, Map<PathBuf, (String, u32)>>,
    pub(crate) dates: Map<String, (i64, u32)>,
    pub(crate) by_day: Map<i64, Map<String, u32>>,
}

impl AliasClaims {
    pub fn from_owners(owners: Map<String, Map<PathBuf, (String, u32)>>) -> Self {
        Self {
            owners,
            ..Self::default()
        }
    }

    /// Apply one declaration, retaining repeated spellings and the native
    /// owner path order used by the alias checkpoint.
    pub fn apply_owner(&mut self, key: &str, path: &Path, relative: &str, add: bool) {
        let key = page_key(key).into_string();
        let count = self
            .owners
            .get(&key)
            .and_then(|owners| owners.get(path))
            .map_or(0, |(_, count)| *count);
        let count = if add {
            count + 1
        } else {
            count.saturating_sub(1)
        };
        self.set_owner_at(key, path, relative.to_owned(), count);
    }

    pub(crate) fn set_owner(&mut self, key: String, relative: String, count: u32) {
        let path = PathBuf::from(&relative);
        self.set_owner_at(key, &path, relative, count);
    }

    fn set_owner_at(&mut self, key: String, path: &Path, relative: String, count: u32) {
        let mut owners = self.owners.get(&key).cloned().unwrap_or_default();
        if count == 0 {
            owners.remove(path);
        } else {
            owners.insert(path.to_owned(), (relative, count));
        }
        if owners.is_empty() {
            self.owners.remove(&key);
        } else {
            self.owners.insert(key, owners);
        }
    }

    pub(crate) fn set_day(&mut self, day: i64, key: String, count: u32) {
        let mut keys = self.by_day.get(&day).cloned().unwrap_or_default();
        if count == 0 {
            keys.remove(&key);
        } else {
            keys.insert(key, count);
        }
        if keys.is_empty() {
            self.by_day.remove(&day);
        } else {
            self.by_day.insert(day, keys);
        }
    }

    /// Keep the held scalar while a key still has any declaration. Its day
    /// can differ from a fresh build when a shared title loses a declaration.
    pub fn apply_dates(&mut self, dates: &[(String, i64)], add: bool) {
        for (key, day) in dates {
            let count = self
                .by_day
                .get(day)
                .and_then(|keys| keys.get(key))
                .copied()
                .unwrap_or(0);
            let count = if add {
                count + 1
            } else {
                count.saturating_sub(1)
            };
            self.set_day(*day, key.clone(), count);

            let count = self.dates.get(key).map_or(0, |(_, count)| *count);
            if add {
                self.dates.insert(key.clone(), (*day, count + 1));
            } else if count > 1 {
                self.dates.insert(key.clone(), (*day, count - 1));
            } else {
                self.dates.remove(key);
            }
        }
    }

    pub fn date(&self, key: &str) -> Option<i64> {
        self.dates.get(key).map(|(day, _)| *day)
    }

    pub fn date_names(&self, day: JournalDate) -> impl Iterator<Item = &String> {
        self.by_day
            .get(&day.ordinal_key())
            .into_iter()
            .flat_map(|keys| keys.iter().map(|(key, _)| key))
    }

    pub fn keys_from(&self, from: &str) -> impl Iterator<Item = &String> {
        self.owners.iter_from(from).map(|(key, _)| key)
    }

    pub fn owner_files(&self, key: &str) -> impl Iterator<Item = &PathBuf> {
        self.owners
            .get(key)
            .into_iter()
            .flat_map(|owners| owners.iter().map(|(path, _)| path))
    }

    pub fn literal_owner_path(&self, key: &str) -> Option<&String> {
        self.literal_owners(key).min()
    }

    pub fn literal_owner_paths(&self, key: &str) -> Option<Vec<String>> {
        let mut paths: Vec<_> = self.literal_owners(key).cloned().collect();
        paths.sort_unstable();
        paths.dedup();
        (!paths.is_empty()).then_some(paths)
    }

    pub fn owner_rows(&self) -> impl Iterator<Item = (&String, &Map<PathBuf, (String, u32)>)> {
        self.owners.iter()
    }

    fn literal_owners(&self, key: &str) -> impl Iterator<Item = &String> {
        self.owners
            .get(key)
            .into_iter()
            .flat_map(|owners| owners.values().map(|(relative, _)| relative))
    }

    /// Resolve owners of a folded key (or exact day), masking date
    /// contributions by ordinary parsed-page claims. Cost is proportional
    /// to the reached key memberships, plus ordering the returned paths.
    pub fn alias_declarers(
        &self,
        key: &str,
        day: Option<JournalDate>,
        parse: impl FnOnce(&str) -> Option<JournalDate>,
        ordinary: impl Fn(&str) -> bool,
    ) -> Vec<PageId> {
        let day = (key.bytes().any(|byte| byte.is_ascii_digit())
            && (day.is_some() || !ordinary(key)))
        .then(|| {
            day.or_else(|| self.date(key).map(JournalDate::from_ordinal))
                .or_else(|| parse(key))
        })
        .flatten();
        let mut owners: Vec<&String> = match day {
            Some(day) => self
                .date_names(day)
                .filter(|key| !ordinary(key))
                .flat_map(|key| self.literal_owners(key))
                .collect(),
            None => self.literal_owners(key).collect(),
        };
        owners.sort_unstable();
        owners.dedup();
        owners
            .into_iter()
            .map(|path| PageId::from(path.as_str()))
            .collect()
    }
}
