//! What the user is asked and answers about another program's writes.
use super::*;

/// Whether the setting "always ask" is on, kept across a relaunch.
pub(in crate::page_host) type AlwaysAsks = Arc<Mutex<Box<dyn Fn() -> bool + Send>>>;

impl PageHost {
    /// The text page `path` had, in the places it asks about: the base of its
    /// review. None: no page asks there, or what it had is not known.
    pub fn base_text(&self, path: &PageId) -> Option<String> {
        let (key, ..) = self.try_identify(path)?;
        let base = move |state: &State<ProductionIo, SystemClock>| {
            let page = state.progress.host.pages.get(&key);
            match page.filter(|page| page.waits_for_user())?.base.clone() {
                Base::Known(text) => text,
                Base::Unknown => None,
            }
        };
        let base = self.driver.shared.read(base).ok()??;
        String::from_utf8(base.to_vec()).ok()
    }

    /// The user's answer about the words another program took out of `key`
    /// ([`MailNotice::taken`]): `put_back` makes Tine's change again in the
    /// page as it is now; else they stay out. Text of the page that is not in
    /// its file goes there first: then the call is refused, as it is when no
    /// words are named any more.
    pub fn answer_taken(
        &self,
        session: u64,
        id: u64,
        key: &str,
        put_back: bool,
    ) -> Result<(), PageRefusal> {
        let key = PageKey::from(key);
        let answer = move |state: &mut State<ProductionIo, SystemClock>| {
            if put_back {
                // The words may be back by now: then nothing is asked.
                let taken = state.progress.written.taken(&key);
                let taken = taken.ok_or(PageRefusal::NotAdmitted)?;
                if state.progress.host.holding(&key).unsaved() {
                    state.progress.save_now(&[key.clone()]);
                    return Err(PageRefusal::NotAdmitted);
                }
                let kind = RequestKind::Submit {
                    bytes: taken.saved,
                    version: STALE,
                    resolve: None,
                    from: Some(taken.from),
                };
                let request = Request {
                    id,
                    generation: 0,
                    page: key.clone(),
                    kind,
                };
                admit(state, session, request, vec![])?;
            }
            state.progress.written.answered(&key, put_back);
            Ok(())
        };
        let answered = self.driver.shared.admission(answer);
        answered.unwrap_or_else(|_| Err(stopped()))
    }
}
