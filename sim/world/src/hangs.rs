//! A program under test that computes for ever: time stands still in the world then, so no limit of steps ends the run, and
//! nothing can interrupt it. It is told with what it had done, and the tests end.
use crate::run::World;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Once, PoisonError, Weak};
use std::time::{Duration, Instant};

/// So long, in real milliseconds, a program may compute between two calls of the system.
static PATIENCE: AtomicU64 = AtomicU64::new(60_000);

/// For a test of this.
pub fn may_compute_for(patience: Duration) {
    PATIENCE.store(patience.as_millis() as u64, Ordering::Relaxed);
}

struct Watched {
    world: Weak<Mutex<World>>,
    test: String,
    steps: usize,
    since: Instant,
}
static ALL: Mutex<Vec<Watched>> = Mutex::new(vec![]);

pub(crate) fn watch(world: &Arc<Mutex<World>>) {
    static WATCH: Once = Once::new();
    WATCH.call_once(|| drop(std::thread::spawn(look)));
    let test = std::thread::current().name().unwrap_or("a thread without a name").to_owned();
    let one = Watched { world: Arc::downgrade(world), test, steps: 0, since: Instant::now() };
    let mut all = ALL.lock().unwrap_or_else(PoisonError::into_inner);
    all.retain(|w| w.world.strong_count() > 0);
    all.push(one);
}

fn look() {
    loop {
        let patience = Duration::from_millis(PATIENCE.load(Ordering::Relaxed));
        std::thread::sleep(patience / 12);
        for one in ALL.lock().unwrap_or_else(PoisonError::into_inner).iter_mut() {
            let Some(world) = one.world.upgrade() else { continue };
            let Ok(world) = world.try_lock() else { continue };
            let steps = world.steps();
            if steps != one.steps {
                (one.steps, one.since) = (steps, Instant::now());
            } else if one.since.elapsed() > patience {
                eprintln!("{} has computed for {patience:?} without a call, after {}", one.test, world.so_far());
                std::process::exit(101);
            }
        }
    }
}
