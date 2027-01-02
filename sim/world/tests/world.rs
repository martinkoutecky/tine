//! Each oddity does what `world.md` says, each disaster leaves what it may leave, each actor does its deed.

use sim_world::*;
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

type Checked = Result<(), String>;

fn p(path: &str) -> &Path {
    Path::new(path)
}

fn error<T>(result: std::io::Result<T>) -> i32 {
    result.err().map_or(0, |e| e.raw_os_error().unwrap_or(-1))
}

const WRITE: Open = Open { write: true, make: Make::IfMissing, empty: false, follow: false };

/// One ordinary run.
fn once(situation: impl Fn(&mut Sim) -> Checked) {
    if let Some(failure) = replay(&situation, &[]) {
        panic!("{failure}");
    }
}

/// Looks at a drive with these settings, outside of a run.
fn on(settings: Settings, look: impl Fn(&Env)) {
    once(|sim| {
        sim.env().set("/", |s| *s = settings.clone());
        look(&sim.env());
        Ok(())
    });
}

/// All that can be left of `/g` over all runs with at most so many oddities.
fn outcomes(oddities: usize, situation: impl Fn(&mut Sim) -> Checked) -> BTreeSet<String> {
    let all = RefCell::new(BTreeSet::new());
    let searched = every(
        &|sim| {
            situation(sim)?;
            let env = sim.env();
            let files = env.files("/g").into_iter().map(|f| format!("{}={}", &f[3..], env.text(&f).unwrap()));
            all.borrow_mut().insert(files.collect::<Vec<_>>().join(" "));
            Ok(())
        },
        oddities,
        1_000_000,
    );
    assert!(searched.complete);
    if let Some(failure) = searched.failure {
        panic!("{failure}");
    }
    all.into_inner()
}

fn set(all: &[&str]) -> BTreeSet<String> {
    all.iter().map(|s| s.to_string()).collect()
}

// ---- Loss of power and kills

/// A page is written anew by `main`; then the power may fail, at any call.
fn power(settings: fn() -> Settings, main: fn(&Env)) -> impl Fn(&mut Sim) -> Checked {
    move |sim| {
        sim.env().set("/", |s| *s = settings());
        sim.env().put("/g/a", "old");
        sim.program("it", move |env| {
            if env.life() == 0 {
                main(env)
            }
        });
        sim.limits.power_losses = 1;
        sim.run()
    }
}

fn write_and_rename(env: &Env) {
    write_all(env, &env.open(p("/g/t"), WRITE).unwrap(), 0, b"news").unwrap();
    env.rename(p("/g/t"), p("/g/a"), Rename::Over).unwrap();
}

#[test]
fn what_is_left_of_a_rename_without_a_flush() {
    let zeros = "\0\0\0\0";
    let before = ["a=old", "a=old t=", "a=old t=ne", "a=old t=news", &format!("a=old t={zeros}")];
    let after = ["a=", "a=ne", "a=news", &format!("a={zeros}")];
    assert_eq!(outcomes(9, power(Settings::plain, write_and_rename)), set(&[&before[..], &after].concat()));
    assert_eq!(outcomes(9, power(Settings::ext4, write_and_rename)), set(&[&before[..], &["a=news"]].concat()));
    // On a stick the rename may be kept by half.
    let torn = outcomes(9, power(Settings::exfat, write_and_rename));
    assert!(torn.contains("a=old") && torn.contains("a=news t=news"), "{torn:?}");
    // On NFS, the server has the names, and closing the file has sent the content.
    let nfs = |env: &Env| {
        let file = env.open(p("/g/t"), WRITE).unwrap();
        write_all(env, &file, 0, b"news").unwrap();
        env.pause();
        drop(file);
        env.rename(p("/g/t"), p("/g/a"), Rename::Over).unwrap();
    };
    assert_eq!(outcomes(9, power(Settings::nfs, nfs)), set(&[&before[1..], &["a=news"]].concat()));
}

#[test]
fn what_was_flushed_stays() {
    let flushed: fn(&Env) = |env| {
        env.removed("old");
        let file = env.open(p("/g/t"), WRITE).unwrap();
        write_all(env, &file, 0, b"news").unwrap();
        env.flush(&file).unwrap();
        env.rename(p("/g/t"), p("/g/a"), Rename::Over).unwrap();
        let _ = env.flush_folder(p("/g"));
        env.wrote("news");
    };
    for settings in [Settings::plain, Settings::ext4, Settings::apfs, Settings::ntfs, Settings::nfs, Settings::exfat] {
        let situation = |sim: &mut Sim| {
            power(settings, flushed)(sim)?;
            sim.check(&[Place::plain("/g")], Duration::ZERO)
        };
        let searched = every(&situation, 9, 1_000_000);
        assert!(searched.complete && searched.failure.is_none(), "{}", searched.failure.unwrap());
    }
}

