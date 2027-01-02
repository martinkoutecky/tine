//! What the store does beside the pages, in the simulated world: files that are added, and backups. `TIMES=20` makes
//! twenty times as many runs.

use sim_world::*;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::Path;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, UNIX_EPOCH};
use store::*;

type Checked = Result<(), String>;

const DRAWERS: &str = "/home/drawers";
const SIZES: Sizes = Sizes { log: 4096, readers: 1, ..Sizes::USUAL };

const NOTHING: Limits =
    Limits { kills: 0, power_losses: 0, faults: 0, clock_jumps: 0, laggards: false, in_turn: false, steps: 20_000 };
const KILLS: Limits = Limits { kills: 2, ..NOTHING };
const POWER: Limits = Limits { power_losses: 1, kills: 1, ..NOTHING };
const FAULTS: Limits = Limits { faults: 2, kills: 1, ..NOTHING };

/// The program under test in one life.
struct Tine {
    env: Env,
    store: Store,
    news: Rc<Receiver<Message>>,
}

impl Tine {
    /// `None`: a call failed, and the user does without Tine in this life.
    fn open(env: &Env) -> Option<Tine> {
        let (sender, news) = channel::<Message>();
        let (store, _) = open_in(env.clone(), Path::new("/graph"), Path::new(DRAWERS), false, sender, SIZES).ok()?;
        Some(Tine { env: env.clone(), store, news: Rc::new(news) })
    }

    fn wait<T: 'static>(&self, wanted: impl Fn(Message) -> Option<T> + 'static) -> T {
        let (news, found) = (self.news.clone(), Rc::new(RefCell::new(None)));
        let there = found.clone();
        self.env.wait_for(move || {
            let mut there = there.borrow_mut();
            while there.is_none() {
                let Ok(message) = news.try_recv() else { break };
                assert!(message != Message::Broken, "a thread of the store has panicked");
                *there = wanted(message);
            }
            there.is_some()
        });
        found.take().expect("it was waited for")
    }

    fn add(&self, name: &str, text: &str) -> Result<FilePath, Why> {
        self.add_to(None, name, text)
    }

    fn add_to(&self, approved: Option<&Path>, name: &str, text: &str) -> Result<FilePath, Why> {
        let ticket = self.store.add(name, Box::new(Cursor::new(text.as_bytes().to_vec())), approved);
        self.wait(move |m| if let Message::Added(t, added) = m { (t == ticket).then_some(added) } else { None })
            .map(|added| added.path)
    }

    fn back_up(&self, lasting: bool, keep: usize) -> Result<Backup, Why> {
        self.back_up_as(BackupWish {
            why: "a test".into(),
            lasting,
            keep,
            since_midnight: Duration::ZERO,
            spares: None,
            first: vec![],
        })
    }

    fn back_up_as(&self, wish: BackupWish) -> Result<Backup, Why> {
        let ticket = self.store.backup(wish);
        self.wait(move |m| if let Message::BackedUp(t, made) = m { (t == ticket).then_some(made) } else { None })
    }

    fn backups(&self) -> Result<Vec<Backup>, Why> {
        let ticket = self.store.backups();
        self.wait(move |m| if let Message::Backups(t, all) = m { (t == ticket).then_some(all) } else { None })
    }

    fn read(&self, name: &str) -> Result<BTreeMap<String, String>, Why> {
        let ticket = self.store.read_backup(None, name, None);
        let files =
            self.wait(move |m| if let Message::BackupRead(t, f) = m { (t == ticket).then_some(f) } else { None })?;
        Ok(files
            .files
            .into_iter()
            .map(|(path, text)| (path.to_string(), String::from_utf8(text.to_vec()).unwrap()))
            .collect())
    }

    fn close(self) {
        let Tine { store, news, env } = self;
        store.close();
        Tine::wait_closed(&env, news);
    }

    fn wait_closed(env: &Env, news: Rc<Receiver<Message>>) {
        let closed = Rc::new(RefCell::new(false));
        env.wait_for(move || {
            let mut closed = closed.borrow_mut();
            *closed |= news.try_iter().any(|m| m == Message::Closed);
            *closed
        });
    }
}

fn refusing(settings: Settings) -> Settings {
    use Fault::*;
    Settings { faults: vec![NoSpace, Denied, Busy, Io, LostAnswer], ..settings }
}

/// Every run with up to two disasters, as far as they go; then some by chance.
fn try_all(run: impl Fn(&mut Sim) -> Checked, limits: Limits) {
    let times: usize = std::env::var("TIMES").ok().and_then(|t| t.parse().ok()).unwrap_or(1);
    let run = |in_turn: bool| {
        let run = &run;
        move |sim: &mut Sim| {
            sim.limits = Limits { in_turn, ..limits };
            run(sim)
        }
    };
    if let Some(failure) = every(&run(true), 2, 1000 * times).failure {
        panic!("{failure}");
    }
    if let Some(failure) = by_chance(&run(false), 0..300 * times as u64) {
        panic!("by chance: {failure}");
    }
}

/// The simplest run, without disasters.
fn once(run: impl Fn(&mut Sim) -> Checked) {
    if let Some(failure) = every(&run, 0, 1).failure {
        panic!("{failure}");
    }
}

// ---- Added files

#[derive(Clone, Copy, PartialEq)]
enum Assets {
    Plain,
    /// A link to a folder on another drive, approved by the user.
    Linked,
    /// Another drive is mounted there.
    Mounted,
}

impl Assets {
    /// Where the files will lie.
    fn lay_out(self, env: &Env) -> std::io::Result<&'static str> {
        match self {
            Assets::Plain => Ok("/graph/assets"),
            Assets::Linked => {
                env.mount("/big", Settings::exfat())?;
                env.put("/big/files/old.png", "somebody's own picture");
                env.make_link("/graph/assets", "/big/files").map(|()| "/big/files")
            }
            Assets::Mounted => env.mount("/graph/assets", Settings::exfat()).map(|()| "/graph/assets"),
        }
    }
}

