//! Files that are no notes (14, M9). The queue holds none of them: it hands a new one on to the store, and passes on what the
//! drive says of the others.
use crate::authority::{Authority, Writer};
use crate::prepare::Waiting;
use acts::Sender;
use acts::{Attached, What, Wish};
use page::{Day, Moment};
use std::io::Read;
use std::sync::mpsc::{self, Receiver};
use store::{Added, Ticket, Why};

pub(crate) struct Adding {
    ticket: Ticket,
    to: mpsc::Sender<Result<String, String>>,
}

/// What may be otherwise than it was: whoever shows it looks. Of notes it is said too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Touched {
    /// By its way from the graph's folder.
    File(String),
    /// Nobody knows: the drive tells of no changes, or a window comes to the front (D12).
    Any,
}

impl<W: Writer> Authority<W> {
    /// `pattern`: how the user wants new files to be called, see `called`. The way to the new file from the graph's folder, once it stands there whole, or why it doesn't.
    pub fn add_file(
        &mut self,
        name: &str,
        pattern: &str,
        content: Box<dyn Read + Send>,
    ) -> Receiver<Result<String, String>> {
        let (to, added) = mpsc::channel();
        // the name of one that may come back stays its own
        let name = called(name, pattern, self.time.moment);
        let is_free = |name: &String| !self.has_gone(&format!("assets/{name}"));
        let name = (1..).map(|n| store::numbered(&name, n)).find(is_free).expect("there is no end of numbers");
        self.adding.push(Adding { ticket: self.store.add(&name, content, self.approved.as_deref()), to });
        added
    }

    /// Is one of these files still on its way?
    pub(crate) fn is_to_come(&self, waiting: &Waiting) -> bool {
        let What::Attach(attach) = &waiting.wish.what else { return false };
        let is_there = self.senders.done(waiting.sender).is_some(); // whoever has gone brings none, but for these
        let comes = |a: &Attached| is_there || self.still_come.contains(&(waiting.sender, a.number));
        let is_known = |a: &Attached| a.file.is_some() || self.brought.contains_key(&(waiting.sender, a.number));
        attach.files.iter().any(|a| !is_known(a) && comes(a))
    }

    /// Those that have come are linked, the others not.
    pub(crate) fn says_what_came(&mut self, waiting: &mut Waiting) {
        let Waiting { sender, wish: Wish { what: What::Attach(attach), .. }, .. } = waiting else { return };
        for one in &mut attach.files {
            let came = self.brought.remove(&(*sender, one.number)).flatten();
            one.file = one.file.take().or(came);
        }
        attach.files.retain(|a| a.file.is_some());
    }

    /// The window has gone. What it wished for is still done, with what has come.
    pub(crate) fn brings_no_more(&mut self, sender: Sender) {
        if !self.waiting.iter().any(|w| w.sender == sender) {
            self.brought.retain(|(from, _), _| *from != sender);
        }
    }

    pub(crate) fn hear_added(&mut self, ticket: Ticket, added: Result<Added, Why>) {
        let Some(i) = self.adding.iter().position(|a| a.ticket == ticket) else { return };
        let added = added.map_err(|why| why.detail).map(|Added { path, is_new }| {
            let path = path.as_str().to_owned();
            if is_new {
                self.unused.added.insert(path.clone())
            } else {
                self.unused.added.remove(&path)
            }; // it may be in use
            path
        });
        let _ = self.adding.swap_remove(i).to.send(added); // who has asked may be gone; the file stays
    }
}

/// What every system calls a picture that is in no file.
const NO_NAME: &str = "image";

/// The name of a new file: the pattern with its own name for `<name>`, and the day and the hour for `<date>` and `<time>`; its
/// ending always stays, as it says what the file is. A picture from the clipboard has no name of its own, only `image`, by which
/// nobody finds one again: it is called by the day and the hour also where the pattern asks for neither.
fn called(name: &str, pattern: &str, now: Moment) -> String {
    let (own, ending) = store::in_two(name);
    let Moment { day: Day { year, month, day }, hour, minute, second } = now;
    let date = format!("{year:04}-{month:02}-{day:02}");
    let time = format!("{hour:02}-{minute:02}-{second:02}");
    let dated = (own == NO_NAME && !pattern.contains("<date>") && !pattern.contains("<time>"))
        .then(|| format!("{own} {date} {time}"));
    // the own name last, so that nothing in it is taken for a sign
    let stem =
        pattern.replace("<date>", &date).replace("<time>", &time).replace("<name>", dated.as_deref().unwrap_or(own));
    if stem.trim().is_empty() { name.to_owned() } else { format!("{stem}{ending}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_by_the_users_pattern() {
        let now = Moment { day: Day::new(2026, 7, 7).unwrap(), hour: 14, minute: 30, second: 5 };
        let cases = [
            ("a b.png", "<name>", "a b.png"),
            ("plan.drawio.svg", "<date> <name>", "2026-07-07 plan.drawio.svg"),
            ("image.png", "<date>_<time>", "2026-07-07_14-30-05.png"),
            ("<date>.png", "<name>", "<date>.png"),
            ("image.png", "<name>", "image 2026-07-07 14-30-05.png"),
            ("image.png", "<date> <name>", "2026-07-07 image.png"),
            ("image.png", "scan", "scan.png"),
            ("images.png", "<name>", "images.png"),
            ("README", "scan", "scan"),
            ("a.png", " ", "a.png"),
        ];
        for (name, pattern, wanted) in cases {
            assert_eq!(called(name, pattern, now), wanted, "{name} by {pattern}");
        }
    }
}
