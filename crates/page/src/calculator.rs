//! A block of `calc`: a sum on each line, and beside each what comes out. spec/03, "A calculator"; design/11-page.md

mod decimal;
mod show;
mod sum;

use decimal::{Decimal, Store};
use serde::{Deserialize, Serialize};
use show::Look;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use sum::{Binary, Function, Step};
use ts_rs::TS;

/// What stands beside a line of a calculator.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Beside {
    Nothing,
    Result(String),
    Marked(NoResult),
}

/// Why a line has none.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum NoResult {
    /// It is no sum: the bytes of the line from the first that could not be read.
    NotRead(Range<usize>),
    /// A name that no line above has given: its place in the line.
    NoSuchName(Range<usize>),
    /// A name that a line above was to give, but that has no result itself: the name, and which line of the sums it is, from 1.
    NamedInVain(String, usize),
    /// A comma that parts no thousands, `3,5`: with the number as it is to be written, if one can tell.
    Comma(Option<String>),
    /// `PI` and `E` can't be given another value.
    Fixed,
    /// `1 / 0`, the root of a negative number and the like.
    NoNumber,
    /// Beyond the limits below.
    TooLarge,
}

/// The limits, in bytes and lines. A file may hold anything.
const TEXT: usize = 100_000;
const LINES: usize = 5_000;
const LINE: usize = 10_000;
/// The work of one text, in the units of `Store`: some 100 ms, and well below 20 MB.
const WORK: u64 = 100_000_000;

/// One answer for each line of the text between the fences.
pub fn calculate(code: &str) -> Vec<Beside> {
    let lines = code.split_terminator('\n');
    if code.len() > TEXT || lines.clone().nth(LINES).is_some() {
        // made to its length at once: a list that grows takes twice the memory
        return vec![Beside::Marked(NoResult::TooLarge); lines.count()];
    }
    let mut sheet =
        Sheet { names: HashMap::new(), in_vain: HashMap::new(), look: Look::new(), store: Store::new(WORK) };
    lines.enumerate().map(|(i, line)| sheet.beside(line, i + 1)).collect()
}

/// What the lines above have left for the next one.
struct Sheet<'a> {
    /// `last` is one of them.
    names: HashMap<&'a str, Rc<Decimal>>,
    /// Those that a marked line was to give, and which.
    in_vain: HashMap<&'a str, usize>,
    look: Look,
    store: Store,
}

impl<'a> Sheet<'a> {
    fn beside(&mut self, line: &'a str, number: usize) -> Beside {
        let answer =
            if self.store.is_empty || line.len() > LINE { Err(NoResult::TooLarge) } else { self.answer(line, number) };
        match answer {
            Ok(None) => Beside::Nothing,
            Ok(Some(result)) => Beside::Result(result),
            Err(why) => Beside::Marked(why),
        }
    }

    fn answer(&mut self, line: &'a str, number: usize) -> Result<Option<String>, NoResult> {
        // a comment runs from `#` to the end
        let text = line.split_once('#').map_or(line, |(sum, _)| sum).trim_end();
        let value = match text.trim_start().strip_prefix(':') {
            Some(command) => {
                self.look.change(command, text.len() - command.len())?;
                self.names.get("last").cloned()
            }
            None if text.is_empty() => None,
            None => Some(self.work_out(text).inspect_err(|why| self.forget(text, number, why))?),
        };
        value.map(|value| self.look.show(&value, &mut self.store)).transpose()
    }

    /// A sum or an assignment. Only one that comes out changes a name.
    fn work_out(&mut self, text: &'a str) -> Result<Rc<Decimal>, NoResult> {
        let sum = sum::read(text)?;
        let target = sum.target.map(|at| &text[at]);
        if matches!(target, Some("PI" | "E")) {
            return Err(NoResult::Fixed);
        }
        let value = self.value(&sum.steps, text)?;
        if let Some(name) = target {
            self.gives(name, value.clone());
        }
        self.gives("last", value.clone());
        Ok(value)
    }

    fn gives(&mut self, name: &'a str, value: Rc<Decimal>) {
        self.in_vain.remove(name);
        self.names.insert(name, value);
    }

    /// A name whose line is marked has no value: no line below goes on with an older one.
    fn forget(&mut self, text: &'a str, number: usize, why: &NoResult) {
        if let Some(name) = sum::target(text) {
            self.names.remove(&text[name.clone()]);
            self.in_vain.insert(&text[name], number);
        }
        // Logseq reads such a line as another number, so what follows would differ from it quietly
        if matches!(why, NoResult::Comma(_)) {
            self.names.remove("last");
            self.in_vain.insert("last", number);
        }
    }

    fn value(&mut self, steps: &[Step], text: &str) -> Result<Rc<Decimal>, NoResult> {
        let store = &mut self.store;
        let mut stack: Vec<Rc<Decimal>> = Vec::new();
        for step in steps {
            let number = match step {
                &Step::Number { radix, whole, part, exponent, percent } => {
                    Decimal::from_digits(radix, whole, part, exponent, percent, store)?
                }
                Step::Mixed([whole, above, below]) => {
                    let mut read = |digits| Decimal::from_digits(10, digits, "", 0, false, store);
                    let (whole, above, below) = (read(whole)?, read(above)?, read(below)?);
                    whole.plus(&above.divided(&below, store)?, store)?
                }
                Step::Name(at) => {
                    let value = match &text[at.clone()] {
                        "PI" => Rc::new(Decimal::from_digits(10, "3", "14159265358979323846", 0, false, store)?),
                        "E" => Rc::new(Decimal::from_digits(10, "2", "71828182845904523536", 0, false, store)?),
                        name => match (self.names.get(name), self.in_vain.get(name)) {
                            (Some(value), _) => value.clone(),
                            (_, Some(line)) => return Err(NoResult::NamedInVain(name.to_owned(), *line)),
                            _ => return Err(NoResult::NoSuchName(at.clone())),
                        },
                    };
                    stack.push(value);
                    continue;
                }
                Step::Negate => pop(&mut stack)?.negated(store)?,
                Step::Factorial => pop(&mut stack)?.factorial(store)?,
                Step::Call(Function::Abs) => pop(&mut stack)?.absolute(store)?,
                Step::Call(Function::Sqrt) => pop(&mut stack)?.root(store)?,
                Step::Call(Function::Float(f)) => pop(&mut stack)?.through(*f, store)?,
                Step::Binary(binary) => {
                    let (right, left) = (pop(&mut stack)?, pop(&mut stack)?);
                    match binary {
                        Binary::Plus => left.plus(&right, store)?,
                        Binary::Minus => left.minus(&right, store)?,
                        Binary::Times => left.times(&right, store)?,
                        Binary::Divided => left.divided(&right, store)?,
                        Binary::Modulo => left.remainder(&right, store)?,
                        Binary::Power => left.power(&right, store)?,
                    }
                }
            };
            stack.push(Rc::new(number));
        }
        pop(&mut stack)
    }
}

/// The steps of a sum that was read leave a number for each that takes one.
fn pop(stack: &mut Vec<Rc<Decimal>>) -> Result<Rc<Decimal>, NoResult> {
    stack.pop().ok_or(NoResult::NoNumber)
}
