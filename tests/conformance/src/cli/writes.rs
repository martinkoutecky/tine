//! Chapter 16, the writing side: what is kept, what is refused, runs in Git, export.

use std::path::Path;
use std::process::Command;

use serde_json::Value;

use super::commands::{kind, shape, ID};
use super::harness::{block, handle, Graph, How, Tine};
use crate::dates;
use crate::report::{same, Check, Fail, Report};
use crate::system::set_mode;

const CONFIG: (&str, &str) = ("logseq/config.edn", "{:file/name-format :triple-lowbar}\n");

fn page<'a>(tine: &'a Tine, content: &str) -> Graph<'a> {
    tine.graph(&[CONFIG, ("pages/P.md", content)])
}

/// The page `pages/P.md` after `args`, which must succeed.
fn after(g: &Graph, args: &[&str], wanted: &str) -> Check {
    let o = g.ok(args)?;
    g.file_is("pages/P.md", Some(wanted.as_bytes())).map_err(|e| match e {
        Fail::Wrong(s) => o.wrong(s),
        skip => skip,
    })
}

/// Reads the name of block `at`, changes the file behind the program's back, then edits the block by that name.
fn edit_after(tine: &Tine, before: &str, at: &str, changed: &str, result: Result<&str, &str>) -> Check {
    let g = page(tine, before);
    let h = handle(&g, "P", at)?;
    g.write("pages/P.md", changed.as_bytes());
    match result {
        Ok(wanted) => after(&g, &["edit", &h, "NEW"], wanted),
        Err(start) => g.refused(&["edit", &h, "NEW"], 6, start).map(|_| ()),
    }
}

fn read(g: &Graph, path: &str) -> String {
    String::from_utf8_lossy(&g.read(path).unwrap_or_default()).into_owned()
}

fn git(dir: &Path, args: &[&str]) -> Result<String, Fail> {
    let o = Command::new("git")
        .current_dir(dir)
        .args(["-c", "user.name=Tester", "-c", "user.email=tester@example.org", "-c", "init.defaultBranch=main"])
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .map_err(|e| Fail::Skip(format!("git cannot be run: {e}")))?;
    if !o.status.success() {
        return Err(format!("git {args:?}: {}", String::from_utf8_lossy(&o.stderr)).into());
    }
    Ok(String::from_utf8_lossy(&o.stdout).into_owned())
}

fn repository(tine: &Tine) -> Result<(Graph<'_>, String), Fail> {
    let g = page(tine, "- mine\n");
    g.write("other.txt", b"other\n");
    git(&g.path, &["init", "-q"])?;
    git(&g.path, &["add", "-A"])?;
    git(&g.path, &["commit", "-q", "-m", "start"])?;
    let v = g.json(&["run", "begin"])?;
    kind(&v, "run", "run:s branch:?")?;
    let run = v["run"].as_str().unwrap().to_string();
    Ok((g, run))
}

