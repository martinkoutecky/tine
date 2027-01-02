//! Unfinished tasks go on to today (06), over the real store in the simulated world: whole or not at all, and never twice.
use authority::{Carry, FromDays, Message, OfCore, Reason, Told, UndoWhich, What};
use authority::{News, PageId};
use page::{Day, Moment};
use sim_world::*;
use std::time::Duration;
use world::Tine;
use world::life::*;

mod world;

const TODAY: &str = "journals/2026_03_02.md";
const DAYS: [(&str, &str); 3] = [
    ("journals/2026_03_01.md", "- TODO c\n\t- under c\n- x\n"),
    ("journals/2026_02_27.md", "- TODO b\n\t- under b\n"),
    ("journals/2026_02_25.md", "- y\n- TODO a\n\t- under a\n"),
];
const CAME: &str = "- TODO a\n\t- under a\n- TODO b\n\t- under b\n- TODO c\n\t- under c\n";
const SECOND: Duration = Duration::from_secs(1);

fn week() -> What {
    What::Carry(Carry { from: FromDays::Last(7), with_outline: false, under_heading: false })
}
fn file(env: &Env, path: &str) -> String {
    env.text(&format!("/graph/{path}")).unwrap_or_default()
}
fn files(env: &Env) -> [String; 4] {
    [TODAY, DAYS[0].0, DAYS[1].0, DAYS[2].0].map(|path| file(env, path))
}
fn with_a_page() -> Vec<(&'static str, &'static str)> {
    [("pages/a.md", "- one\n")].into_iter().chain(DAYS).collect()
}
fn told(tine: &Tine) -> Vec<Told> {
    let all =
        tine.heard.iter().filter_map(|(_, n)| if let News::Accepted(a) = n { Some(a.told.clone()) } else { None });
    all.flatten().filter(|t| matches!(t, Told::Carried { .. } | Told::TasksStayed { .. })).collect()
}
fn came(tasks: u32) -> Told {
    Told::Carried { tasks, to: "Mar 2nd, 2026".into(), none_on: None }
}
/// The day that stayed, and whether it is for the marks of a merge or as its file can't be written.
fn stayed(told: &Told) -> (&str, bool) {
    let Told::TasksStayed { days } = told else { panic!("{told:?}") };
    let [day] = &days[..] else { panic!("{days:?}") };
    let has_marks = matches!(day.why, Reason::ReadOnly(_, page::ReadOnly::MergeMarkers));
    assert!(has_marks || matches!(day.why, Reason::CannotWrite(..)), "{day:?}");
    (&day.name, has_marks)
}

#[test]
fn one_undo_puts_everything_back() {
    lives_with(
        &with_a_page(),
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let wish = row.wishes(tine, week());
            row.until_done(tine, wish);
            assert_eq!((row.answers(tine, wish), told(tine)), (vec!["done".to_owned()], vec![came(3)]));
            passes(tine, 3 * SECOND);
            assert_eq!(files(&tine.env), [CAME, "- x\n", "\n", "- y\n"]);
            let wish = row.wishes(tine, undo());
            row.until_done(tine, wish);
            passes(tine, 3 * SECOND);
            assert_eq!(files(&tine.env), ["", DAYS[0].1, DAYS[1].1, DAYS[2].1]);
            let wish = row.wishes(tine, What::OfCore(OfCore::Redo(UndoWhich::default())));
            row.until_done(tine, wish);
            // once more there is nothing, and that is no step
            let wish = row.wishes(tine, week());
            row.until_done(tine, wish);
            assert_eq!(told(tine), [came(3), came(3), came(0)]);
            let wish = row.wishes(tine, undo());
            row.until_done(tine, wish);
            closes(tine);
            assert_eq!(files(&tine.env), ["", DAYS[0].1, DAYS[1].1, DAYS[2].1]);
        },
    );
}

/// S060.
#[test]
fn killed_anywhere_it_is_whole_or_not_at_all() {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        DAYS.iter().for_each(|(path, text)| env.put(&format!("/graph/{path}"), text));
        sim.program("tine", move |env| {
            let Some(mut tine) = Tine::open(env) else { return };
            tine.until(|t| !t.authority.snapshot().reading);
            if env.life() == 0 {
                let mut row = Row::of(&mut tine);
                let wish = row.wishes(&mut tine, week());
                row.until_done(&mut tine, wish);
            }
            closes(&mut tine);
        });
        sim.limits = Limits {
            in_turn: true,
            kills: 1,
            power_losses: 1,
            faults: 0,
            clock_jumps: 0,
            laggards: false,
            steps: 30_000,
        };
        sim.run()?;
        let now = files(&env);
        let is_one = now == [CAME, "- x\n", "\n", "- y\n"] || now == ["", DAYS[0].1, DAYS[1].1, DAYS[2].1];
        if is_one { Ok(()) } else { Err(format!("by half: {now:?}")) }
    };
    let searched = every(&run, 1, 2000);
    println!("{} runs, all: {}", searched.runs, searched.complete);
    if let Some(failure) = searched.failure {
        panic!("{failure}");
    }
}

