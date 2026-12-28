//! What a page's window is told: the answers to its requests and the page's text, and which texts it can name a version
//! of (`docs/storage-contract.md`, "A version names one text").
use super::{Answer, Event, Host, HostIo, Mail, Refusal, Request, Text};
use std::sync::Arc;
use tine_text::Document;

/// The keys of two blocks that stand in both versions (`HostStore::join_page`).
pub(super) type Twice = (Option<String>, String);

/// Two texts of a page as one (`HostIo::join`).
pub(super) type Joined = (Text, Arc<Document>, Vec<Twice>);

/// What a submit is joined from when its page has got another text since.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Typed {
    /// The text of the version it names; none: a version that names no text the host has.
    pub(super) text: Option<Text>,
    /// What was typed, with the keys its blocks have in the window.
    pub(super) document: Arc<Document>,
}

/// The texts of an open page its window can name a version of (`docs/storage-contract.md`): the one it types on, and
/// the one on its way to it. A newer one is sent only once the window has said that it shows that.
#[derive(Clone, Debug, Default)]
pub(super) struct Named {
    pub(super) on: Option<(u64, Text)>,
    pub(super) way: Option<(u64, Text)>,
}

impl Named {
    pub(super) fn text(&self, version: u64) -> Option<&Text> {
        let named = self.on.iter().chain(&self.way);
        named
            .filter(|(v, _)| *v == version)
            .map(|(_, text)| text)
            .next()
    }

    /// The window shows `version`.
    pub(super) fn shown(&mut self, version: u64) {
        if self.way.as_ref().is_some_and(|(v, _)| *v == version) {
            self.on = self.way.take();
        }
    }
}

impl<F: HostIo> Host<F> {
    /// Answer `request`: the page's text now is the one it names, or, when `took`, the one the window has.
    pub(super) fn answer(&mut self, request: &Request, key: &str, took: bool) {
        let page = self.pages.get(key);
        let (version, text) = page.map_or((0, None), |p| (p.version, p.buf.clone()));
        self.answer_text(request, key, took, version, text);
    }

    /// Answer `request` with the version of `text`: what the window sent, when `took`.
    pub(super) fn answer_text(
        &mut self,
        request: &Request,
        key: &str,
        took: bool,
        version: u64,
        text: Text,
    ) {
        if request.generation != self.generation {
            return;
        }
        if took && self.subscriptions.contains(key) {
            // A window that waits for this answer takes no other text, so one still on its way is never shown.
            let (on, way) = (Some((version, text)), None);
            self.named.insert(key.into(), Named { on, way });
        }
        let answer = Answer {
            id: request.id,
            generation: request.generation,
            version,
            took,
        };
        self.events.push(Event::Answer {
            page: key.into(),
            answer: answer.clone(),
        });
        self.outbox.insert(
            key.into(),
            Mail {
                page: self.pages.get(key).cloned(),
                answer: Some(answer),
                generation: self.generation,
            },
        );
    }

    /// An answer that did not take `request`, with its typed reason.
    pub(super) fn refused(&mut self, request: &Request, key: &str, reason: Refusal) {
        if request.generation == self.generation {
            self.events.push(Event::Refused {
                page: key.into(),
                id: request.id,
                reason,
            });
        }
        self.answer(request, key, false);
    }

    /// The window is gone, or another took its place: nothing is told to it any more.
    pub(super) fn window_crash(&mut self) {
        self.generation = self
            .generation
            .checked_add(1)
            .expect("generation exhausted");
        self.outbox.clear();
        self.subscriptions.clear();
        self.named.clear();
        self.switch_abort();
        // Admitted requests, including the applying worker, retain custody.
    }

    pub(super) fn receive(&mut self, page: &str) -> Option<Mail> {
        let mail = self.outbox.remove(page)?;
        // Until the failed-open answer is consumed the window is still sent,
        // so intervening page applications must coalesce into that answer.
        if mail.page.is_none() && mail.answer.is_some() {
            self.subscriptions.remove(page);
            self.named.remove(page);
        }
        Some(mail)
    }

    /// Whether the window can be sent `page`'s text now: none it has not said to show is on its way, or this is it.
    pub(super) fn sends(&self, page: &str, version: u64) -> bool {
        let way = self.named.get(page).and_then(|named| named.way.as_ref());
        way.is_none_or(|(v, _)| *v == version)
    }

    /// `page`'s text goes to its window.
    pub(super) fn sent(&mut self, page: &str, version: u64, text: Text) {
        if self.subscriptions.contains(page) {
            let named = self.named.entry(page.into()).or_default();
            if named.on.as_ref().is_none_or(|(v, _)| *v != version) {
                named.way = Some((version, text));
            }
        }
    }

    /// The window shows `version` of `page`.
    pub(super) fn shown(&mut self, page: &str, version: u64) {
        if let Some(named) = self.named.get_mut(page) {
            named.shown(version);
        }
    }
}
