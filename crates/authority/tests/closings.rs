//! What is begun and not closed gets a closing line (P3), and loses it when it is mended: over the real store in the
//! simulated world.
use authority::{Erase, Message, OfCore, Spot, Type, UndoWhich, What};
use rules::{Letters, Stamp};
use sim_world::*;
use std::time::Duration;
use world::Tine;
use world::life::{Row, page, passes, text};

mod world;

const PAGE: &str = "pages/a";
const SECOND: Duration = Duration::from_secs(1);

/// The page `a` in a world of its own.
fn opened(sim: &mut Sim, end: &str, text: &str) -> Result<(), String> {
    let env = sim.env();
    env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
    env.put(&format!("/graph/{PAGE}.{end}"), text);
    sim.limits.steps = 400_000;
    Ok(())
}

fn block_of(tine: &Tine, word: &str) -> (Spot, String) {
    let page = page(tine, "a");
    let block = page.blocks().find(|b| b.text().contains(word)).unwrap();
    (Spot { page: page.id, block: block.id, behind: None }, block.text().to_owned())
}

/// Of the block with the code, one for each letter.
fn own_letters(tine: &Tine) -> Vec<Stamp> {
    let (spot, text) = block_of(tine, "code");
    let runs = page(tine, "a").block(spot.block).unwrap().letters(0..text.len());
    runs.iter().flat_map(|run| (0..run.len).map(|n| run.first.plus(n))).collect()
}

/// Behind so many letters of the block with this word.
fn types(tine: &Tine, word: &str, at: usize, text: &str) -> What {
    let (spot, _) = block_of(tine, word);
    let page = page(tine, "a");
    let spot = Spot { behind: page.block(spot.block).unwrap().behind(at), ..spot };
    What::Type(Type { spot, text: text.into(), instead_of: None })
}

fn erases(tine: &Tine, word: &str, part: std::ops::Range<usize>) -> What {
    let (spot, _) = block_of(tine, word);
    let runs = page(tine, "a").block(spot.block).unwrap().letters(part);
    What::Erase(Erase { letters: Letters { page: spot.page, block: spot.block, runs } })
}

#[test]
fn a_closing_line_goes_when_nothing_needs_it_any_more() {
    const TEXT: &str = "- ```\n  code\n  ```\n- words\n- ```\n  more\n  ```\n";
    let run = |sim: &mut Sim| {
        opened(sim, "md", TEXT)?;
        sim.program("tine", |env| {
            let mut tine = Tine::open(env).unwrap();
            tine.until(|t| t.page().is_some_and(|page| t.authority.text_of(page).is_some()));
            let mut me = Row::of(&mut tine);
            for is_undone in [true, false] {
                let (_, whole) = block_of(&tine, "code");
                let broken = erases(&tine, "code", whole.len() - 1..whole.len());
                me.wishes(&mut tine, broken);
                passes(&mut tine, 2 * SECOND);
                assert_eq!(block_of(&tine, "code").1, "```\ncode\n``\n```");
                let mends = match is_undone {
                    true => What::OfCore(OfCore::Undo(UndoWhich::default())),
                    false => types(&tine, "code", whole.len() - 1, "`"),
                };
                me.wishes(&mut tine, mends);
                passes(&mut tine, 2 * SECOND);
                assert_eq!(text(&tine, "a"), TEXT);
                assert_eq!(env.text("/graph/pages/a.md").unwrap(), TEXT);
            }
        });
        sim.run()
    };
    if let Some(failure) = every(&run, 0, 1).failure {
        panic!("{failure}");
    }
}

/// However much has to be closed in one entry, no two letters have one stamp, and the files say what was typed.
#[test]
fn many_long_closing_lines_at_once() {
    let long = "x".repeat(3000);
    let files: Vec<String> = (0..60)
        .map(|n| {
            let one = format!("  #+END_{long}\n");
            format!("- #+BEGIN_{long}\n  {n}\n{one}- words {n}\n- #+BEGIN_{long}\n  more\n{one}")
        })
        .collect();
    let run = |sim: &mut Sim| {
        let env = sim.env();
        env.mount("/graph", Settings::ext4()).map_err(|e| e.to_string())?;
        let files = files.clone();
        files.iter().enumerate().for_each(|(n, text)| env.put(&format!("/graph/pages/p{n}.md"), text));
        env.put("/graph/pages/a.md", "- a\n");
        sim.limits.steps = 4_000_000;
        sim.program("tine", move |env| {
            let mut tine = Tine::open(env).unwrap();
            tine.until(|t| t.page().is_some());
            let mut me = Row::of(&mut tine);
            for n in 0..files.len() {
                let page = page(&tine, &format!("p{n}"));
                let block = page.blocks().next().unwrap();
                let end = block.text().rfind('\n').unwrap();
                let letters = Letters { page: page.id, block: block.id, runs: block.letters(end..block.text().len()) };
                me.wishes(&mut tine, What::Erase(Erase { letters }));
            }
            passes(&mut tine, 5 * SECOND);
            let pages = tine.authority.snapshot().pages.clone();
            let mut runs: Vec<_> =
                pages.iter().flat_map(|p| p.row().to_vec()).flat_map(|b| b.letters(0..b.text().len())).collect();
            runs.sort_by_key(|run| run.first);
            assert!(runs.windows(2).all(|two| two[0].last() < two[1].first));
            for (n, text) in files.iter().enumerate() {
                let is = env.text(&format!("/graph/pages/p{n}.md")).unwrap().to_ascii_lowercase();
                assert_eq!(is, text.to_ascii_lowercase());
            }
        });
        sim.run()
    };
    if let Some(failure) = every(&run, 0, 1).failure {
        panic!("{failure}");
    }
}

