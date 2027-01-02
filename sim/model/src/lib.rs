//! # The storage rules of `design/01-storage-rules.md` as a small program
//!
//! It is the referee: where the real `store` and `authority` do something else, one of the two is wrong, and this is
//! short enough to see which. It has never seen the core, and is never changed together with it.
//!
//! **To read:** `rule.rs` lists the rules, with the choices where the page can be read in two ways. `store.rs` is what is
//! done with files, call by call: a job reads like D3, `?` stands for "here it may die or fail". `authority.rs` is what is
//! decided in between, without calls. `world.rs` is the disk, and what a loss of power leaves of it; `others.rs` the other
//! programs; `state.rs` puts all that can come next side by side; `promises.rs` says what must hold, in the words of
//! `spec/12`. `follow.rs` holds the model beside the real store, step by step (`crates/store/src/beside_the_model.rs`). Words are `a` (was there), `a+` (typed here), `a*` (by another program).
//!
//! **To run:** `bin/build cargo test -p sim-model`. It walks through all moments of all small cases, the nearest first, so
//! what it prints is a shortest run that breaks a promise. `MOST=2000000` looks at more moments of each case, `ONLY="no
//! swap,write"` at some cases only; `-- --ignored --nocapture each_rule` leaves out each rule in turn, `OFF=Look` one.

pub mod authority;
pub mod follow;
pub mod others;
pub mod promises;
pub mod rule;
pub mod search;
pub mod state;
pub mod store;
pub mod text;
pub mod world;
