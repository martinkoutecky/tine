//! A block keeps its key when its page changes outside, and a key never names another block:
//! what the host mails to the window, and what a later read of the page answers.
use super::*;
use tine_index::model::BlockDto;

fn flat(blocks: &[BlockDto], out: &mut Vec<(String, String)>) {
    for b in blocks {
        out.push((b.raw.replace('\n', "|"), b.id.clone()));
        flat(&b.children, out);
    }
}
fn keys(dto: &PageDto) -> Vec<(String, String)> {
    let mut out = Vec::new();
    flat(&dto.blocks, &mut out);
    out
}
/// `after` arrives from outside; each of its blocks is the block of `before` at the given line, or a new one.
fn follows(name: &str, before: &str, after: &str, was: &[Option<usize>]) {
    let rel = "pages/p.md";
    let live = Live::new(&[(rel, before)]);
    let (_key, opened) = live.open(rel);
    let MailText::Page { dto } = &opened.text else {
        panic!()
    };
    let old = keys(dto);
    let mail = live.adopt_externally(rel, after);
    let MailText::Page { dto } = &mail.text else {
        panic!("{name}: {:?}", mail.text)
    };
    let now = keys(dto);
    assert_eq!(now.len(), was.len(), "{name}");
    for ((text, key), was) in now.iter().zip(was) {
        let from = old.iter().position(|(_, k)| k == key);
        assert_eq!(from, *was, "{name}: {text:?}");
    }
    let read = live.store.page(&PageId::from(rel)).unwrap().doc;
    assert_eq!(
        keys(&read),
        now,
        "{name}: a read answers the keys of the mail"
    );
    live.host.stop();
}

#[test]
fn a_block_keeps_its_key_in_the_mail_of_an_outside_change() {
    let id = "6a3b0c1e-1111-4111-8111-111111111111";
    let up = id.to_uppercase();
    follows(
        "insert at top",
        "- a\n- b\n- c\n",
        "- new\n- a\n- b\n- c\n",
        &[None, Some(0), Some(1), Some(2)],
    );
    follows(
        "delete first",
        "- a\n- b\n- c\n",
        "- b\n- c\n",
        &[Some(1), Some(2)],
    );
    follows(
        "a block with id::, moved and edited",
        &format!("- a\n- b\n  id:: {id}\n- c\n"),
        &format!("- new\n- c\n- a\n- b2\n  id:: {up}\n"),
        &[None, Some(2), Some(0), Some(1)],
    );
    follows(
        "one block edited in its place",
        "- a\n- b\n- c\n",
        "- a\n- DONE b\n- c\n",
        &[Some(0), Some(1), Some(2)],
    );
    follows(
        "the caret's empty bullet, a line elsewhere",
        "- a\n-\n",
        "- new\n- a\n-\n",
        &[None, Some(0), Some(1)],
    );
    follows(
        "only line endings",
        "- a\n- b\n",
        "- a\r\n- b\r\n",
        &[Some(0), Some(1)],
    );
}

fn page_dto(page: &MailPage) -> PageDto {
    match &page.text {
        MailText::Page { dto } => (**dto).clone(),
        other => panic!("{other:?}"),
    }
}

/// A block goes to another page and the text its page first had comes back from outside, twice: every block of the
/// graph has its own key.
#[test]
fn a_block_that_left_its_page_never_shares_its_key_with_one_that_comes_back() {
    let (p, first) = ("pages/p.md", "- a\n- b\n- c\n");
    let live = Live::new(&[(p, first), ("pages/q.md", "- q\n"), ("pages/r.md", "- r\n")]);
    let (key, opened) = live.open(p);
    let (mut page, mut version) = (page_dto(&opened), opened.version);
    let mut left = Vec::new();
    for to in ["pages/q.md", "pages/r.md"] {
        let (to_key, target) = live.open(to);
        let mut target_page = page_dto(&target);
        let b = page.blocks.remove(1);
        assert_eq!(b.raw, "b");
        left.push(b.id.clone());
        target_page.blocks.push(b);
        for (key, dto, version) in [
            (&to_key, &target_page, target.version),
            (&key, &page, version),
        ] {
            let id = live.id();
            live.host
                .submit(
                    live.host.session(),
                    id,
                    key,
                    dto,
                    version,
                    None,
                    &[EditKind::MoveBlocks],
                )
                .unwrap();
            live.answer(key, id);
        }
        live.until_disk(p, "- a\n- c\n");
        live.until_indexed(p, "- a\n- c\n");
        let back = live.adopt_externally(p, first);
        (page, version) = (page_dto(&back), back.version);
        let mut all: Vec<String> = keys(&page).into_iter().map(|(_, key)| key).collect();
        all.extend(left.iter().cloned());
        let distinct: std::collections::HashSet<_> = all.iter().collect();
        assert_eq!(distinct.len(), all.len(), "{to}: {all:?}");
        assert_eq!(
            keys(&live.store.page(&PageId::from(p)).unwrap().doc),
            keys(&page)
        );
    }
    live.host.stop();
}

/// Open and outside reload of a page of 10,000 blocks: medians, and the peak memory of the process.
#[test]
#[ignore]
fn cost_open_and_reload() {
    let text = |top: &str| {
        let mut text = String::from(top);
        for i in 0..2_500 {
            text += &format!("- block {i} with some words\n\t- child {i} [[a]]\n\t- same\n\t-\n");
        }
        text
    };
    let rel = "pages/p.md";
    let (mut opens, mut reloads) = (Vec::new(), Vec::new());
    for _ in 0..5 {
        let live = Live::new(&[(rel, &text(""))]);
        let t = Instant::now();
        live.open(rel);
        opens.push(t.elapsed().as_secs_f64() * 1e3);
        for n in 0..4 {
            let next = text(&format!("- new {n}\n"));
            let t = Instant::now();
            live.adopt_externally(rel, &next);
            reloads.push(t.elapsed().as_secs_f64() * 1e3);
        }
        live.host.stop();
    }
    opens.sort_by(f64::total_cmp);
    reloads.sort_by(f64::total_cmp);
    let peak = std::fs::read_to_string("/proc/self/status").unwrap();
    let peak = peak.lines().find(|l| l.starts_with("VmHWM")).unwrap();
    println!(
        "COST open {:.1} ms (min {:.1}) reload {:.1} ms (min {:.1}) {peak}",
        opens[2], opens[0], reloads[10], reloads[0]
    );
}
