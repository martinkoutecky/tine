use super::small::*;
use acts::*;

const S: &str = "SCHEDULED: <2026-07-07 Tue>";
const D: &str = "DEADLINE: <2026-07-09 Thu>";

#[test]
fn rewriting_keeps_what_stays_the_same() {
    let mut g = Graph::of(&with_ids("- the old words\n  id:: A\n  more\n"));
    let at = g.spot("the old words|");
    g.does(What::Rewrite(Rewrite {
        page: PAGE,
        block: at.block,
        text: "all the new words\nmore".into(),
        author: None,
    }));
    assert_eq!(g.text(), with_ids("- all the new words\n  id:: A\n  more\n"));
    g.does(What::Type(Type { spot: at, text: "!".into(), instead_of: None }));
    assert_eq!(g.text(), with_ids("- all the new words!\n  id:: A\n  more\n"));
    g.does(What::Rewrite(Rewrite { page: PAGE, block: at.block, text: "a\n- child".into(), author: None }));
    assert_eq!(g.text(), with_ids("- a\n  id:: A\n\t- child\n"));
}

#[test]
fn rewriting_keeps_what_the_new_text_does_not_name() {
    let record = "  :LOGBOOK:\n  CLOCK: [2026-12-10 Thu 14:00:00]\n  :END:\n";
    let cases = [
        (format!("- DOING a\n  status:: open\n{record}"), "DOING b", format!("- DOING b\n  status:: open\n{record}")),
        ("- a\n  status:: open\n  cost:: 1\n".into(), "a\nstatus:: done", "- a\n  status:: done\n  cost:: 1\n".into()),
        ("- a\n  status:: open\n  cost:: 1\n".into(), "b\ncost:: 2", "- b\n  status:: open\n  cost:: 2\n".into()),
        ("- a\n  p:: 1\n".into(), "b\nmore", "- b\n  p:: 1\n  more\n".into()),
        ("- a\n  p:: 1\n".into(), "```\ncode\n```", "- p:: 1\n  ```\n  code\n  ```\n".into()),
        ("- p:: 1\n  q:: 2\n  > more\n".into(), "```\ncode\n```", "- p:: 1\n  q:: 2\n  ```\n  code\n  ```\n".into()),
        ("-\n  p:: 1\n  more\n".into(), "> a", "- p:: 1\n  > a\n".into()),
        ("- p:: 1\n\t- c\n".into(), "a", "- a\n  p:: 1\n\t- c\n".into()),
        (format!("- TODO a\n  {S}\n  {D}\n"), "ship it", format!("- ship it\n  {S}\n  {D}\n")),
        (
            format!("- TODO a\n  {S}\n  {D}\n"),
            "b\nDEADLINE: <2026-08-01 Sat>",
            format!("- b\n  {S}\n  DEADLINE: <2026-08-01 Sat>\n"),
        ),
        (format!("- a\n  {S} {D} call\n"), "b\nmore", format!("- b\n  {S} {D}\n  more\n")),
        (
            format!("- a\n  {S} {D}\n"),
            "b\nmore\nSCHEDULED: <2026-08-01 Sat>",
            format!("- b\n  SCHEDULED: <2026-08-01 Sat>\n  more\n  {D}\n"),
        ),
        (format!("- a\n  {S}\n"), "```\ncode\n```", format!("-\n  {S}\n  ```\n  code\n  ```\n")),
        (
            "- DONE a\n  CLOSED: [2026-07-07 Tue 14:00]\n".into(),
            "DONE b",
            "- DONE b\n  CLOSED: [2026-07-07 Tue 14:00]\n".into(),
        ),
        (
            format!("- a\n{record}  b\n{}", record.replace("14:00", "15:00")),
            "c",
            format!("- c\n{record}{}", record.replace("14:00", "15:00")),
        ),
    ];
    for (before, new, after) in cases {
        let mut g = Graph::of(&before);
        let block = g.pages.get(PAGE).unwrap().blocks().next().unwrap().id;
        g.does(What::Rewrite(Rewrite { page: PAGE, block, text: new.into(), author: None }));
        assert_eq!(g.text(), after, "{before:?} gets {new:?}");
    }
}
