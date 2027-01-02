//! What a text says once a page has another name (chapter 04).
use page::{Kind, Settings};
use queries::Rename;
use rules::{Block, BlockId, Stamp};

fn renames(old: &str, new: &str) -> Rename {
    Rename::new(old, new, &Settings::default().properties)
}

fn block(text: &str) -> Block {
    let nobody = Stamp::new(0, 0);
    Block::new(BlockId(nobody), 0, text.to_owned(), nobody)
}

/// The text after it, and how many places keep the old name.
fn after(old: &str, new: &str, text: &str, kind: Kind) -> (String, u32) {
    written(&renames(old, new), text, kind)
}

fn written(rename: &Rename, text: &str, kind: Kind) -> (String, u32) {
    let renamed = rename.text(&block(text), kind);
    let mut text = text.to_owned();
    for patch in renamed.patches.iter().rev() {
        text.replace_range(patch.part.clone(), &patch.text);
    }
    (text, renamed.stay)
}

#[test]
fn names() {
    let table: &[(&str, &str, &str, Option<&str>)] = &[
        ("Work", "Job", "work", Some("Job")),
        ("Work", "Job", "Work/Plans/x", Some("Job/Plans/x")),
        ("Work", "Job", "Workshop", None),
        ("Work", "Work/Old", "Work", Some("Work/Old")),
        ("a/b", "c", "A/B/d", Some("c/d")),
        ("a/b", "c", "a/x", None),
        ("Ada", "Ada Berg", "Notes on [[Ada]]", Some("Notes on [[Ada Berg]]")),
        ("Ada", "B", "[[x [[Ada]]]] and [[ada/c]] [[d]]", Some("[[x [[B]]]] and [[B/c]] [[d]]")),
        ("Cafe\u{301}", "Tea", "CAFÉ/x", Some("Tea/x")),
    ];
    for (old, new, name, wanted) in table {
        assert_eq!(renames(old, new).name(name).as_deref(), *wanted, "{old} to {new}: {name}");
    }
}

#[test]
fn links() {
    let table: &[(&str, &str, &str, &str)] = &[
        (
            "Work",
            "Job",
            "see [[Work]] and #work, [[Work/Plans]], not Work",
            "see [[Job]] and #Job, [[Job/Plans]], not Work",
        ),
        ("Work", "New job", "#Work #work/a", "#[[New job]] #[[New job/a]]"),
        ("New job", "Work", "#[[New job]] [[ new job ]]", "#[[Work]] [[ Work ]]"),
        ("Work", "Job", "[Work]([[Work]]) [w](Work)", "[Work]([[Job]]) [w](Job)"),
        ("Work", "Job 2.0", "[w](Work)", "[w]([[Job 2.0]])"),
        ("Ada", "Ada Berg", "[[Notes on [[Ada]]]] [[Ada]]", "[[Notes on [[Ada Berg]]]] [[Ada Berg]]"),
        ("Work", "Job", "x\ntags:: Work, b", "x\ntags:: Job, b"),
        ("Work", "a, b", "x\ntags:: Work, b", "x\ntags:: [[a, b]], b"),
        ("Work", "Job", "alias:: Work, Work/x", "alias:: Work, Job/x"),
        ("status", "state", "x\nstatus:: open\nother:: status", "x\nstate:: open\nother:: status"),
        ("tags", "labels", "x\ntags:: tags", "x\ntags:: labels"),
        ("TODO", "Chores", "TODO see [[TODO]] #TODO `[[TODO]]`", "TODO see [[Chores]] #Chores `[[TODO]]`"),
        ("my note", "My Note", "[[my note]] [[My Note]]", "[[My Note]] [[My Note]]"),
        ("Work", "Job", "{{embed [[Work]]}}", "{{embed [[Job]]}}"),
    ];
    for (old, new, text, wanted) in table {
        assert_eq!(after(old, new, text, Kind::Markdown), ((*wanted).to_owned(), 0), "{old} to {new}");
    }
    let (org, wanted) = ("Head :work:\n[[Work][w]] #work", "Head :Job:\n[[Job][w]] #Job");
    assert_eq!(after("Work", "Job", org, Kind::Org), (wanted.to_owned(), 0));
}

