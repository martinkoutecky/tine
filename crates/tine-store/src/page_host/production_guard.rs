//! Store-owned path and create rules at the host's actual I/O boundary.
use super::*;
use crate::transaction::WriteEngine;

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
        // Shared with the Store, so attachment captures no redundant identity
        // and cannot accept a replacement since Store::open.
        crate::model::checked_write_target(
            &self.graph,
            path,
            "graph root",
            Some(&self.root_binding),
        )
        .map(drop)
        .map_err(failure)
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
        if let Some(proposal) = self.day_proposals.get(page) {
            return store
                .check_journal_create(
                    proposal,
                    &tine_names::PageId::from(self.spellings.spelling(page)),
                )
                .map(|occupant| occupant.map(|id| id.to_string()))
                .map_err(|error| failure(crate::io_error::store_error(error)));
        }
        let file = tine_names::FileId::from(self.spellings.spelling(page));
        let source = source.map(|source| tine_names::FileId::from(source.to_owned()));
        // A retained raw create or binary rescue keeps opaque bytes, as its
        // transaction does. Only decodable text contributes a preamble name;
        // the filename identity and unreadable-owner rules still apply.
        let text = std::str::from_utf8(bytes.as_deref().unwrap_or_default()).unwrap_or("");
        let proposed = store.graph.entry_for_path_in(&target, Some(text));
        let rule = self
            .creation_rules
            .get(page)
            .filter(|rule| rule.bytes == *bytes);
        let name = match rule {
            Some(rule) => rule.name.as_deref(),
            None => proposed.as_ref().map(|entry| entry.name.as_str()),
        };
        let source = rule
            .and_then(|rule| rule.source.as_ref())
            .or(source.as_ref());
        match store
            .page_plan(None)
            .creating_save_owner(&file, name, source)
        {
            Ok(()) => Ok(None),
            Err(crate::Why::Refused(crate::Refusal::Twin { existing })) => {
                Ok(Some(existing.as_str().into()))
            }
            Err(crate::Why::Refused(crate::Refusal::UnreadableOwner { file })) => {
                Ok(Some(file.as_str().into()))
            }
            Err(_) => Err(failure(io::Error::other(
                "could not check creating save owner",
            ))),
        }
    }
}