#[test]
fn a_flush_that_failed_keeps_nothing_later() {
    let left = outcomes(3, |sim| {
        sim.env().put("/g/a", "");
        sim.env().set("/", |s| s.faults = vec![Fault::Io]);
        sim.limits.faults = 1;
        sim.limits.power_losses = 1;
        sim.program("it", |env| {
            let Ok(file) = env.open(p("/g/a"), WRITE) else {
                return;
            };
            if env.life() > 0 {
                return;
            }
            if write_all(env, &file, 0, b"x").is_ok() && env.flush(&file).is_err() && env.flush(&file).is_ok() {
                env.put("/g/said", "safe");
            }
        });
        sim.run()
    });
    assert!(left.contains("a= said=safe"), "{left:?}");
}

#[test]
fn renames_between_folders_need_both_flushed() {
    let left = outcomes(9, |sim| {
        sim.env().put("/g/x/a", "1");
        sim.env().put("/g/y/b", "2");
        sim.limits.power_losses = 1;
        sim.program("it", |env| {
            if env.life() == 0 {
                env.rename(p("/g/x/a"), p("/g/y/a"), Rename::Over).unwrap();
                env.flush_folder(p("/g/y")).unwrap();
            }
        });
        sim.run()
    });
    assert_eq!(left, set(&["x/a=1 y/b=2", "y/a=1 y/b=2", "x/a=1 y/a=1 y/b=2"]));
}

#[test]
fn a_kill_keeps_what_was_written_and_frees_the_lock() {
    let left = outcomes(3, |sim| {
        sim.env().put("/g/a", "");
        sim.limits.kills = 2;
        sim.program("it", |env| {
            let file = env.open(p("/g/a"), WRITE).unwrap();
            env.lock(&file, false).expect("the dead one has no lock any more");
            write_all(env, &file, env.stat_file(&file).unwrap().len, format!("{}", env.life()).as_bytes()).unwrap();
            env.pause();
        });
        sim.run()
    });
    assert_eq!(left, set(&["a=0", "a=1", "a=2", "a=01", "a=02", "a=12", "a=012"]));
}

/// The other one changes the file while the killed one is off, and after it is back, and before it died.
#[test]
fn others_go_on_while_a_program_is_off() {
    let left = outcomes(1, |sim| {
        sim.env().put("/g/a", "");
        sim.limits.kills = 1;
        sim.program("it", |env| {
            env.edit("/g/a", |old| format!("{old}{}", env.life()));
            env.sleep(Duration::from_secs(10));
        });
        sim.other("other", |env| {
            env.sleep(Duration::from_secs(5));
            env.edit("/g/a", |old| format!("{old}x"));
        });
        sim.run()
    });
    assert_eq!(left, set(&["a=0x", "a=01x", "a=0x1", "a=1x", "a=x1"]));
}

/// Destructors of a killed program run, but change nothing.
#[test]
fn a_dead_program_reaches_nothing() {
    struct CleanUp(Env);
    impl Drop for CleanUp {
        fn drop(&mut self) {
            let _ = self.0.remove(p("/g/a"));
        }
    }
    let left = outcomes(1, |sim| {
        sim.env().put("/g/a", "x");
        sim.limits.kills = 1;
        sim.program("it", |env| {
            if env.life() == 0 {
                let _clean = CleanUp(env.clone());
                env.pause();
            }
        });
        sim.run()
    });
    assert_eq!(left, set(&["", "a=x"]));
}

// ---- Turns

#[test]
fn all_orders_are_tried() {
    let left = outcomes(9, |sim| {
        sim.env().put("/g/a", "");
        for name in ["1", "2", "3"] {
            sim.other(name, move |env| env.edit("/g/a", |old| format!("{old}{name}")));
        }
        sim.run()
    });
    assert_eq!(left, set(&["a=123", "a=132", "a=213", "a=231", "a=312", "a=321"]));
}

#[test]
fn a_run_repeats_itself() {
    let situation = |sim: &mut Sim| {
        busy(sim, Settings::android().troubled());
        sim.run()?;
        Err("to see the story".into())
    };
    for seed in 0..200 {
        let found = by_chance(&situation, seed..seed + 1).unwrap();
        let again = replay(&situation, &found.picks).unwrap();
        assert_eq!(found.story, again.story);
    }
}

#[test]
fn threads_wait_for_each_other_and_time_passes() {
    once(|sim| {
        sim.program("it", |env| {
            let count = Arc::new(AtomicU32::new(0));
            let same = count.clone();
            env.spawn(move |env| {
                env.sleep(Duration::from_secs(5));
                same.store(1, Ordering::Relaxed);
            });
            let before = env.elapsed();
            env.wait_for(move || count.load(Ordering::Relaxed) == 1);
            assert_eq!(env.elapsed() - before, Duration::from_secs(5));
        });
        sim.run()
    });
}

