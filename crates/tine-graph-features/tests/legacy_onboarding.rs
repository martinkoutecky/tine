use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use tine_names::PageKind;

use tine_config::{Config, FileNameFormat};
use tine_names::PageId;
use tine_ops::guide;
use tine_ops::guide::{
    bundled_guide_pages, guide_copy_page_name, rewrite_bundled_guide_links, GUIDE_TEMPLATES,
};
use tine_store::Store;

const TARGET_ID: &str = "7a1c0f5e-0000-4000-8000-000000000001";

fn scratch(label: &str) -> PathBuf {
    let dir = crate::test_support::fresh_dir(&format!("tine-onboard-port-{label}-"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn open(dir: &Path) -> std::sync::Arc<Store> {
    std::sync::Arc::new(Store::open(dir, Default::default()).unwrap().0)
}

fn page_id(store: &Store, name: &str) -> PageId {
    store
        .whole_graph()
        .unwrap()
        .resolve(&tine_names::persisted(name, PageKind::Page))
        .claimant()
        .unwrap_or_else(|| panic!("page {name:?} not listed"))
        .clone()
}

fn atomic_write(root: &Path, path: &Path, bytes: &[u8]) {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let temp = root.join(format!(
        ".guide-fixture-{}",
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::write(&temp, bytes).unwrap();
    fs::rename(temp, path).unwrap();
}

#[test]
fn demo_graph_scaffolds_and_resolves() {
    let _integration_guard = crate::integration_lock();
    let parent = scratch("demo");
    let dir = guide::create_demo_graph(&parent, "notes").unwrap();
    assert!(dir.join("logseq/config.edn").is_file());
    assert!(dir.join("journals").is_dir());
    assert!(dir.join("assets/quick-capture.png").is_file());
    let cfg = Config::parse(&fs::read_to_string(dir.join("logseq/config.edn")).unwrap());
    assert_eq!(cfg.file_name_format, FileNameFormat::TripleLowbar);
    assert!(dir.join("pages/Features___Quick capture.md").is_file());
    assert!(dir.join("pages/Tine Guide.md").is_file());
    assert!(dir.join("pages/Feature showcase.md").is_file());
    assert!(dir.join("pages/Project___Roadmap.md").is_file());
    let store = open(&dir);
    for template in GUIDE_TEMPLATES {
        store
            .page(&page_id(&store, template.title))
            .unwrap_or_else(|e| panic!("page {:?} failed to load: {e:?}", template.title));
    }
    let view = store.whole_graph().unwrap();
    assert!(
        view.blocks(&[TARGET_ID.to_string()], true).unwrap()[0].is_some(),
        "block-ref target missing"
    );
    assert_eq!(
        view.block_ref_counts().get(TARGET_ID).copied(),
        Some(2),
        "expected 2 referrers of the demo block"
    );
    let dto = store.page(&page_id(&store, "Welcome to Tine")).unwrap().doc;
    let parents = |needle: &str| {
        dto.blocks
            .iter()
            .any(|b| b.raw.starts_with(needle) && !b.children.is_empty())
    };
    assert!(
        parents("## Try the basics"),
        "section heading should parent its body"
    );
    assert!(
        parents("# Welcome to Tine"),
        "page heading should parent its intro"
    );
}

#[test]
fn bundled_guide_pages_are_read_only_virtual_pages() {
    let _integration_guard = crate::integration_lock();
    let pages = bundled_guide_pages();
    let index = pages
        .iter()
        .find(|p| p.title == "Tine Guide")
        .expect("guide index is bundled");
    assert_eq!(index.page.name, "Tine-guide/Tine Guide");
    assert!(index.page.read_only);
    assert!(index.page.guide);
    let sheets = pages
        .iter()
        .find(|p| p.title == "Features/Sheets")
        .expect("sheets guide is bundled");
    assert!(sheets.markdown.contains("Create one yourself"));
    assert!(sheets
        .page
        .blocks
        .iter()
        .any(|b| b.raw.contains("Positional grid")));
    let plugins = pages
        .iter()
        .find(|p| p.title == "Features/Plugins")
        .expect("plugins guide is bundled");
    assert!(plugins.markdown.contains("installed disabled"));
    assert!(plugins.markdown.contains("not Logseq or Obsidian plugins"));
}

#[test]
fn guide_explains_page_title_identity_and_files_outside_page_directory() {
    let _integration_guard = crate::integration_lock();
    let tips = bundled_guide_pages()
        .into_iter()
        .find(|page| page.title == "Features/Tips & shortcuts")
        .expect("tips guide is bundled");
    assert!(tips.markdown.contains("title:: Project/Roadmap"));
    assert!(tips
        .markdown
        .contains("keeps the file at its existing path"));
    assert!(tips.markdown.contains("archive/"));
    assert!(tips.markdown.contains(":hidden [\"archive/private\"]"));
    assert!(tips.markdown.contains("non-Latin keyboard layout"));
    assert!(tips.markdown.contains("AZERTY and Dvorak"));
    assert!(tips
        .markdown
        .contains("Text you type keeps the selected language"));
}

#[test]
fn guide_explains_grid_edit_first() {
    let _integration_guard = crate::integration_lock();
    let sheets = bundled_guide_pages()
        .into_iter()
        .find(|p| p.title == "Features/Sheets")
        .expect("sheets guide is bundled");
    for instruction in [
        "Editing a grid",
        "Single-click",
        "reading order",
        "first child",
        "Tab",
        "Shift+Tab",
        "removes that empty child",
        "Esc",
        "keeps your text",
        "ruling",
    ] {
        assert!(
            sheets.markdown.contains(instruction),
            "missing {instruction}"
        );
    }
}

#[test]
fn guide_explains_favorites_groups_nesting_and_page_storage() {
    let _integration_guard = crate::integration_lock();
    let tips = bundled_guide_pages()
        .into_iter()
        .find(|page| page.title == "Features/Tips & shortcuts")
        .expect("tips guide is bundled");
    assert!(tips.markdown.contains("+ New group"));
    assert!(tips.markdown.contains("to any depth"));
    assert!(tips.markdown.contains("tine.favorites:: true"));
    assert!(tips.markdown.contains("config.edn :favorites"));
}

#[test]
fn guide_explains_following_the_link_at_the_caret() {
    let _integration_guard = crate::integration_lock();
    // GH #274: Ctrl+O / Ctrl+Shift+O follow the link nearest the caret.
    let tips = bundled_guide_pages()
        .into_iter()
        .find(|page| page.title == "Features/Tips & shortcuts")
        .expect("tips guide is bundled");
    assert!(tips.markdown.contains("**Ctrl+O** opens that page"));
    assert!(tips
        .markdown
        .contains("**Ctrl+O** opens what a click on it opens"));
    assert!(tips
        .markdown
        .contains("**Ctrl+Shift+O** opens it in the right sidebar"));
    // GH #262: the Ctrl+A ladder from text to subtree to the whole page.
    assert!(tips
        .markdown
        .contains("press it again to select the block with its children"));
    // GH #480: the menu route above a bullet that owns its Enter key.
    assert!(tips.markdown.contains("choose **Insert block above**"));
    // GH #352: the export content choice names its output.
    assert!(tips
        .markdown
        .contains("choose **Plain text** for the text as displayed"));
    // GH #522: the palette resets interface zoom.
    assert!(tips.markdown.contains("**Reset interface zoom**"));
    // GH #523: unbinding keeps the command; Reset restores the default.
    assert!(tips.markdown.contains("**Unbind**"));
    assert!(tips.markdown.contains("**Reset** restores its default"));
    let capture = bundled_guide_pages()
        .into_iter()
        .find(|page| page.title == "Features/Quick capture")
        .expect("capture guide is bundled");
    assert!(capture.markdown.contains("**File capture** button"));
}

#[test]
fn guide_explains_margin_comments() {
    let _integration_guard = crate::integration_lock();
    // Margin dialogue slice 1 (vision 2026-10 §3.7): Ctrl/Cmd+R comments on a
    // selection as a `tine.quote::` child; a stale quote is kept, never dropped.
    let tips = bundled_guide_pages()
        .into_iter()
        .find(|page| page.title == "Features/Tips & shortcuts")
        .expect("tips guide is bundled");
    assert!(tips.markdown.contains("## Comment on a passage — Ctrl+R"));
    for workflow in [
        "selection toolbar's **Comment** button",
        "Comment and reply editors hide every `tine.*` property",
        "speech bubble at the right edge",
        "click its **Reply…** box at the bottom",
        "**Enter** and **Shift+Enter** insert a line break",
        "**Escape** or **Cancel** discards the draft",
        "empty reply creates no block and does not save the page",
        "short quote inside that same thread",
        "deletes that comment and its replies",
        "**Ctrl/Cmd+Z** restores them together",
        "**Find in page** shows them again too when it reaches a comment",
    ] {
        assert!(
            tips.markdown.contains(workflow),
            "missing comment workflow: {workflow}"
        );
    }
    assert!(tips
        .markdown
        .contains("select a few words and press **Ctrl/Cmd+R**"));
    assert!(tips
        .markdown
        .contains("an ordinary child bullet carrying a `tine.quote::` property"));
    assert!(tips
        .markdown
        .contains("**Comment on selection** in the command palette"));
    assert!(tips
        .markdown
        .contains("right-clicking words you have selected in a block's text"));
    assert!(tips
        .markdown
        .contains("struck through with **quoted text changed**"));
    assert!(tips
        .markdown
        .contains("A bullet with a `tine.author::` property"));
    // Comment identity (D-20261017-LD1): the "Your name" setting.
    assert!(tips.markdown.contains("**Settings > Editor > Your name**"));
    assert!(tips
        .markdown
        .contains("saved with `tine.author:: <your name>`"));
    // tine#841: the one-time question in a git graph, and what Skip does.
    assert!(tips.markdown.contains("In a graph that is under git, the first comment or reply you write without a name asks **How should your comments be signed?** once"));
    assert!(tips
        .markdown
        .contains("**Skip** writes the comment without it and Tine does not ask again"));
    // GH #891: comments are annotations; the name chip opens the block menu.
    assert!(tips.markdown.contains("Comments cannot be dragged"));
    assert!(tips
        .markdown
        .contains("Right-click the name chip (long-press on a phone) for the block menu"));
    // D-20261107-MC3 §§5–7: width tiers and live annotation entry points.
    assert!(tips
        .markdown
        .contains("shows threads in a column on the right"));
    assert!(tips
        .markdown
        .contains("**Enter** and **Shift+Enter** insert a line break"));
    // D-20261108-MC7/MC8: hover opens the popover; no rail and no counts; only
    // an unhighlightable thread keeps a marker; the In a popup display choice.
    assert!(!tips.markdown.contains("slim passage rail"));
    assert!(tips
        .markdown
        .contains("hover the highlighted words to open their thread in a live popover"));
    assert!(tips
        .markdown
        .contains("a click on the words still places the caret"));
    assert!(tips
        .markdown
        .contains("its block shows a small comment marker that opens it"));
    assert!(tips
        .markdown
        .contains("A block shows no count of its own comments."));
    assert!(tips
        .markdown
        .contains("**In a popup** works the same at every width, including Wide mode"));
    // DESIGN §12: the open-threads review is a sidebar query; unread is the change mark.
    assert!(tips.markdown.contains("**Review all open comments.**"));
    assert!(tips.markdown.contains("Review open comments on this page"));
    assert!(tips
        .markdown
        .contains("(and (property tine.quote) (not (property tine.resolved true)))"));
    assert!(tips.markdown.contains("**N below, M changed**"));
    assert!(tips.markdown.contains("Graphs without git show no marks."));
    assert!(tips.markdown.contains("live popover"));
    assert!(tips.markdown.contains("bottom sheet"));
    assert!(tips.markdown.contains("swipe between passages"));
}

#[test]
fn pdf_guide_explains_conflict_discard_and_crop_cleanup_retry() {
    let _integration_guard = crate::integration_lock();
    let pdf = bundled_guide_pages()
        .into_iter()
        .find(|page| page.title == "Features/PDF annotation")
        .expect("PDF guide is bundled");
    assert!(pdf.markdown.contains("Discard my changes"));
    assert!(pdf.markdown.contains("Retry cleanup"));
    assert!(pdf.markdown.contains("A bare full path works the same way"));
}

fn extract_page_links(markdown: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = markdown;
    while let Some(i) = rest.find("[[") {
        let after = &rest[i + 2..];
        let Some(j) = after.find("]]") else { break };
        out.push(after[..j].trim().to_string());
        rest = &after[j + 2..];
    }
    out
}

#[test]
fn guide_link_set_is_closed_over_demo_pages() {
    let _integration_guard = crate::integration_lock();
    let guide: HashSet<String> = GUIDE_TEMPLATES
        .iter()
        .map(|t| tine_names::page_key(t.title).into_string())
        .collect();
    let demo: HashSet<String> = GUIDE_TEMPLATES
        .iter()
        .map(|t| tine_names::page_key(t.title).into_string())
        .collect();
    for template in GUIDE_TEMPLATES {
        for target in extract_page_links(template.markdown) {
            let key = tine_names::page_key(&target);
            if demo.contains(key.as_str()) {
                assert!(guide.contains(key.as_str()), "guide page {:?} links to demo page {:?}, which is not in GUIDE_TEMPLATES — the link dangles in the in-app guide and in copy-into-graph. Add it to GUIDE_TEMPLATES.", template.title, target);
            }
        }
    }
}

#[test]
fn guide_copy_rewrites_interguide_page_refs_only() {
    let _integration_guard = crate::integration_lock();
    let copied = [
        "Tine Guide",
        "Features/Sheets",
        "Features/Formulas",
        "Features/Quick capture",
        "Features/PDF annotation",
        "Features/Plugins",
        "Features/Tips & shortcuts",
        "Feature showcase",
    ];
    let index = GUIDE_TEMPLATES
        .iter()
        .find(|p| p.title == "Tine Guide")
        .unwrap()
        .markdown;
    let mut sample = index.to_string();
    sample.push_str("\n- [[Martin]] #demo #sheets-demo\n- [read showcase]([[Feature showcase]])\n- {{embed [[Features/Tips & shortcuts]]}}\n- {{query [[Features/Quick capture]]}}\n");
    let pairs = (copied.iter()).map(|title| (title, guide_copy_page_name(title.trim())));
    let renames = tine_names::rename::RenameMap::new(pairs, None);
    let out = rewrite_bundled_guide_links(&sample, &renames, tine_store::query_rename_macros());
    assert!(
        out.contains("[[tine-guide/Features/Sheets]]"),
        "index link was not rewritten: {out}"
    );
    assert!(
        out.contains("[read showcase]([[tine-guide/Feature showcase]])"),
        "labelled page link was not rewritten: {out}"
    );
    assert!(
        out.contains("{{embed [[tine-guide/Features/Tips & shortcuts]]}}"),
        "embed page link was not rewritten: {out}"
    );
    assert!(
        out.contains("{{query [[tine-guide/Features/Quick capture]]}}"),
        "query page link was not rewritten: {out}"
    );
    assert!(
        out.contains("[[Martin]] #demo #sheets-demo"),
        "non-guide refs must stay verbatim: {out}"
    );
}

#[test]
fn copy_guide_into_graph_writes_whole_lowercase_namespace_and_assets() {
    let _integration_guard = crate::integration_lock();
    let dir = scratch("whole");
    fs::create_dir_all(dir.join("pages")).unwrap();
    let store = open(&dir);
    let host = crate::test_host(&store);
    let copied = guide::copy_guide_into_graph(&store, &host, "Features/Sheets").unwrap();
    assert_eq!(copied.name, "tine-guide/Features/Sheets");
    assert!(copied.created);
    assert_eq!(copied.created_pages.len(), GUIDE_TEMPLATES.len());
    assert!(copied.skipped_pages.is_empty());
    assert_eq!(copied.copied_assets, vec!["quick-capture.png".to_string()]);
    for template in bundled_guide_pages() {
        let name = guide_copy_page_name(&template.title);
        let id = page_id(&store, &name);
        assert!(
            store
                .path_for_os_handoff(&id.file(), false)
                .unwrap()
                .is_file(),
            "missing copied guide page {name}"
        );
        let dto = store.page(&id).unwrap().doc;
        assert_eq!(dto.name, name);
        assert!(
            !dto.read_only && !dto.guide,
            "copied guide page must be normal/editable: {name}"
        );
    }
    let index = fs::read_to_string(
        store
            .path_for_os_handoff(&page_id(&store, "tine-guide/Tine Guide").file(), false)
            .unwrap(),
    )
    .unwrap();
    assert!(index.contains("[[tine-guide/Features/Sheets]]"));
    assert!(!index.contains("[[Features/Sheets]]"));
    assert!(dir.join("assets/quick-capture.png").is_file());
}

#[test]
fn recopy_guide_skips_existing_pages_without_clobbering_user_edits() {
    let _integration_guard = crate::integration_lock();
    let dir = scratch("recopy");
    fs::create_dir_all(dir.join("pages")).unwrap();
    let store = open(&dir);
    let host = crate::test_host(&store);
    guide::copy_guide_into_graph(&store, &host, "Tine Guide").unwrap();
    let edited = guide_copy_page_name("Features/Sheets");
    let edited_path = store
        .path_for_os_handoff(&page_id(&store, &edited).file(), false)
        .unwrap();
    atomic_write(&dir, &edited_path, b"- user edits stay\n");
    store.refresh(tine_store::Depth::Stamps).unwrap();
    let before: HashMap<String, String> = GUIDE_TEMPLATES
        .iter()
        .map(|template| {
            let name = guide_copy_page_name(template.title);
            let path = store
                .path_for_os_handoff(&page_id(&store, &name).file(), false)
                .unwrap();
            (name, fs::read_to_string(path).unwrap())
        })
        .collect();
    // The Guide page the reader is on names it as well as its title does.
    let shown = "Tine-guide/Features/Sheets";
    let existing = guide::copy_guide_into_graph(&store, &host, shown).unwrap();
    assert_eq!(existing.name, edited);
    assert!(!existing.created);
    assert!(existing.created_pages.is_empty());
    assert_eq!(existing.skipped_pages.len(), GUIDE_TEMPLATES.len());
    for (name, body) in before {
        let path = store
            .path_for_os_handoff(&page_id(&store, &name).file(), false)
            .unwrap();
        assert_eq!(
            fs::read_to_string(path).unwrap(),
            body,
            "recopy clobbered {name}"
        );
    }
    assert_eq!(
        fs::read_to_string(edited_path).unwrap(),
        "- user edits stay\n"
    );
}

#[cfg(unix)]
#[test]
fn copy_guide_rejects_pages_directory_symlink_swap() {
    let _integration_guard = crate::integration_lock();
    use std::os::unix::fs::symlink;
    let dir = scratch("pages-swap");
    let outside = scratch("pages-outside");
    fs::create_dir_all(dir.join("pages")).unwrap();
    let store = open(&dir);
    let host = crate::test_host(&store);
    fs::remove_dir(dir.join("pages")).unwrap();
    symlink(&outside, dir.join("pages")).unwrap();
    assert!(guide::copy_guide_into_graph(&store, &host, "Tine Guide").is_err());
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn copy_guide_rejects_assets_directory_symlink_swap() {
    let _integration_guard = crate::integration_lock();
    use std::os::unix::fs::symlink;
    let dir = scratch("assets-swap");
    let outside = scratch("assets-outside");
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::create_dir_all(dir.join("assets")).unwrap();
    let store = open(&dir);
    let host = crate::test_host(&store);
    fs::remove_dir(dir.join("assets")).unwrap();
    symlink(&outside, dir.join("assets")).unwrap();
    assert!(guide::copy_guide_into_graph(&store, &host, "Tine Guide").is_err());
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
}

#[test]
fn guide_explains_missing_links_and_old_web_engines() {
    let _integration_guard = crate::integration_lock();
    let pages = bundled_guide_pages();
    let links = &pages
        .iter()
        .find(|p| p.title == "Reference/Pages, links, references, and search")
        .unwrap()
        .markdown;
    let platforms = &pages
        .iter()
        .find(|p| p.title == "Reference/Platforms and mobile")
        .unwrap()
        .markdown;
    assert!(links.contains("dotted underline") && links.contains("create the page"));
    assert!(platforms.contains("too old") && platforms.contains("startup"));
    assert!(platforms.contains("macOS 12.3") && platforms.contains("updating the Safari app"));
    assert!(platforms.contains("signed and notarized") && !platforms.contains("unsigned"));
}

#[test]
fn guide_explains_phone_drawer_motion() {
    let _integration_guard = crate::integration_lock();
    let pages = bundled_guide_pages();
    for title in ["Reference/Platforms and mobile", "Start/Where things are"] {
        let page = pages.iter().find(|page| page.title == title).unwrap();
        assert!(page.markdown.contains("slide in and out"));
        assert!(page.markdown.contains("Reduce Motion"));
        assert!(page.markdown.contains("instant"));
        assert!(page.markdown.contains("immediately"));
    }
}

#[test]
fn guide_explains_query_sort_search_retry_and_print_refusal() {
    let _integration_guard = crate::integration_lock();
    let pages = bundled_guide_pages();
    let page = |title: &str| {
        &pages
            .iter()
            .find(|page| page.title == title)
            .unwrap()
            .markdown
    };
    assert!(page("Features/Sheets").contains("**Table-only sort**"));
    assert!(page("Features/Sheets").contains("clear that local order"));
    assert!(page("Features/Sheets").contains("repeated aggregate entries"));
    assert!(page("Workflows/Find and revisit").contains("**Retry**"));
    assert!(page("Workflows/Find and revisit").contains("**Searching blocks…**"));
    assert!(page("Workflows/Find and revisit").contains("**No matched blocks**"));
    assert!(page("Reference/Files, external edits, and backups").contains("**Print query limit**"));
    assert!(page("Reference/Files, external edits, and backups")
        .contains("supersedes the pending export"));
    assert!(page("Reference/Files, external edits, and backups")
        .contains("also while one of its blocks is open in the editor"));
}

#[test]
fn guide_says_the_launch_backup_waits_for_a_quiet_start() {
    let _integration_guard = crate::integration_lock();
    let pages = bundled_guide_pages();
    let files = &pages
        .iter()
        .find(|p| p.title == "Reference/Files, external edits, and backups")
        .unwrap()
        .markdown;
    assert!(
        files.contains("once opening has gone quiet") && files.contains("at most three minutes")
    );
    assert!(!files.contains("about a second after opening"));
    assert!(files.contains("Even while you keep editing"));
    assert!(files.contains("only a successful commit does"));
    assert!(files.contains("this device's status below each explanation"));
}

#[test]
fn guide_explains_hierarchy_queries_and_empty_relations() {
    let _integration_guard = crate::integration_lock();
    let page = bundled_guide_pages()
        .into_iter()
        .find(|page| page.title == "Workflows/Find and revisit")
        .unwrap();
    for meaning in [
        "`parent` (direct parent)",
        "`ancestors` (all parents above)",
        "`descendants` (all blocks below, at any depth)",
        "the result is the anchor block",
        "`any` is false and `none` and `every` are true",
        "any(ancestors, content match 'project')",
    ] {
        assert!(
            page.markdown.contains(meaning),
            "missing hierarchy query guidance: {meaning}"
        );
    }
}

/// OG-G (checkpoint-5 mess lane): the Guide described behaviour og no longer
/// has. Each assertion pins the current behaviour by a positive phrase and
/// rejects the stale one: /query opens the condition list with the chooser
/// closed (Martin 2026-10-03, UI-OG-GH619-SLASH-QUERY-CHOOSER), the query text
/// sits behind "Edit as text" (UI-OG-GH619-EDIT-AS-TEXT), a condition can be
/// dragged into another group (UI-OG-GH619-DRAG-BETWEEN-GROUPS), scheduled and
/// deadline ranges save as `{{tine-query …}}`, and the conflicts list
/// is remembered in the launch cache.
#[test]
fn guide_describes_the_current_query_sheet_and_conflict_list() {
    let _integration_guard = crate::integration_lock();
    let page = |title: &str| {
        GUIDE_TEMPLATES
            .iter()
            .find(|template| template.title == title)
            .unwrap_or_else(|| panic!("Guide page {title:?} is not bundled"))
            .markdown
    };
    let queries = page("Features/Queries");
    let find = page("Workflows/Find and revisit");
    for (name, text) in [("Queries", queries), ("Find and revisit", find)] {
        assert!(
            text.contains(
                "opens the query sheet on its empty condition list; press **+ Add condition**"
            ),
            "{name}: /query opens the condition list and the user presses + Add condition"
        );
        assert!(
            !text.contains("field chooser ready"),
            "{name}: /query no longer opens the field chooser by itself"
        );
    }
    assert!(find.contains("Open **⋯ → Edit as text**"));
    assert!(find.contains("The real results remain below the editor as your live preview"));
    assert!(
        !find.contains("It is always there"),
        "the query text is behind Edit as text"
    );
    assert!(find.contains("Drop the handle onto another group to move the condition into it"));
    assert!(!find.contains("only ever reorders within one list"));
    let model = page("Reference/Tine query model");
    assert!(model.contains("**Tine-only features** (scheduled and deadline ranges,"));
    assert!(model.contains("{{tine-query @block scheduled between today and '+7d'}}"));
    assert!(!model.contains("Scheduled and deadline *ranges* are not on this list"));
    let tips = page("Features/Tips & shortcuts");
    assert!(!tips.contains("Nothing is stored"));
    assert!(tips.contains("its own disposable launch cache"));
    assert_eq!(
        tips.matches("- **Code blocks**:").count(),
        1,
        "the Code blocks tip is written once"
    );
}
