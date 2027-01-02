//! The template that each day begins with: once a day and device, when all has been read (06, N14).
use crate::authority::{Authority, Writer};
use crate::prepare::Waiting;
use crate::senders::{Answered, Ask};
use acts::{BeginDay, Cursor, Expects, Given, MayChange, Sender, Told, What, Who, Wish};
use page::{Answer, Day, Filling, from_template};
use rules::{PageId, Run};
use std::time::Duration;

/// Of so many days it is remembered: a clock may go back, or have been wrong.
const REMEMBERED: usize = 10;
/// So long what is put on today waits until its template stands there, for which all has to be read. Its text may stand
/// nowhere else (Q31), so then it comes without, and the template below it.
pub(crate) const FOR_THE_TEMPLATE: Duration = Duration::from_secs(5);

#[derive(Default)]
pub(crate) struct Today {
    /// The days that have been begun on this device, the last one at the end. `None`: nobody has said it yet, and none is
    /// begun.
    begun: Option<Vec<Day>>,
    /// Its template is on its way.
    under_way: Option<UnderWay>,
    /// Begun, and what came of it may not be in its file yet.
    to_tell: Option<PageId>,
    /// It could not be done: not tried again before the next start.
    given_up: Option<Day>,
    /// Tine itself wishes for it.
    me: Option<(Sender, u32)>,
    asked: u64,
}

struct UnderWay {
    day: Day,
    page: PageId,
    ask: Ask,
}

impl<W: Writer> Authority<W> {
    /// These days were begun before.
    pub(crate) fn hear_begun(&mut self, days: Vec<Day>) {
        self.today.begun = Some(days);
    }

    /// Does today still get its template?
    fn is_today_to_begin(&self) -> bool {
        let today = self.time.moment.day;
        self.settings.journals
            && self.settings.day_template.is_some()
            && self.today.begun.as_ref().is_some_and(|days| !days.contains(&today))
            && self.today.given_up != Some(today)
            && !self.is_replaced
            && self.ending.is_none()
    }

    /// What is put on today from outside comes behind the template (06). Who types never waits.
    pub(crate) fn comes_after_the_template(&self, wish: &Wish) -> bool {
        let day = match &wish.what {
            What::Add(add) => self.directory.day_of(add.page),
            What::CreatePage(create) => self.directory.day_of(create.page),
            What::Carry(_) | What::Capture(_) => {
                let day = wish.given.time.day;
                Some(day).filter(|day| self.name_where_it_goes(wish) == Some(self.directory.name_of_day(*day)))
            }
            _ => None,
        };
        day == Some(self.time.moment.day) && self.is_today_to_begin()
    }

    /// Of an act that finds its page by a name: tasks go to the day on which this was wished for, also if midnight has passed since
    /// (06), and so does a capture for which nothing else is said (15).
    fn name_where_it_goes(&self, wish: &Wish) -> Option<String> {
        let day = wish.given.time.day;
        match &wish.what {
            What::Carry(_) => Some(self.directory.name_of_day(day)),
            What::Capture(capture) => Some(capture.goes_to(day, &self.settings)),
            _ => None,
        }
    }
    pub(crate) fn where_it_goes(&self, wish: &Wish) -> Option<PageId> {
        match self.directory.page_named(&self.name_where_it_goes(wish)?) {
            Answer::Is(page) => page,
            Answer::NotYet => None,
        }
    }
    pub(crate) fn begin_where_it_goes(&mut self, wish: &Wish) {
        let Some(name) = self.name_where_it_goes(wish) else { return };
        if self.directory.page_named(&name) == Answer::Is(None) {
            self.page_without_file(&name);
        }
    }