#[test]
fn what_never_ends_is_a_failure() {
    let why = |situation: Situation| replay(situation, &[]).unwrap().why;
    let waits = |sim: &mut Sim| {
        sim.program("it", |env| env.wait_for(|| false));
        sim.run()
    };
    assert_eq!(why(&waits), "waits for ever: it");
    let turns = |sim: &mut Sim| {
        sim.program("it", |env| {
            loop {
                env.pause()
            }
        });
        sim.run()
    };
    assert!(why(&turns).starts_with("no end"));
    let panics = |sim: &mut Sim| {
        sim.program("it", |env| {
            env.pause();
            panic!("no {}", 1)
        });
        sim.run()
    };
    let why = why(&panics);
    assert!(why.starts_with("panic at ") && why.ends_with(": no 1"), "{why}");
}

#[test]
fn a_sleeper_may_wake_early_only_with_laggards() {
    let situation = |laggards: bool| {
        move |sim: &mut Sim| {
            sim.env().put("/g/a", "");
            sim.program("slow", |env| env.edit("/g/a", |old| format!("{old}1")));
            sim.other("sleeper", |env| {
                env.sleep(Duration::from_secs(9));
                env.edit("/g/a", |old| format!("{old}2"));
            });
            sim.limits.laggards = laggards;
            sim.run()
        }
    };
    assert_eq!(outcomes(9, situation(false)), set(&["a=12"]));
    assert_eq!(outcomes(9, situation(true)), set(&["a=12", "a=21"]));
}

#[test]
fn the_clock_may_jump() {
    let back = Rc::new(Cell::new(false));
    let seen = back.clone();
    let situation = move |sim: &mut Sim| {
        let seen = seen.clone();
        sim.limits.clock_jumps = 1;
        sim.program("it", move |env| {
            let (day, time) = (env.now(), env.elapsed());
            env.pause();
            env.pause();
            seen.set(seen.get() | (env.now() < day));
            assert!(env.elapsed() >= time);
        });
        sim.run()
    };
    assert!(every(&situation, 1, 1000).failure.is_none());
    assert!(back.get());
}

/// So that a program built for threads takes it as its `Files`.
#[test]
fn an_env_may_go_to_other_threads() {
    fn takes<T: Files + Clock + Clone + Send + Sync + 'static>() {}
    takes::<Env>();
}

// ---- Names

#[test]
fn capitals_and_accents() {
    let two = |settings: Settings, one: &'static str, other: &'static str| {
        let same = Rc::new(Cell::new(false));
        let out = same.clone();
        on(settings, move |env| {
            env.put(&format!("/{one}"), "x");
            out.set(env.stat(p(&format!("/{other}"))).is_ok());
        });
        same.get()
    };
    assert!(!two(Settings::ext4(), "Foo", "foo"));
    assert!(
        two(Settings::ntfs(), "Foo", "foo")
            && two(Settings::apfs(), "Foo", "foo")
            && two(Settings::android(), "Foo", "foo")
    );
    assert!(!two(Settings::ntfs(), "stra\u{df}e", "STRASSE") && two(Settings::apfs(), "stra\u{df}e", "STRASSE"));
    assert!(!two(Settings::ntfs(), "\u{e9}", "e\u{301}") && two(Settings::apfs(), "\u{e9}", "e\u{301}"));
    let listed = |settings: Settings, name: &'static str| {
        on(settings, move |env| {
            env.put("/\u{e9}", "x");
            assert_eq!(env.list(p("/")).unwrap()[0].name, name);
        })
    };
    listed(Settings::apfs(), "\u{e9}");
    listed(Settings { accents: Accents::Decomposed, ..Settings::apfs() }, "e\u{301}");
}

#[test]
fn a_rename_to_other_capitals() {
    for (settings, name) in [(Settings::apfs(), "foo"), (Settings::ntfs(), "foo"), (Settings::android(), "Foo")] {
        on(settings, |env| {
            env.put("/Foo", "x");
            env.rename(p("/Foo"), p("/foo"), Rename::Over).unwrap();
            assert_eq!(env.list(p("/")).unwrap()[0].name, name);
            assert_eq!(env.text("/foo").unwrap(), "x");
        });
    }
}