/// Whatever is broken and mended by letters, quickly or slowly: as many Undos bring the text back to the letter, and Redo
/// all that was written.
#[test]
fn undo_brings_back_what_was_broken_by_chance() {
    const PAGES: [(&str, &str); 5] = [
        ("md", "- ```\n  code\n  ```\n- words\n- ```\n  more\n  ```\n"),
        ("md", "- a $$x$$ code\n- words\n- $$y$$ more\n"),
        ("md", "- #+BEGIN_QUOTE\n  code\n  #+END_QUOTE\n- words\n- #+BEGIN_QUOTE\n  more\n  #+END_QUOTE\n"),
        ("org", "* a\n#+BEGIN_SRC\ncode\n#+END_SRC\n* words\n* b\n#+BEGIN_SRC\nmore\n#+END_SRC\n"),
        ("md", "- ~~~\n  code\n  ~~~\n  behind\n- ```\n  words\n  ```\n- ~~~\n  more\n  ~~~\n"),
    ];
    let run = |sim: &mut Sim| {
        let (end, source) = PAGES[sim.env().choose(PAGES.len())];
        opened(sim, end, source)?;
        sim.program("tine", move |env| {
            let mut tine = Tine::open(env).unwrap();
            tine.until(|t| t.page().is_some_and(|page| t.authority.text_of(page).is_some()));
            let mut me = Row::of(&mut tine);
            let writer = me.stamps.take(1).first.writer();
            let first = own_letters(&tine);
            let his = |tine: &Tine| -> String {
                let now = block_of(tine, "code").1;
                let all = own_letters(tine).into_iter().zip(now.chars());
                all.filter(|(l, _)| l.writer() == writer || first.contains(l)).map(|(_, c)| c).collect()
            };
            let mut does = |tine: &mut Tine, what: What| {
                let wish = me.wishes(tine, what);
                me.until_done(tine, wish);
                passes(tine, Duration::from_millis([0, 100, 900, 3000][env.choose(4)]));
                me.answers(tine, wish).last().is_some_and(|a| a == "done")
            };
            let mut way = vec![];
            for _ in 0..1 + env.choose(5) {
                let (_, now) = block_of(&tine, "code");
                // into the closing line he does not write here: what becomes of that is not Undo's alone
                let letters = own_letters(&tine);
                let is_his = |at: usize| letters.get(at).is_some_and(|l| l.writer() == writer || first.contains(l));
                let is_sign = |(at, c): &(usize, char)| "`$#~\n".contains(*c) && is_his(*at);
                let signs: Vec<usize> = now.char_indices().filter(is_sign).map(|c| c.0).collect();
                if signs.is_empty() {
                    break;
                }
                let at = signs[env.choose(signs.len())];
                let is_behind_his = at == 0 || is_his(at - 1);
                let what = match env.choose(3) {
                    0 if is_behind_his => types(&tine, "code", at, ["`", "$$", "```", "\n~~~", "\n"][env.choose(5)]),
                    _ => erases(&tine, "code", at..at + 1),
                };
                does(&mut tine, what);
                way.push(block_of(&tine, "code").1);
            }
            passes(&mut tine, 3 * SECOND);
            let written = his(&tine);
            let mut steps = 0;
            while does(&mut tine, What::OfCore(OfCore::Undo(UndoWhich::default()))) {
                steps += 1;
                way.push(block_of(&tine, "code").1);
            }
            passes(&mut tine, 3 * SECOND);
            assert_eq!(text(&tine, "a"), source, "after {steps} by way of {way:#?}");
            assert_eq!(env.text(&format!("/graph/{PAGE}.{end}")).unwrap(), source);
            (0..steps).for_each(|_| assert!(does(&mut tine, What::OfCore(OfCore::Redo(UndoWhich::default())))));
            passes(&mut tine, 3 * SECOND);
            assert_eq!(his(&tine), written, "done again"); // which line closes it depends on what was open when
            assert!(tine.authority.text_of(page(&tine, "a").id).is_some());
            tine.takes(Message::Close { patience: Duration::from_secs(3600) });
            tine.until(|t| t.closed.is_some());
        });
        sim.run()
    };
    let times = std::env::var("TIMES").map_or(1, |t| t.parse().unwrap());
    if let Some(failure) = by_chance(&run, 0..200 * times) {
        panic!("{failure}");
    }
}
