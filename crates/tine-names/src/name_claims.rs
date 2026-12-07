use crate::{
    compare_page_claimants, page_key, AliasClaims, FileId, NameOwners, PageEntry, PageKind,
    RealPageNames, RealPageOwners,
};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tine_base::persistent::Map;
use tine_config::{
    date::{JournalDate, JournalFormat},
    Config,
};

/// Discovered physical file claims, ordered within each typed name bucket.
pub type ClaimantMap = Map<(bool, String), Vec<PageEntry>>;
/// The typed discovery bucket holding a particular physical path.
pub type ClaimantPaths = Map<PathBuf, (PageKind, String)>;

/// The inputs of the name resolver at one captured publication.
#[derive(Clone)]
pub struct NameClaims {
    pub(crate) root: PathBuf,
    pub(crate) config: Arc<Config>,
    pub(crate) format: Arc<JournalFormat>,
    pub(crate) claimants: Arc<ClaimantMap>,
    pub(crate) paths: Arc<ClaimantPaths>,
    pub(crate) ordinary: OrdinaryClaims,
    pub(crate) aliases: AliasClaims,
    pub(crate) unreadable: Arc<Vec<(FileId, String)>>,
}

#[derive(Clone)]
pub(crate) enum OrdinaryClaims {
    Parsed(RealPageOwners),
    Mask(Map<String, ()>),
}

impl NameClaims {
    pub fn new(
        root: PathBuf,
        config: Arc<Config>,
        format: Arc<JournalFormat>,
        claimants: Arc<ClaimantMap>,
        paths: Arc<ClaimantPaths>,
        real_names: RealPageOwners,
        aliases: AliasClaims,
        unreadable: Arc<Vec<(FileId, String)>>,
    ) -> Self {
        Self {
            root,
            config,
            format,
            claimants,
            paths,
            ordinary: OrdinaryClaims::Parsed(real_names),
            aliases,
            unreadable,
        }
    }

    pub fn empty(config: Config) -> Self {
        let format = Arc::new(config.journal_format());
        let real_names = RealPageOwners::new(Arc::new(RealPageNames::new()), config.journals_dir());
        Self::new(
            PathBuf::new(),
            Arc::new(config),
            format,
            Arc::default(),
            Arc::default(),
            real_names,
            AliasClaims::default(),
            Arc::default(),
        )
    }

    pub fn claimants(&self) -> &Arc<ClaimantMap> {
        &self.claimants
    }

    pub fn name_by_path(&self) -> &Arc<ClaimantPaths> {
        &self.paths
    }

    pub fn claimant_at(&self, path: &Path) -> Option<&PageEntry> {
        let (kind, name) = self.paths.get(path)?;
        self.bucket(name, *kind)
            .iter()
            .find(|entry| entry.path == path)
    }

    pub fn bucket(&self, name: &str, kind: PageKind) -> &[PageEntry] {
        #[cfg(feature = "test-faults")]
        tine_base::cost_counters::name_index_read();
        self.claimants
            .get(&(kind == PageKind::Journal, page_key(name)))
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    pub fn both_buckets(&self, name: &str) -> Vec<PageEntry> {
        let mut entries: Vec<_> = [PageKind::Page, PageKind::Journal]
            .into_iter()
            .flat_map(|kind| self.bucket(name, kind).iter().cloned())
            .collect();
        entries.sort_by(|a, b| compare_page_claimants(self.config.journals_dir(), a, b));
        entries
    }

    pub fn alias_declarers(&self, name: &str, day: Option<JournalDate>) -> Vec<crate::PageId> {
        #[cfg(feature = "test-faults")]
        tine_base::cost_counters::name_index_read();
        self.aliases.alias_declarers(
            &page_key(name),
            day,
            |key| self.format.parse_stem(key),
            |key| self.is_ordinary(key),
        )
    }

    /// The inputs a rewrite can amend before choosing a name's owner.
    pub fn rewrite_owners(
        &self,
        name: &str,
        day_spellings: impl FnOnce(JournalDate, &str) -> Vec<String>,
    ) -> NameOwners {
        let lookup = crate::claim_lookup(&self.format, name, PageKind::Page);
        let day = lookup.day.map(JournalDate::from_ordinal);
        let spellings = match day {
            Some(day) => {
                let mut keys = day_spellings(day, &lookup.name);
                keys.push(page_key(name));
                let mut seen = HashSet::new();
                keys.retain(|key| seen.insert(key.clone()));
                keys
            }
            None => vec![page_key(name)],
        };
        NameOwners {
            claimants: crate::claimants(self, &lookup),
            declarers: self.alias_declarers(name, day),
            spellings,
            journals_dir: self.config.journals_dir().to_owned(),
        }
    }

    pub(crate) fn is_ordinary(&self, key: &str) -> bool {
        match &self.ordinary {
            OrdinaryClaims::Parsed(owners) => owners.is_ordinary(key),
            OrdinaryClaims::Mask(mask) => mask.contains_key(key),
        }
    }

    pub fn unreadable(&self) -> &Arc<Vec<(FileId, String)>> {
        &self.unreadable
    }
}