/// Two pictures of one name are added, and a third by another program. What Tine calls added stands there whole, also
/// after a crash; and nothing in the folder is half a file, whatever happens.
fn pictures(sim: &mut Sim, drive: Settings, somebody: bool, assets: Assets) -> Checked {
    const FIRST: &str = "the first picture, pixel by pixel";
    const SECOND: &str = "another picture";
    const THIRD: &str = "somebody's own picture";
    let env = sim.env();
    env.mount("/graph", drive).map_err(|e| e.to_string())?;
    env.put("/graph/pages/a.md", "- one\n");
    let folder = assets.lay_out(&env).map_err(|e| e.to_string())?;
    let approved = (assets == Assets::Linked).then_some(Path::new(folder));
    let told: Rc<RefCell<Vec<(FilePath, &str)>>> = Rc::default();
    let added = told.clone();
    sim.program("tine", move |env| {
        let Some(tine) = Tine::open(env) else { return };
        for text in if env.life() == 0 { vec![FIRST, SECOND] } else { vec![] } {
            if let Ok(path) = tine.add_to(approved, "photo.png", text) {
                added.borrow_mut().push((path, text));
            }
        }
        tine.close();
    });
    if somebody {
        sim.other("somebody", |env| {
            env.sleep(Duration::from_millis(1000 + env.choose(4) as u64));
            env.put("/graph/new.png", THIRD);
            let (from, to) = (Path::new("/graph/new.png"), Path::new("/graph/assets/photo.png"));
            drop(env.make_folder(Path::new("/graph/assets")).and_then(|()| env.rename(from, to, Rename::IfFree)));
        });
    }
    sim.run()?;

    let env = sim.env();
    for (path, text) in told.borrow().iter() {
        let there = env.text(&path.as_str().replacen("assets", folder, 1));
        if there.as_deref() != Some(*text) {
            return Err(format!("{path} was added and holds {there:?} instead of {text:?}"));
        }
    }
    // What a kill leaves in a folder on another drive is hidden, and the next file added clears it away.
    for file in env.files(folder).into_iter().filter(|f| !f.contains("/.tine-next-")) {
        let text = env.text(&file).unwrap_or_default();
        if ![FIRST, SECOND, THIRD].contains(&&*text) {
            return Err(format!("{file} holds {text:?}"));
        }
    }
    Ok(())
}

mod added {
    use super::*;

    #[test]
    fn killed() {
        try_all(|sim| pictures(sim, Settings::ext4(), true, Assets::Plain), KILLS);
        try_all(|sim| pictures(sim, Settings::android(), false, Assets::Plain), KILLS);
        try_all(|sim| pictures(sim, Settings::ext4(), false, Assets::Linked), KILLS);
    }
    #[test]
    fn power_lost() {
        for drive in [Settings::ext4, Settings::plain, Settings::exfat] {
            for assets in [Assets::Plain, Assets::Linked, Assets::Mounted] {
                try_all(|sim| pictures(sim, drive(), false, assets), POWER);
            }
        }
    }
    #[test]
    fn refused() {
        try_all(|sim| pictures(sim, refusing(Settings::ext4()), true, Assets::Plain), FAULTS);
        for assets in [Assets::Plain, Assets::Linked, Assets::Mounted] {
            try_all(|sim| pictures(sim, refusing(Settings::android()), false, assets), FAULTS);
        }
    }
}

/// Without disasters: nothing goes through a link that the user has not approved, or that leads elsewhere now.
#[test]
fn a_folder_outside() {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put("/graph/pages/a.md", "- one\n");
        env.put("/other/theirs.txt", "theirs");
        Assets::Linked.lay_out(&env).map_err(|e| e.to_string())?;
        sim.program("tine", |env| {
            let (big, other) = (Path::new("/big/files"), Path::new("/other"));
            let tine = Tine::open(env).unwrap();
            let refused = |approved| tine.add_to(approved, "new.png", "text").unwrap_err().kind == Hindrance::LeadsOut;
            assert!(refused(None) && refused(Some(other)));
            assert_eq!((env.files("/big").len(), env.files("/other").len()), (1, 1));

            // What a crash has left there goes; what others have there, another Tine too, does not.
            let ours = env
                .list(Path::new(DRAWERS))
                .unwrap()
                .into_iter()
                .find_map(|l| Some(l.name.strip_prefix("graph-")?.to_string()));
            let half = format!("/big/files/.tine-next-{}-1-9.1.part", ours.unwrap());
            env.put(&half, "hal");
            env.put("/big/files/.tine-next-zzzzzz-1-9.1.part", "hal");
            assert_eq!(tine.add_to(Some(big), "old.png", "text").unwrap().as_str(), "assets/old_2.png");
            assert_eq!(env.text("/big/files/old_2.png").as_deref(), Some("text"));
            assert_eq!((env.text(&half), env.files("/big").len()), (None, 3));

            env.remove(Path::new("/graph/assets")).unwrap();
            env.make_link("/graph/assets", "/other").unwrap();
            assert!(refused(Some(big)) && refused(None));
            assert_eq!((env.files("/big").len(), env.files("/other").len()), (3, 1));
            tine.close();
        });
        sim.limits = NOTHING;
        sim.run()
    };
    once(run);
}

