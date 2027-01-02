//! Time, chance and threads of the real system: the same on all of them, but for the clock that goes on in sleep.

use crate::machine::{Machine, elapsed};
use calls::{Bell, Clock, Threads};
use std::hash::{BuildHasher, Hasher, RandomState};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

impl Clock for Machine {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }

    fn elapsed(&self) -> Duration {
        elapsed()
    }

    fn sleep(&self, time: Duration) {
        std::thread::sleep(time);
    }

    fn random(&self) -> u64 {
        // The standard library's keys come from the system's chance.
        RandomState::new().build_hasher().finish()
    }
}

impl Threads for Machine {
    fn spawn(&self, name: &str, thread: impl FnOnce(&Machine) + Send + 'static) {
        let system = self.clone();
        let started = std::thread::Builder::new().name(name.into()).spawn(move || thread(&system));
        started.expect("the system gives a thread");
    }

    fn wait(&self, bell: &Arc<Bell>, heard: u64, at_most: Duration) {
        bell.wait(heard, at_most);
    }
}
