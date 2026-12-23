#[test]
fn rename_merge_and_journal_rename_proposals_are_documented_in_the_bundled_guide() {
    let tips = include_str!("templates/tips.md");
    for control in [
        "offers to **merge** them",
        "the aliases join",
        "A page merge keeps both bodies' original text and layout",
        "clashing or repeated properties, including equal values",
        "stops with **Q-TITLE**",
        "It changes no files",
        "use their first spelling",
        // CM step 2, model r6 O6: union by reading, survivor header, leftover.
        "the page that remains keeps its own header",
        // Review round 2: keys and the leftover title after the rename's map.
        "`old::` and `new::` are then one key",
        "names that read as the same page",
        "made only when there are such lines",
        "Org source header lines, drawer entries included, stay inside a quote",
        "blocks hang under the source page's header but nothing of that header is left",
        "an Org source drawer entry clashes with one the remaining page has",
        "holds other text besides names, such as a file link",
        "write the aliases there as plain names separated by commas",
        "A file link or a macro such as `{{embed x}}` alone on an alias line declares no alias",
        "Saving it again keeps the survivor's name",
        "Tag-shaped aliases keep their `#` and existing brackets",
        // GH #535: when an unsaved page still stops a rename, or a refusal
        // reads as arbitrary.
        "stops the rename only if the rename would change that page",
        "Other pages keep their unsaved edits through the rename",
        "or in Org by `#+TITLE:`, gets the new name",
        "Opening a graph never renames journal files",
        "**Rename to date names**",
        // CM M-Q6, M-Q7, R14, B4's survivor substitution, model r6 O2/O3.
        "offers to merge into the journal, whichever way the date is written",
        // D-20261115-HELP: the alias dialog; D-20261116-TAGH: united tags.
        "opens the **rename dialog** instead of renaming",
        "and which one the name opens now (**Machine Learning**)",
        "has its own **Merge into** choice",
        "including links whose text stays the same but which will open a different page",
        "**Use the name for this page** first removes `ML`",
        "If the rename cannot happen, the alias line is put back",
        "A choice Tine would refuse is not offered; the dialog says why",
        "the question shows the tags they will share",
        "If the merge then does not happen, both lines are put back as they were",
        "Renaming a page to an alias it declares itself is one step",
        "a day cannot be renamed, and no rename respells one",
        "A rename also updates a plainly spelled link to the page's own file",
        "a block already has both the old and the new property and the new name would be written there, the rename is refused",
        "name the page that remains (`Machine Learning`)",
        "`ML notes/x` becomes `Machine Learning/x`",
        "inside its own namespace that is already used",
        "is refused with that page's name",
        // CM step 2 slice 2, model r6 O4 (touched names) and O7 (report).
        "and another page is already `B/x`, or when several files claim one",
        "Tine lists the files where that happened",
        // D-20261111-CMDF/-MA/-MOA, D-20261115-HELP: the day move.
        "type, say, `Trip`) offers to **move its notes** there instead",
        "lists the pages whose links to the day keep opening the day",
        "The day keeps its properties, including its `alias::` line, and gets one block, `Moved to [[Trip]]`",
        "if the move cannot happen, neither changes",
        // D-20261019-M2(6): the contested-name dialog.
        "**Keep it, merge the others into it**",
    ] {
        assert!(
            tips.contains(control),
            "missing family-16 Guide control: {control}"
        );
    }
    // Model r6 O7 and O8 (slice 2): the report and the settings step.
    let pages = include_str!("templates/pages-links-references-search.md");
    for control in [
        "A rename writes a plain `#tag` when Tine reads the new name whole",
        "a name that starts with `+` or `$` is written in brackets",
        "Neither row lists a journal as another name of itself",
        "A page whose title is a date can receive a merge",
        "A title in a first-bullet property header follows a rename too",
        "Blank lines before a first-bullet property header keep its properties and children in place during a merge",
        "it writes the new title there and keeps the header's child blocks beneath it",
        "An indented source can merge while keeping its block depths",
        "Different indentation on later blocks keeps their continuation text and fenced code intact",
        "An Org page ending in blank lines can receive a merge, including a page containing only a header",
        "Opening prose with spaces or tabs on trailing lines can merge too",
        "resolve the conflict before merging; nothing is merged",
        "**Save it and rename** saves that file normally",
        "Each further file needs another click",
        "a successful save stays even if the rename cannot finish",
        "the rename notice asks you to retry in a moment",
        "When unsaved changes stop a rename, the notice names the page",
        "Tine's own check failed means a bug in Tine",
        "choose two different files, use matching Markdown or Org formats",
        "Some ordinary files exceed the merge writer's current capabilities",
        "rewrite an alias declaration as plain comma-separated names",
        "A Markdown page's properties are the property lines at its very top, up to the first blank or other line",
        "the page shows it, its links count, a rename updates them",
        // D-20261119-PG: later property groups are opening text, shown as written.
        "a later group of `key:: value` lines after that blank line stays those lines, not page properties",
        // UI-CM-ORG-PREAMBLE-ROW: the Org page view (review of 717cc3085).
        "An Org page's opening text is the text before its first heading, apart from the `#+` property lines",
        "clicking that row makes the text the page's first heading and edits it there",
        "nothing was renamed or merged",
        "Pending edits may already have been saved before a refusal; those saves stay",
        "Tine lists the files where either happened",
        "and a property key `a/x::` into `b/x::`",
        "The label of a file link that names the page",
        "after a merge each page is listed once in Favorites, in its first place",
        "none of it changes and Tine says so",
        "Renaming a day instead offers to move its notes to the page you typed",
    ] {
        assert!(pages.contains(control), "missing Guide control: {control}");
    }
}