/// Without disasters: a picture is read in parts, and never through a link out of the graph, in the last place or on the
/// way; one that is replaced between two parts shows it by its size or time.
#[test]
fn parts_and_links() {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put("/graph/assets/a.png", "0123456789");
        env.put("/other/theirs.png", "theirs");
        for (link, target) in [
            ("/graph/assets/last.png", "/other/theirs.png"),
            ("/graph/assets/back.png", "../../other/theirs.png"),
            ("/graph/assets/way", "/other"),
            ("/graph/assets/up", "../../other"),
        ] {
            env.make_link(link, target).map_err(|e| e.to_string())?;
        }
        sim.program("tine", |env| {
            let tine = Tine::open(env).unwrap();
            let parts = tine.store.parts();
            let read = |path: &str, from, length| parts.read(&FilePath::new(path).unwrap(), from, length, None);
            let first = read("assets/a.png", 0, 4).unwrap();
            assert_eq!((&first.bytes[..], first.size), (&b"0123"[..], 10));
            for none in ["assets/last.png", "assets/back.png", "assets/way/theirs.png", "assets/up/theirs.png"] {
                assert!(read(none, 0, 4).is_err(), "{none}");
            }
            env.sleep(Duration::from_secs(3));
            env.put("/graph/assets/a.png", "abcdefghij");
            let second = read("assets/a.png", 4, 100).unwrap();
            assert_eq!((&second.bytes[..], second.size), (&b"efghij"[..], 10));
            assert_ne!(second.time, first.time);
            tine.close();
        });
        sim.limits = NOTHING;
        sim.run()
    };
    once(run);
}

/// The looks are read whole, also through a link out of the graph, and say why nothing came.
#[test]
fn looks_are_read_whole() {
    let css = || FilePath::new("logseq/custom.css").unwrap();
    once(|sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put("/graph/pages/a.md", "- a");
        env.put("/graph/logseq/config.edn", "{}");
        sim.program("tine", move |env| {
            let tine = Tine::open(env).unwrap();
            let parts = tine.store.parts();
            let whole = || parts.whole(&css());
            assert_eq!(whole().unwrap(), Some(None), "there is none");
            env.make_link("/graph/logseq/custom.css", "/other/mine.css").unwrap();
            let leads_nowhere = whole().unwrap_err();
            assert_ne!(leads_nowhere.kind(), std::io::ErrorKind::NotFound, "{leads_nowhere}");
            env.put("/other/mine.css", "theirs");
            assert_eq!(whole().unwrap(), Some(Some(b"theirs"[..].into())));
            env.set_allowed("/other/mine.css", false, false).unwrap();
            assert_eq!(whole().unwrap_err().kind(), std::io::ErrorKind::PermissionDenied);
            tine.close();
        });
        sim.limits = NOTHING;
        sim.run()
    });
}

/// One that is written while it is read is never taken for whole.
#[test]
fn looks_that_change_while_they_are_read() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let caught = Arc::new(AtomicUsize::new(0));
    let run = |sim: &mut Sim| {
        let (env, caught) = (sim.env(), caught.clone());
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put("/graph/logseq/custom.css", "before");
        sim.program("tine", move |env| {
            let tine = Tine::open(env).unwrap();
            let parts = tine.store.parts();
            for _ in 0..20 {
                match parts.whole(&FilePath::new("logseq/custom.css").unwrap()).unwrap() {
                    None => _ = caught.fetch_add(1, Ordering::Relaxed),
                    Some(holds) => {
                        let text = String::from_utf8(holds.unwrap().to_vec()).unwrap();
                        assert!(text.trim_end_matches(['+', '\n']) == "before", "{text}");
                    }
                }
            }
            tine.close();
        });
        sim.other("editor", |env| {
            for _ in 0..20 {
                actors::append(env, Path::new("/graph/logseq/custom.css"), "+").unwrap();
            }
        });
        sim.limits = NOTHING;
        sim.run()
    };
    if let Some(failure) = by_chance(&run, 0..100) {
        panic!("by chance: {failure}");
    }
    assert!(caught.load(Ordering::Relaxed) > 0, "no run wrote while it was read");
}

/// Without disasters: the names, and what a full drive leaves behind.
#[test]
fn a_name_that_is_taken_and_a_full_drive() {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put("/graph/assets/Plan.drawio.svg", "a plan");
        sim.program("tine", |env| {
            let tine = Tine::open(env).unwrap();
            let name = |name: &str| tine.add(name, "text").map(|path| path.to_string());
            assert_eq!(name("plan.drawio.svg").as_deref(), Ok("assets/plan_2.drawio.svg"));
            assert_eq!(name("a:b.png").as_deref(), Ok("assets/a_b.png"));
            // the very same bytes again, also under the second name
            assert_eq!(name("a:b.png").as_deref(), Ok("assets/a_b.png"));
            assert_eq!(name("PLAN.drawio.svg").as_deref(), Ok("assets/plan_2.drawio.svg"));
            env.set("/graph", |s| s.space = Some(0));
            assert_eq!(name("more.png").unwrap_err().kind, Hindrance::Full);
            env.set("/graph", |s| s.space = None);
            assert_eq!(env.files("/graph/assets").len(), 3);
            assert!(env.files("/graph/logseq/.tine-tmp").is_empty(), "{:?}", env.files("/graph/logseq/.tine-tmp"));
            tine.close();
        });
        sim.limits = NOTHING;
        sim.run()
    };
    once(run);
}

// ---- The trash

/// Two versions of one page and a picture lie in the trash, and all come back, whatever happens: each is there or in its
/// place, whole, in every moment; never does one take the place of another.
fn trash(sim: &mut Sim, drive: Settings) -> Checked {
    let env = sim.env();
    env.mount("/graph", drive).map_err(|e| e.to_string())?;
    let lies = [
        ("logseq/.recycle/abcdef-1-1__pages_a.md", "- first\n"),
        ("logseq/.recycle/abcdef-1-2__pages_a.md", "- second\n"),
        ("logseq/.recycle/assets_x.png", "a picture"),
    ];
    lies.iter().for_each(|(path, text)| env.put(&format!("/graph/{path}"), text));
    env.put("/graph/pages/b.md", "- b\n");
    sim.program("tine", |env| {
        let Some(tine) = Tine::open(env) else { return };
        let ticket = tine.store.trash();
        let listed =
            tine.wait(move |m| if let Message::Trash(t, all) = m { (t == ticket).then_some(all) } else { None });
        for one in listed.unwrap_or_default() {
            let Was::Like(was) = &one.was else { panic!("{one:?}") };
            let to = FilePath::new(&was.replacen('_', "/", 1)).unwrap();
            let ticket = tine.store.put_back(&one.name, to);
            let back = move |m| if let Message::PutBack(t, back) = m { (t == ticket).then_some(back) } else { None };
            if let Ok(path) = tine.wait(back) {
                assert!(tine.env.text(&format!("/graph/{path}")).is_some(), "{path} is not there");
            }
        }
        tine.close();
    });
    sim.run()?;
    let texts = || env.files("/graph").into_iter().filter_map(|path| Some((env.text(&path)?, path)));
    for (_, text) in lies {
        let stands: Vec<String> = texts().filter(|(t, p)| t == text && !p.contains(".tine-tmp")).map(|t| t.1).collect();
        if stands.is_empty() {
            return Err(format!("{text:?} is gone"));
        }
    }
    let whole = |text: &str| text == "- b\n" || lies.iter().any(|(_, t)| *t == text);
    match texts().find(|(text, path)| (path.contains("/pages/") || path.contains("/assets/")) && !whole(text)) {
        Some((text, path)) => Err(format!("{path} holds {text:?}")),
        None => Ok(()),
    }
}

