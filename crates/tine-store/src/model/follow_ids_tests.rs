//! Which keys a page changed outside keeps ([`page_parse::follow_ids`]).
use super::page_parse::follow_ids;
use super::*;

fn doc(text: &str) -> Document {
    tine_text::doc::parse(text)
}
fn flat(blocks: &[DocBlock], out: &mut Vec<(String, String, String)>) {
    for b in blocks {
        out.push((
            b.uuid.to_string(),
            b.raw().to_string(),
            format!("{:?}", shape(b)),
        ));
        flat(&b.children, out);
    }
}
fn shape(b: &DocBlock) -> Vec<String> {
    let mut all = vec![b.raw().to_string(), b.children.len().to_string()];
    b.children.iter().for_each(|c| all.extend(shape(c)));
    all
}
fn lines(d: &Document) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    flat(&d.roots, &mut out);
    out
}
fn keyed(text: &str) -> Document {
    let mut d = doc(text);
    assign_doc_runtime_ids(&mut d.roots, "pages/p.md");
    d
}
fn followed(was: &Document, text: &str) -> Document {
    let mut d = doc(text);
    follow_ids(&mut d, Some(was));
    assign_doc_runtime_ids(&mut d.roots, "pages/p.md");
    d
}
/// For each block of `now`, the line of `was` it is.
fn from(was: &str, now: &str) -> Vec<Option<usize>> {
    let was = keyed(was);
    let old = lines(&was);
    (lines(&followed(&was, now)).iter())
        .map(|(key, ..)| old.iter().position(|(k, ..)| k == key))
        .collect()
}

#[test]
fn a_block_proven_there_keeps_its_key_and_no_other_gets_it() {
    // A twin that went away or came: nobody knows which one is left.
    assert_eq!(
        from("- x\n- q\n- x\n", "- q\n- x\n- z\n"),
        [Some(1), None, None]
    );
    assert_eq!(
        from(
            "- x\n\t- a\n- x\n\t- b\n",
            "- x\n\t- new\n- x\n\t- a\n- x\n\t- b\n"
        ),
        [None, None, None, Some(1), None, Some(3)]
    );
    // Twins with other children, swapped.
    assert_eq!(
        from("- x\n\t- a\n- x\n\t- b\n", "- x\n\t- b\n- x\n\t- a\n"),
        [None, Some(3), None, Some(1)]
    );
    // Two parents, each with an equal child, change places; the same without children.
    assert_eq!(
        from("- P\n\t- x\n- Q\n\t- x\n", "- Q\n\t- x\n- P\n\t- x\n"),
        [Some(2), None, Some(0), None]
    );
    assert_eq!(
        from("- P\n- x\n- Q\n- x\n", "- Q\n- x\n- P\n- x\n"),
        [Some(2), None, Some(0), None]
    );
    // Equal lines above and below what changed.
    assert_eq!(
        from("- x\n- a\n- b\n- x\n", "- x\n- b\n- new\n- a\n- x\n"),
        [Some(0), Some(2), None, Some(1), Some(3)]
    );
    // Two empty bullets, a line above them.
    assert_eq!(
        from("- a\n-\n-\n", "- a2\n- n\n-\n-\n"),
        [None, None, Some(1), Some(2)]
    );
    // Two neighbours rewritten at once: nothing proves which is which.
    assert_eq!(
        from("- a\n- b\n- c\n", "- a2\n- b2\n- c\n"),
        [None, None, Some(2)]
    );
    // One block rewritten in its place: it or another, so its key goes; twins beside it stay.
    assert_eq!(
        from("- x\n- a\n- x\n", "- x\n- b\n- x\n"),
        [Some(0), None, Some(2)]
    );
    // Another block's id in the same place.
    assert_eq!(
        from(
            "- a\n  id:: 6a3b0c1e-1111-4111-8111-111111111111\n- c\n",
            "- a\n  id:: 6a3b0c1e-1111-4111-8111-222222222222\n- c\n"
        ),
        [None, Some(1)]
    );
}