pub fn run(tine: &Tine, report: &mut Report) {
    report.case("cli/write/json-written", || {
        let g = page(tine, "- a\n");
        let v = g.json(&["add", "- b\n- c", "--page", "P"])?;
        kind(&v, "written", "page:s name:s rev:s blocks:a more:?")?;
        same("blocks written", 2, v["blocks"].as_array().unwrap().len())?;
        let next = v["blocks"][0].as_str().ok_or("block names are text")?;
        // The name a write hands back serves the next command.
        after(&g, &["edit", next, "B"], "- a\n- B\n  tine.author:: agent\n- c\n  tine.author:: agent\n")
    });

    report.case("cli/write/readable-written", || {
        let g = page(tine, "- a\n");
        let o = g.ok(&["add", "- b\n- c", "--page", "P"])?;
        let lines: Vec<&str> = o.stdout.lines().collect();
        if lines.len() != 3
            || !lines[0].starts_with("written P rev ")
            || !lines[1..].iter().all(|l| l.contains('~') || l.contains('-'))
        {
            return Err(o.wrong("wanted `written NAME rev REV` and one block name per line"));
        }
        Ok(())
    });

    report.case("cli/write/new-page-with-header", || {
        let g = page(tine, "- a\n");
        g.ok(&["add", "tags:: x\n\n- first", "--page", "New"])?;
        same("file", "tags:: x\n\n- first\n  tine.author:: agent\n", &read(&g, "pages/New.md"))
    });

    report.case("cli/write/today-is-made", || {
        let g = page(tine, "- a\n");
        let day = dates::today();
        g.ok(&["add", "x", "--journal", "--no-author"])?;
        if day != dates::today() {
            return Err(Fail::Skip("midnight passed".into()));
        }
        same("today's file", "- x\n", &read(&g, &format!("journals/{}.md", dates::iso(day, '_'))))
    });

    report.case("cli/write/offset-day", || {
        let g = page(tine, "- a\n");
        let day = dates::today() - 7;
        g.ok(&["add", "x", "--journal=-7d", "--no-author"])?;
        if day != dates::today() - 7 {
            return Err(Fail::Skip("midnight passed".into()));
        }
        same("the file of seven days ago", "- x\n", &read(&g, &format!("journals/{}.md", dates::iso(day, '_'))))
    });

    report.case("cli/write/author-from-environment", || {
        let g = page(tine, "- a\n");
        let env = [("TINE_AUTHOR", "codex")];
        g.run_how(&["add", "b", "--page", "P"], How { env: &env, ..How::default() }).exit(0)?;
        same("after add", "- a\n- b\n  tine.author:: codex\n", &read(&g, "pages/P.md"))?;
        // It does not sign over a block on `edit`.
        let h = handle(&g, "P", "1")?;
        g.run_how(&["edit", &h, "A"], How { env: &env, ..How::default() }).exit(0)?;
        same("after edit", "- A\n- b\n  tine.author:: codex\n", &read(&g, "pages/P.md"))
    });

    report.case("cli/write/edit-keeps-properties-time-record-and-children", || {
        let g = page(
            tine,
            "- DOING a\n  status:: open\n  :LOGBOOK:\n  CLOCK: [2026-12-10 Thu 14:00:00]\n  :END:\n\t- child\n",
        );
        let h = handle(&g, "P", "1")?;
        after(
            &g,
            &["edit", &h, "DOING b"],
            "- DOING b\n  status:: open\n  :LOGBOOK:\n  CLOCK: [2026-12-10 Thu 14:00:00]\n  :END:\n\t- child\n",
        )
    });

    report.case("cli/write/edit-replaces-a-named-property", || {
        let g = page(tine, "- a\n  status:: open\n  cost:: 1\n");
        let h = handle(&g, "P", "1")?;
        after(&g, &["edit", &h, "a\nstatus:: done"], "- a\n  status:: done\n  cost:: 1\n")
    });

    report.case("cli/write/position-with-revision", || {
        let g = page(tine, "- a\n- b\n");
        let rev = g.json(&["page", "show", "P"])?["rev"].as_str().ok_or("no rev")?.to_string();
        after(&g, &["edit", "P/2", "B", "--rev", &rev], "- a\n- B\n")
    });

    report.case("cli/write/only-if-page-as-read", || {
        let g = page(tine, "- a\n- b\n");
        let rev = g.json(&["page", "show", "P"])?["rev"].as_str().ok_or("no rev")?.to_string();
        let h = handle(&g, "P", "2")?;
        g.write("pages/P.md", b"- A\n- b\n");
        g.refused(&["edit", &h, "B", "--rev", &rev], 6, "tine: stale:").map(|_| ())
    });

    report.case("cli/write/refusal-hands-back-the-name", || {
        let g = page(tine, "- a\n- b\n");
        let o = g.run(&["--json", "edit", "P/2", "B"]).exit(6)?;
        let v = o.json()?;
        same("reason", "revision-required", v["error"]["detail"]["reason"].as_str().unwrap_or("?"))?;
        let name = v["error"]["detail"]["handle"].as_str().ok_or_else(|| o.wrong("detail.handle is missing"))?;
        after(&g, &["edit", name, "B"], "- a\n- B\n")
    });

    report.case("cli/write/found-after-blocks-added-above", || {
        edit_after(tine, "- a\n- b\n", "2", "- top\n- a\n- b\n", Ok("- top\n- a\n- NEW\n"))
    });
    report.case("cli/write/found-after-folding", || {
        edit_after(
            tine,
            "- a\n\t- c\n",
            "1",
            "- a\n  collapsed:: true\n\t- c\n",
            Ok("- NEW\n  collapsed:: true\n\t- c\n"),
        )
    });
    report.case("cli/write/found-after-gaining-an-id", || {
        let changed = format!("- a\n  id:: {ID}\n- b\n");
        let wanted = format!("- NEW\n  id:: {ID}\n- b\n");
        edit_after(tine, "- a\n- b\n", "1", &changed, Ok(&wanted))
    });
    report.case("cli/write/words-changed", || {
        edit_after(tine, "- a\n- b\n", "2", "- a\n- b more\n", Err("tine: stale:"))
    });

    for (name, args, reason) in [
        ("unclosed-fence", vec!["add", "```\nopen", "--page", "P"], "tine: refused:does-not-round-trip:"),
        ("page-title-renames", vec!["prop", "set", "--page", "P", "title", "Other"], "tine: refused:renames-page:"),
    ] {
        report.case(format!("cli/refused/{name}"), || {
            let g = page(tine, "- a\n- b\n");
            g.refused(&args, 6, reason).map(|_| ())
        });
    }

    report.case("cli/refused/block-becomes-page-properties", || {
        let g = page(tine, "- a\n- b\n");
        let h = handle(&g, "P", "1")?;
        let before = g.tree();
        let o = g.run(&["edit", &h, "title:: x"]).exit(6)?;
        let reasons = ["page-properties", "does-not-round-trip", "renames-page"];
        if !reasons.iter().any(|r| o.stderr.starts_with(&format!("tine: refused:{r}:"))) {
            return Err(o.wrong(format!("wanted one of the reasons {reasons:?}")));
        }
        g.only_changed(&before, &[]).map_err(|e| o.wrong(e))
    });

    report.case("cli/refused/graph-read-only", || {
        let g = tine.graph(&[
            ("logseq/config.edn", "{:file/name-format :triple-lowbar\n :hidden [\"/x"),
            ("pages/P.md", "- a\n"),
        ]);
        g.ok(&["page", "show", "P"])?;
        g.refused(&["add", "x", "--page", "P"], 6, "tine: refused:read-only:").map(|_| ())
    });

    report.case("cli/refused/run-without-git", || {
        let g = page(tine, "- a\n");
        g.refused(&["run", "begin"], 6, "tine: refused:git:").map(|_| ())
    });

    report.case("cli/exit/write-cannot-be-made-safe", || {
        let g = page(tine, "- a\n");
        let dir = g.path.join("pages");
        set_mode(&dir, 0o555).unwrap();
        if std::fs::write(dir.join("probe"), b"").is_ok() {
            return Err(Fail::Skip("this user may write to a folder without write permission".into()));
        }
        set_mode(dir.join("P.md"), 0o444).unwrap();
        let before = g.tree();
        let o = g.run(&["add", "x", "--page", "P"]).exit(7)?;
        set_mode(&dir, 0o755).unwrap();
        g.only_changed(&before, &[]).map_err(|e| o.wrong(e))
    });

    report.case("cli/exit/two-pages-one-id", || {
        let g = tine.graph(&[
            CONFIG,
            ("pages/A.md", &format!("- a\n  id:: {ID}\n")),
            ("pages/B.md", &format!("- b\n  id:: {ID}\n")),
        ]);
        // Which block a doubly held id means is not said; writing must not guess.
        let o = g.run(&["edit", ID, "x", "--overwrite"]);
        if ![3, 6].contains(&o.code) {
            return Err(o.wrong("two blocks have this id: wanted exit 3 (ambiguous) or 6"));
        }
        same("A", &format!("- a\n  id:: {ID}\n"), &read(&g, "pages/A.md"))?;
        same("B", &format!("- b\n  id:: {ID}\n"), &read(&g, "pages/B.md"))
    });

    report.case("cli/write/delete-unreferenced-needs-no-yes", || {
        let g = page(tine, "- a\n- gone\n\t- and its child\n");
        let h = handle(&g, "P", "2")?;
        let v = g.json(&["delete", &h])?;
        kind(&v, "deleted", "page:s name:s rev:s broken_refs:a removed_text:s format:s")?;
        let removed = v["removed_text"].as_str().unwrap();
        if !removed.contains("gone") || !removed.contains("and its child") {
            return Err(format!("the reply should carry what was removed: {v}").into());
        }
        same("file", "- a\n", &read(&g, "pages/P.md"))
    });

    for (name, before, now) in [
        ("child", "- parent\n", "- parent\n\t- unseen\n"),
        ("changed-child", "- parent\n\t- seen\n", "- parent\n\t- other words\n"),
        (
            "blanks-in-code",
            "- ```python\n  if ok:\n      go()\n      done()\n  ```\n",
            "- ```python\n  if ok:\n      go()\n  done()\n  ```\n",
        ),
        (
            "time-record",
            "- DOING task\n",
            "- DOING task\n  :LOGBOOK:\n  CLOCK: [2026-07-07 Tue 14:30:05]--[2026-07-07 Tue 15:30:05] =>  01:00:00\n  :END:\n",
        ),
    ] {
        report.case(format!("cli/write/delete-takes-nothing-unseen-{name}"), || {
            let g = page(tine, before);
            let h = handle(&g, "P", "1")?;
            g.write("pages/P.md", now.as_bytes());
            g.ok(&["serve", &g.path.to_string_lossy(), "--stop"])?; // the next command reads the file anew
            g.refused(&["delete", &h], 6, "tine: stale:")?;
            same("file", now, &read(&g, "pages/P.md"))
        });
    }

    report.case("cli/write/a-parent-is-still-found-with-something-new-under-it", || {
        let g = page(tine, "- parent\n");
        let h = handle(&g, "P", "1")?;
        g.ok(&["add", "one", "--under", &h, "--no-author"])?;
        after(&g, &["edit", &h, "other words"], "- other words\n\t- one\n")
    });

    report.case("cli/write/delete-referenced-before-the-first-bullet", || {
        let target = format!("- keep\n  id:: {ID}\n");
        let g = tine.graph(&[CONFIG, ("pages/P.md", &target), ("pages/Note.md", &format!("See (({ID}))\n\n- body\n"))]);
        let h = handle(&g, "P", "1")?;
        let o = g.refused(&["--json", "delete", &h], 6, "{")?;
        let v: serde_json::Value = serde_json::from_str(&o.stderr).map_err(|e| o.wrong(e))?;
        if v["error"]["detail"]["broken_refs"] != serde_json::json!(["Note"]) {
            return Err(o.wrong("detail.broken_refs should name the page Note"));
        }
        same("file", &target, &read(&g, "pages/P.md"))
    });

    report.case("cli/write/delete-tells-empty-blocks-too", || {
        let g = page(tine, "- a\n\t-\n\t- c\n- b\n");
        let v = g.json(&["delete", &handle(&g, "P", "1")?])?;
        same("removed_text", "a\n\t\n\tc\n", v["removed_text"].as_str().unwrap_or_default())
    });

    report.case("cli/read/a-block-tells-its-dates-and-tags", || {
        let g = page(tine, "- TODO x #a [[b]] #[[c d]]\n  SCHEDULED: <2026-07-07 Tue>\n  DEADLINE: <2026-07-08 Wed 10:00>\n  tags:: e\n");
        let v = g.json(&["page", "show", "P"])?;
        let b = &v["page"]["blocks"][0];
        let is = serde_json::json!([b["scheduled"], b["deadline"], b["tags"]]);
        let wanted = serde_json::json!(["<2026-07-07 Tue>", "<2026-07-08 Wed 10:00>", ["a", "c d", "e"]]);
        if is == wanted { Ok(()) } else { Err(format!("{is}, wanted {wanted}").into()) }
    });

    report.case("cli/read/names-of-two-files-with-one-name-can-be-used", || {
        let g = tine.graph(&[CONFIG, ("pages/Pine.md", "- needle\n"), ("pages/pine.org", "* other\n")]);
        let v = g.json(&["search", "needle"])?;
        let found = v["hits"].as_array().into_iter().flatten().find_map(|hit| hit["block"].as_str());
        let name = found.ok_or_else(|| format!("no block found: {v}"))?;
        g.ok(&["block", "show", name])?;
        g.refused(&["page", "create", "Pine"], 3, "tine: ambiguous:").map(|_| ())
    });

    report.case("cli/read/doctor-tells-broken-settings", || {
        let g = tine.graph(&[("logseq/config.edn", "{:hidden [\"/x"), ("pages/P.md", "- a\n")]);
        let o = g.run(&["--json", "doctor", &g.path.to_string_lossy()]).exit(1)?;
        if o.stdout.contains("settings-broken") {
            Ok(())
        } else {
            Err(o.wrong("settings-broken is not told"))
        }
    });

    for flag in ["--yes", "--force"] {
        report.case(format!("cli/write/delete-referenced{flag}"), || {
            let g = tine.copy("cli/graph");
            let v = g.json(&["delete", ID, "--overwrite", flag])?;
            shape(&v, "broken_refs:a")?;
            if v["broken_refs"].as_array().unwrap().is_empty() {
                return Err(format!("Shed refers to the block; broken_refs is empty: {v}").into());
            }
            same("file", "- TODO two\n- same\n- same\n", &read(&g, "pages/Proof.md"))
        });
    }

    for (name, flag, at, target, wanted) in [
        ("under", "--under", "2", "1", "- a\n\t- b\n\t\t- c\n"),
        ("before", "--before", "2", "1", "- b\n\t- c\n- a\n"),
        ("after", "--after", "1", "2", "- b\n\t- c\n- a\n"),
    ] {
        report.case(format!("cli/write/move-{name}"), || {
            let g = page(tine, "- a\n- b\n\t- c\n");
            let (from, to) = (handle(&g, "P", at)?, handle(&g, "P", target)?);
            after(&g, &["move", &from, flag, &to], wanted)
        });
    }

    report.case("cli/write/move-to-another-page", || {
        let g = tine.graph(&[CONFIG, ("pages/P.md", "- a\n- b\n\t- c\n"), ("pages/Q.md", "- q\n")]);
        let (from, to) = (handle(&g, "P", "2")?, handle(&g, "Q", "1")?);
        g.ok(&["move", &from, "--after", &to])?;
        same("P", "- a\n", &read(&g, "pages/P.md"))?;
        same("Q", "- q\n- b\n\t- c\n", &read(&g, "pages/Q.md"))
    });

    report.case("cli/write/prop-on-page-and-journal", || {
        let g = tine.graph(&[CONFIG, ("pages/P.md", "- a\n"), ("journals/2026_12_10.md", "- j\n")]);
        // Whether a blank line comes between a new page property and the first block is not said.
        let header = |path: &str, line: &str, rest: &str| -> Check {
            let p = read(&g, path);
            let ok = p.strip_prefix(line).and_then(|p| p.strip_suffix(rest)).is_some_and(|b| b.trim().is_empty());
            if ok {
                Ok(())
            } else {
                Err(format!("{path}: wanted {line:?} before {rest:?}, given {p:?}").into())
            }
        };
        g.ok(&["prop", "set", "--page", "P", "status", "open"])?;
        header("pages/P.md", "status:: open\n", "- a\n")?;
        g.ok(&["prop", "remove", "--page", "P", "status"])?;
        let p = read(&g, "pages/P.md");
        if p.contains("status") || !p.ends_with("- a\n") {
            return Err(format!("after prop remove the page is {p:?}").into());
        }
        g.ok(&["prop", "set", "--journal=2026-12-10", "mood", "good"])?;
        header("journals/2026_12_10.md", "mood:: good\n", "- j\n")
    });

    report.case("cli/write/prop-remove-block", || {
        let g = page(tine, "- a\n  status:: open\n  cost:: 1\n");
        let h = handle(&g, "P", "1")?;
        after(&g, &["prop", "remove", &h, "status"], "- a\n  cost:: 1\n")
    });

    report.case("cli/write/comment-and-reply", || {
        let g = page(tine, "- the passage here\n");
        let h = handle(&g, "P", "1")?;
        let v = g.json(&["add", "why?", "--under", &h])?;
        let comment = v["blocks"][0].as_str().ok_or("add gives no block name")?.to_string();
        g.ok(&["prop", "set", &comment, "tine.quote", "passage"])?;
        let comment = handle(&g, "P", "1.1")?;
        g.ok(&["add", "because", "--under", &comment])?;
        let p = read(&g, "pages/P.md");
        let dated = p.contains("\t\t- because\n") && p.contains("\t\t  tine.date:: ");
        if !p.starts_with("- the passage here\n\t- why?\n") || !p.contains("tine.quote:: passage") || !dated {
            return Err(format!("wanted a comment with tine.quote and a dated reply under it: {p:?}").into());
        }
        Ok(())
    });

    report.case("cli/write/page-create", || {
        let g = page(tine, "- a\n");
        g.ok(&["page", "create", "New/Deeper"])?;
        g.read("pages/New___Deeper.md").ok_or("no file pages/New___Deeper.md")?;
        same("the other page", "- a\n", &read(&g, "pages/P.md"))
    });

    report.case("cli/write/page-rename", || {
        let g = tine.copy("cli/graph");
        let old = read(&g, "pages/Proof.md");
        let shed = read(&g, "pages/Shed.md");
        let v = g.json(&["page", "rename", "Proof", "Evidence"])?;
        kind(&v, "page-renamed", "old:s name:s report:o")?;
        same("new file", &old, &read(&g, "pages/Evidence.md"))?;
        same("old file is gone", None, g.read("pages/Proof.md"))?;
        same("links follow", &shed.replace("[[Proof]]", "[[Evidence]]"), &read(&g, "pages/Shed.md"))
    });

    report.case("cli/write/page-delete-json", || {
        let g = tine.copy("cli/graph");
        let v = g.json(&["page", "delete", "Proof", "--force"])?;
        kind(&v, "page-deleted", "page:s name:s broken_refs:a git:?")?;
        same("file is gone", None, g.read("pages/Proof.md"))
    });

    report.case("cli/write/six-at-once", || {
        let g = page(tine, "- a\n");
        let codes: Vec<(i32, String)> = std::thread::scope(|s| {
            let g = &g;
            let jobs: Vec<_> = (0..6)
                .map(|i| {
                    s.spawn(move || {
                        let o = g.run(&["add", &format!("block {i}"), "--journal", "--no-author"]);
                        (o.code, o.report())
                    })
                })
                .collect();
            jobs.into_iter().map(|j| j.join().unwrap()).collect()
        });
        if let Some((_, why)) = codes.iter().find(|(c, _)| *c != 0) {
            return Err(format!("one of six appends failed\n{why}").into());
        }
        let file = g.tree().into_iter().find(|(n, _)| n.starts_with("journals/")).ok_or("no journal file")?;
        let mut lines: Vec<String> = String::from_utf8_lossy(&file.1).lines().map(String::from).collect();
        lines.sort();
        same("all six blocks are there", (0..6).map(|i| format!("- block {i}")).collect::<Vec<_>>(), lines)
    });

    report.case("cli/run/record-show-end", || {
        let (g, run) = repository(tine)?;
        g.write("other.txt", b"changed by me\n");
        g.write("pages/P.md", b"- mine, edited\n");
        let v = g.json(&["add", "one", "--page", "P", "--run", &run, "--author", "bot"])?;
        shape(&v["git"], "committed:b commit:? error:? message:?")?;
        let env = [("TINE_RUN", run.as_str()), ("TINE_AUTHOR", "bot")];
        g.run_how(&["add", "two", "--page", "P"], How { env: &env, ..How::default() }).exit(0)?;
        let log = git(&g.path, &["log", "--format=%an <%ae>|%B|--end--"])?;
        let agents = log.matches("bot <agent@tine.invalid>|").count();
        same("commits of the agent", 2, agents)?;
        same("trailers Tine-Run", 2, log.matches(&format!("Tine-Run: {run}")).count())?;
        if !log.contains("Tester <tester@example.org>|") || !log.contains("Tine-Snapshot: ") {
            return Err(
                format!("my own edit should be recorded first under my name, with Tine-Snapshot:\n{log}").into()
            );
        }
        let other = git(&g.path, &["status", "--porcelain", "--", "other.txt"])?;
        same("a file of mine that the run did not touch", " M other.txt\n", &other)?;
        let v = g.json(&["run", "show", &run])?;
        kind(&v, "run-commits", "run:s commits:a")?;
        same("run show", 2, v["commits"].as_array().unwrap().len())?;
        for c in v["commits"].as_array().unwrap() {
            shape(c, "commit:s agent:s author:? subject:s")?;
        }
        let v = g.json(&["run", "end", &run, "-m", "two things"])?;
        kind(&v, "run-end", "squashed:b commits:? kept_because:?")?;
        let log = git(&g.path, &["log", "--format=%an|%s"])?;
        if v["squashed"] == true && log.matches("bot|").count() != 1 {
            return Err(format!("squashed, yet the agent has not exactly one commit:\n{log}").into());
        }
        Ok(())
    });

    report.case("cli/run/revert", || {
        let (g, run) = repository(tine)?;
        g.ok(&["add", "one", "--page", "P", "--run", &run])?;
        g.ok(&["add", "two", "--page", "P", "--run", &run])?;
        let v = g.json(&["run", "revert", &run])?;
        kind(&v, "run-revert", "revert_run:s pages:a")?;
        for p in v["pages"].as_array().unwrap() {
            shape(p, "page:s reverted:b rev:? kept:a error:?")?;
        }
        same("file", "- mine\n", &read(&g, "pages/P.md"))?;
        let log = git(&g.path, &["log", "--format=%B"])?;
        if !log.contains("Tine-Run-Revert: ") {
            return Err(format!("the undo should carry Tine-Run-Revert:\n{log}").into());
        }
        Ok(())
    });

    report.case("cli/run/revert-keeps-my-correction", || {
        let (g, run) = repository(tine)?;
        g.ok(&["add", "one", "--page", "P", "--run", &run, "--no-author"])?;
        g.ok(&["add", "two", "--page", "P", "--run", &run, "--no-author"])?;
        g.write("pages/P.md", b"- mine\n- one, corrected\n- two\n");
        let v = g.json(&["run", "revert", &run])?;
        same("file", "- mine\n- one, corrected\n", &read(&g, "pages/P.md"))?;
        if !v["pages"].to_string().contains("one, corrected") {
            return Err(format!("the undo should list the correction it kept: {v}").into());
        }
        Ok(())
    });

    report.case("cli/run/revert-brings-a-deleted-page-back-to-its-file", || {
        let (g, run) = repository(tine)?;
        let org = "* there\n** under it\n";
        g.write("pages/O.org", org.as_bytes());
        g.ok(&["serve", &g.path.to_string_lossy(), "--stop"])?; // the next one has read it from the start
                                                                // the option stands before the name
        g.ok(&["page", "delete", "--author", "bot", "--run", &run, "O", "--yes"])?;
        if g.path.join("pages/O.org").exists() || !g.path.join("pages/P.md").exists() {
            return Err("wanted O.org deleted, and nothing else".into());
        }
        g.ok(&["serve", &g.path.to_string_lossy(), "--stop"])?; // whoever knew where it was is gone
        g.json(&["run", "revert", &run])?;
        same("file", org, &read(&g, "pages/O.org"))
    });

    report.case("cli/run/rename-refuses", || {
        let (g, run) = repository(tine)?;
        let before = g.tree();
        let o = g.run(&["page", "rename", "P", "Q", "--run", &run]);
        if ![2, 6].contains(&o.code) {
            return Err(o.wrong("a rename cannot belong to a run: wanted exit 2 or 6"));
        }
        g.only_changed(&before, &[]).map_err(|e| o.wrong(e))
    });

    for kind_of in ["static", "live"] {
        report.case(format!("cli/export/{kind_of}"), || {
            let g = tine.graph(&[
                CONFIG,
                ("pages/Open.md", "public:: true\n\n- shown words\n"),
                ("pages/Closed.md", "- hidden words\n"),
            ]);
            let out = tine.empty();
            let before = g.tree();
            let graph = g.path.to_string_lossy().into_owned();
            let parent = out.path.to_string_lossy().into_owned();
            let o = g.ok(&["export", kind_of, &graph, "--output", &parent, "--name", "site"])?;
            g.only_changed(&before, &[]).map_err(|e| o.wrong(e))?;
            let site = out.tree();
            if !site.keys().any(|n| n == "site/index.html") {
                return Err(o.wrong(format!(
                    "no site/index.html under the output folder: {:?}",
                    site.keys().take(9).collect::<Vec<_>>()
                )));
            }
            if let Some(n) = site.iter().find(|(_, c)| String::from_utf8_lossy(c).contains("hidden words")) {
                return Err(o.wrong(format!("the unpublished page's text is in {}", n.0)));
            }
            Ok(())
        });
    }

    // from a disk a browser may run what stands beside a page, whatever its head forbids: so nothing is written that could
    report.case("cli/export/nothing-runs", || {
        const BAD: &str = "public:: true\nof:: <script>a()</script> [x](javascript:a())\n\n- <script src=\"a.js\">a()</script>\n- <b onclick=\"a()\">x</b> <img src=x onerror=a()>\n- <a href=\"javascript:a()\">x</a> <a href=\" JaVa\tscript:a()\">x</a> [x](javascript:a()) ![x](javascript:a())\n- <svg onload=a()><script>a()</script></svg>\n- [[\"><script>a()</script>]] #\"onclick=a() {{m}} ![\" onerror=\"a()](../assets/b.svg)\n- {{query (task TODO)}}\n- TODO <script>a()</script>\n- ```html\n  <script>a()</script>\n  ```\n- #+BEGIN_EXPORT html\n  <script>a()</script><b onclick=a()>x</b>\n  #+END_EXPORT\n";
        let g = tine.graph(&[
            ("logseq/config.edn", "{:macros {\"m\" \"<script>a()</script><b onclick=a()>x</b>\"}}"),
            ("pages/A.md", BAD),
            ("pages/B.org", "#+public: true\n\n* [[javascript:a()][x]] @@html:<script>a()</script><b onclick=a()>x</b>@@\n#+BEGIN_EXPORT html\n<script>a()</script><a href=\"javascript:a()\">x</a>\n#+END_EXPORT\n"),
            ("pages/C.md", "public:: true\ntitle:: <script>a()</script>\" onclick=\"a()\n\n- [[A]]\n"),
            ("assets/b.svg", "<svg xmlns=\"http://www.w3.org/2000/svg\" onload=\"a()\"><script>a()</script></svg>"),
        ]);
        for kind in ["static", "live"] {
            let out = tine.empty();
            let (graph, parent) = (g.path.to_string_lossy().into_owned(), out.path.to_string_lossy().into_owned());
            let o = g.ok(&["export", kind, &graph, "--output", &parent, "--name", "site"])?;
            let mut site = out.tree();
            // what Tine brings along; the notes stand there as a text that nothing takes for a page
            site.retain(|way, _| !way.starts_with("site/live/"));
            if site.keys().filter(|way| way.ends_with(".html")).count() < 5 {
                return Err(o.wrong("three pages, and those that lead to them"));
            }
            for (way, bytes) in &site {
                let text = String::from_utf8_lossy(bytes);
                if let Some(what) = what_runs(&text) {
                    return Err(o.wrong(format!("{way} has {what}")));
                }
            }
        }
        Ok(())
    });

    report.case("cli/export/nothing-public", || {
        let g = page(tine, "- a\n");
        let out = tine.empty();
        let (graph, parent) = (g.path.to_string_lossy().into_owned(), out.path.to_string_lossy().into_owned());
        let o = g.run(&["export", "static", &graph, "--output", &parent]).exit(1)?;
        if !o.stderr.starts_with("tine: ") {
            return Err(o.wrong("publishing nothing should say why"));
        }
        Ok(())
    });

    report.case("cli/export/unclear", || {
        let g = tine.graph(&[("logseq/config.edn", "{:hidden ["), ("pages/P.md", "public:: true\n\n- a\n")]);
        let out = tine.empty();
        let (graph, parent) = (g.path.to_string_lossy().into_owned(), out.path.to_string_lossy().into_owned());
        let o = g.run(&["export", "static", &graph, "--output", &parent]).exit(6)?;
        if !o.stderr.starts_with("tine: refused:export: ") {
            return Err(o.wrong("nobody can tell whether the page is hidden"));
        }
        Ok(())
    });

    report.case("cli/export/shown", || {
        let g = tine.graph(&[("pages/Mine.md", "public: false\n\n- a\n"), ("pages/Open.md", "public:: true\n\n- b\n")]);
        let out = tine.empty();
        let (graph, parent) = (g.path.to_string_lossy().into_owned(), out.path.to_string_lossy().into_owned());
        let args = ["export", "static", &graph, "--output", &parent, "--name", "site", "--all-pages"];
        for before in [true, false] {
            let o = g.ok(&args)?;
            let told: Vec<&str> = o.stderr.lines().filter(|line| line.contains("Mine")).collect();
            if told.len() != 1 + usize::from(before) || !o.stderr.lines().next().is_some_and(|l| l.contains("public")) {
                return Err(o.wrong("what may have been meant to stay stands first, then what is new; and it goes on"));
            }
        }
        Ok(())
    });

    report.case("cli/export/query", || {
        let g = tine.graph(&[CONFIG, ("pages/P.md", "public:: true\n\n- TODO findme\n")]);
        let graph = g.path.to_string_lossy().into_owned();
        g.ok(&["export", "query", &graph, "--query", "(task TODO)", "--name", "q"])?;
        g.read("published-queries/q/index.html").ok_or("no published-queries/q/index.html")?;
        g.ok(&["export", "query", &graph, "--query", "(task TODO)", "--name", "q", "--force"])?;
        // What it wrote is no page.
        let v: Value = g.json(&["pages"])?;
        let ids: Vec<&str> = v["pages"].as_array().into_iter().flatten().filter_map(|p| p["id"].as_str()).collect();
        same("pages after publishing", vec!["pages/P.md"], ids)
    });

    report.case("cli/write/block-read-after-add", || {
        let g = page(tine, "- a\n");
        g.ok(&["add", "- b\n\t- c", "--page", "P"])?;
        same("the added child", "c", block(&g, "P", "2.1")?["raw"].as_str().unwrap_or("?").lines().next().unwrap_or(""))
    });
}