mod what_comes_back_from_the_trash {
    use super::*;

    #[test]
    fn undisturbed() {
        once(|sim| {
            trash(sim, Settings::ntfs())?;
            let env = sim.env();
            let there = |path: &str| env.text(&format!("/graph/{path}"));
            assert_eq!(there("pages/a.md").as_deref(), Some("- first\n"));
            assert_eq!(there("pages/a_2.md").as_deref(), Some("- second\n"));
            assert_eq!(there("assets/x.png").as_deref(), Some("a picture"));
            assert!(env.files("/graph/logseq/.recycle").is_empty());
            Ok(())
        });
    }

    #[test]
    fn killed() {
        try_all(|sim| trash(sim, Settings::ntfs()), KILLS);
    }

    #[test]
    fn power_lost() {
        for drive in [Settings::ext4, Settings::exfat] {
            try_all(|sim| trash(sim, drive()), POWER);
        }
    }

    #[test]
    fn refused() {
        try_all(|sim| trash(sim, refusing(Settings::ext4())), FAULTS);
    }
}

/// A picture that nothing names goes to the trash and one that a page names stays, whatever happens: in every moment each is
/// whole in one of the two places. Somebody else's writing goes nowhere else either.
fn discarded(sim: &mut Sim, drive: Settings, assets: Assets, somebody: bool) -> Checked {
    let env = sim.env();
    env.mount("/graph", drive).map_err(|e| e.to_string())?;
    let folder = assets.lay_out(&env).map_err(|e| e.to_string())?;
    env.put(&format!("{folder}/a b.png"), "a picture");
    env.put(&format!("{folder}/used.png"), "used");
    env.put("/graph/pages/a.md", "- ![](../assets/used.png)\n");
    env.put("/graph/logseq/.recycle/assets_a b.png", "an old one");
    sim.program("tine", move |env| {
        let Some(tine) = Tine::open(env) else { return };
        for name in ["used.png", "a b.png", "none.png"] {
            let ticket = tine.store.discard(FilePath::new(&format!("assets/{name}")).unwrap());
            let what = tine
                .wait(move |m| if let Message::Discarded(t, what) = m { (t == ticket).then_some(what) } else { None });
            let is_there = tine.env.text(&format!("{folder}/{name}")).is_some();
            match what {
                Ok(Discarded::InTrash(as_name)) => {
                    assert!(tine.env.text(&format!("/graph/logseq/.recycle/{as_name}")).is_some());
                    assert!(name == "a b.png" && (somebody || !is_there));
                }
                Ok(Discarded::NamedIn(by)) => assert!(name == "used.png" && by == "pages/a.md" && is_there),
                Ok(Discarded::Missing) => assert!(!is_there || somebody),
                Ok(Discarded::Outside) => {
                    assert!(assets == Assets::Linked && (is_there || somebody || name == "none.png"))
                }
                Err(_) => {} // it may have gone all the same, if the answer was lost
            }
        }
        tine.close();
    });
    if somebody {
        sim.other("editor", move |env| {
            env.sleep(Duration::from_millis(env.choose(6) as u64 * 300));
            drop(actors::syncthing(env, Path::new(&format!("{folder}/a b.png")), None, Some("a new picture")));
        });
    }
    sim.run()?;
    let env = sim.env();
    let all: Vec<(String, String)> = [folder, "/graph/logseq/.recycle"]
        .iter()
        .flat_map(|folder| env.files(folder))
        .filter(|path| !path.contains("/.tine-next-"))
        .filter_map(|path| Some((env.text(&path)?, path)))
        .collect();
    let wanted = ["a picture", "used", "an old one"];
    if env.text(&format!("{folder}/used.png")).as_deref() != Some("used") {
        return Err("what is used has gone".into());
    }
    let whole = ["somebody's own picture", "a new picture"];
    if let Some(half) = all.iter().find(|(text, _)| !wanted.contains(&&**text) && !whole.contains(&&**text)) {
        return Err(format!("{half:?} is not whole"));
    }
    match wanted.iter().find(|text| !somebody && !all.iter().any(|(t, _)| t == *text)) {
        Some(gone) => Err(format!("{gone:?} is gone: {all:?}")),
        None => Ok(()),
    }
}

mod what_is_discarded {
    use super::*;

    #[test]
    fn undisturbed() {
        for assets in [Assets::Plain, Assets::Linked, Assets::Mounted] {
            once(|sim| {
                discarded(sim, Settings::ext4(), assets, false)?;
                let there = sim.env().files("/graph/logseq/.recycle");
                let wanted = if assets == Assets::Linked { 1 } else { 2 }; // what others may use too stays
                if there.len() == wanted { Ok(()) } else { Err(format!("{there:?}")) }
            });
        }
    }