#[test]
fn long_and_forbidden_names() {
    let long = format!("/{}", "\u{6f22}".repeat(100));
    let how = Open { write: true, make: Make::New, ..Open::default() };
    on(Settings::ext4(), |env| assert_eq!(error(env.open(p(&long), how)), errno::ENAMETOOLONG));
    on(Settings::ntfs(), |env| {
        assert_eq!(error(env.open(p(&long), how)), 0);
        assert_eq!(error(env.open(p("/a:b"), how)), errno::EINVAL);
        env.put("/dots. .", "x");
        assert!(env.stat(p("/dots")).is_ok());
        assert_eq!(error(env.stat(p("/dots/below"))), errno::ENOENT);
    });
}

// ---- What is refused

#[test]
fn refused_calls() {
    on(Settings::android(), |env| {
        env.put("/a", "x");
        env.put("/c", "x");
        assert_eq!(error(env.rename(p("/a"), p("/b"), Rename::IfFree)), errno::EINVAL);
        assert_eq!(error(env.rename(p("/a"), p("/c"), Rename::IfFree)), errno::EEXIST);
        assert_eq!(error(env.rename(p("/a"), p("/b"), Rename::Over)), 0);
        assert_eq!(error(env.link(p("/b"), p("/d"))), errno::EPERM);
    });
    on(Settings::nfs(), |env| assert_eq!(error(env.flush_folder(p("/"))), errno::EINVAL));
    on(Settings::plain(), |env| {
        env.put("/d/a", "x");
        env.set_allowed("/d/a", true, false).unwrap();
        assert_eq!(error(env.open(p("/d/a"), WRITE)), errno::EACCES);
        env.set_allowed("/d", true, false).unwrap();
        assert_eq!(error(env.remove(p("/d/a"))), errno::EACCES);
        assert_eq!(error(env.open(p("/d/b"), WRITE)), errno::EACCES);
        env.set_allowed("/d", true, true).unwrap();
        assert_eq!(error(env.remove(p("/d/a"))), 0);
    });
}

#[test]
fn locks() {
    let two = |locks: Locks, look: fn(std::io::Result<()>)| {
        on(Settings { locks, ..Settings::plain() }, move |env| {
            let (one, other) = (env.open(p("/a"), WRITE).unwrap(), env.open(p("/a"), WRITE).unwrap());
            let first = env.lock(&one, false);
            assert_eq!(first.is_ok(), locks != Locks::Unsupported);
            look(env.lock(&other, false));
            drop(one);
            assert_eq!(env.lock(&other, false).is_ok(), locks != Locks::Unsupported);
        })
    };
    two(Locks::Work, |r| assert_eq!(r.unwrap_err().kind(), std::io::ErrorKind::WouldBlock));
    two(Locks::NoEffect, |r| assert!(r.is_ok()));
    two(Locks::Unsupported, |r| assert_eq!(r.unwrap_err().kind(), std::io::ErrorKind::Unsupported));
    // waiting for it
    let left = outcomes(9, |sim| {
        sim.env().put("/g/a", "");
        for name in ["1", "2"] {
            sim.other(name, move |env| {
                let file = env.open(p("/g/a"), WRITE).unwrap();
                env.lock(&file, true).unwrap();
                let text = env.text("/g/a").unwrap();
                env.pause();
                write_all(env, &file, 0, format!("{text}{name}").as_bytes()).unwrap();
            });
        }
        sim.run()
    });
    assert_eq!(left, set(&["a=12", "a=21"]));
}

#[test]
fn a_held_file() {
    for (settings, refused) in [(Settings::ntfs(), errno::EBUSY), (Settings::ext4(), 0)] {
        once(move |sim| {
            sim.env().set("/", |s| *s = settings.clone());
            sim.env().put("/a", "x");
            sim.env().put("/b", "y");
            sim.other("scanner", |env| actors::scanner(env, p("/a"), Duration::from_secs(1)).unwrap());
            sim.program("it", move |env| {
                env.sleep(Duration::from_millis(500));
                assert_eq!(error(env.rename(p("/b"), p("/a"), Rename::Over)), refused);
                assert_eq!(error(env.open(p("/a"), WRITE)), refused);
                env.sleep(Duration::from_secs(1));
                assert_eq!(error(env.open(p("/a"), WRITE)), 0);
            });
            sim.run()
        });
    }
}

#[test]
fn no_space() {
    on(Settings { space: Some(5), ..Settings::plain() }, |env| {
        let file = env.open(p("/a"), WRITE).unwrap();
        assert_eq!(env.write(&file, 0, b"12345678").unwrap(), 5);
        assert_eq!(error(env.write(&file, 5, b"678")), errno::ENOSPC);
        assert_eq!(env.write(&file, 0, b"abc").unwrap(), 3);
        env.truncate(&file, 1).unwrap();
        assert_eq!(env.write(&file, 1, b"zz").unwrap(), 2);
        env.remove(p("/a")).unwrap();
        assert_eq!(env.write(&file, 3, b"123").unwrap(), 2, "an open file keeps its space");
        assert_eq!(error(env.write(&file, 5, b"3")), errno::ENOSPC);
        drop(file);
        assert_eq!(env.write(&env.open(p("/b"), WRITE).unwrap(), 0, b"12345").unwrap(), 5);
    });
}