    pub(crate) fn begins_today(&mut self) {
        self.has_begun();
        if self.today.under_way.is_some() || !self.is_today_to_begin() || !self.unread.is_empty() {
            return;
        }
        // with no window open nobody sees the day before something is put on it
        let is_seen = self.senders.iter().any(|(_, one)| one.is_window);
        if !is_seen && !self.waiting.iter().any(|w| self.comes_after_the_template(&w.wish)) {
            return;
        }
        let day = self.time.moment.day;
        let name = self.settings.day_template.clone().expect("today is to begin");
        let template = match self.directory.template_named(&name, &self.pages) {
            Answer::NotYet => return,
            Answer::Is(None) => {
                self.tell_all(vec![Told::NoTemplate { name, day: self.directory.name_of_day(day) }]);
                return self.is_begun(day, None);
            }
            Answer::Is(Some(at)) => at,
        };
        let title = self.directory.name_of_day(day);
        let page = match self.directory.page_named(&title) {
            Answer::NotYet => return,
            Answer::Is(Some(page)) => page,
            Answer::Is(None) => self.page_without_file(&title),
        };
        let kind = self.pages.get(page).map_or(self.settings.preferred_kind, |page| page.kind());
        let filling = Filling { now: self.time.moment, page: &title, kind, settings: &self.settings };
        let from = self.pages.get(template.0).and_then(|p| Some((p, p.position(template.1)?)));
        let blocks = from.map(|(page, root)| from_template(page, root, &filling)).unwrap_or_default();
        let ask = self.wishes_for(BeginDay { page, blocks });
        self.today.under_way = Some(UnderWay { day, page, ask });
    }

    fn wishes_for(&mut self, what: BeginDay) -> Ask {
        let what = What::BeginDay(what);
        if self.today.me.is_none() {
            let (sender, writer) = self.senders.connect(false);
            self.today.me = Some((sender, writer));
        }
        let (sender, writer) = self.today.me.as_ref().expect("just made");
        let given = Given {
            time: self.time.moment,
            stamps: Run::none_of(*writer),
            cursor: Cursor::Stays,
            within: None,
            composition: None,
            pressed: None,
            links: vec![],
        };
        let wish = Wish {
            what,
            given,
            from: Who::Tine,
            because_of: None,
            expects: Expects::Nothing,
            may_change: MayChange::Everything,
        };
        self.today.asked += 1;
        let ask = Ask::Ticket(self.today.asked);
        self.asked += 1;
        self.waiting.push(Waiting::new(*sender, ask, wish, self.asked, self.time.since_start));
        ask
    }

    fn has_begun(&mut self) {
        let (Some(under_way), Some((me, _))) = (&self.today.under_way, &self.today.me) else { return };
        let Some(answered) = self.senders.answered(*me, under_way.ask) else { return };
        let (day, page) = (under_way.day, under_way.page);
        self.today.under_way = None;
        match answered {
            Answered::Accepted(_) => self.is_begun(day, Some(page)),
            Answered::Refused(_) => self.today.given_up = Some(day),
        }
    }

    fn is_begun(&mut self, day: Day, page: Option<PageId>) {
        let days = self.today.begun.get_or_insert_default();
        days.push(day);
        days.drain(..days.len().saturating_sub(REMEMBERED));
        self.today.to_tell = page;
        if page.is_none() {
            self.out.begun = self.today.begun.clone();
        }
    }

    /// Whoever remembers it hears of it when the template is in the file: if all ends before, it comes again.
    pub(crate) fn tells_what_has_begun(&mut self) {
        if self.today.to_tell.is_some_and(|page| !self.owing.contains(&page)) {
            self.today.to_tell = None;
            self.out.begun = self.today.begun.clone();
        }
    }

    /// Midnight.
    pub(crate) fn next_day(&self) -> Option<Duration> {
        let waits = self.settings.journals && self.settings.day_template.is_some() && self.today.begun.is_some();
        let now = self.time.moment;
        let gone = (u64::from(now.hour) * 60 + u64::from(now.minute)) * 60 + u64::from(now.second);
        waits.then(|| self.time.since_start + Duration::from_secs(86_400_u64.saturating_sub(gone).max(1)))
    }
}