    /// What may need it, and how.
    #[test]
    fn what_may_name_it_keeps_it() {
        fn bytes(env: &Env, path: &str, bytes: &[u8]) {
            env.put(path, "");
            let file =
                env.open(path.as_ref(), Open { write: true, make: Make::No, empty: false, follow: true }).unwrap();
            env.append(&file, bytes).unwrap();
        }
        let latin = |env: &Env| bytes(env, "/graph/pages/old.md", b"- ![](../assets/pl\xe1n.png)");
        let wide = |env: &Env| bytes(env, "/graph/pages/wide.md", b"\xff\xfe-\0 \0");
        let film = |env: &Env| bytes(env, "/graph/assets/film", b"\0\0\0 ftyp \xe1 plan.png");
        type Case = (&'static str, &'static str, fn(&Env));
        let cases: [Case; 10] = [
            ("plan.png", "goes", |_| {}),
            ("plan.png", "goes", film),
            ("plán.png", "stays", latin),
            ("plan.png", "goes", latin),
            ("plan.png", "stays", wide),
            ("plan.png", "named", |env| env.put("/graph/logseq/.recycle/pages_b.md", "- ![](../assets/plan.png)")),
            ("plan.png", "goes", |env| env.put("/graph/logseq/bak/pages/b.md", "- ![](../assets/plan.png)")),
            ("plan.png", "named", |env| env.put("/graph/assets/drawing.svg", "<image href=\"plan.png\"/>")),
            ("plan.png", "stays", |env| env.make_link("/graph/custom.css", "/home/my.css").unwrap()),
            ("plan.png", "stays", |env| env.make_link("/graph/draws", "/home/draws").unwrap()),
        ];
        for (i, (name, wanted, besides)) in cases.into_iter().enumerate() {
            once(|sim| {
                let env = sim.env();
                env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
                env.put("/graph/pages/a.md", "- a\n");
                env.put(&format!("/graph/assets/{name}"), "a picture");
                besides(&env);
                sim.program("tine", move |env| {
                    let tine = Tine::open(env).unwrap();
                    let path = FilePath::new(&format!("assets/{name}")).unwrap();
                    let ticket = tine.store.discard(path.clone());
                    let what = tine.wait(move |m| match m {
                        Message::Discarded(t, what) => (t == ticket).then_some(what),
                        _ => None,
                    });
                    let became = match &what {
                        Ok(Discarded::InTrash(_)) => "goes",
                        Ok(Discarded::NamedIn(_)) => "named",
                        Err(_) => "stays",
                        _ => "?",
                    };
                    assert_eq!(became, wanted, "{i}: {what:?}");
                    assert_eq!(tine.env.text(&format!("/graph/{path}")).is_some(), wanted != "goes");
                    tine.close();
                });
                sim.run()
            });
        }
    }

    #[test]
    fn killed() {
        for assets in [Assets::Plain, Assets::Linked, Assets::Mounted] {
            try_all(|sim| discarded(sim, Settings::ntfs(), assets, false), KILLS);
        }
    }

    #[test]
    fn power_lost() {
        for (drive, assets) in
            [(Settings::ext4(), Assets::Plain), (Settings::exfat(), Assets::Plain), (Settings::ext4(), Assets::Linked)]
        {
            try_all(|sim| discarded(sim, drive.clone(), assets, false), POWER);
        }
    }

    /// A stick may lose both names of a file that is just being moved: every moment, and all that may be left then.
    #[test]
    fn power_lost_on_a_stick() {
        let limits = Limits { kills: 0, ..POWER };
        let run = |sim: &mut Sim| {
            sim.limits = Limits { in_turn: true, ..limits };
            discarded(sim, Settings::exfat(), Assets::Plain, false)
        };
        if let Some(failure) = every(&run, 2, 20_000).failure {
            panic!("{failure}");
        }
    }

    #[test]
    fn refused() {
        for assets in [Assets::Plain, Assets::Linked] {
            try_all(|sim| discarded(sim, refusing(Settings::ext4()), assets, false), FAULTS);
        }
    }

    #[test]
    fn somebody_writes() {
        for assets in [Assets::Plain, Assets::Linked] {
            try_all(|sim| discarded(sim, Settings::ext4(), assets, true), NOTHING);
        }
    }
}

/// Files that are no pages get an older text: in every moment each is whole, and what it held is there, too.
/// `his`: when another program may save one of them.
fn replaced(sim: &mut Sim, drive: Settings, his: &[Duration]) -> Checked {
    let (env, his) = (sim.env(), his.to_vec());
    let somebody = !his.is_empty();
    env.mount("/graph", drive).map_err(|e| e.to_string())?;
    env.put("/graph/logseq/custom.css", "now");
    env.put("/graph/logseq/same.css", "same");
    let files = [("logseq/custom.css", "then"), ("logseq/same.css", "same"), ("assets/x.edn", "marks")];
    sim.program("tine", move |env| {
        let Some(tine) = Tine::open(env) else { return };
        let files = files.map(|(path, text)| (FilePath::new(path).unwrap(), text.as_bytes().into()));
        let ticket = tine.store.replace(files.into(), b"note"[..].into());
        let all = tine
            .wait(move |m| if let Message::FilesReplaced(t, all) = m { (t == ticket).then_some(all) } else { None });
        for (path, text) in [("logseq/custom.css", "then"), ("assets/x.edn", "marks")] {
            let has_failed = all.failed.iter().any(|(p, _)| p.as_str() == path);
            assert!(
                has_failed || somebody || tine.env.text(&format!("/graph/{path}")).as_deref() == Some(text),
                "{path}: {all:?}"
            );
        }
        tine.close();
    });
    sim.other("editor", move |env| {
        if somebody {
            // to the moment, also between two calls of Tine's: nobody else goes first then
            env.wait_for_file("/graph/none", |_| false, his[env.choose(his.len())]);
            env.put("/graph/logseq/custom.css", "his");
        }
    });
    sim.run()?;
    let stands = |text: &str| {
        let is_it = |path: &String| !path.ends_with(".part") && env.text(path).as_deref() == Some(text);
        env.files("/graph").iter().filter(|path| is_it(path)).count()
    };
    // what came out in the moment of a kill: the next start puts it there
    let is_kept = |path: &String| path.contains("/kept/") && env.text(path).is_some_and(|text| text.ends_with("his"));
    let has_his = || stands("his") > 0 || env.files(DRAWERS).iter().any(is_kept);
    let css = env.text("/graph/logseq/custom.css");
    match css.as_deref() {
        Some("now" | "then") if !somebody && stands("now") > 0 && stands("same") == 1 => Ok(()),
        Some("then" | "his") if somebody && has_his() => Ok(()),
        _ => Err(format!("{css:?}, {:?}", env.files("/graph"))),
    }
}