#[test]
fn every_fault_comes() {
    let seen = Rc::new(RefCell::new(BTreeSet::new()));
    let out = seen.clone();
    let situation = move |sim: &mut Sim| {
        sim.env().set("/", |s| s.faults = Settings::plain().troubled().faults);
        sim.env().put("/a", "x");
        sim.limits.faults = 1;
        let out = out.clone();
        sim.program("it", move |env| {
            let renamed = error(env.rename(p("/a"), p("/b"), Rename::Over));
            let made = error(env.open(p("/c"), WRITE));
            out.borrow_mut().insert((renamed, env.stat(p("/b")).is_ok(), made));
        });
        sim.run()
    };
    assert!(every(&situation, 2, 10_000).failure.is_none());
    let renames = [(0, true, 0), (errno::EACCES, false, 0), (errno::EBUSY, false, 0), (errno::EIO, true, 0)];
    let opens = [(0, true, errno::ENOSPC), (0, true, errno::EACCES), (0, true, errno::EBUSY)];
    assert_eq!(*seen.borrow(), renames.into_iter().chain(opens).collect());
}

// ---- Numbers, times, placeholders, drives

#[test]
fn numbers_of_files() {
    let again = |settings: Settings, same: bool| {
        on(settings, move |env| {
            env.put("/a", "x");
            let number = env.stat(p("/a")).unwrap().number;
            env.remove(p("/a")).unwrap();
            env.put("/b", "x");
            assert_eq!(env.stat(p("/b")).unwrap().number == number, same);
        })
    };
    again(Settings::ext4(), true);
    again(Settings::apfs(), false);
    let changed = Rc::new(Cell::new(false));
    let out = changed.clone();
    let situation = move |sim: &mut Sim| {
        sim.env().set("/", |s| *s = Settings::nfs());
        sim.env().put("/a", "x");
        let out = out.clone();
        sim.program("it", move |env| {
            let number = || env.stat(p("/a")).unwrap().number;
            out.set(out.get() | (number() != number()));
        });
        sim.run()
    };
    assert!(every(&situation, 1, 100).failure.is_none() && changed.get());
}

#[test]
fn times_of_files() {
    let modified = |env: &Env, path: &str| env.stat(p(path)).unwrap().modified;
    on(Settings { time_step: Duration::from_secs(2), ..Settings::plain() }, |env| {
        env.put("/a", "1234");
        let before = modified(env, "/a");
        env.put("/a", "9999");
        assert_eq!(before, modified(env, "/a"));
    });
    for (settings, stays) in [(Settings::android(), true), (Settings::plain(), false)] {
        on(settings, |env| {
            env.put("/a", "x");
            let before = modified(env, "/a");
            env.put("/b", "y");
            env.rename(p("/b"), p("/a"), Rename::Over).unwrap();
            assert_eq!(modified(env, "/a") == before, stays);
        });
    }
    on(Settings::apfs(), |env| {
        env.put("/a", "x");
        let old = env.now() - Duration::from_secs(1000);
        env.set_modified(&env.open(p("/a"), WRITE).unwrap(), old).unwrap();
        assert_eq!(env.stat(p("/a")).unwrap().born, Some(old));
    });
    on(Settings::nfs(), |env| {
        env.put("/a", "x");
        assert_eq!(env.stat(p("/a")).unwrap().born, None);
    });
}

#[test]
fn placeholders() {
    on(Settings::plain(), |env| {
        env.put("/a", "- far away");
        let read = |env: &Env| read_all(env, &env.open(p("/a"), Open::default()).unwrap());
        env.set_placeholder("/a", Some(Placeholder::Fails)).unwrap();
        assert_eq!(error(read(env)), errno::EIO);
        env.set_placeholder("/a", Some(Placeholder::ReadsEmpty)).unwrap();
        assert_eq!((read(env).unwrap().len(), env.stat(p("/a")).unwrap().len), (0, 0));
        env.set_placeholder("/a", None).unwrap();
        assert_eq!(read(env).unwrap(), b"- far away");
    });
}

#[test]
fn a_drive_is_pulled_and_another_put_in() {
    on(Settings::plain(), |env| {
        env.mount("/graph", Settings::exfat()).unwrap();
        env.put("/graph/a", "first");
        let file = env.open(p("/graph/a"), WRITE).unwrap();
        assert_eq!(error(env.rename(p("/graph/a"), p("/a"), Rename::Over)), errno::EXDEV);
        let first = env.unmount("/graph").unwrap();
        assert_eq!(error(env.stat(p("/graph"))), errno::ENOENT);
        assert_eq!(error(env.write(&file, 0, b"x")), errno::EIO);
        env.mount("/graph", Settings::exfat()).unwrap();
        env.put("/graph/a", "second");
        env.unmount("/graph").unwrap();
        env.mount_again("/graph", first).unwrap();
        assert_eq!(env.text("/graph/a").unwrap(), "first");
    });
}

