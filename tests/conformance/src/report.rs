//! Cases, their outcome and the summary. A skipped case is never a passed one.

/// Why a case did not pass.
#[derive(Debug)]
pub enum Fail {
    Wrong(String),
    /// It could not be run; the text says why.
    Skip(String),
}

impl From<String> for Fail {
    fn from(s: String) -> Fail {
        Fail::Wrong(s)
    }
}

impl From<&str> for Fail {
    fn from(s: &str) -> Fail {
        Fail::Wrong(s.into())
    }
}

pub type Check = Result<(), Fail>;

#[derive(Default)]
pub struct Report {
    /// Only cases whose name holds one of these run; empty: all.
    pub only: Vec<String>,
    /// Cases with such a beginning wait for something that is not built, the second word. One that passes all the same is a
    /// failure: it is to leave the list, and stays green from then on.
    pub not_built: &'static [(&'static str, &'static str)],
    /// Only the n-th of so many equal shares of the cases runs, beside the others.
    pub share: Option<(usize, usize)>,
    /// So many were met, whoever runs them.
    pub seen: usize,
    /// Print each case as it ends.
    pub verbose: bool,
    pub passed: Vec<String>,
    pub failed: Vec<(String, String)>,
    pub skipped: Vec<(String, String)>,
}

impl Report {
    pub fn case(&mut self, name: impl Into<String>, run: impl FnOnce() -> Check) {
        let name = name.into();
        if !self.only.is_empty() && !self.only.iter().any(|o| name.contains(o.as_str())) {
            return;
        }
        self.seen += 1;
        if self.share.is_some_and(|(n, of)| self.seen % of != n) {
            return;
        }
        let waits_for = self.not_built.iter().find(|(beginning, _)| name.starts_with(beginning)).map(|(_, what)| what);
        let done = match (run(), waits_for) {
            (Ok(()), Some(what)) => {
                Err(Fail::Wrong(format!("it passes: take it out of the list of those that wait for {what}")))
            }
            (Err(Fail::Wrong(_)), Some(what)) => Err(Fail::Skip(format!("not built yet: {what}"))),
            (done, _) => done,
        };
        match done {
            Ok(()) => self.passed.push(name),
            Err(Fail::Wrong(why)) => {
                if self.verbose {
                    println!("FAIL {name}\n{}\n", indent(&why));
                }
                self.failed.push((name, why));
            }
            Err(Fail::Skip(why)) => self.skipped.push((name, why)),
        }
    }

    pub fn and(mut self, other: Report) -> Report {
        self.passed.extend(other.passed);
        self.failed.extend(other.failed);
        self.skipped.extend(other.skipped);
        self
    }

    /// Prints the summary and gives the exit code: 0 all passed, 1 something failed, 2 only skips stand in the way.
    pub fn finish(&self, what: &str) -> i32 {
        // Skips are many and alike until the program exists: one line for each reason.
        let mut reasons: Vec<(&str, Vec<&str>)> = Vec::new();
        for (name, why) in &self.skipped {
            match reasons.iter_mut().find(|r| r.0 == why) {
                Some(r) => r.1.push(name),
                None => reasons.push((why, vec![name])),
            }
        }
        for (why, names) in reasons {
            println!(
                "SKIPPED {} case(s), {why}: {}{}",
                names.len(),
                names[0],
                if names.len() > 1 { ", ..." } else { "" }
            );
        }
        println!("{what}: {} passed, {} failed, {} skipped", self.passed.len(), self.failed.len(), self.skipped.len());
        if !self.failed.is_empty() {
            1
        } else if !self.skipped.is_empty() || self.passed.is_empty() {
            2
        } else {
            0
        }
    }
}

pub fn indent(s: &str) -> String {
    s.lines().map(|l| format!("    {l}")).collect::<Vec<_>>().join("\n")
}

/// The usual comparison: `Ok` when equal, else both sides.
pub fn same<T: PartialEq + std::fmt::Debug>(what: &str, wanted: T, given: T) -> Check {
    if wanted == given {
        Ok(())
    } else {
        Err(Fail::Wrong(format!("{what}\nwanted: {wanted:?}\ngiven:  {given:?}")))
    }
}
