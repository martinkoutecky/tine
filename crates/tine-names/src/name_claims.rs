use crate::{
    compare_page_claimants, page_key, AliasClaims, FileId, PageEntry, PageKind, RealPageNames,
    RealPageOwners, Identity, Request, Resolved, Target,
};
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
pub struct Inventory {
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

impl Inventory {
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
        let real_names = RealPageOwners::new(Arc::new(RealPageNames::new()), &config.journals_dir);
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

    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Resolve within a captured publication without reading files or the clock.
    /// Work is bounded by the matching claims and alias declarations. An exact
    /// file outside this publication has no answer.
    pub fn resolve(&self, request: Request<'_>) -> Option<Target> {
        let legacy = matches!(request, Request::LegacyJournal(_));
        let (name, day, physical_only) = match request {
            Request::LegacyJournal(title) => {
                let day = self.format.parse(title);
                let journals = self.bucket(title, PageKind::Journal);
                let both;
                let displayed = match day {
                    None if !journals.is_empty() => {
                        both = self.both_buckets(title);
                        both.as_slice()
                    }
                    Some(day)
                        if !journals
                            .iter()
                            .any(|entry| entry.date_key == Some(day.ordinal_key())) =>
                    {
                        journals
                    }
                    _ => &[],
                };
                let entries = displayed
                    .iter()
                    .filter(|entry| day.is_none() || entry.date_key.is_some());
                if let Some((claimant, answer)) =
                    Resolved::from_claimants(&self.config.journals_dir, entries)
                {
                    return Some(Target::new(Identity::of(title, claimant.date_key), answer));
                }
                (title, day, false)
            }
            Request::Name(name) | Request::Link(name) => {
                (name, self.format.parse(name), false)
            }
            Request::Day(day) => ("", Some(day), true),
            Request::File(id) => {
                let entry = self.claimant_at(&self.root.join(id.as_str()))?;
                return Some(Target::new(
                    Identity::of(&entry.name, entry.date_key),
                    Resolved::Existing { id: id.clone(), others: Vec::new() },
                ));
            }
        };
        let ordinal = day.map(|day| day.ordinal_key());
        let identity = Identity::of(name, ordinal);
        let answer = match day {
            Some(day) => {
                let title = self.format.title(day);
                let entries = self.bucket(&title, PageKind::Journal);
                self.resolve_entries(name, entries.iter().filter(|e| e.date_key == ordinal), Some(day), physical_only)
            }
            None if legacy => Resolved::Absent {
                id: crate::proposed_file(&self.config, &self.format, name, true),
            },
            None => {
                let entries = self.both_buckets(name);
                self.resolve_entries(name, entries.iter().filter(|e| e.date_key.is_none()), None, false)
            }
        };
        Some(Target::new(identity, answer))
    }

    fn resolve_entries<'a>(
        &self,
        name: &str,
        entries: impl Iterator<Item = &'a PageEntry> + Clone,
        day: Option<JournalDate>,
        physical_only: bool,
    ) -> Resolved {
        if let Some((_, found)) = Resolved::from_claimants(&self.config.journals_dir, entries) {
            return found;
        }
        if !physical_only {
            let owners = self.alias_declarers(name, day);
            if !owners.is_empty() {
                return Resolved::Alias { owners };
            }
        }
        match day {
            Some(day) => Resolved::absent_day(&self.config, &self.format, day),
            None => Resolved::absent_page(&self.config, name),
        }
    }

    pub fn journal_format(&self) -> &JournalFormat {
        &self.format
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

    pub fn entry_for_file(&self, file: &crate::PageId) -> Option<&PageEntry> {
        self.claimant_at(&self.root.join(file.as_str()))
    }

    pub fn bucket(&self, name: &str, kind: PageKind) -> &[PageEntry] {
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
        entries.sort_by(|a, b| compare_page_claimants(&self.config.journals_dir, a, b));
        entries
    }

    pub fn alias_declarers(&self, name: &str, day: Option<JournalDate>) -> Vec<crate::PageId> {
        self.aliases.alias_declarers(
            &page_key(name),
            day,
            |key| self.format.parse(key),
            |key| self.is_ordinary(key),
        )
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