// ---- Notices

/// The notices the program got, for one change of `/g/d/a`.
fn notices(kind: Notices) -> BTreeSet<Vec<Notice>> {
    let all = Rc::new(RefCell::new(BTreeSet::new()));
    let out = all.clone();
    let situation = move |sim: &mut Sim| {
        sim.env().put("/g/d/a", "");
        sim.env().set("/", |s| s.notices = kind);
        let out = out.clone();
        sim.program("it", move |env| {
            let watch = env.watch(p("/g")).unwrap();
            let mut got = Vec::new();
            while let Some(notice) = env.next_notice(&watch, Duration::from_secs(10)) {
                got.push(notice);
            }
            out.borrow_mut().insert(got);
        });
        sim.other("other", |env| {
            env.sleep(Duration::from_secs(1));
            env.edit("/g/d/a", |_| "x".into());
        });
        sim.run()
    };
    assert!(every(&situation, 1, 1000).failure.is_none());
    all.take()
}

#[test]
fn notices_go_wrong_in_every_way() {
    let at = |path: &str| Notice::At(path.into());
    let (right, silent) = (vec![at("/g/d/a")], vec![]);
    assert_eq!(notices(Notices::default()), BTreeSet::from([right.clone()]));
    assert_eq!(notices(Notices { silent: true, ..Notices::default() }), BTreeSet::from([silent.clone()]));
    let all = Notices {
        silent: false,
        missing: true,
        doubled: true,
        late: true,
        merged: true,
        overflow: true,
        used_up: false,
    };
    let odd = [silent, vec![at("/g/d/a"), at("/g/d/a")], vec![at("/g/d")], vec![Notice::Everywhere], right];
    let got = notices(all);
    assert!(odd.iter().all(|o| got.contains(o)), "{got:?}");
}

#[test]
fn no_more_watches() {
    let situation = |sim: &mut Sim| {
        sim.env().put("/g/a", "");
        sim.program("it", |env| {
            let watch = env.watch(p("/g")).unwrap();
            env.set("/", |s| s.notices.used_up = true);
            assert!(env.watch(p("/g")).is_err());
            for file in ["/g/d/e/b", "/g/d/c", "/g/a"] {
                env.put(file, "new");
            }
            let heard: Vec<_> = std::iter::from_fn(|| env.next_notice(&watch, Duration::from_secs(1))).collect();
            let at = |path: &str| Notice::At(path.into());
            assert_eq!(heard, [Notice::NotAll, at("/g/d"), at("/g/a")]);
        });
        sim.run()
    };
    assert!(replay(&situation, &[]).is_none());
}

#[test]
fn a_late_notice_and_a_name_already_gone() {
    let order = |late: bool| {
        move |sim: &mut Sim| {
            sim.env().put("/g/d/a", "");
            sim.env().set("/", |s| s.notices.late = late);
            sim.program("it", |env| {
                let watch = env.watch(p("/g/d")).unwrap();
                while let Some(Notice::At(path)) = env.next_notice(&watch, Duration::from_secs(10)) {
                    let there = u8::from(env.stat(&path).is_ok());
                    env.edit("/g/said", |old| format!("{old}{}{there} ", path.file_name().unwrap().display()));
                }
            });
            sim.other("other", |env| {
                env.sleep(Duration::from_secs(1));
                actors::editor_by_rename(env, p("/g/d/a"), &actors::adding("x")).unwrap();
            });
            sim.run()
        }
    };
    let said = |s: &String| s.split_once("said=").unwrap().1.trim().to_string();
    let usual: BTreeSet<String> = outcomes(2, order(false)).iter().map(said).collect();
    assert!(usual.iter().any(|s| s.starts_with(".a.tmp0")), "the temporary file is gone already: {usual:?}");
    let late: BTreeSet<String> = outcomes(1, order(true)).iter().map(said).collect();
    assert!(late.iter().any(|s| s.ends_with(".a.tmp0") && s.contains("a1 ")), "{late:?}");
}

