use super::small::*;
use acts::*;

/// `line`: the picture in it between `<` and `>`.
fn does(path: &str, line: &str, what: impl Fn(rules::Letters) -> What) -> (String, String) {
    let bare = line.replace(['<', '>'], "");
    let sign = if path.ends_with("org") { "* " } else { "- " };
    let mut g = Graph::at(path, &format!("{sign}{}\n", bare.replace('\n', "\n  ")));
    let (page, block) = g.found(bare.lines().next().unwrap());
    let runs = block.letters(line.find('<').unwrap()..line.find('>').unwrap() - 1);
    g.does(what(rules::Letters { page, block: block.id, runs }));
    let after = g.pages.get(PAGE).unwrap().block(block.id).unwrap().text().to_owned();
    (bare, after)
}

/// Chapter 03: as Logseq reads it, and all else that stands there stays.
#[test]
fn a_size_is_written_behind_the_link() {
    for (path, line, width, after) in [
        ("a.md", "see <![](assets/a.png)> it", Some(50), r#"see ![](assets/a.png){:width "50%"} it"#),
        ("a.md", r#"<![](assets/a.png){:width "50%"}> it"#, Some(25), r#"![](assets/a.png){:width "25%"} it"#),
        ("a.md", r#"<![](assets/a.png){:width "50%"}> it"#, None, "![](assets/a.png) it"),
        ("a.md", "<![](assets/a.png){:height 300, :width 400}>", Some(25), r#"![](assets/a.png){:width "25%"}"#),
        ("a.md", "<![](assets/a.png){:height 300, :width 400}>", None, "![](assets/a.png)"),
        ("a.md", "<![](assets/a.png){:height 300}>", Some(1), r#"![](assets/a.png){:width "1%"}"#),
        ("a.md", "<![](assets/a.png){:a 1}>", Some(25), r#"![](assets/a.png){:width "25%", :a 1}"#),
        ("a.md", "<![](assets/a.png){:a 1, :width 20}>", None, "![](assets/a.png){:a 1}"),
        ("a.md", "<![](assets/a.png){mine}>", Some(25), r#"![](assets/a.png){:width "25%"}{mine}"#),
        (
            "a.md",
            "![](assets/a.png) <![](assets/a.png)>",
            Some(25),
            r#"![](assets/a.png) ![](assets/a.png){:width "25%"}"#,
        ),
        ("a.org", "see <[[./assets/a.png]]> it", Some(50), r#"see [[./assets/a.png]]{:width "50%"} it"#),
        ("a.org", "<[[assets/a.png][assets/a.png]]>", Some(50), r#"[[assets/a.png][assets/a.png]]{:width "50%"}"#),
    ] {
        let (_, text) = does(path, line, |letters| What::Resize(Resize { letters, width }));
        assert_eq!(text, after, "{line} in {path}");
    }
}

#[test]
fn a_picture_goes_with_one_blank_or_its_line() {
    for (line, after) in [
        ("see <![](assets/a.png)> it", "see it"),
        ("see <![](assets/a.png)>", "see"),
        ("<![](assets/a.png)> it", "it"),
        ("<![](assets/a.png)>", ""),
        ("see <![](assets/a.png)>, it", "see , it"),
        ("see\n<![](assets/a.png){:width 20}>\nit", "see\nit"),
        ("see\n<![](assets/a.png)>", "see"),
        ("<![](assets/a.png)>\nit", "it"),
    ] {
        let remove = |letters| What::RemovePicture(RemovePicture { letters, file: "assets/a.png".into() });
        assert_eq!(does("a.md", line, remove).1, after, "{line}");
    }
}

/// Of a picture that was changed meanwhile, or is another one, nothing is done.
#[test]
fn only_the_picture_that_was_seen() {
    let mut g = Graph::of("- ![](../assets/a.png)\n- c\n");
    let whole = |g: &Graph, line: &str| {
        let (page, block) = g.found(line);
        rules::Letters { page, block: block.id, runs: block.letters(0..line.len()) }
    };
    let (picture, letters) = (whole(&g, "![](../assets/a.png)"), whole(&g, "c"));
    g.refuses(What::RemovePicture(RemovePicture { letters: picture, file: "assets/b.png".into() }));
    g.refuses(What::Resize(Resize { letters, width: Some(50) }));
}
