//! Written cases, each four texts: what the file held, what we made of it, what he wrote, and what the page is then.
use super::device::Device;
use crate::{Seen, Version, take_in};
use acts::Told;
use page::{Kind, read};
use rules::{Page, PageId, Pages, Stamp, Stamps, apply};
use std::sync::Arc;
use std::time::Duration;

type Case = (&'static str, &'static str, &'static str, &'static str, &'static str);

/// Each also after a restart, when what was typed is only known from the versions.
fn all_right(cases: &[Case], is_saved: bool) {
    let mut wrong = String::new();
    for ((name, base, mine, his, wanted), is_new) in cases.iter().flat_map(|c| [(c, false), (c, true)]) {
        let mut tine = Device::of(1, base);
        tine.edit(mine);
        if is_saved {
            tine.save();
        }
        if is_new {
            tine.starts_again();
        }
        tine.finds(his);
        let is = tine.save();
        if is.trim_end() != wanted.trim_end() {
            wrong.push_str(&format!(
                "{name}{}\n  is     {is:?}\n  wanted {wanted:?}\n",
                if is_new { " after a restart" } else { "" }
            ));
        }
    }
    assert!(wrong.is_empty(), "\n{wrong}");
}

#[test]
fn he_writes_before_we_have_saved() {
    let cases = [
        (
            "S001",
            "- order seeds",
            "- order seeds and pots",
            "- order seeds\n- water the figs",
            "- order seeds and pots\n- water the figs",
        ),
        (
            "S002",
            "- call Ana about the contract on Monday",
            "- call Vera about the contract on Monday",
            "- call Ana about the contract on Tuesday",
            "- call Vera about the contract on Tuesday",
        ),
        (
            "S002 touching",
            "- buy red apples today",
            "- buy green apples today",
            "- buy red pears today",
            "- buy green pears today",
        ),
        (
            "S003",
            "- DOING write report",
            "- DONE write report",
            "- CANCELED write report",
            "- DONE write report\n- CANCELED write report",
        ),
        (
            "S004",
            "- ship v2\n\t- notes",
            "- ship v3\n\t- notes",
            "- ship v4\n\t- notes",
            "- ship v3\n\t- notes\n- ship v4",
        ),
        (
            "S005",
            "- TODO call\n- TODO call\n- TODO call",
            "- TODO call\n- TODO call Ivo\n- TODO call",
            "- TODO call\n- TODO call\n- TODO call\n- TODO call",
            "- TODO call\n- TODO call\n- TODO call Ivo\n- TODO call",
        ),
        (
            "S007",
            "- alpha beta gamma delta",
            "- alpha beta gamma delta epsilon",
            "- alpha beta\n- gamma delta",
            "- alpha beta\n- gamma delta epsilon",
        ),
        (
            "S008",
            "- Trip\n- book ferry",
            "- Trip\n- book ferry on Friday",
            "- Trip\n\t- book ferry",
            "- Trip\n\t- book ferry on Friday",
        ),
        ("S009", "- fix gate\n- z", "- fix gate soon\n- z", "- z", "- fix gate soon\n- z"),
        (
            "A14 child under",
            "- Trip\n- Other",
            "- Trip\n\t- book ferry\n- Other",
            "- Other",
            "- Trip\n\t- book ferry\n- Other",
        ),
        (
            "a word and what stands behind it",
            "- call Vera\n- z",
            "- call Vera soon\n- z",
            "- call Ana\n- z",
            "- call Ana soon\n- z",
        ),
        ("signs", "- ok 👍", "- ok 👍 yes", "- ok 👎", "- ok 👎 yes"),
        ("a word before ours", "- b1k", "- bm2k", "- t3k b1k", "- t3k bm2k"),
        ("he removes our word", "- one two three", "- one zwei three", "- one three", "- one zwei three"),
        (
            "both add to a word",
            "- the pot here",
            "- the pots here",
            "- the potter here",
            "- the pots here\n- the potter here",
        ),
        ("both change a word", "- call Vera\n- z", "- call Ivo\n- z", "- call Ana\n- z", "- call Ivo\n- call Ana\n- z"),
        ("a letter each", "- v1", "- v2", "- v3", "- v2\n- v3"),
        ("ours split", "- a b c d", "- a b\n- c d", "- a b c d e", "- a b\n- c d e"),
        (
            "we remove, he goes on",
            "- one\n- draft intro",
            "- one",
            "- one\n- draft intro properly",
            "- one\n- draft intro properly",
        ),
        (
            "we remove, he shortens",
            "- a\n- call Eva tomorrow\n- z",
            "- a\n- z",
            "- a\n- call Eva\n- z",
            "- a\n- call Eva\n- z",
        ),
        (
            "we remove, he writes under it",
            "- one\n- old idea",
            "- one",
            "- one\n- old idea\n\t- child",
            "- one\n- old idea\n\t- child",
        ),
        ("S012 file with an empty bullet", "- ", "- stones", "- benches", "- stones\n- benches"),
        ("both append in block", "- a b", "- a b mine", "- a b theirs", "- a b mine theirs"),
        ("their join", "- a\n- b\n- c", "- a\n- b x\n- c", "- a b\n- c", "- a b x\n- c"),
        ("moved", "- a a\n- b b\n- c c", "- a a\n- b b x\n- c c", "- b b\n- a a\n- c c", "- b b x\n- a a\n- c c"),
        (
            "two pushups",
            "- 10 push-ups\n- z",
            "- 10 push-ups\n- z q",
            "- 10 push-ups\n- 10 push-ups\n- z",
            "- 10 push-ups\n- 10 push-ups\n- z q",
        ),
        ("empty bullet, not mine", "- a\n- ", "- a x\n- ", "- a\n- benches", "- a x\n- benches"),
        ("japanese", "- 私は犬が好き", "- 私は猫が好き", "- 僕は犬が好き", "- 僕は猫が好き"),
        (
            "split and changed",
            "- alpha beta gamma delta",
            "- alpha mine gamma delta",
            "- alpha his\n- gamma delta",
            "- alpha mine\n- alpha his\n- gamma delta",
        ),
        (
            "joined and changed",
            "- alpha beta\n- gamma delta",
            "- alpha mine\n- gamma delta",
            "- alpha his gamma delta",
            "- alpha mine\n- alpha his\n- gamma delta",
        ),
    ];
    all_right(&cases, false);
}

#[test]
fn he_writes_after_we_have_saved() {
    let cases = [
        (
            "S017",
            "- plan: paint",
            "- plan: paint the fence",
            "- plan: paint\n- buy brush",
            "- plan: paint the fence\n- buy brush",
        ),
        ("S018 first", "- plan: paint", "- plan: paint the fence", "- plan: paint", "- plan: paint the fence"),
        (
            "A7",
            "- start",
            "- start\n- check the mail\n- call Vera",
            "- start\n- check the mail\n- buy stamps",
            "- start\n- check the mail\n- call Vera\n- buy stamps",
        ),
        (
            "N12",
            "- TODO task one\n- TODO task two\n- TODO task three\n- TODO task four\n- TODO task five",
            "- TODO task one\n- secret key: 9942",
            "- TODO task one",
            "- TODO task one\n- secret key: 9942",
        ),
        ("S054 same word later", "- call Vera", "- call Ivo", "- call Ana", "- call Ivo\n- call Ana"),
        ("state on two devices", "- TODO x y", "- DOING x y", "- DONE x y", "- DOING x y\n- DONE x y"),
        ("stale with deleted block", "- a\n- gone soon", "- a", "- a\n- gone soon\n- x", "- a\n- x"),
        ("S054 pack pick peck", "- pack", "- pick", "- peck", "- pick\n- peck"),
        ("TODO WAITING DONE", "- TODO x", "- WAITING x", "- DONE x", "- WAITING x\n- DONE x"),
        (
            "Mon Fri Sun",
            "- on Monday we go",
            "- on Friday we go",
            "- on Sunday we go",
            "- on Friday we go\n- on Sunday we go",
        ),
        ("S102", "- draft", "- final", "- final (approved)", "- final (approved)"),
        ("empty bullet, saved", "- a\n- ", "- a\n- stones", "- a\n- benches", "- a\n- stones\n- benches"),
        (
            "S003 saved",
            "- DOING write report",
            "- DONE write report",
            "- CANCELED write report",
            "- DONE write report\n- CANCELED write report",
        ),
        (
            "S004 saved",
            "- ship v2\n\t- notes",
            "- ship v3\n\t- notes",
            "- ship v4\n\t- notes",
            "- ship v3\n\t- notes\n- ship v4",
        ),
        (
            "Q20, else saved at once",
            "- pack\n- z",
            "- pick\n- z\n- call Vera",
            "- peck\n- z\n- call Vera",
            "- pick\n- peck\n- z\n- call Vera",
        ),
        (
            "S002 saved",
            "- call Vera about the lease on Monday",
            "- call Vera about the lease on Tuesday",
            "- call Vera about the contract on Monday",
            "- call Vera about the contract on Tuesday",
        ),
        ("astra pick 1 peck 2", "- we pack 1", "- we pick 1", "- we peck 2", "- we pick 1\n- we peck 2"),
    ];
    all_right(&cases, true);
}

/// D7, D8: a stale copy and a line written again on purpose look alike.
#[test]
fn a_line_removed_here_and_written_again() {
    let mut tine = Device::of(1, "- bread\n- milk\n- z\n");
    tine.edit("- bread\n- z\n");
    tine.save();
    let again = "- bread\n- milk\n- z\n";
    tine.finds(again);
    assert_eq!((tine.save().as_str(), &tine.old[..]), ("- bread\n- z\n", &["milk".to_owned()][..]));
    tine.finds(again);
    assert_eq!((tine.save().as_str(), tine.old.len()), (again, 1));
}

#[test]
fn a_word_exchanged_here_and_set_back_there() {
    let mut tine = Device::of(1, "- TODO call\n- z\n");
    tine.edit("- DONE call\n- z\n");
    tine.save();
    tine.finds("- TODO call\n- z\n");
    assert_eq!((tine.save().as_str(), &tine.old[..]), ("- DONE call\n- z\n", &["TODO call".to_owned()][..]));
}

/// A word of ours in it that he had not seen does not bring a removed block back.
#[test]
fn a_block_removed_here_stays_away() {
    let mut tine = Device::of(1, "- bread\n- milk\n");
    tine.edit("- bread\n- milk and eggs\n");
    tine.save();
    tine.edit("- bread\n");
    tine.save();
    tine.finds("- bread\n- milk\n- tea\n");
    assert_eq!((tine.save().as_str(), &tine.old[..]), ("- bread\n- tea\n", &["milk".to_owned()][..]));
}

/// Several rounds: what we make of the page, what he writes, what the page is then. Each is saved.
fn goes(first: Option<&str>, rounds: &[(Option<&str>, Option<&str>, &str)]) {
    for is_new in [false, true] {
        let mut tine = first.map_or_else(|| Device::without_a_file(1), |first| Device::of(1, first));
        for (i, (mine, his, wanted)) in rounds.iter().enumerate() {
            mine.iter().for_each(|mine| tine.edit(mine));
            tine.save();
            if is_new && i + 1 == rounds.len() {
                tine.starts_again();
            }
            his.iter().for_each(|his| tine.finds(his));
            let after = if is_new { ", at the end after a restart" } else { "" };
            assert_eq!(tine.save(), *wanted, "round {}{after}, old {:?}", i + 1, tine.old);
        }
    }
}

#[test]
fn a_file_begun_by_both() {
    goes(None, &[(Some("- stones\n"), Some("- benches\n"), "- stones\n- benches\n")]);
}

/// What stands on the page as the other wording was put there by us, not by him (K4).
#[test]
fn the_other_wording_is_not_his_to_take_away() {
    let two = "- DONE write report\n- CANCELED write report\n";
    let more = "- DONE write report today\n- CANCELED write report\n- his\n";
    let his = "- CANCELED write report\n- his\n";
    let rounds = [
        (Some("- DONE write report\n"), Some("- CANCELED write report\n"), two),
        (Some("- DONE write report today\n- CANCELED write report\n"), Some(his), more),
    ];
    goes(Some("- DOING write report\n"), &rounds);
}

/// D7: with the second time all is over that was before.
#[test]
fn after_the_second_time() {
    let again = "- b1k b2k\n";
    let rounds = [
        (Some("- b1k bm3k\n"), Some(again), "- b1k bm3k\n"),
        (None, Some(again), again),
        (None, Some("- bt4k b2k\n"), "- bt4k b2k\n"),
    ];
    goes(Some(again), &rounds);
    let his = "- b\n- t4k\n";
    let more = "- b\n\t- t5k\n- t4k\n";
    let rounds = [(Some("- a\n"), Some(his), "- t4k\n"), (None, Some(his), his), (None, Some(more), more)];
    goes(Some("- b\n- a\n"), &rounds);
}

#[test]
fn after_the_second_time_of_a_split() {
    let his = "- b1k\n- b2k\n- b3k b4k\n";
    let rounds = [
        (Some("- b1k b2k\n- b3k\n- b4k\n"), Some(his), "- b1k\n- b2k\n- b3k\n- b4k\n"),
        (None, Some(his), his),
        (None, Some("- b1k\n- b2k\n"), "- b1k\n- b2k\n"),
    ];
    goes(Some("- b1k b2k\n- b3k b4k\n"), &rounds);
}

/// L1: he had read only what he had written.
#[test]
fn he_goes_on_with_his_own() {
    let rounds =
        [(Some("- m2k\n"), Some("- t3k\n"), "- m2k\n- t3k\n"), (None, Some("- t3k t4k\n"), "- m2k\n- t3k t4k\n")];
    goes(Some("- \n"), &rounds);
}

#[test]
fn what_both_wrote_alike_beside_more_of_ours() {
    goes(Some("- b1k b2k\n"), &[(Some("- bm4k b2k m3k\n"), Some("- bm4k b2k\n"), "- bm4k b2k m3k\n")]);
}

/// What is to be told, and what not (D6).
#[test]
fn only_what_stays_is_said_to_stay() {
    let start = "- start\n- check the mail\n- call Vera\n";
    for (first, mine, his) in [
        ("- start\n", start, "- start\n- check the mail\n- buy stamps\n"),
        ("- \n", "- stones\n", "- benches\n"),
        ("- a\n- z\n", "- a\n- new one\n- his\n- z\n", "- a\n- new one\n- z\n"),
    ] {
        let mut tine = Device::of(1, first);
        tine.edit(mine);
        tine.save();
        tine.finds(his);
        assert!(!tine.told.iter().any(|t| matches!(t, Told::Stayed { .. })), "{his:?} tells {:?}", tine.told);
    }
}

#[test]
fn a_split_of_ours_that_was_saved() {
    let his = "- alpha beta gamma delta epsilon\n";
    let wanted = "- alpha beta\n- gamma delta epsilon\n";
    goes(Some("- alpha beta gamma delta\n"), &[(Some("- alpha beta\n- gamma delta\n"), Some(his), wanted)]);
}

#[test]
fn a_join_of_ours_that_was_saved() {
    let mut tine = Device::of(1, "- a one\n- b two\n- z\n");
    tine.edit("- a one b two\n- z\n");
    tine.save();
    tine.finds("- a one\n- b two more\n- z\n");
    assert_eq!((tine.save().as_str(), tine.kept.len()), ("- a one b two more\n- z\n", 0), "{:?}", tine.kept);
}

/// Half a word is saved, and an old text comes: that he has "v2" does not show that he had read "v" (S018).
#[test]
fn half_a_word_saved() {
    let mut tine = Device::of(1, "- ship v2\n");
    let first = tine.page().blocks().next().unwrap().id;
    tine.retypes(first, "ship v");
    tine.save();
    tine.edit("- ship v3\n");
    tine.finds("- ship v2\n");
    assert_eq!(tine.save(), "- ship v3\n");
}

/// Found by chance (tests/promised.rs), each as it went: `me` changes the page, `he` writes, `is` the page then.
#[test]
fn found_by_chance() {
    let runs = [
        "file b1k|b2k|. me b1k_b2k|. he b1k|>t4k|b2k|. is b1k_b2k|>t4k|. me b1k_bm5k|>t4k|. save he b1k|>t4k|b2k|. is b1k_bm5k|>t4k|b2k|.",
        "file b1k|.|b2k|b3k_b4k_b5k he b1k|b2k|b4k_b5k me b1k|.|b4k_b5k save me b1k|.|b4k_b5 save me b1k|.|b4k_bm9k \
         he b1k_b2k has bm9k",
        "file b1k me b1k_m2k me b1_m2k save me bm3k_m2k he t4k_m2k is bm3k_m2k|t4k_m2k save he t4k_m2k is t4k_m2k",
        "file .|>.|b1k_b2k|. me b1k_b2k|. he .|>.|b1k_b2k|. save he .|>.|b1k_b2k|. me bm4k_b2k|. save restart \
         he .|>.|b1k_b2k|. is bm4k_b2k|.",
        "file .|b1k me ~ he .|t4k_b1k is t4k_b1k",
        "file a_b me a he a|b is a he a|c_b is a|c",
        "file a|b|c me a|b|D_c save me D_c|a|b save he D_c_e|a|b is D_c_e|a|b",
        "file a|b|c me ab|c save me x_ab_y|c he ab|c|d is x_ab_y|c|d",
        "file a_one|>b_two|c me c save he a_one|>b_two_his|c is a_one|>b_two_his|c",
        "file b1k|b2k_b3k me b1k me b1 save me bm5k he bt6k|b2k_b3k is bm5k|bt6k he bt6k is bm5k|bt6k",
    ];
    let mut wrong = String::new();
    for run in runs {
        let words: Vec<&str> = run.split_whitespace().collect();
        let mut tine = Device::of(1, &lines(words[1]));
        let mut i = 2;
        while i < words.len() {
            let what = words.get(i + 1).copied().unwrap_or_default();
            let is_right = match words[i] {
                "me" => {
                    tine.edit(&lines(what));
                    true
                }
                "he" => {
                    tine.finds(&lines(what));
                    true
                }
                "is" => tine.text() == lines(what),
                "has" => tine.text().contains(what),
                "once" => tine.text().matches(what).count() == 1,
                alone => {
                    if alone == "save" {
                        drop(tine.save())
                    } else {
                        tine.starts_again()
                    }
                    i += 1;
                    continue;
                }
            };
            if !is_right {
                let is = short(&tine.text());
                wrong.push_str(&format!("{run}\n   {} {what}, but it is {is}\n", words[i]));
            }
            i += 2;
        }
    }
    assert!(wrong.is_empty(), "\n{wrong}");
}

/// Ours, saved half typed, is the first wording also where he has joined the line it stands in to another.
#[test]
fn he_joins_the_line_that_has_our_wording() {
    let mut tine = Device::of(1, &lines("b1k|b2k b3k b4k|b5k"));
    tine.edit(&lines("b1k|b2k b3k b4k b5k"));
    tine.edit(&lines("b1k|b2k b3k b4k b5"));
    tine.save();
    tine.edit(&lines("b1k|b2k b3k b4k bm7k"));
    tine.finds(&lines("b1k b2k b3k b4k|bt8k"));
    assert_eq!(short(&tine.save()), "b1k b2k b3k b4k bm7k|bt8k");
}

/// He moves the property of a block to the one above; the block itself stays the one it was.
#[test]
fn he_moves_a_property_to_the_block_above() {
    let mut tine = Device::of(1, "- one\n  author:: agent\n");
    let mut text = "- one\n  author:: agent\n".to_owned();
    for word in ["two", "three"] {
        text += &format!("- {word}\n  author:: agent\n");
        tine.edit(&text);
        tine.save();
    }
    tine.edit(&(text + "- four\n  author:: agent\n"));
    tine.finds("- one\n  author:: agent\n- two\n  author:: agent\n  author:: agent\n- three\n");
    let wanted =
        "- one\n  author:: agent\n- two\n  author:: agent\n  author:: agent\n- three\n- four\n  author:: agent\n";
    assert_eq!(tine.save(), wanted);
    // what we typed is ours still
    tine.finds(&wanted.replace("- three\n", ""));
    assert_eq!(tine.kept, ["three"]);
}

/// What he writes in place of a word of a line that we have moved to another page is a line of its own here.
#[test]
fn he_changes_a_line_that_we_moved_to_another_page() {
    for (his, wanted) in
        [("one|pears two", "one|pears two"), ("one|apples pears", "one|apples pears"), ("one|pears", "one|pears")]
    {
        let mut tine = Device::of(1, &lines("one|apples two"));
        let block = tine.page().row()[2].id;
        tine.moves_to_another_page(block);
        tine.finds(&lines(his));
        assert_eq!(short(&tine.save()), wanted);
    }
}

/// What he had read is told by its number among all versions, also those in which there was no file.
#[test]
fn he_writes_before_a_file_goes_for_the_second_time() {
    let mut tine = Device::of(1, &lines("one|two"));
    tine.is_away_for_a_while();
    tine.finds(&lines("one|his"));
    tine.edit(&lines("one|his|mine"));
    tine.has_swapped_out_what_he_wrote();
    assert_eq!(short(&tine.save()), "one|his|mine");
}

/// We join two lines and type on; the file has got the join and only a blank of the word. He puts a line behind it.
#[test]
fn he_reads_a_joined_line_with_the_blank_of_the_next_word() {
    let cases = [
        (
            "s1z|>s2z|s3z",
            "s1zs2z|s3z",
            "_s1zs2z|s3z",
            "_p5z_s1zs2z_p6z|s3z",
            "_s1zs2z|s3z|e7z",
            "_p5z_s1zs2z_p6z|s3z|e7z",
        ),
        ("s1z|s2z|s3z", "s1zs2z|s3z", "s1zs2z_|s3z", "s1zs2z_p10z|s3z", "s1zs2z_|e11z|s3z", "s1zs2z_p10z|e11z|s3z"),
    ];
    for (base, joined, saved, then, his, wanted) in cases {
        let mut tine = Device::of(1, &lines(base));
        tine.edit(&lines(joined));
        tine.edit(&lines(saved));
        tine.save();
        tine.edit(&lines(then));
        tine.finds(&lines(his));
        assert_eq!(tine.save(), lines(wanted));
    }
}

/// We erase a blank while another program appends a line to the file it read.
#[test]
fn two_words_joined_here_are_one_when_he_appends() {
    let mut tine = Device::of(1, "- blue bird\n");
    tine.erases_blank(4);
    tine.finds("- blue bird\n- more\n");
    assert_eq!(tine.save(), "- bluebird\n- more\n");
}

/// Two versions differ in a blank only, that we have put into the middle of a word: he had read the one that has it.
#[test]
fn he_reads_a_word_that_a_blank_has_parted() {
    let mut tine = Device::of(1, &lines("s4z"));
    tine.edit(&lines("_q5zs4z"));
    tine.save();
    tine.finds(&lines("_q5zs4z|e7z"));
    tine.edit(&lines("_q5z_s4z|e7z"));
    tine.save();
    tine.finds(&lines("_q5z_s4z_e11z|e7z"));
    assert_eq!(tine.save(), lines("_q5z_s4z_e11z|e7z"));
}

/// He moves a line and writes a word before it, while all lines of the file are new ones of ours.
#[test]
fn he_moves_a_line_of_ours_and_writes_before_it() {
    let mut tine = Device::of(1, &lines("s1z"));
    for text in ["s1z|c6z", "s1z|c6z|c8z", "s1z|c6z|c8z|c9z", "s1z|c6z|c8z|c9z|c10z"] {
        tine.edit(&lines(text));
        tine.save();
    }
    tine.edit(&lines("s1z|c6z|c8z|c9z|c10z|c11z"));
    tine.finds(&lines("s1z|c6z|c9z|c8z|c10z"));
    assert_eq!(short(&tine.text()), "s1z|c6z|c9z|c8z|c10z|c11z");
    tine.finds(&lines("s1z|c6z|e12z c9z|c8z|c10z"));
    assert_eq!(short(&tine.text()), "s1z|c6z|e12z c9z|c8z|c10z|c11z");
}

/// The same in one go.
#[test]
fn he_moves_a_line_of_ours_and_writes_before_it_at_once() {
    let mut tine = Device::of(1, &lines("s1z"));
    tine.edit(&lines("s1z|c6z|c8z|c9z|c10z"));
    tine.save();
    tine.edit(&lines("s1z|c6z|c8z|c9z|c10z|c11z"));
    tine.finds(&lines("s1z|c6z|e12z c9z|c8z|c10z|e13z"));
    assert_eq!(short(&tine.text()), "s1z|c6z|e12z c9z|c8z|c10z|c11z|e13z");
}

/// What he takes away and writes elsewhere with a few words of it is not the same line: what we did to ours is not done to his.
#[test]
fn a_new_line_of_his_is_not_an_old_one_of_ours() {
    let all = [
        ("TODO bread|eggs|ham", "DONE bread|eggs|ham", "eggs|TODO milk|ham", "DONE bread|eggs|TODO milk|ham"),
        ("TODO bread|eggs|ham", "TODO bread|>rye|eggs|ham", "eggs|TODO milk|ham", "TODO bread|>rye|eggs|TODO milk|ham"),
        (
            "call Vera about bread|eggs|ham",
            "call Vera about rye bread|eggs|ham",
            "eggs|call Vera tomorrow|ham",
            "call Vera about rye bread|eggs|call Vera tomorrow|ham",
        ),
        (
            "Eva\n  tags:: shop|eggs|ham",
            "Eva|eggs|ham",
            "eggs|ham|Ivo\n  tags:: shop",
            "Eva|eggs|ham|Ivo\n  tags:: shop",
        ),
        (
            "Eva\n  tags:: shop|eggs|ham",
            "Eva\n  tags:: work|eggs|ham",
            "eggs|ham|Ivo\n  tags:: shop",
            "Eva\n  tags:: work|eggs|ham|Ivo\n  tags:: shop",
        ),
    ];
    for (base, ours, his, wanted) in all {
        let mut tine = Device::of(1, &lines(base));
        tine.edit(&lines(ours));
        tine.finds(&lines(his));
        assert_eq!(tine.text(), lines(wanted), "{ours}, {his}");
    }
}

/// He has put it elsewhere and written beside it, and something else into its place: so he had read it.
#[test]
fn a_line_put_elsewhere_does_not_come_back() {
    for his in ["one|bread|jam|buy milk", "one|bread|rye|jam|buy milk", "one|bread|jam|rye|buy milk"] {
        let mut tine = Device::of(1, &lines("one"));
        tine.edit(&lines("one|bread|milk|jam"));
        tine.save();
        tine.finds(&lines(his));
        assert_eq!(short(&tine.text()), his);
    }
}

/// He moves a line and changes no word: that is nearer than that he had read an older version and written a line of ours anew.
#[test]
fn lines_swapped_do_not_double() {
    let mut tine = Device::of(1, &lines("one|bread"));
    tine.edit(&lines("one|bread|milk"));
    tine.save();
    tine.finds(&lines("one|bread|jam"));
    assert_eq!(short(&tine.save()), "one|bread|milk|jam");
    tine.finds(&lines("one|milk|bread|jam"));
    assert_eq!(short(&tine.text()), "one|milk|bread|jam");
}

/// I erase the last word and press Enter there; he had read it and puts another in its place, with a blank before it.
#[test]
fn a_word_put_for_an_erased_one_stands_when_the_block_was_split_there() {
    for his in ["- buy  milks\n- \n", "- buy milks\n- \n", "- buy  bread\n- \n", "- buy milks\n"] {
        let mut tine = Device::of(1, "- buy\n");
        tine.finds("- buy milk\n");
        tine.edit("- buy \n");
        tine.splits_last("buy ".len());
        assert_eq!(tine.save(), "- buy \n- \n");
        tine.finds(his);
        let word = his.split_whitespace().nth(2).unwrap();
        assert_eq!(tine.text().matches(word).count(), 1, "{his:?} {:?}", tine.text());
    }
}

/// What we have moved here from another page he can only have from our file, though the text before is as near.
#[test]
fn he_has_read_what_came_from_another_page() {
    let mut tine = Device::of(1, &lines("s4z"));
    tine.finds(&lines("s4z e10z"));
    tine.moves_to_another_page(tine.page().row()[1].id);
    tine.save();
    tine.moves_here("s3z");
    tine.save();
    tine.finds(&lines("s3z e13z"));
    assert_eq!(short(&tine.text()), "s3z e13z");
}

/// The last block goes to another page, the empty file is saved, and the block comes back. He writes into the empty file.
#[test]
fn he_has_read_a_page_that_we_emptied() {
    let mut tine = Device::of(1, &lines("milk"));
    let milk = tine.page().row()[1].id;
    tine.moves_to_another_page(milk);
    tine.save();
    tine.moves_back(milk);
    tine.finds(&lines("tea"));
    assert_eq!(short(&tine.text()), "milk|tea");
}

/// It seems that he had read the first text and taken a word away; but it was his own last one.
#[test]
fn what_his_file_has_does_not_vanish_silently() {
    let mut tine = Device::of(1, &lines("b1k b2k"));
    tine.edit(&lines("b2k"));
    let block = tine.page().row()[1].id;
    tine.retypes(block, "b2");
    tine.save();
    tine.retypes(block, "bm4k");
    tine.finds(&lines("bt5k b2k"));
    assert_eq!(short(&tine.text()), "bm4k|bt5k b2k");
    tine.finds(&lines("b2k"));
    assert!(tine.text().contains("b2k") || tine.kept.concat().contains("b2k"), "{:?} {:?}", tine.text(), tine.kept);
}

/// Two devices whose files are exchanged, and nobody writes any more: the page doesn't grow. Each story: the first text, what
/// the phone makes of it, saving each, what the laptop does then, and what it makes of the page when it has taken that in.
#[test]
fn two_devices_come_to_rest() {
    let stories: [(&str, &[&str], &[&str], &str); 2] = [
        ("a b|c", &["a b|c y1k", "a b|c y1k|x", "a b|y1k"], &["a b|c x5k"], ""),
        ("a|c", &["a|c|>y2k"], &["a|c x1k", "a|c x1k|x3k"], "a|c x1k|>.|x3k"),
    ];
    let mut wrong = String::new();
    for (first, by_phone, by_laptop, then) in stories {
        let (mut phone, mut laptop) = (Device::of(1, &lines(first)), Device::of(2, &lines(first)));
        for text in by_phone {
            phone.edit(&lines(text));
            phone.save();
        }
        for text in by_laptop {
            laptop.edit(&lines(text));
            if by_laptop.len() > 1 {
                laptop.save();
            }
        }
        let mut file = phone.save();
        laptop.finds(&file);
        if !then.is_empty() {
            laptop.edit(&lines(then));
        }
        let mut went = vec![];
        for _ in 0..6 {
            file = laptop.save();
            phone.finds(&file);
            went.push(short(&file));
            file = phone.save();
            laptop.finds(&file);
            went.push(short(&file));
        }
        if went[8..].iter().any(|l| *l != went[8]) {
            wrong.push_str(&format!("{first}\n    {}\n", went.join("\n    ")));
        }
    }
    assert!(wrong.is_empty(), "\n{wrong}");
}

/// Lines are parted by `|`, one deeper by `>`, `_` is a blank, `.` an empty line; `~` no line at all.
fn lines(short: &str) -> String {
    let line = |l: &str| {
        let depth = l.len() - l.trim_start_matches('>').len();
        format!("{}- {}\n", "\t".repeat(depth), l[depth..].replace('_', " ").replace('.', ""))
    };
    short.split('|').filter(|l| *l != "~").map(line).collect()
}

fn short(text: &str) -> String {
    text.trim_end().replace('\n', "|").replace('\t', ">").replace("- ", "")
}

/// D7, T6: after a text that came twice he may still have an older one of ours, if his shows a word of it that was not there.
#[test]
fn an_older_copy_after_the_second_time() {
    let his = "- s1\n- s3\n\t- s2\n";
    let mut tine = Device::of(1, his);
    tine.edit(&format!("{his}- x9\n"));
    tine.save();
    tine.finds(his);
    tine.edit(&format!("{his}- c5\n- c6\n"));
    tine.save();
    tine.finds(his);
    tine.edit(&format!("{}- c7\n- c8\n", tine.text()));
    tine.save();
    tine.finds("- s1\n\t- s2\n- s3\n- x9\n- c5\n- c6\n");
    assert_eq!(tine.text(), "- s1\n\t- s2\n- s3\n- x9\n- c5\n- c6\n- c7\n- c8\n");
}

/// He has an older text of ours and moves a line in it, back and forth: what stood there then is not new.
#[test]
fn a_line_moved_in_an_older_text_doubles_nothing() {
    let mut tine = Device::of(1, "- s1z\n\t- s2z\n- s3z\n");
    let his = "- s1z\n- s3z\n\t- s2z\n";
    tine.finds(his);
    tine.edit(&format!("{his}- c5z\n- c6z\n"));
    tine.save();
    tine.finds("- s1z\n\t- s2z\n- s3z\n");
    tine.finds(his);
    tine.edit(&format!("{his}- c5z\n- c6z\n- c7z\n- c8z\n"));
    tine.save();
    tine.finds("- s1z\n\t- s2z\n- s3z\n- c5z\n- c6z\n");
    assert_eq!(tine.text(), "- s1z\n\t- s2z\n- s3z\n- c5z\n- c6z\n- c7z\n- c8z\n");
}

/// What he writes in a line never comes into a line that we have put below it meanwhile.
#[test]
fn his_words_do_not_go_into_a_property_of_ours() {
    let cases = [
        (
            "- a1\n\t- c1\n",
            "- a1\n  collapsed:: true\n\t- c1\n",
            "- a1 b2\n\t- c1\n",
            "- a1 b2\n  collapsed:: true\n\t- c1\n",
        ),
        ("- a1\n", "- a1 m3\n  size:: 5\n", "- a1 b2\n", "- a1 m3 b2\n  size:: 5\n"),
        ("- a1\n", "- a1\n  size:: 5\n", "- a1 b2\n  more\n", "- a1 b2\n  size:: 5\n  more\n"),
        ("- a1\n", "- a1 m3\n", "- a1\n  size:: 5\n", "- a1 m3\n  size:: 5\n"),
        ("- a1\n", "- a1\n  size:: 5\n", "- a1\n  cost:: 7\n", "- a1\n  size:: 5\n  cost:: 7\n"),
        ("- a1 d4\n", "- a1 d4\n  size:: 5\n", "- a1 e5\n", "- a1 e5\n  size:: 5\n"),
    ];
    for (before, ours, his, after) in cases {
        let mut tine = Device::of(1, before);
        tine.edit(ours);
        tine.finds(his);
        assert_eq!(tine.text(), after, "{ours:?} {his:?}");
        assert!(tine.kept.is_empty() && tine.old.is_empty());
    }
}

/// He has a line of ours whole, and beside it a word that stood there in the version he had read, before we changed it: that is
/// a word of his own, and takes nothing out of our line.
#[test]
fn he_writes_a_word_anew_that_we_had_changed() {
    let mut tine = Device::of(1, "- a1\n");
    tine.edit("- b2\n");
    tine.edit("- b2\n- m3\n");
    tine.finds("- h4 a1\n");
    assert_eq!(tine.text(), "- h4 b2\n- m3\n");
    tine.save();
    tine.finds("- h4 b2\n- a1\n");
    assert_eq!(tine.text(), "- h4 b2\n- m3\n- a1\n");

    let mut tine = Device::of(1, "- a1 b2\n");
    tine.edit("- a1 b2\n- m3\n");
    tine.edit("- a1 c5\n- m3\n");
    tine.save();
    tine.finds("- a1 c5\n- b2\n");
    assert_eq!(tine.text(), "- a1 c5\n- m3\n- b2\n");
}

/// Nor into one that we had put there and taken back, for Redo brings it again: the block was folded, and Undo.
#[test]
fn his_words_do_not_go_into_a_property_that_comes_again() {
    for is_saved in [false, true] {
        let mut tine = Device::of(1, "- a1\n\t- c1\n");
        tine.edit("- a1\n  collapsed:: true\n\t- c1\n");
        if is_saved {
            tine.save();
        }
        tine.edit("- a1\n\t- c1\n");
        if is_saved {
            tine.save();
        }
        tine.finds("- a1 b2\n\t- c1\n");
        assert_eq!(tine.text(), "- a1 b2\n\t- c1\n");
        tine.has_again_what_went();
        assert_eq!(tine.text(), "- a1 b2\n  collapsed:: true\n\t- c1\n", "saved: {is_saved}");
    }
}

/// A line break of ours that is gone parts nothing: what we typed behind it stands before his (R2).
#[test]
fn a_line_break_of_ours_that_went() {
    let mut tine = Device::of(1, "- a1\n");
    tine.edit("- a1\n  m3\n");
    tine.edit("- a1 m3\n");
    tine.finds("- a1 b2\n");
    assert_eq!(tine.text(), "- a1 m3 b2\n");
}

/// A page was deleted, another was called by its name for a while, and he wrote into the file that is left: the oldest text
/// of the file is of a page with another head.
#[test]
fn the_file_was_another_pages_before() {
    let mut stamps = Stamps::of(0); // the files'
    let mut row = |text: &str| read(text.as_bytes(), Kind::Markdown, &mut stamps).row;
    let (before, ours, new) = (row("- it\n"), row("- ours\n- and more\n"), row(""));
    let went = Page::of(PageId(Stamp::new(0, 7)), "a".into(), Kind::Markdown, ours.clone());
    let left = went.left_behind(PageId(Stamp::new(0, 0)), "a".into());
    let his = vec![left.head().clone(), row("- his own\n").remove(1)];
    let now = his.iter().chain(&left.row()[1..]).cloned().collect();
    let page = Page::of(left.id, "a".into(), "pages/a.md", now);
    let versions = [(&before, false), (&ours, true), (&his, false)];
    let versions = versions.map(|(row, ours)| Version { row: row.clone(), ours, age: Duration::from_secs(9) });
    let (read, before, young) = (None, None, Duration::from_secs(600));
    let taken = take_in(
        &Seen { page: &page, versions: &versions, new: &new, read, before, young, quiet: page::Quiet::USUAL },
        &mut Stamps::of(2),
    );
    let mut pages = Pages::default();
    pages.put(Arc::new(page.clone()));
    let after = apply(&pages, &taken.edit);
    assert!(after.get(page.id).unwrap().says_nothing(), "he has emptied it");
}

/// His text is ours less one line. He had read it, so nothing that he left standing comes a second time; the line stays once
/// if there are words of ours in it.
#[test]
fn he_takes_one_line_away() {
    let bread = "- start\n- bread\n";
    let stands_once = |tine: &mut Device, his: &str, wanted: &str| {
        tine.finds(his);
        assert_eq!(tine.save(), wanted);
        tine.finds(his);
        assert_eq!(tine.save(), his, "the second time he means it");
    };

    // written on since the save, and another one folded
    let mut tine = Device::of(1, bread);
    tine.edit("- start here\n- bread and mi\n- call Vera\n\t- today\n");
    tine.save();
    tine.edit("- start here\n- bread and milk\n- call Vera\n  collapsed:: true\n\t- today\n");
    let wanted = "- start here\n- bread and milk\n- call Vera\n  collapsed:: true\n\t- today\n";
    tine.finds("- start here\n- call Vera\n\t- today\n");
    assert_eq!(tine.save(), wanted);

    // moved here from another page, and two others joined
    let mut tine = Device::of(1, "- one\n- two\n- three\n");
    tine.moves_here("milk");
    let ids: Vec<_> = tine.page().blocks().map(|b| b.id).collect();
    tine.joins(ids[1], ids[2]);
    tine.save();
    stands_once(&mut tine, "- one\n- twothree\n", "- one\n- twothree\n- milk\n");

    // a line of his own, and another one that was joined with it and is parted again
    let mut tine = Device::of(1, "- two\n- three\n- mail\n");
    let ids: Vec<_> = tine.page().blocks().map(|b| b.id).collect();
    tine.joins(ids[1], ids[2]);
    tine.save();
    tine.edit("- \n- threemail\n");
    tine.save();
    tine.edit("- threemail\n");
    tine.splits_last(5);
    tine.save();
    tine.finds("- three\n");
    assert_eq!(tine.save(), "- three\n");

    // he had read the file before we wrote in it: what we have taken out of the line counts as well, and it stays
    let mut tine = Device::of(1, "- start\n- draft of intro\n- z\n");
    tine.edit("- start\n- draft intro\n- z\n- more\n");
    tine.save();
    tine.finds("- start\n- z\n");
    assert_eq!(tine.save(), "- start\n- draft intro\n- z\n- more\n");
}

/// A line of his was cut, and the file saved; then he adds one that looks like it, and the cut is taken back before that is
/// saved. He has taken nothing away, so both stand.
#[test]
fn he_adds_a_line_to_what_we_wrote_last() {
    let mut tine = Device::of(1, "- start\n- mail\n");
    let mail = tine.page().blocks().last().unwrap().id;
    tine.moves_to_another_page(mail);
    tine.save();
    tine.moves_back(mail);
    tine.finds("- start\n- mill\n");
    assert_eq!(tine.save(), "- mail\n- start\n- mill\n");
}

fn each_finds(tine: &mut Device, texts: &[(&str, &str)]) {
    for (his, wanted) in texts {
        tine.finds(his);
        assert_eq!(tine.save(), *wanted, "{his:?}");
    }
}

/// He changes the word before mine and joins the next line to it, all at once; when another parts them again, the blank before
/// my word stays. (A sign that is a word by itself: between others a blank would be put in again.)
#[test]
fn he_joins_a_line_to_one_in_which_he_has_changed_the_last_word() {
    let mut tine = Device::of(1, "- buy 字\n- ring Eva\n");
    tine.edit("- buy 字 today\n- ring Eva\n");
    tine.save();
    each_finds(
        &mut tine,
        &[
            ("- buy 新\n- ring Eva\n", "- buy 新 today\n- ring Eva\n"),
            ("- buy 字 ring Eva\n", "- buy 字 today ring Eva\n"),
            ("- buy 字\n- ring Eva\n- go\n", "- buy 字 today\n- ring Eva\n- go\n"),
        ],
    );
}

/// Three with old copies: two join lines, the third has them apart. The blank that goes is theirs, not the one before my word.
#[test]
fn a_line_joined_by_two_is_parted_by_a_third() {
    let mut tine = Device::of(1, "- 字\n- b\n- c\n");
    tine.edit("- 字\n- b\n- c z\n");
    tine.save();
    tine.edit("- 字\n- b y\n- c z\n");
    tine.save();
    each_finds(&mut tine, &[("- 字\n\t- b\n- c\n", "- 字\n\t- b y\n- c z\n")]);
    tine.edit("- 字 x\n\t- b y\n- c z\n");
    tine.save();
    each_finds(
        &mut tine,
        &[
            ("- 字\n- q\n- b\n- c\n", "- 字 x\n- q\n- b y\n- c z\n"),
            ("- 字\n- c\n", "- 字 x\n- b y\n- c z\n"),
            ("- 字\n- q\n- b c\n", "- 字 x\n- q\n- b y c z\n"),
            ("- 字 c\n", "- 字 x b y c z\n"),
            ("- 字\n- b\n- c\n- e\n", "- 字 x\n- b y\n- c z\n- e\n"),
        ],
    );
}

/// A word is half typed in the text before the first bullet, and he puts a bullet above it: it goes along whole.
#[test]
fn what_is_typed_in_the_head_goes_along_into_his_block() {
    for half in ["bi", "?'"] {
        let mut tine = Device::of(1, "blue\n\n- s3\n");
        tine.types_in_the_head(&format!(" {half}"));
        let saved = tine.save();
        tine.types_in_the_head("rd");
        tine.finds(&format!("- new\n{saved}"));
        assert_eq!(tine.save(), format!("- new\n  blue {half}rd\n- s3\n"));
    }
}

/// A line of another program is moved to another page and back, and that is not in the file yet when he takes another line of his
/// away: he had not read it there.
#[test]
fn a_line_that_is_back_stays_when_he_takes_another_away() {
    let mut tine = Device::of(1, "- s4\n");
    tine.finds("- s4\n- call\n- ring\n");
    let block = tine.page().blocks().last().unwrap().id;
    tine.moves_to_another_page(block);
    assert_eq!(tine.save(), "- s4\n- call\n");
    tine.moves_back(block);
    assert_eq!(tine.text(), "- ring\n- s4\n- call\n");
    tine.finds("- s4\n");
    assert_eq!(tine.save(), "- ring\n- s4\n", "told {:?} kept {:?} old {:?}", tine.told, tine.kept, tine.old);
}