#[test]
fn another_machine_is_not_heard_and_a_folder_swapped_is_not_followed() {
    once(|sim| {
        sim.env().put("/g/a", "old");
        sim.env().put("/new/a", "new");
        sim.afar("afar", |env| env.edit("/g/b", |_| "x".into()));
        sim.program("it", |env| {
            let watch = env.watch(p("/g")).unwrap();
            let next = || env.next_notice(&watch, Duration::from_secs(1));
            assert_eq!(next(), None);
            actors::swap_folder(env, p("/g"), p("/g.old"), p("/new")).unwrap();
            assert_eq!(env.text("/g/a").unwrap(), "new");
            env.put("/g/a", "newer");
            assert_eq!(next(), None);
            env.put("/g.old/a", "older");
            assert_eq!(next(), Some(Notice::At("/g/a".into())));
        });
        sim.run()
    });
}

#[test]
fn a_list_may_miss_a_file_that_is_renamed_meanwhile() {
    let left = outcomes(2, |sim| {
        ["a", "b", "y", "z"].iter().for_each(|n| sim.env().put(&format!("/g/d/{n}"), ""));
        sim.env().set("/", |s| s.list_in_halves = true);
        sim.program("it", |env| {
            let names: Vec<String> = env.list(p("/g/d")).unwrap().into_iter().map(|l| l.name).collect();
            env.put("/g/said", &names.concat());
        });
        sim.other("other", |env| env.rename(p("/g/d/z"), p("/g/d/aa"), Rename::Over).unwrap());
        sim.run()
    });
    assert!(left.iter().any(|l| l.ends_with("said=aby")), "{left:?}");
}

// ---- The other programs

const A: &str = "/g/a.md";

/// What is written as one text may be embedded in a line, even twice and with no gap.
#[test]
fn the_words_are_counted_by_their_exact_bytes() {
    once(|sim| {
        let words: Vec<_> = (0..sim_signs::SAMPLES.len()).map(|i| format!("p{}", sim_signs::word(i))).collect();
        let written = words.clone();
        sim.program("writer", move |env| {
            for word in &written {
                env.wrote(word);
            }
            env.put(A, &format!("- {}\n", written.concat().repeat(2)));
        });
        sim.run()?;
        let places = [Place::plain("/g")];
        sim.check(&places, Duration::ZERO)?;
        for word in words {
            assert_eq!(sim.count(&word, &places), 2, "{word}");
        }
        Ok(())
    });
}

/// Without a swap nobody can save what comes between the last look and the rename over it. Whoever could have seen it, or
/// could have swapped, has lost it.
#[test]
fn what_comes_between_the_last_look_and_a_rename() {
    let is_lost = |drive: fn() -> Settings, saved_at: u64, flushes: bool| {
        let run = move |sim: &mut Sim| {
            sim.env().set("/", |s| *s = drive());
            sim.env().put("/g/a", "- old\n");
            sim.env().put("/g/b", "- old\n- ours\n");
            sim.program("tested", move |env| {
                env.sleep(Duration::from_millis(10));
                let file = env.open(p("/g/a"), Open::default()).unwrap();
                env.read(&file, 0, &mut [0; 100]).unwrap();
                if flushes {
                    env.flush_folder(p("/g")).unwrap();
                }
                env.sleep(Duration::from_millis(10));
                env.rename(p("/g/b"), p("/g/a"), Rename::Over).unwrap();
            });
            sim.other("editor", move |env| {
                env.sleep(Duration::from_millis(saved_at));
                env.edit("/g/a", |old| format!("{old}- theirs\n"));
            });
            sim.run()?;
            sim.check(&[Place::plain("/g")], Duration::ZERO)
        };
        replay(&run, &[]).is_some()
    };
    assert!(!is_lost(Settings::exfat, 15, false));
    assert!(is_lost(Settings::exfat, 5, false), "it was there to be seen");
    assert!(is_lost(Settings::exfat, 15, true), "one has to look once more");
    assert!(is_lost(Settings::ext4, 15, false), "here one swaps");
}

/// What one actor leaves of the page if nobody disturbs it. It may lose nothing.
fn alone(before: &str, actor: impl Fn(&Env) -> std::io::Result<()> + 'static) -> String {
    let left = RefCell::new(String::new());
    let actor = Rc::new(actor);
    once(|sim| {
        sim.env().put("/g/.git/index", "");
        sim.env().put(A, before);
        let actor = actor.clone();
        sim.other("actor", move |env| actor(env).unwrap());
        sim.run()?;
        sim.check(&[Place::plain("/g")], Duration::ZERO)?;
        assert_eq!(sim.missing(&[Place::plain("/g")], Duration::ZERO), []);
        let env = sim.env();
        let files = env.files("/g").into_iter().filter(|f| !f.contains(".git"));
        let files = files.map(|f| format!("{}={}", &f[3..], env.text(&f).unwrap()));
        *left.borrow_mut() = files.collect::<Vec<_>>().join(" ");
        Ok(())
    });
    left.into_inner()
}