mod what_replaces_a_file {
    use super::*;

    #[test]
    fn whatever_happens() {
        once(|sim| {
            replaced(sim, Settings::ntfs(), &[])?;
            assert_eq!(sim.env().text("/graph/logseq/custom.css").as_deref(), Some("then"));
            assert_eq!(sim.env().files("/graph/logseq/.recycle").len(), 1);
            Ok(())
        });
        try_all(|sim| replaced(sim, Settings::ntfs(), &[]), KILLS);
        try_all(|sim| replaced(sim, Settings::ext4(), &[]), POWER);
        try_all(|sim| replaced(sim, refusing(Settings::ext4()), &[]), FAULTS);
    }

    /// Whatever he writes while it is replaced stands in the file or in the trash.
    #[test]
    fn while_another_program_writes_it() {
        let his = [1000, 1001, 1002].map(Duration::from_millis);
        try_all(|sim| replaced(sim, Settings::ext4(), &his), NOTHING);
        try_all(|sim| replaced(sim, Settings::ext4(), &his), KILLS);
        try_all(|sim| replaced(sim, refusing(Settings::ext4()), &his), FAULTS);
    }

    /// He saves in any moment of it, and Tine is killed, or refused something, in any other.
    #[test]
    fn whenever_another_program_writes_it() {
        for his in (0..12).map(|n| Duration::from_micros(1_001_000 + 500 * n)) {
            for (drive, limits) in [(Settings::ext4(), KILLS), (refusing(Settings::ext4()), FAULTS)] {
                let run = |sim: &mut Sim| {
                    sim.limits = Limits { in_turn: true, ..limits };
                    replaced(sim, drive.clone(), &[his])
                };
                if let Some(failure) = every(&run, 1, 5000).failure {
                    panic!("he saves after {his:?}: {failure}");
                }
            }
        }
    }
}

// ---- Backups

const PAGES: [&str; 3] = ["pages/a.md", "pages/b.md", "logseq/config.edn"];

/// Backups are made while another program writes. Each that Tine has called made is there, as long as it is one of the
/// newest two, and holds each file as it was at some moment.
fn backups(sim: &mut Sim, home: Settings, somebody: bool) -> Checked {
    let env = sim.env();
    env.set("/", |s| *s = home);
    env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
    for path in PAGES {
        env.put(&format!("/graph/{path}"), &format!("{path} 0"));
    }
    env.put("/graph/assets/film.mp4", "no note");
    let (made, wrong): (Rc<RefCell<Vec<String>>>, Rc<RefCell<Checked>>) =
        (Rc::default(), Rc::new(RefCell::new(Ok(()))));
    let (told, says) = (made.clone(), wrong.clone());
    sim.program("tine", move |env| {
        let Some(tine) = Tine::open(env) else { return };
        for _ in 0..3 {
            if let Ok(backup) = tine.back_up(false, 2) {
                told.borrow_mut().retain(|name| *name != backup.name);
                told.borrow_mut().push(backup.name);
            }
            env.sleep(Duration::from_millis(1500));
        }
        // A call may be refused, also at a second try.
        let there = || tine.backups().ok().filter(|all| all.iter().all(|b| b.state != BackupState::Unreadable));
        let there = there().or_else(there).or_else(there).expect("two calls are refused at most");
        let whole: Vec<&String> = there.iter().filter(|b| b.state == BackupState::Whole).map(|b| &b.name).collect();
        for name in told.borrow().iter() {
            // One made just before a kill counts too, though nobody was told of it.
            if !whole.contains(&name) && whole.iter().filter(|other| **other > name).count() < 2 {
                *says.borrow_mut() = Err(format!("{name} is not among {there:?}"));
            }
        }
        for name in whole {
            let files = tine.read(name).or_else(|_| tine.read(name)).or_else(|_| tine.read(name));
            let is_right = |files: &BTreeMap<String, String>| {
                files.len() == PAGES.len() && files.iter().all(|(path, text)| text.starts_with(path))
            };
            if !files.as_ref().is_ok_and(is_right) {
                *says.borrow_mut() = Err(format!("{name} holds {files:?}"));
            }
        }
        tine.close();
    });
    sim.other("editor", move |env| {
        for n in 1..if somebody { 4 } else { 1 } {
            env.sleep(Duration::from_millis([200, 1100, 2600][env.choose(3)]));
            let path = PAGES[env.choose(PAGES.len())];
            env.edit(&format!("/graph/{path}"), |_| format!("{path} {n}"));
        }
    });
    sim.run()?;
    wrong.replace(Ok(()))
}

mod backed_up {
    use super::*;

    #[test]
    fn killed() {
        try_all(|sim| backups(sim, Settings::ext4(), true), KILLS);
    }
    #[test]
    fn power_lost() {
        // What the other program has not flushed goes with the power, whatever Tine does.
        for home in [Settings::ext4, Settings::plain] {
            try_all(|sim| backups(sim, home(), false), POWER);
        }
    }
    #[test]
    fn refused() {
        // Of a file that could not be read the backup says so; here only Tine's own drive refuses.
        try_all(|sim| backups(sim, refusing(Settings::ext4()), true), FAULTS);
    }
}