/// The first element of a file, read as a browser reads it, by which something could run. What stands in a text is escaped and
/// begins no element.
fn what_runs(text: &str) -> Option<String> {
    for piece in text.split('<').skip(1) {
        let name: String =
            piece.chars().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
        if ["script", "iframe", "object", "embed", "base"].contains(&&*name) {
            return Some(format!("<{}", piece.chars().take(60).collect::<String>()));
        }
        // names and values of its attributes, as they stand behind each other
        let mut rest = piece[name.len()..].trim_start();
        while !name.is_empty() && !rest.is_empty() && !rest.starts_with('>') {
            let end = rest.find(|c: char| c.is_whitespace() || c == '=' || c == '>').unwrap_or(rest.len());
            let attribute = rest[..end].to_ascii_lowercase();
            rest = rest[end..].trim_start();
            let mut value = "";
            if let Some(behind) = rest.strip_prefix('=') {
                let behind = behind.trim_start();
                let (said, more) = match behind.chars().next() {
                    Some(quote @ ('"' | '\'')) => behind[1..].split_once(quote).unwrap_or((&behind[1..], "")),
                    _ => behind.split_at(behind.find(|c: char| c.is_whitespace() || c == '>').unwrap_or(behind.len())),
                };
                (value, rest) = (said, more.trim_start());
            } else if end == 0 {
                rest = &rest[rest.chars().next().map_or(0, char::len_utf8)..];
            }
            let plain: String = value.chars().filter(|c| !c.is_whitespace() && !c.is_control()).collect();
            let plain = plain.to_ascii_lowercase();
            let is_plain_address =
                !plain.starts_with("javascript") && (!plain.starts_with("data:") || plain.starts_with("data:image/"));
            if attribute.starts_with("on") || !is_plain_address {
                return Some(format!("{attribute}={value}"));
            }
        }
    }
    None
}