#[test]
fn what_each_actor_leaves() {
    use actors::*;
    let second = Duration::from_secs(1);
    let both = "a.md=- a\n- b";
    assert_eq!(alone("- a", |env| logseq(env, p(A), &adding("- b"))), both);
    assert_eq!(alone("- a", |env| editor_in_place(env, p(A), &adding("- b"))), both);
    assert_eq!(alone("- a", |env| editor_by_rename(env, p(A), &adding("- b"))), both);
    assert_eq!(alone("- a", |env| editor_by_backup(env, p(A), &adding("- b"))), both);
    assert_eq!(alone("- a", |env| append(env, p(A), "- b")), both);
    assert_eq!(alone("- a", move |env| deliver_in_pieces(env, p(A), "- a\n- b", 3, second)), both);
    let log = move |env: &Env| {
        logger(env, p(A), "log", second, 2);
        Ok(())
    };
    assert_eq!(alone("- a", log), "a.md=- a\n- log 1.\n- log 2.");
    assert_eq!(alone("- a b c", move |env| agent(env, p(A), second, &removing(" b"))), "a.md=- a c");
    assert_eq!(alone("- a", |env| syncthing(env, p(A), Some("- a"), Some("- a\n- b"))), both);
    assert_eq!(alone("- a", |env| syncthing(env, p(A), Some("- a"), None)), "");
    let conflict = "a.md=- 0\n- b a.sync-conflict-20260302-090000-ABCDEFG.md=- a";
    assert_eq!(alone("- a", |env| syncthing(env, p(A), Some("- 0"), Some("- 0\n- b"))), conflict);
    let switch = |old: &'static str| {
        move |env: &Env| git_switch(env, p("/g"), &[(p(A), Some(old), Some("- b")), (p("/g/c"), None, Some("c"))])
    };
    assert_eq!(alone("- a", switch("- a")), "a.md=- b c=c");
    assert_eq!(alone("- a", switch("- 0")), "a.md=- a");
    assert_eq!(alone("- a", |env| git_merge(env, p(A), "- a", "- b")), "a.md=- b");
    let marked = "a.md=<<<<<<< HEAD\n- a\n=======\n- b\n>>>>>>> theirs\n";
    assert_eq!(alone("- a", |env| git_merge(env, p(A), "- 0", "- b")), marked);
}

/// Many at once on one page, on any drive, with every disaster.
fn busy(sim: &mut Sim, settings: Settings) {
    use actors::*;
    let env = sim.env();
    env.set("/", |s| *s = settings);
    env.put("/g/.git/index", "");
    env.put(A, "- a");
    sim.limits =
        Limits { kills: 2, power_losses: 2, faults: 3, clock_jumps: 1, laggards: true, in_turn: false, steps: 5000 };
    sim.program("tested", |env| {
        let Ok(watch) = env.watch(p("/g")) else {
            return;
        };
        for _ in 0..3 {
            let _ = env.next_notice(&watch, Duration::from_secs(2));
            let _ = env.list(p("/g"));
            let _ = editor_by_rename(env, p(A), &adding("- tested"));
        }
    });
    sim.other("logseq", |env| drop(logseq(env, p(A), &adding("- logseq"))));
    sim.other("vim", |env| drop(editor_by_backup(env, p(A), &adding("- vim"))));
    sim.other("syncthing", |env| drop(syncthing(env, p(A), Some("- a"), Some("- a\n- phone"))));
    sim.other("git", |env| drop(git_switch(env, p("/g"), &[(p(A), Some("- a"), Some("- branch"))])));
    sim.other("log", |env| logger(env, p(A), "log", Duration::from_secs(1), 3));
    sim.other("scanner", |env| drop(scanner(env, p(A), Duration::from_secs(3))));
    sim.afar("afar", |env| drop(append(env, p(A), "- afar")));
}

/// Whatever happens, the names, the lengths and the contents still fit together afterwards.
#[test]
fn the_world_holds_together() {
    let drives: [fn() -> Settings; 7] = [
        Settings::plain,
        Settings::ext4,
        Settings::apfs,
        Settings::ntfs,
        Settings::nfs,
        Settings::android,
        Settings::exfat,
    ];
    for (i, drive) in drives.iter().enumerate() {
        let situation = |sim: &mut Sim| {
            busy(sim, drive().troubled());
            sim.run()?;
            let env = sim.env();
            for path in env.files("/") {
                let stat = env.stat(p(&path)).map_err(|e| format!("{path}: {e}"))?;
                let text = env.text(&path).unwrap();
                if stat.len != text.len() as u64 && !text.contains(char::REPLACEMENT_CHARACTER) {
                    return Err(format!("{path}: {stat:?}"));
                }
            }
            Ok(())
        };
        if let Some(failure) = by_chance(&situation, 0..3000) {
            panic!("drive {i}: {failure}");
        }
    }
}
