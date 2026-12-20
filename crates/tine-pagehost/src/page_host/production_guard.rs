//! Store-owned path and create rules at the host's actual I/O boundary.
use super::*;

/// An admitted operation's original raw-create / DTO / move preconditions.
/// Ephemeral, bounded by its creating pages; failures keep them for retry.
pub(super) struct Creation {
    bytes: Text,
    name: Option<String>,
    source: Option<tine_names::FileId>,
}

impl ProductionIo {
    pub(in crate::page_host) fn note_creation(
        &mut self,
        page: &str,
        bytes: Text,
        name: Option<String>,
        source: Option<tine_names::FileId>,
    ) {
        self.creation_rules.insert(
            page.into(),
            Creation {
                bytes,
                name,
                source,
            },
        );
    }

    pub(super) fn creation_input(&mut self, page: &str, bytes: &Text) {
        if self
            .creation_rules
            .get(page)
            .is_some_and(|rule| rule.bytes != *bytes)
        {
            self.creation_rules.remove(page);
        }
    }

    pub(super) fn check_path(&self, path: &Path) -> IoResult<()> {
        self.bound.write_target(path).map(drop).map_err(failure)
    }

    pub(super) fn check_target(&self, path: &Path) -> IoResult<tine_store::host_seam::WriteTarget> {
        self.bound.write_target(path).map_err(failure)
    }

    pub(super) fn creating_owner(
        &self,
        page: &str,
        bytes: &Text,
        source: Option<&str>,
    ) -> IoResult<Option<String>> {
        let Some(store) = self.store.upgrade() else {
            // Isolated physical adapters have no logical graph inventory.
            return Ok(None);
        };
        let target = self.page_path(page);
        self.check_path(&target)?;
        let spelling = tine_names::PageId::from(self.spellings.spelling(page));
        let source = source.map(|source| tine_names::FileId::from(source.to_owned()));
        let rule = self
            .creation_rules
            .get(page)
            .filter(|rule| rule.bytes == *bytes);
        let name = rule.map(|rule| rule.name.as_deref());
        let source = rule
            .and_then(|rule| rule.source.as_ref())
            .or(source.as_ref());
        match tine_engine::check_creating_owner(
            &store,
            &spelling,
            bytes.as_deref(),
            self.day_proposals.get(page),
            name,
            source,
        ) {
            Ok(occupant) => Ok(occupant),
            Err(tine_store::Why::Refused(tine_store::Refusal::Twin { existing })) => {
                Ok(Some(existing.as_str().into()))
            }
            Err(tine_store::Why::Refused(tine_store::Refusal::UnreadableOwner { file })) => {
                Ok(Some(file.as_str().into()))
            }
            Err(tine_store::Why::Failed(error)) => Err(failure(error.into())),
            Err(_) => Err(failure(io::Error::other(
                "could not check creating save owner",
            ))),
        }
    }
}