#[test]
fn random_outside_changes_never_move_a_key_to_another_text() {
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut roll = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    for _ in 0..20_000 {
        let mut page = |max: usize| {
            let (mut text, mut depth) = (String::new(), 0);
            for _ in 0..1 + roll(max) {
                let raw = ["", "x", "x", "y", "z", "w"][roll(6)];
                text += &format!("{}- {raw}\n", "\t".repeat(depth));
                depth = roll(depth + 2).min(3);
            }
            text
        };
        let (one, two) = (page(6), page(6));
        let was = keyed(&one);
        let now = followed(&was, &two);
        let (old, new) = (lines(&was), lines(&now));
        assert_eq!(
            new.iter().map(|l| &l.0).collect::<HashSet<_>>().len(),
            new.len(),
            "{one}\n{two}"
        );
        let moved = |l: &&(String, String, String)| old.iter().any(|o| o.0 == l.0 && o.1 != l.1);
        assert_eq!(new.iter().filter(moved).count(), 0, "{one}\n{two}");
        let in_place =
            old.len() == new.len() && old.iter().zip(&new).filter(|(a, b)| a.1 != b.1).count() == 1;
        for l in &new {
            let Some(o) = old.iter().find(|o| o.0 == l.0) else {
                continue;
            };
            let twins = old.iter().filter(|x| x.1 == l.1).count();
            assert!(
                in_place || twins < 2 || o.2 == l.2,
                "a twin with other children\n{one}\n{two}"
            );
        }
    }
}

/// A whole build of the index keys a text as a first load; a block another one took its text from has that very key.
#[test]
fn a_rebuilt_index_gives_no_key_to_two_blocks() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pages/P.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "- p\n- q\n- p2\n").unwrap();
    let graph = Graph::open(dir.path());
    let read = || graph.with_pages(|pages| pages.iter().next().unwrap().1.as_ref().clone());
    let mut doc = read();
    // Typed in Tine: `p` becomes `q`, `q` becomes `z`.
    doc.roots[0].set_raw("q");
    doc.roots[1].set_raw("z");
    let ours = b"- q\n- z\n- p2\n";
    std::fs::write(&path, ours).unwrap();
    graph.transaction_publish_page(&path, Some(ours), Some(&doc), false);
    graph.invalidate_cache();
    std::fs::write(&path, "- p\n- q\n- p2\n").unwrap();
    let (was, now) = (lines(&doc), lines(&read()));
    let from: Vec<_> = now
        .iter()
        .map(|(key, ..)| was.iter().position(|(k, ..)| k == key))
        .collect();
    assert_eq!(from, [None, Some(0), Some(2)]);
    assert_eq!(now.iter().map(|l| &l.0).collect::<HashSet<_>>().len(), 3);
}

/// `--ignored --nocapture`: what the keys of a page of 10,000 blocks cost.
#[test]
#[ignore]
fn cost_of_ten_thousand_blocks() {
    let page = |top: &str| {
        let mut text = String::from(top);
        for i in 0..2_500 {
            text += &format!("- block {i} with some words\n\t- child {i} [[a]]\n\t- same\n\t-\n");
        }
        text
    };
    let (one, two) = (page(""), page("- new\n"));
    let ms = |f: &mut dyn FnMut()| {
        let mut all: Vec<_> = (0..9)
            .map(|_| {
                let t = std::time::Instant::now();
                f();
                t.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        all.sort_by(f64::total_cmp);
        all[4]
    };
    let was = keyed(&one);
    println!("parse            {:.2} ms", ms(&mut || drop(doc(&two))));
    let fresh = doc(&two);
    println!("clone            {:.2} ms", ms(&mut || drop(fresh.clone())));
    println!(
        "clone+keys       {:.2} ms",
        ms(&mut || {
            let mut d = fresh.clone();
            assign_doc_runtime_ids(&mut d.roots, "pages/p.md");
        })
    );
    println!(
        "clone+keep_ids   {:.2} ms",
        ms(&mut || {
            let mut d = fresh.clone();
            page_parse::keep_ids(&mut d, Some(&was));
        })
    );
    println!(
        "clone+follow_ids {:.2} ms",
        ms(&mut || {
            let mut d = fresh.clone();
            follow_ids(&mut d, Some(&was));
        })
    );
    let kept = lines(&followed(&was, &two))
        .iter()
        .filter(|l| lines(&was).len() > 0 && was_has(&was, &l.0))
        .count();
    println!("kept {kept} of 10000");
}
fn was_has(was: &Document, key: &str) -> bool {
    thread_local!(static K: std::cell::RefCell<HashSet<String>> = Default::default());
    K.with(|k| {
        let mut k = k.borrow_mut();
        if k.is_empty() {
            k.extend(lines(was).into_iter().map(|l| l.0));
        }
        k.contains(key)
    })
}