/// A backup got its name just before Tine was killed: the name may not be on the medium yet. If the next Tine takes it for
/// the last one, no loss of power may take it away after that.
#[test]
fn one_that_a_kill_left_behind() {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put("/graph/pages/a.md", "- one\n");
        let told: Rc<RefCell<Option<String>>> = Rc::default();
        let last = told.clone();
        sim.program("tine", move |env| {
            let tine = Tine::open(env).unwrap();
            if env.life() == 0 {
                let name = tine.back_up(false, 2).unwrap().name;
                let zip = env.files(DRAWERS).into_iter().find(|f| f.ends_with(&name)).unwrap();
                env.rename(zip.as_ref(), zip.replace(".zip", "_2.zip").as_ref(), Rename::Over).unwrap();
                *last.borrow_mut() = Some(tine.back_up(false, 2).unwrap().name);
                env.sleep(Duration::from_secs(1));
            } else if let Some(name) = &*last.borrow() {
                assert!(name.ends_with("_2.zip"));
                assert!(tine.read(name).is_ok(), "{name} is gone");
            }
            tine.close();
        });
        sim.run()
    };
    try_all(run, Limits { power_losses: 1, ..NOTHING });
}

/// The user is ten hours ahead of UTC: his second day begins on the first one of the names.
#[test]
fn which_go_when_there_are_too_many() {
    const HOURS: [(char, u64); 12] = [
        ('a', 0),
        ('b', 1), // 20 o'clock on the first day
        ('c', 12),
        ('d', 13), // 8 o'clock on the second
        ('e', 36),
        ('f', 37),
        ('g', 38),
        ('h', 39),
        ('i', 40), // on the third
        ('j', 64),
        ('k', 88),
        ('l', 112), // and one a day
    ];
    let left_after = [('f', "bcdef"), ('g', "bdefg"), ('h', "bdfgh"), ('i', "bdghi"), ('j', "bdhij"), ('k', "bdijk")];
    let run = move |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        sim.program("tine", move |env| {
            let tine = Tine::open(env).unwrap();
            let begun = env.now();
            let mut made: BTreeMap<String, char> = BTreeMap::new();
            for (one, hour) in HOURS {
                env.put("/graph/pages/a.md", &format!("- {one}\n"));
                let now = begun + Duration::from_secs(3600 * hour);
                env.sleep(now.duration_since(env.now()).unwrap_or_default());
                let there = env.now().duration_since(UNIX_EPOCH).unwrap() + Duration::from_secs(3600 * 10);
                let since_midnight = Duration::from_secs(there.as_secs() % 86400);
                let wish = BackupWish {
                    why: "a test".into(),
                    lasting: false,
                    keep: 5,
                    since_midnight,
                    spares: None,
                    first: vec![],
                };
                made.insert(tine.back_up_as(wish).unwrap().name, one);
                let left: String = tine.backups().unwrap().iter().map(|b| made[&b.name]).collect();
                if let Some((_, wanted)) = left_after.iter().find(|(after, _)| *after == one) {
                    assert_eq!(left, *wanted, "after {one}");
                }
                assert!(one != 'l' || left == "dijkl", "each is the last of its day: {left}");
            }
            tine.close();
        });
        sim.limits = NOTHING;
        sim.run()
    };
    if let Some(failure) = replay(&run, &[]) {
        panic!("{failure}");
    }
}

/// An act goes on as soon as its files are in the backup that comes before it (D11): they are in it as they were, whatever
/// is written there then, and it is finished also if the graph is closed at once.
#[test]
fn files_read_first_may_change_while_the_others_are_copied() {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        let path = |n: usize| format!("pages/{n}.md");
        (0..30).for_each(|n| env.put(&format!("/graph/{}", path(n)), "- one\n"));
        sim.program("tine", move |env| {
            let tine = Tine::open(env).unwrap();
            let first = [21, 7, 99].iter().filter_map(|n| FilePath::new(&path(*n))).collect();
            let (why, since_midnight) = ("a test".to_owned(), Duration::ZERO);
            let ticket =
                tine.store.backup(BackupWish { why, lasting: false, keep: 2, since_midnight, spares: None, first });
            let missing = tine.wait(move |m| match m {
                Message::BackupHolds(t, missing) => (t == ticket).then_some(missing),
                Message::BackedUp(..) => panic!("nobody was told before"),
                _ => None,
            });
            assert_eq!(missing, Vec::<String>::new());
            env.put(&format!("/graph/{}", path(7)), "- two\n");
            tine.close();
            let tine = Tine::open(env).unwrap();
            let all = tine.backups().unwrap();
            assert_eq!(all.len(), 1);
            let files = tine.read(&all[0].name).unwrap();
            assert_eq!(files.len(), 30);
            assert!(files.values().all(|text| text == "- one\n"), "{files:?}");
            tine.close();
        });
        sim.limits = NOTHING;
        sim.run()
    };
    if let Some(failure) = replay(&run, &[]) {
        panic!("{failure}");
    }
}