/// Chapter 04: names of properties in key spelling, in queries and macros too, and links to the page's file.
#[test]
fn other_uses() {
    let files = |old: &str, new: &str| vec![(format!("pages/{old}"), format!("pages/{new}"))];
    let table: &[(&str, &str, &str, &str)] = &[
        ("my note", "My Page", "x\nmy-note:: a\nMy_Note:: b", "x\nmy-page:: a\nmy-page:: b"),
        (
            "Work",
            "New job",
            "{{query (and [[Work]] #Work (page Work))}}",
            "{{query (and [[New job]] #[[New job]] (page \"New job\"))}}",
        ),
        (
            "Work",
            "Job",
            "{{query (property work \"Work\") {:title \"Work\"}}}",
            "{{query (property job \"Work\") {:title \"Work\"}}}",
        ),
        (
            "Work",
            "Job",
            "{{tine-query @block and ref('Work/x') and prop('work') > 1}}",
            "{{tine-query @block and ref('Job/x') and prop('job') > 1}}",
        ),
        (
            "Oak",
            "New oak",
            "{{tine-query @block and (page.name = 'oak' or page.name in ('Oak', 'far')) and content = 'Oak'}}",
            "{{tine-query @block and (page.name = 'New oak' or page.name in ('New oak', 'far')) and content = 'Oak'}}",
        ),
        (
            "Oak",
            "Ash",
            "{{tine-query @page name = \"Oak\" or namespace = 'Oak'}} {{query (property tags Oak)}}",
            "{{tine-query @page name = \"Ash\" or namespace = 'Ash'}} {{query (property tags Ash)}}",
        ),
        ("Oak", "it's", "{{tine-query @page name = 'Oak'}}", "{{tine-query @page name = 'it''s'}}"),
        ("it's", "Oak", "{{tine-query @page name = 'it''s'}}", "{{tine-query @page name = 'Oak'}}"),
        (
            "Work",
            "Job",
            "{{namespace Work}} {{renderer :a, [[Work]], Work}}",
            "{{namespace Job}} {{renderer :a, [[Job]], Work}}",
        ),
        (
            "Work",
            "Job",
            "#+BEGIN_QUERY\n{:query [:find (pull ?b [*]) :where [?p :block/name \"work\"]]}\n#+END_QUERY",
            "#+BEGIN_QUERY\n{:query [:find (pull ?b [*]) :where [?p :block/name \"job\"]]}\n#+END_QUERY",
        ),
        (
            "Work",
            "New job",
            "[Work](../pages/Work.md) [x](./Work.md) [y](../assets/Work.md)",
            "[Work](../pages/New%20job.md) [x](./New%20job.md) [y](../assets/Work.md)",
        ),
        ("My Work", "Job", "[w](../pages/My%20Work.md)", "[w](../pages/Job.md)"),
        (
            "Work",
            "New Job",
            "title:: x\nfilters:: {\"work\" true, \"work/a\" false, \"other\" true}",
            "title:: x\nfilters:: {\"new job\" true, \"new job/a\" false, \"other\" true}",
        ),
    ];
    for (old, new, text, wanted) in table {
        let rename = renames(old, new).with_files(files(&format!("{old}.md"), &format!("{new}.md")));
        assert_eq!(written(&rename, text, Kind::Markdown), ((*wanted).to_owned(), 0), "{old} to {new}");
        assert!(rename.uses(&block(text), Kind::Markdown, &Default::default()).0);
    }
    let rename = renames("My Work", "a/b c").with_files(files("My Work.org", "a%2Fb c.org"));
    let (org, wanted) = ("[[file:../pages/My Work.org][w]]", "[[file:../pages/a%2Fb c.org][w]]");
    assert_eq!(written(&rename, org, Kind::Org), (wanted.to_owned(), 0));
    let rename = renames("My Work", "a/b").with_files(files("My Work.md", "a%2Fb.md"));
    assert_eq!(written(&rename, "[w](My%20Work.md)", Kind::Markdown), ("[w](a%252Fb.md)".into(), 0));
}

/// Where the new name cannot be written, the place stays and is counted.
#[test]
fn a_writing_that_cannot_hold_the_name() {
    assert_eq!(
        after("status", "id", "x\nstatus:: [[status]]", Kind::Markdown),
        ("x\nstatus:: [[id]]".into(), 1),
        "a property that Tine would understand"
    );
    assert_eq!(after("Work", "New job", "Head [[Work]] :work:", Kind::Org), ("Head [[New job]] :work:".into(), 1));
}

/// A search that is open follows as the page does that keeps the same one: in links, and in nothing else.
#[test]
fn what_is_sought() {
    use page::{Language, Refined, SearchFor};
    let rename = renames("Old", "New name");
    let words = Refined {
        all: "Old [[old]] [[Old/x]]".into(),
        any: "a [[Old]]".into(),
        phrase: "of [[Old]]".into(),
        none: "[[Older]]".into(),
    };
    let query = |text: &str, language| SearchFor::Query { text: text.into(), language };
    let table = [
        (
            SearchFor::Words(words),
            SearchFor::Words(Refined {
                all: "Old [[New name]] [[New name/x]]".into(),
                any: "a \"[[New name]]\"".into(),
                phrase: "of [[New name]]".into(),
                none: "[[Older]]".into(),
            }),
        ),
        (
            query("(and [[Old]] (task TODO))", Language::Logseq),
            query("(and [[New name]] (task TODO))", Language::Logseq),
        ),
        (query("(page-tags other)", Language::Logseq), query("(page-tags other)", Language::Logseq)),
        (
            query("@block and links to [[Old]]", Language::Tine),
            query("@block and links to [[New name]]", Language::Tine),
        ),
    ];
    for (asks, wanted) in table {
        assert_eq!(rename.search(&asks), wanted);
        // the page that keeps it follows alike
        if let SearchFor::Query { .. } = &asks {
            let kept = after("Old", "New name", &asks.as_text().unwrap(), Kind::Markdown).0;
            assert_eq!(wanted.as_text().unwrap(), kept);
        }
    }
}

/// Another name that changes, and changes back, never takes the pages with it that have it in theirs.
#[test]
fn back_from_another_name_of_a_page() {
    let back = Rename::of_alias("Oak", "Elm", &Settings::default().properties).back();
    assert_eq!((back.name("elm").as_deref(), back.name("Elm/Costs")), (Some("Oak"), None));
}