#[test]
fn a_day_that_cannot_be_written_or_is_not_settled_keeps_its_tasks() {
    const MARKS: &str = "<<<<<<< a\n- TODO b\n=======\n- TODO bb\n>>>>>>> b\n";
    let mut files_with_marks = with_a_page();
    files_with_marks[2].1 = MARKS;
    lives_with(
        &files_with_marks,
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let wish = row.wishes(tine, week());
            row.until_done(tine, wish);
            let said = told(tine);
            assert_eq!((&said[0], stayed(&said[1])), (&came(2), ("Feb 27th, 2026", true)));
            closes(tine);
            let now = "- TODO a\n\t- under a\n- TODO c\n\t- under c\n";
            assert_eq!(files(&tine.env), [now, "- x\n", MARKS, "- y\n"]);
        },
    );
    lives_with(
        &with_a_page(),
        |_| {},
        |tine| {
            let path = format!("/graph/{}", DAYS[1].0);
            tine.env.set_allowed(&path, true, false).unwrap();
            let mut row = Row::of(tine);
            let wish = row.wishes(tine, week());
            row.until_done(tine, wish);
            let said = told(tine);
            assert_eq!((&said[0], stayed(&said[1])), (&came(2), ("Feb 27th, 2026", false)));
            // asked for this very day, he hears why it can't be
            let snapshot = tine.authority.snapshot();
            let is_it = |p: &&std::sync::Arc<authority::Page>| p.file.as_deref() == Some(DAYS[1].0);
            let day: PageId = snapshot.pages.iter().find(is_it).unwrap().id;
            let of_it = What::Carry(Carry { from: FromDays::Page(day), with_outline: false, under_heading: false });
            let wish = row.wishes(tine, of_it);
            row.until_done(tine, wish);
            assert!(
                row.answers(tine, wish).last().unwrap().starts_with("CannotWrite"),
                "{:?}",
                row.answers(tine, wish)
            );
            closes(tine);
            assert_eq!(file(&tine.env, DAYS[1].0), DAYS[1].1);
        },
    );
}

/// Whenever another program writes a task onto a day meanwhile, that is somewhere, and nothing is there twice.
#[test]
fn another_program_writes_a_day_meanwhile() {
    for pause in (0..12).map(|n| n * 60) {
        lives_with(
            &with_a_page(),
            |_| {},
            move |tine| {
                let mut row = Row::of(tine);
                let path = format!("/graph/{}", DAYS[1].0);
                let wish = row.wishes(tine, week());
                passes(tine, Duration::from_millis(pause));
                let now = tine.env.text(&path).unwrap();
                tine.env.put(&path, &format!("{now}- TODO his\n"));
                row.until_done(tine, wish);
                passes(tine, 30 * SECOND);
                closes(tine);
                let all = files(&tine.env).concat();
                for line in ["TODO a", "under a", "TODO b", "under b", "TODO c", "under c", "TODO his"] {
                    assert_eq!(all.matches(&format!("- {line}\n")).count(), 1, "{line} after {pause} ms: {all}");
                }
            },
        );
    }
}

/// It goes to the day that was today when he asked, though that is over when all has been read.
/// Another file may say by its title that it is today: before all are read nobody knows, and no second page is made for the day.
#[test]
fn while_files_are_unread_today_may_be_any_of_them() {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put("/graph/journals/2026_03_01.md", "- TODO call\n");
        env.put("/graph/pages/z.md", "title:: Mar 2nd, 2026\n\n- his\n");
        sim.program("tine", |env| {
            let mut tine = Tine::open(env).unwrap();
            tine.hangs = Some(("z.md", 3 * SECOND));
            let mut me = Row::of(&mut tine);
            let wish = me.wishes(&mut tine, week());
            me.until_done(&mut tine, wish);
            passes(&mut tine, 5 * SECOND);
            assert_eq!(env.text("/graph/pages/z.md").unwrap(), "title:: Mar 2nd, 2026\n\n- his\n- TODO call\n");
            assert!(env.text("/graph/journals/2026_03_02.md").is_none());
        });
        sim.run()
    };
    if let Some(failure) = every(&run, 0, 1).failure {
        panic!("{failure}");
    }
}

#[test]
fn midnight_passes_while_it_waits() {
    fn clock(since: Duration) -> Moment {
        let is_over = since > 3 * SECOND;
        let day = Day::new(2026, 3, if is_over { 3 } else { 2 }).unwrap();
        Moment { day, hour: if is_over { 0 } else { 23 }, minute: 0, second: 0 }
    }
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).unwrap();
        DAYS.iter().chain([&("pages/Far.md", "- away\n")]).for_each(|(p, text)| env.put(&format!("/graph/{p}"), text));
        sim.record();
        sim.limits.steps = 40_000;
        sim.program("tine", move |env| {
            let mut tine = Tine::open(env).unwrap();
            tine.clock = clock;
            tine.hangs = Some(("Far", 10 * SECOND));
            let mut row = Row::of(&mut tine);
            let wish = row.wishes(&mut tine, week());
            row.until_done(&mut tine, wish);
            assert!(env.elapsed() > 3 * SECOND);
            closes(&mut tine);
        });
        sim.run()?;
        assert_eq!(files(&env)[0], CAME);
        Ok(())
    };
    if let Some(failure) = every(&run, 0, 1).failure {
        panic!("{failure}");
    }
}

/// Behind it, and it still comes: tasks out of files are no reason to take the day for begun elsewhere.
#[test]
fn today_has_its_template_before() {
    let mut files = with_a_page();
    files.push(("logseq/config.edn", "{:default-templates {:journals \"daily\"}}\n"));
    files.push(("pages/T.md", "- Day\n  template:: Daily\n  template-including-parent:: false\n\t- Morning\n"));
    lives_with(
        &files,
        |_| {},
        |tine| {
            let mut row = Row::of(tine);
            let wish = row.wishes(tine, week());
            tine.takes(Message::Begun(vec![]));
            row.until_done(tine, wish);
            closes(tine);
            assert_eq!(file(&tine.env, TODAY), format!("- Morning\n{CAME}"));
        },
    );
}