/// Without disasters, one after the other.
#[test]
fn what_is_kept_and_what_goes() {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put("/graph/pages/a.md", "- one\n");
        env.put("/graph/pages/b.md", "- bee\n");
        env.put("/graph/publish/a.md", "- one\n");
        sim.program("tine", |env| {
            let tine = Tine::open(env).unwrap();
            let names = || tine.backups().unwrap().into_iter().map(|b| b.name).collect::<Vec<_>>();
            env.sleep(Duration::from_secs(5));
            let first = tine.back_up(false, 2).unwrap();
            assert_eq!((first.files, first.why.as_str(), first.state), (2, "a test", BackupState::Whole));
            env.sleep(Duration::from_secs(5));
            assert_eq!(tine.back_up(false, 2).unwrap(), first, "nothing has changed");
            let lasting = tine.back_up(true, 2).unwrap();
            assert_ne!(lasting.name, first.name);

            let mut last = lasting.clone();
            for n in 0..3 {
                env.put("/graph/pages/a.md", &format!("- one {n}\n"));
                env.sleep(Duration::from_secs(5));
                last = tine.back_up(false, 2).unwrap();
            }
            let left = names();
            assert!(left.len() == 3 && left.contains(&lasting.name) && !left.contains(&first.name), "{left:?}");
            assert_eq!(tine.read(&last.name).unwrap()["pages/a.md"], "- one 2\n");
            assert_eq!(tine.read(&lasting.name).unwrap()["pages/a.md"], "- one\n");

            // One byte of the last one goes bad: nothing is taken over from it, and nothing restored.
            let zip = env.files(DRAWERS).into_iter().find(|f| f.ends_with(&last.name)).unwrap();
            let file = env.open(Path::new(&zip), Open { write: true, ..Open::default() }).unwrap();
            env.write(&file, 45, b"?").unwrap();
            assert_eq!(tine.read(&last.name).unwrap_err().kind, Hindrance::Failed);
            // Nor is it the answer when nothing has changed since: the graph as it is would be in no backup.
            let again = tine.back_up(false, 2).unwrap();
            assert_ne!(again.name, last.name);
            assert_eq!(tine.read(&again.name).unwrap()["pages/a.md"], "- one 2\n");
            env.put("/graph/pages/b.md", "- bees\n");
            let new = tine.back_up(false, 2).unwrap();
            assert_eq!(tine.read(&new.name).unwrap()["pages/a.md"], "- one 2\n");

            // No room: the old ones stay, and nothing half lies about.
            env.put("/graph/pages/b.md", "- wasps\n");
            env.set("/", |s| s.space = Some(0));
            let before = names();
            assert_eq!(tine.back_up(false, 1).unwrap_err().kind, Hindrance::Full);
            assert_eq!(names(), before);
            assert!(!env.files(DRAWERS).iter().any(|f| f.ends_with(".zip.part")));
            let ticket = tine.store.remove_backup(&lasting.name);
            let left =
                tine.wait(move |m| if let Message::Backups(t, all) = m { (t == ticket).then_some(all) } else { None });
            assert_eq!(left.unwrap().len(), before.len() - 1);
            env.set("/", |s| s.space = None);
            tine.close();
        });
        sim.limits = NOTHING;
        sim.run()
    };
    once(run);
}

// ---- Beside the installed Tine

/// Q27: of what another Tine keeps in the graph nothing is touched, and no call even names it. The id is shared: whoever
/// writes it first gives it.
#[test]
fn another_tine_in_the_same_graph() {
    const ID: &str = "/graph/logseq/tine-graph-id";
    const THEIRS: [&str; 5] = [".tine-old/deep/x.md", ".tine-state", ".tine-tmpx/y", ".tine-nextx", ".tine-later/z.md"];
    let is_named = |line: &str| THEIRS.iter().any(|name| line.contains(name.split('/').next().unwrap()));
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put("/graph/pages/a.md", "- one\n");
        env.put("/graph/pages/b.md", "- bee\n");
        let (later, before) = THEIRS.split_last().unwrap();
        before.iter().for_each(|name| env.put(&format!("/graph/logseq/{name}"), name));
        env.put(ID, " odd\n\n");
        let all = |env: &Env| {
            let paths = before.iter().map(|name| format!("/graph/logseq/{name}")).chain([ID.to_string()]);
            paths.map(|path| (env.text(&path), env.stat(path.as_ref()).unwrap().modified)).collect::<Vec<_>>()
        };
        let at_first = all(&env);
        let later = format!("/graph/logseq/{later}");
        sim.program("tine", move |env| {
            for life in 0..2 {
                let tine = Tine::open(env).unwrap();
                let (a, b) = (FilePath::new("pages/a.md").unwrap(), FilePath::new("pages/b.md").unwrap());
                let held = |text: &str| Some(text.as_bytes().into());
                let texts = ["- one\n", "- two\n", "- three\n"];
                let (from, to) = (held(texts[life]), held(texts[life + 1]));
                let mut errands = vec![Errand { path: a, from, to }];
                if life == 0 {
                    errands.push(Errand { path: b, from: held("- bee\n"), to: None });
                }
                tine.store.log(Entry { errands, ..Entry::default() });
                tine.store.hurry(None);
                tine.wait(|m| (m == Message::Quiet).then_some(()));
                tine.add("cat.png", "a cat").unwrap();
                tine.back_up(false, 2).unwrap();
                env.sleep(Duration::from_secs(60));
                tine.close();
            }
        });
        sim.other("installed", move |env| {
            env.sleep(Duration::from_secs(20));
            env.put(&later, "later");
        });
        sim.limits = NOTHING;
        sim.run()?;
        assert_eq!(
            (env.text("/graph/pages/a.md").as_deref(), env.text("/graph/pages/b.md")),
            (Some("- three\n"), None)
        );
        if all(&env) == at_first { Ok(()) } else { Err("something of the other one's has changed".into()) }
    };
    once(run);
    let story = story_of(&run, 0);
    let ours: Vec<&str> = story.lines().filter(|line| line.contains(" tine: ")).collect();
    assert!(ours.len() > 100, "{story}");
    let named: Vec<_> = ours.into_iter().filter(|line| is_named(line) && !line.contains("notice: ")).collect();
    assert_eq!(named, [""; 0]);
}

/// It writes its id between our look and our rename.
#[test]
fn an_id_that_another_was_faster_with() {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put("/graph/pages/a.md", "- one\n");
        sim.program("tine", |env| {
            let tine = Tine::open(env).unwrap();
            env.sleep(Duration::from_secs(1));
            tine.close();
        });
        sim.other("installed", |env| {
            let id = Path::new("/graph/logseq/tine-graph-id");
            env.sleep(Duration::from_micros(50 * env.choose(80) as u64));
            let _ = env.make_folder("/graph/logseq".as_ref());
            if let Ok(file) = env.open(id, Open { write: true, make: Make::New, empty: false, follow: false }) {
                env.write(&file, 0, b"theirs").unwrap();
                env.sleep(Duration::from_millis(500));
                assert_eq!(env.text("/graph/logseq/tine-graph-id").as_deref(), Some("theirs"));
            }
        });
        sim.run()?;
        let parts = env.files("/graph/logseq/.tine-tmp");
        if parts.is_empty() { Ok(()) } else { Err(format!("left behind: {parts:?}")) }
    };
    try_all(run, NOTHING);
}
