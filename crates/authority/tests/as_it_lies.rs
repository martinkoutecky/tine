//! Files that lie there otherwise than Tine would leave them: with Git's marks of a conflict, as links, damaged.

mod world;
use authority::{Message, News, Told};
use sim_world::*;
use std::path::Path;
use std::time::Duration;
use world::Tine;
use world::life::*;

fn told(tine: &Tine) -> Vec<Told> {
    let heard =
        tine.heard.iter().filter_map(|(_, news)| if let News::Accepted(a) = news { Some(&a.told) } else { None });
    heard.flatten().cloned().collect()
}

/// Git makes its marks as wide as `conflict-marker-size` says.
#[test]
fn a_page_in_conflict_is_not_written() {
    for width in [7, 10] {
        let marks = ["<", "=", ">"].map(|sign| sign.repeat(width));
        let text = format!("{} HEAD\n- ours\n{}\n- theirs\n{} incoming\n- tail\n", marks[0], marks[1], marks[2]);
        let original = text.clone();
        lives_with(
            &[("pages/a.md", &text)],
            |_| {},
            move |tine| {
                let mut row = Row::of(tine);
                let typing = types(tine, "a", " changed");
                let wish = row.wishes(tine, typing);
                row.until_done(tine, wish);
                passes(tine, Duration::from_secs(8));
                closes(tine);
                assert_eq!(tine.env.text("/graph/pages/a.md"), Some(original.clone()));
            },
        );
    }
}

fn in_a_world(life: impl Fn(&Env) + Clone + 'static) {
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        env.put("/graph/pages/a.md", "- one\n");
        sim.limits.steps = 2_000_000;
        sim.program("tine", life.clone());
        sim.run()
    };
    if let Some(failure) = every(&run, 0, 1).failure {
        panic!("{failure}");
    }
}

#[test]
fn settings_are_read_through_a_link() {
    in_a_world(|env| {
        env.put("/graph/private/b.md", "- hidden\n");
        env.put("/graph/shared.edn", "{:hidden [\"/private\"]}");
        env.put("/graph/logseq/other.edn", "");
        env.make_link("/graph/logseq/config.edn", "../shared.edn").unwrap();
        let mut tine = Tine::open(env).unwrap();
        tine.until(|t| !t.authority.snapshot().reading);
        let names: Vec<_> = tine.authority.snapshot().pages.iter().map(|p| p.name.to_string()).collect();
        assert!(names.contains(&"a".into()) && !names.contains(&"b".into()), "{names:?}");
        closes(&mut tine);
    });
}

#[test]
fn a_window_hears_of_a_damaged_log_once() {
    in_a_world(|env| {
        let mut tine = Tine::open(env).unwrap();
        tine.until(|t| t.page().is_some());
        let mut row = Row::of(&mut tine);
        let typing = types(&tine, "a", &"much ".repeat(60_000));
        let wish = row.wishes(&mut tine, typing);
        row.until_done(&mut tine, wish);
        closes(&mut tine);
        drop(tine);
        env.sleep(Duration::from_secs(1));
        let parts: Vec<_> =
            env.files("/").into_iter().filter(|f| f.contains("/log/") && f.ends_with(".part")).collect();
        assert!(!parts.is_empty());
        parts.iter().for_each(|part| env.edit_for_good(part, |text| text[..text.len() - 1].into()));
        let mut tine = Tine::open(env).unwrap();
        passes(&mut tine, Duration::from_secs(5));
        let is_it = |t: &Told| matches!(t, Told::LogDamaged { folder } if Path::new(folder).ends_with("log"));
        for expected in [1, 1] {
            let row = Row::of(&mut tine);
            tine.takes(Message::LastNumber { sender: row.me, request: 1, number: 0 }); // as each window begins
            passes(&mut tine, Duration::from_secs(5));
            assert_eq!(told(&tine).iter().filter(|t| is_it(t)).count(), expected);
        }
        closes(&mut tine);
    });
}
