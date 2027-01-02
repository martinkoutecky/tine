//! # A simulated world of files
//!
//! A drive in memory, other programs that use it, and all that may go wrong with either. A program under test runs in
//! it as an ordinary function making ordinary blocking calls (the trait `Files`), and between any two calls anything
//! else may happen: another program's step, a kill, a loss of power. Every such freedom is a choice, taken by chance
//! from a seed or by a search through all of them, and the list of choices repeats the run exactly.
//!
//! ```
//! use sim_world::{actors, every, Clock, Env, Files, Make, Open, Place, Settings, Sim, write_all};
//! use std::{path::Path, time::Duration};
//!
//! // A naive program: it reads, thinks, and writes the whole page in place.
//! fn save(env: &Env) {
//!     let page = Path::new("/graph/a.md");
//!     let old = env.text("/graph/a.md").unwrap();
//!     let file = env.open(page, Open { write: true, empty: true, ..Open::default() }).unwrap();
//!     write_all(env, &file, 0, format!("{old}\n- mine").as_bytes()).unwrap();
//!     env.wrote("- mine");
//! }
//!
//! let situation = |sim: &mut Sim| {
//!     sim.env().put("/graph/a.md", "- before");
//!     sim.program("tine", |env| if env.life() == 0 { save(env) });
//!     sim.other("script", |env| drop(actors::append(env, Path::new("/graph/a.md"), "- theirs")));
//!     sim.limits.kills = 1;
//!     sim.run()?;
//!     sim.check(&[Place::plain("/graph")], Duration::ZERO)
//! };
//! let failure = every(&situation, 2, 100_000).failure.expect("a kill after the truncation");
//! assert_eq!(failure.oddities(), 1);
//! println!("{failure}"); // the reason, the calls one by one, and what stands in the files
//! ```
//!
//! **Where things are.** `crates/calls`: the traits, all that a program may ask of the system. `settings`: how one drive behaves,
//! each oddity a switch, and the sets for ext4, APFS, NTFS, NFS, Android and a stick. `disk`: the drives, and what is left
//! after a loss of power. `run`: programs, turns, time, disasters, notices, faults. `actors`: Logseq, editors, Syncthing,
//! Git, scripts, agents. `texts`: who wrote and removed what, and whether it still stands. `choices`, `search`: chance,
//! every way, again, smaller.
//!
//! **Rules for a program in it.** It asks only `Files` and `Clock` for files, time and chance, and shares no memory with
//! other programs. Threads are `Env::spawn`, waiting for one another `Env::wait_for`; real threads and locks would stop
//! the world. What it holds in memory dies with it, since its main is called anew; destructors run then, and their calls
//! fail. A situation must do the same for the same choices: no `HashMap` order, no real clock.
//!
//! **What a run means.** Pick 0 is always the ordinary thing, so the number of other picks, the oddities, measures how
//! unlikely a run is; `every` goes through them by that number, and its first failure has the fewest. One step is one
//! call. Time stands still while programs run (but for 50 µs a call) unless `Limits::laggards` lets sleepers wake early.
//!
//! **What it does not show.** How a real system orders its writes in detail: `Settings` allow at least what is believed
//! possible, and content may tear anywhere where a real drive tears at 4096 bytes. Two network clients that see different
//! states of one drive, and calls that hang on an open file (by a path: `Env::hangs`). Names that are not UTF-8 (they give EILSEQ), Windows' own error numbers (a held
//! file gives EBUSY), access rights beyond may-read and may-write, sizes on the medium beyond the bytes of the contents.
//! Programs that are not made of calls to `Files`: a library that opens files itself can't run here.

pub mod actors;
mod calls;
mod choices;
mod disk;
pub mod errno;
mod events;
mod hangs;
mod run;
mod search;
mod settings;
mod texts;

pub use self::calls::*;
pub use disk::Placeholder;
pub use events::{Event, Happened};
pub use hangs::may_compute_for;
pub use run::{Env, File, Limits, Sim, Watch};
pub use search::{Failure, Searched, Situation, by_chance, every, replay, story_of, survived_panic};
pub use settings::*;
pub use texts::{Meant, Missing, Place};
