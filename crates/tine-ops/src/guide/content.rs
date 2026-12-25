//! Bundled Guide content: the canonical Guide pages and the embedded assets.
//! Pure data; `tine_ops::guide` writes it into a graph. It sits
//! downstream of `tine-index` so that editing a Guide page rebuilds only this
//! crate and its consumers. The new-graph `logseq/config.edn` is not Guide
//! content: the store writes it for every new graph
//! (`tine_config::NEW_GRAPH_CONFIG_EDN`).

use tine_index::model::PageDto;
use tine_index::projection::markdown_page_dto;

#[derive(Debug, Clone, serde::Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GuidePage {
    pub title: String,
    pub markdown: String,
    #[cfg_attr(feature = "ts", ts(type = "import(\"../types\").PageDto"))]
    pub page: PageDto,
}

pub fn bundled_guide_pages() -> Vec<GuidePage> {
    GUIDE_TEMPLATES
        .iter()
        .map(|t| {
            let mut page = markdown_page_dto(&guide_page_name(t.title), t.title, t.markdown);
            page.read_only = true;
            page.guide = true;
            GuidePage {
                title: t.title.to_string(),
                markdown: t.markdown.to_string(),
                page,
            }
        })
        .collect()
}

/// The capture-window screenshot embedded by the quick-capture page.
pub const QUICK_CAPTURE_PNG: &[u8] = include_bytes!("templates/assets/quick-capture.png");

/// In-memory namespace for bundled, read-only guide pages. These pages are
/// rendered live in the running app but are not graph files.
pub const GUIDE_DISPLAY_PREFIX: &str = "Tine-guide/";

/// Real graph namespace used only by the explicit guide-copy action.
pub const GUIDE_COPY_PREFIX: &str = "tine-guide/";

/// One canonical manifest feeds all three Guide surfaces: the onboarding graph,
/// the in-app read-only Guide, and the generated website demo. Keeping the list
/// in one place prevents a page from silently disappearing from one surface.
pub struct GuideTemplate {
    pub title: &'static str,
    pub markdown: &'static str,
}

pub const GUIDE_TEMPLATES: &[GuideTemplate] = &[
    GuideTemplate {
        title: "Tine Guide",
        markdown: include_str!("templates/guide.md"),
    },
    // Welcome + Roadmap are link/block-ref targets of the other guide pages
    // (showcase → [[Welcome to Tine]]; welcome → [[Project/Roadmap]] + a block
    // over on Roadmap). The guide set must stay *closed* under its own links, or
    // those links dangle in the in-app guide and in the copied-into-graph copy.
    // The `guide_link_set_is_closed` test enforces this invariant.
    GuideTemplate {
        title: "Welcome to Tine",
        markdown: include_str!("templates/welcome.md"),
    },
    GuideTemplate {
        title: "Features/Sheets",
        markdown: include_str!("templates/sheets.md"),
    },
    GuideTemplate {
        title: "Features/Queries",
        markdown: include_str!("templates/queries.md"),
    },
    GuideTemplate {
        title: "Features/Formulas",
        markdown: include_str!("templates/formulas.md"),
    },
    GuideTemplate {
        title: "Features/Quick capture",
        markdown: include_str!("templates/quick-capture.md"),
    },
    GuideTemplate {
        title: "Features/PDF annotation",
        markdown: include_str!("templates/pdf.md"),
    },
    GuideTemplate {
        title: "Features/Share pages",
        markdown: include_str!("templates/share-pages.md"),
    },
    GuideTemplate {
        title: "Features/Plugins",
        markdown: include_str!("templates/plugins.md"),
    },
    GuideTemplate {
        title: "Features/Tips & shortcuts",
        markdown: include_str!("templates/tips.md"),
    },
    GuideTemplate {
        title: "Feature showcase",
        markdown: include_str!("templates/showcase.md"),
    },
    GuideTemplate {
        title: "Project/Roadmap",
        markdown: include_str!("templates/roadmap.md"),
    },
    GuideTemplate {
        title: "Workflows/Structure repeated information",
        markdown: include_str!("templates/structure-repeated-information.md"),
    },
    GuideTemplate {
        title: "Reference/Files, external edits, and backups",
        markdown: include_str!("templates/files-external-edits-backups.md"),
    },
    GuideTemplate {
        title: "Start/Bring an existing graph",
        markdown: include_str!("templates/bring-existing-graph.md"),
    },
    GuideTemplate {
        title: "Reference/Troubleshooting and recovery",
        markdown: include_str!("templates/troubleshooting-recovery.md"),
    },
    GuideTemplate {
        title: "Workflows/Capture and plan your day",
        markdown: include_str!("templates/capture-plan-day.md"),
    },
    GuideTemplate {
        title: "Reference/Journals, tasks, and scheduling",
        markdown: include_str!("templates/journals-tasks-scheduling.md"),
    },
    GuideTemplate {
        title: "Workflows/Find and revisit",
        markdown: include_str!("templates/find-and-revisit.md"),
    },
    GuideTemplate {
        title: "Reference/Pages, links, references, and search",
        markdown: include_str!("templates/pages-links-references-search.md"),
    },
    GuideTemplate {
        title: "Workflows/Research a document",
        markdown: include_str!("templates/research-document.md"),
    },
    GuideTemplate {
        title: "Start/Where things are",
        markdown: include_str!("templates/where-things-are.md"),
    },
    GuideTemplate {
        title: "Workflows/Keep context visible",
        markdown: include_str!("templates/keep-context-visible.md"),
    },
    GuideTemplate {
        title: "Workflows/Extend Tine",
        markdown: include_str!("templates/extend-tine.md"),
    },
    GuideTemplate {
        title: "Workflows/Customize Tine's look",
        markdown: include_str!("templates/customize-look.md"),
    },
    GuideTemplate {
        title: "Reference/Tine query model",
        markdown: include_str!("templates/query-model.md"),
    },
    GuideTemplate {
        title: "Reference/Command line",
        markdown: include_str!("templates/command-line.md"),
    },
    GuideTemplate {
        title: "Reference/Platforms and mobile",
        markdown: include_str!("templates/platforms-and-mobile.md"),
    },
];

pub struct GuideAsset {
    pub name: &'static str,
    pub bytes: &'static [u8],
}

/// Every embedded asset the Guide templates reference: top-level names, sorted,
/// no duplicates. `asset_manifest_tests` checks this against the templates, so
/// the copy path writes the list directly without scanning them at runtime.
pub const GUIDE_ASSETS: &[GuideAsset] = &[GuideAsset {
    name: "quick-capture.png",
    bytes: QUICK_CAPTURE_PNG,
}];

pub fn guide_page_name(title: &str) -> String {
    format!("{GUIDE_DISPLAY_PREFIX}{title}")
}

pub fn guide_copy_page_name(title: &str) -> String {
    format!("{GUIDE_COPY_PREFIX}{title}")
}

pub fn guide_link_renames() -> tine_names::rename::RenameMap {
    let pairs = GUIDE_TEMPLATES
        .iter()
        .map(|template| (template.title, guide_copy_page_name(template.title)));
    tine_names::rename::RenameMap::new(pairs, None)
}

pub fn rewrite_bundled_guide_links(
    markdown: &str,
    renames: &tine_names::rename::RenameMap,
    queries: &dyn tine_names::rename::QueryMacros,
) -> String {
    let at = tine_names::refs::RenameFormat::new("pages/Page.md", queries);
    tine_names::refs::rename_rewrite(markdown, false, renames, at)
}

#[cfg(test)]
mod journal_guide_tests {
    #[test]
    fn journals_shift_click_and_ordinary_navigation_are_documented() {
        let journals = include_str!("templates/journals-tasks-scheduling.md");
        assert!(journals.contains("**Shift-click Journals** in the left sidebar or toolbar"));
        assert!(journals.contains("right sidebar without leaving the main page"));
        assert!(journals.contains("A plain click or **g j** still opens the multi-day feed"));
        // GH #1050: Journals takes the page-link modifiers.
        assert!(journals.contains(
            "**Ctrl/Cmd-click** or middle-click Journals opens the feed in a background tab"
        ));
        assert!(journals.contains("**Alt-click** opens it in the other pane"));
        assert!(journals.contains("when the feed is already open, these clicks bring it forward"));
    }

    /// CM-DAYFILE (D-20261111-CMR14): a date-named page file is its day.
    #[test]
    fn a_date_named_page_file_is_documented_as_its_day() {
        let journals = include_str!("templates/journals-tasks-scheduling.md");
        assert!(journals.contains("A date is always a day's journal, never an ordinary page."));
        assert!(journals.contains("is that day's journal where it lies"));
        assert!(journals.contains("your edits of the day are saved into that file"));
        assert!(journals.contains("the one in `journals/` is shown"));
        assert!(journals.contains("A day without a file gets its new file in `journals/`."));
        assert!(journals.contains("it can lose its date and leave the feed"));
        assert!(journals.contains("opens as an undated journal under its filename stem"));
        assert!(journals.contains("Elsewhere it opens as an ordinary page"));
        assert!(journals.contains("open and edit the original file by its path"));
        assert!(journals.contains("Editing the padded date creates a separate journal file"));
    }

    #[test]
    fn sidebar_commands_are_documented() {
        let journals = include_str!("templates/journals-tasks-scheduling.md");
        let context = include_str!("templates/keep-context-visible.md");
        assert!(journals.contains("**Open today's journal in right sidebar**"));
        assert!(context.contains("**Open current page in right sidebar**"));
        assert!(context.contains("**Open today's journal in right sidebar**"));
        assert!(context.contains("neither has a key until you assign one"));
        assert!(context.contains("**Alt-click** any `[[link]]`"));
        let reference = include_str!("templates/pages-links-references-search.md");
        assert!(reference
            .contains("**Ctrl/Cmd+click** or **middle-click** opens it in a background tab"));
        assert!(reference.contains("**Alt+click** opens it in the other pane"));
    }

    #[test]
    fn reference_change_notices_offer_undo() {
        let reference = include_str!("templates/pages-links-references-search.md");
        assert!(
            reference.contains("Deleting referenced blocks or merging them with Backspace/Delete")
        );
        assert!(reference.contains("with **Undo** to restore the blocks and their ids"));
    }

    #[test]
    fn unlinked_references_say_they_are_found_on_opening() {
        // Cost audit 2026-11-02 row 6a: nothing is computed while folded.
        let reference = include_str!("templates/pages-links-references-search.md");
        assert!(reference.contains("they are looked for only when you open the section"));
    }

    #[test]
    fn the_language_setting_says_where_it_is_and_what_it_never_translates() {
        let places = include_str!("templates/where-things-are.md");
        assert!(places.contains("**Appearance** starts with Language, Toolbar and Mode"));
        assert!(places.contains("Settings search reveals these controls too"));
        assert!(places.contains("**System default** follows your system's language"));
        assert!(
            places.contains("Your notes, page names, properties and queries are never translated")
        );
    }

    #[test]
    fn search_workspace_and_find_explain_visible_views_and_destinations() {
        let reference = include_str!("templates/pages-links-references-search.md");
        let tips = include_str!("templates/tips.md");
        assert!(reference.contains("split panes and expanded right-sidebar items"));
        assert!(reference.contains("pane order then sidebar stack order"));
        assert!(reference.contains("Clicking a result opens a new tab and keeps Search unchanged"));
        assert!(reference.contains("Page results offer the same right-click menu"));
        assert!(tips.contains("**Enter** / **Shift+Enter** move forward / backward"));
        assert!(tips.contains("In a Search tab, clicking a result opens a new tab"));
        // GH #796: where a plain click or Enter opens a Search-tab result is a setting.
        assert!(reference.contains("**Settings → Editor → Advanced → Search results open in**"));
        assert!(reference.contains("**New tab** is the default"));
        assert!(
            tips.contains("**Settings → Editor → Advanced → Search results open in → This tab**")
        );
    }

    #[test]
    fn find_and_replace_is_documented() {
        let reference = include_str!("templates/pages-links-references-search.md");
        let revisit = include_str!("templates/find-and-revisit.md");
        let tips = include_str!("templates/tips.md");
        for detail in [
            "**Replace with**",
            "**Replace all**",
            "as one **Undo** step",
            "a link's address (unless a property row shows it as plain text) and hidden properties such as `id::` are never changed",
            "A footnote's name changes only with **Replace all**",
            "a bare file path in an `icon::` property stays as it is",
            "**⋯** menu → **Find in page**",
        ] {
            assert!(
                reference.contains(detail),
                "missing find/replace detail: {detail}"
            );
        }
        assert!(revisit.contains("**⋯** menu → **Find in page**"));
        assert!(tips.contains("**Replace** and **Replace all**"));
    }

    #[test]
    fn workspace_windows_are_documented() {
        let context = include_str!("templates/keep-context-visible.md");
        assert!(context.contains("**Show Workspaces** in **Settings → Appearance → Advanced**"));
        assert!(context.contains("hiding them does not delete them"));
        assert!(context.contains("This preference belongs to this device"));
        for detail in [
            "## Open a page in its own window",
            "New windows use the size of the last page window you resized",
            "**Open in new window**",
            "**Open current page in new window**",
            "It has no left or right sidebar.",
            "text you just typed is kept",
            "the ones that were open come back",
            "Switching to another graph closes them.",
        ] {
            assert!(
                context.contains(detail),
                "missing workspace-window Guide detail: {detail}"
            );
        }
    }

    #[test]
    fn keyboard_block_commands_are_documented() {
        // R2 B1 (GH #513, #576, #448, #379, #634, #525, #633): every command
        // that ships without a default key must be findable in the Guide by
        // the label the palette and Settings show.
        let tips = include_str!("templates/tips.md");
        for label in [
            "Ctrl/Cmd+Shift+V",
            "Option+Shift+Cmd+V",
            "Edit → Paste and Match Style",
            "except while a word is being composed",
            "Paste as link",
            "Duplicate block below (with children)",
            "Duplicate block above (with children)",
            "Insert child block",
            "Collapse (one level)",
            "Expand (one level)",
            "Set depth 0",
            "Set depth 9",
            "Depth 2 opens the block and its children and folds the grandchildren",
            "once its children are all folded",
            "a folded block opens by itself first",
            "Copy block refs of the selected blocks",
            "Search for the selected text",
        ] {
            assert!(
                tips.contains(label),
                "Guide is missing keyboard command: {label}"
            );
        }
        for outcome in [
            "each further press opens the next level",
            "ignoring leaves",
            "each press is one Undo step",
            "when a press folds or opens the results themselves, it also reaches writable results not drawn yet",
        ] {
            assert!(
                tips.contains(outcome),
                "missing progressive expansion outcome: {outcome}"
            );
        }
        let search = include_str!("templates/pages-links-references-search.md");
        for outcome in [
            "press **ArrowDown**",
            "page and block results",
            "scroll the highlighted row",
            "**Shift+Enter**",
            "**Ctrl/Cmd+Enter**",
            "**Alt+Enter**",
            "on the first result returns to the search box",
            "does not wrap around",
        ] {
            assert!(
                search.contains(outcome),
                "missing Search keyboard outcome: {outcome}"
            );
        }
    }

    #[test]
    fn page_icon_property_remains_editable_in_the_guide() {
        let reference = include_str!("templates/pages-links-references-search.md");
        assert!(
            reference.contains("`tine.icon::` property stays visible in the page-properties block")
        );
        assert!(reference.contains("click its row to edit it"));
        for detail in [
            "**Set page icon…**",
            "**Remove page icon**",
            "emoji or short text",
            "including external file changes",
            "`#+tine.icon:`",
            "A page with no `tine.icon::` uses its `icon::` property instead",
            "`tine.icon::` wins",
        ] {
            assert!(
                reference.contains(detail),
                "Guide is missing page icon capability: {detail}"
            );
        }
    }

    #[test]
    fn tab_and_sidebar_actions_are_documented() {
        let favorites = include_str!("templates/find-and-revisit.md");
        for detail in [
            "**Favourite block**",
            "a `((uuid))` row",
            "clicking zooms into that block",
            "never add `favorite::` properties",
            "**Write favorites to config.edn**",
            "Delete the page to go back to the `config.edn` list",
        ] {
            assert!(
                favorites.contains(detail),
                "missing block favorites guidance: {detail}"
            );
        }
        let previews = include_str!("templates/pages-links-references-search.md");
        for detail in [
            "a preview of its blocks",
            // D-20261023-VQ: the preview's blocks are live and editable in place.
            "click a block's text to edit it right there",
            "the first **Esc** ends the edit and the next one closes the preview",
            // GH #735: Logseq's hover delay and height cap, and page-faithful content.
            "opens after a one-second pause",
            "**Hover preview delay**",
            "seconds (default **1**)",
            "Touch long-press keeps its own delay",
            // GH #824 / D-20261110-TT: Logseq's `:ui/enable-tooltip?` as a Settings switch.
            "**Reference previews**",
            "never open a preview, and on a touch screen holding a page link or tag opens its menu instead",
            "`:ui/enable-tooltip?` in `config.edn`, as in Logseq",
            "It stops at 600 pixels or half the window, whichever is taller",
            "shows code blocks, callouts, quotes and folds the way the page does",
            "Its arrow folds or unfolds the source block",
            "Undo restores both",
            "the fold stays local to the preview",
            "**Open source**",
            "source page's title and page properties",
            "These actions switch to the new tab",
            "preview stays open while its **… → Page actions** menu is open",
            "keeps your current tab active and confirms **Opened in a new tab**",
            "it is listed under **Open tabs** in the left sidebar",
            "Block embed breadcrumbs",
            // GH #779: the trail's parent crumbs are links.
            "Each parent in the trail opens that block when you click it",
            // GH #417/#418: per-occurrence actions on references and embeds.
            "**Edit link** and **Remove reference**",
            // D-20261019-QC(5): OG's Replace with text / embed on a block reference.
            "**Replace with text**, **Replace with embed**, **Edit link** and **Remove reference**",
            "a labelled reference `[label](((id)))` is replaced whole, label included",
            "Hover an embed to show **Edit link**, **Open source** and **Remove**",
            "never the embedded page or block, and **Undo** brings it back",
            "the same buttons appear while you edit a block inside the embed",
        ] {
            assert!(
                previews.contains(detail),
                "missing reference guidance: {detail}"
            );
        }
        let context = include_str!("templates/keep-context-visible.md");
        for detail in [
            "**Close others**, **Collapse others**",
            "its ✕ closes it",
            "sidebar header's ⋯ menu offers **Collapse all**, **Expand all**, and **Close all**",
            "for a page, **Open as page**",
            "Drag the sidebar's left edge to resize it",
            "Tabs stretch to fill the strip",
            "**Open tabs** list in the left sidebar appears once a second tab is open",
            "**Move out of group**",
            "Closing a tab never closes the tabs nested under it",
            "Use **Open tabs** in the left sidebar to switch tabs",
            "a tab zoomed into a block is named for that block",
            "anywhere onto another pane's tab bar to put it last there",
        ] {
            assert!(
                context.contains(detail),
                "missing tab/sidebar Guide detail: {detail}"
            );
        }
    }

    #[test]
    fn selection_menu_and_keyboard_calendar_are_documented() {
        let tips = include_str!("templates/tips.md");
        for action in [
            "Copy blocks",
            "Cut blocks",
            "Copy block refs",
            "Copy block embeds",
            "Delete blocks",
        ] {
            assert!(tips.contains(action), "missing selection action: {action}");
        }
        assert!(tips.contains("one Undo step"));
        assert!(tips.contains("complete subtrees for pasting"));
        assert!(tips.contains(
            "**Copy block refs**, **Copy block embeds**, and **Copy link** sit in the same menu"
        ));
        let references = include_str!("templates/pages-links-references-search.md");
        assert!(references
            .contains("**Expand all** if any group is folded, otherwise **Collapse all**"));
        let research = include_str!("templates/research-document.md");
        assert!(research.contains("**Copy / export as…** offers Markdown and rendered copies"));
        assert!(!research.contains("Copy page as Markdown"));
        let queries = include_str!("templates/queries.md");
        assert!(queries.contains("**⋯ → Collapse all / Expand all** is one toggle"));
        let calendar = include_str!("templates/journals-tasks-scheduling.md");
        for behavior in [
            "keyboard focus",
            "**Left/Right**",
            "**Up/Down**",
            "**Enter**",
            "**Escape**",
            "same caret",
        ] {
            assert!(
                calendar.contains(behavior),
                "missing calendar behavior: {behavior}"
            );
        }
    }

    #[test]
    fn todays_sections_page_is_documented() {
        let text = include_str!("templates/journals-tasks-scheduling.md");
        for required in [
            "**Customize today's sections…**",
            "`tine.journal-sections:: true`",
            "in outline order",
            "Delete the page, or set the marker to `false`, to go back to `config.edn`",
            "Tine never writes to `config.edn`",
            "the Agenda window setting no longer applies",
        ] {
            assert!(
                text.contains(required),
                "missing sections-page fact: {required}"
            );
        }
    }

    #[test]
    fn journal_logseq_query_config_is_documented_with_examples() {
        let text = include_str!("templates/journals-tasks-scheduling.md");
        for required in [
            ":default-queries",
            ":journals",
            ":scheduled/future-days 7",
            ":feature/disable-scheduled-and-deadline-query?",
            ":inputs []",
            ":collapsed? true",
            "Priority A tasks",
            "Config edits apply live",
            "Graph code is never executed",
            "a query with no results shows nothing",
            "strictly after today and strictly before 14 days ahead",
            "A reference on a parent block does not include its children",
            "Technical details",
        ] {
            assert!(
                text.contains(required),
                "missing journal config guidance: {required}"
            );
        }
    }

    /// Martin 2026-10-11: Logseq's default NOW priority sort is the one
    /// `:result-transform` Tine runs; every other one still refuses whole.
    #[test]
    fn the_one_supported_result_transform_is_documented() {
        let model = include_str!("templates/query-model.md");
        assert!(model.contains(r#"(sort-by (fn [h] (get h :block/priority "Z")) result)"#));
        assert!(model.contains("missing one last"));
        assert!(include_str!("templates/queries.md")
            .contains("other than Logseq's default priority sort"));
    }

    /// GH #1000: a click inside a query's results does not open the query.
    #[test]
    fn a_click_inside_query_results_is_documented() {
        let queries = include_str!("templates/queries.md");
        assert!(
            queries.contains("A click inside a query's results belongs to the blocks shown there")
        );
        assert!(queries.contains("click the query's header beside its title, or the block's edge"));
    }

    /// Card hB3Lv8 (Martin 2026-10-19): day-relative queries follow the date.
    #[test]
    fn day_relative_queries_following_the_date_are_documented() {
        let queries = include_str!("templates/queries.md");
        assert!(queries.contains("runs again by itself when the date changes"));
        assert!(queries.contains("A query with no such date is not run again."));
    }

    #[test]
    fn sidebar_and_direct_search_actions_are_documented() {
        let tips = include_str!("templates/tips.md");
        for control in [
            "sidebar/grow-width",
            "sidebar/shrink-width",
            "right-sidebar/grow-width",
            "right-sidebar/shrink-width",
            "go/search-tab",
            "All four start unbound",
            "Titles that fit show no tooltip",
        ] {
            assert!(
                tips.contains(control),
                "missing sidebar/search Guide control: {control}"
            );
        }
    }

    #[test]
    fn journal_controls_are_documented_in_the_bundled_guide() {
        let tips = include_str!("templates/tips.md");
        for control in [
            "/That day",
            "g n",
            "g p",
            "**g h** opens the graph's home page",
            ":default-home {:page",
            "Renaming the home page (or a namespace it lives in) keeps it the home page",
            "Drag an item by its header to reorder the list.",
            "default journal template",
            "Carry unfinished tasks",
            ":hidden [\"archive/private\"]",
        ] {
            assert!(
                tips.contains(control),
                "missing journal Guide control: {control}"
            );
        }
        // og 22b: settings writes never overwrite a half-delivered config.edn.
        let files = include_str!("templates/files-external-edits-backups.md");
        assert!(files.contains("`logseq/config.edn` is live too"));
        assert!(files.contains("editing resumes and the notice clears automatically"));
        assert!(files.contains(
            "An Org file Tine cannot safely round-trip keeps its own read-only restriction"
        ));
        assert!(files.contains("refused rather than written if `config.edn` is half-written"));
        // og-B (ADR 0062): snapshots cover text outside pages/ and journals/.
        assert!(files.contains("pages kept in other folders or at the graph root"));
        assert!(files.contains("moved into the restore's recovery folder"));
        // og-backup-zip (ADR 0074): a snapshot is one zip a user can open
        // without Tine, found per platform; unrestorable ones are labelled.
        for control in [
            "## Where your backups are",
            "Each snapshot is one ordinary `.zip` file",
            "without Tine",
            "`backups/<graph folder name>-<code>.zips/`",
            "~/Library/Application Support/<app id>/backups/",
            "%APPDATA%\\<app id>\\backups\\",
            "a file manager cannot open",
            "**Damaged**",
            "A launch where nothing changed since the newest snapshot writes no new one",
            "Tine has no button that opens this folder",
            // REVIEW-backup-zip F10 / D9: the hand-recovery procedure, the
            // size refusal and the keep-count's exemptions.
            "## Recovering by hand with Tine closed",
            "Quit Tine completely",
            "never directly over your graph",
            "copy over what snapshots do not contain",
            "may total at most 512 MiB",
            "The snapshot taken before a restore is never pruned and does not count",
            "nothing is pruned and old snapshots pile up",
        ] {
            assert!(
                files.contains(control),
                "missing backup Guide control: {control}"
            );
        }
        // og-J2 (master d017d1afc): assets refresh in place after an outside change.
        assert!(files.contains("Files in `assets/` are watched too"));
        assert!(files.contains("offers the original asset file"));
        assert!(files.contains("hover over **Preview unavailable** to use **Copy image**"));
        assert!(files.contains("`{{img ...}}` image macros"));
        assert!(files.contains(
            "On Linux under X11, a photo whose PNG is over 16 MB is copied as a file only"
        ));
        assert!(files
            .contains("image viewer keeps copying the original file after an outside asset edit"));
        assert!(files.contains("Missing files keep their missing-image placeholder"));
        assert!(files.contains("import their original bytes unchanged"));
        assert!(files.contains("pixel-only clipboard image is saved as PNG"));
        assert!(files.contains("An open PDF, audio, or video is not swapped while you use it"));
    }
}

#[cfg(test)]
mod pdf_workspace_guide_tests {
    #[test]
    fn bundled_pdf_guide_describes_tab_and_mobile_reader() {
        let pdf = include_str!("templates/pdf.md");
        for detail in [
            "Opening and reading a PDF changes no graph files",
            "![Paper](doc.pdf#page=2)",
            "Only a final `#page=N` opens a page.",
            "**Ctrl/Cmd + 0** fits the page width",
            "created when you first highlight or annotate",
            "tab in a companion pane",
            "same one-pane history",
            "page and zoom are restored",
            "zooms around the pointer",
            "visible page regions",
            "long-press a highlight",
            "use **Back**",
            "**Open another view**",
            "appears in the other at once",
        ] {
            assert!(
                pdf.contains(detail),
                "missing PDF workspace Guide detail: {detail}"
            );
        }
        assert!(super::GUIDE_TEMPLATES
            .iter()
            .any(|page| page.title == "Features/PDF annotation"));
        assert!(include_str!("templates/guide.md").contains("[[Features/PDF annotation]]"));
        let research = include_str!("templates/research-document.md");
        assert!(research.contains("`file://` link"));
        assert!(research.contains("operating system's default PDF viewer"));
        assert!(
            research.contains("without copying the file into assets or creating annotation files")
        );
    }
}

#[cfg(test)]
mod parity_guide_tests {
    #[test]
    fn tips_cover_home_and_settings_parity() {
        let tips = include_str!("templates/tips.md");
        for phrase in [
            "Settings → Graph",
            "Settings → Shortcuts",
            "Settings → Appearance",
            "Toggle maximize active pane",
            "Open in new tab",
            "Settings → Help & diagnostics",
            "**Copy report**, or on desktop **Save report…**; nothing is uploaded",
            "If Tine did not close cleanly last time, it says so",
            ":ref/linked-references-collapsed-threshold",
            "**Ctrl/Cmd+Shift+C** copies an embed",
            "hover a result to copy it",
        ] {
            assert!(tips.contains(phrase), "Tips missing {phrase}");
        }
    }

    #[test]
    fn the_default_open_level_of_references_is_documented() {
        // GH #793: `:ref/default-open-blocks-level`, restored from Logseq.
        let guide = include_str!("templates/pages-links-references-search.md");
        for phrase in [
            ":ref/default-open-blocks-level",
            "(default `2`)",
            "so you can select the whole list and copy it",
            "A block you folded yourself with `collapsed:: true` stays folded",
            "nothing is written to your files",
        ] {
            assert!(guide.contains(phrase), "Guide missing {phrase}");
        }
    }

    #[test]
    fn the_alias_group_rows_and_owner_rule_are_documented() {
        // D-20261019-AL1/AL2 (card hB9Zjw): names apart from real pages, and
        // the fixed rule an alias of several pages opens.
        let guide = include_str!("templates/pages-links-references-search.md");
        for phrase in [
            "**Also called** lists the group's names that have no page file of their own",
            "**Related pages in this alias group** lists the other names that do have their own page",
            "Their blocks are never merged into one view",
            "opens the page whose file path comes first in plain character order",
            "A name with its own page file opens that file",
            "even when the file is empty",
            "The alias group keeps that unrelated ordinary file separate",
            "Links already on screen follow changes to the date's alias owner",
        ] {
            assert!(guide.contains(phrase), "Guide missing {phrase}");
        }
    }

    #[test]
    fn welcome_names_the_alias_completion_label() {
        // GH #558: an alias row in `[[` completion names the page it belongs to.
        let welcome = include_str!("templates/welcome.md");
        assert!(welcome.contains("labelled **alias of** its page"));
        // GH #259: a marker-label click toggles the open pair only.
        assert!(welcome.contains("flips between the pair and never clears `DONE`"));
    }
}

#[cfg(test)]
mod merge_sibling_guide_tests {
    #[test]
    fn alt_enter_and_merge_selected_blocks_are_documented() {
        let tips = include_str!("templates/tips.md");
        for text in [
            "**Alt+Enter** while editing adds an empty block at the same level",
            "after its whole subtree",
            "**Merge selected blocks** is in **Commands**",
            "starts unbound",
            "Children in the selected subtrees join the merged text too, even when folded",
            "It is one Undo step.",
            "a block ID that other blocks refer to moves to the merged block",
        ] {
            assert!(tips.contains(text), "missing Guide detail: {text}");
        }
    }
}

#[cfg(test)]
mod search_guide_tests {
    #[test]
    fn friendly_search_sections_scope_and_save_are_documented() {
        let tips = include_str!("templates/tips.md");
        for text in [
            "**Pages** and **Blocks**",
            "Pages match",
            "Names or content",
            "Save page",
            "tine.page-match-scope:: content",
            "Each section has its own **Display** control",
        ] {
            assert!(
                tips.contains(text),
                "missing friendly search Guide detail: {text}"
            );
        }
        let queries = include_str!("templates/queries.md");
        assert!(queries.contains("An alias result opens its owner page"));
        assert!(queries.contains("authored page properties as columns"));
        assert!(
            queries.contains("Sample keeps the first N of that order, separately for each section")
        );
        assert!(queries.contains("Pages board groups adjacent results"));
    }
    #[test]
    fn the_links_section_examples_are_valid_tql() {
        // docs/contracts/tql-links-near.md: every query the Guide shows for
        // `links`, `linked_by` and `near` must read as the language reads it.
        let queries = include_str!("templates/queries.md");
        let section = queries
            .split("- ## Links between pages")
            .nth(1)
            .and_then(|rest| rest.split("\n- ## ").next())
            .expect("the Guide has a Links between pages section");
        let mut checked = 0;
        for (at, code) in section.split('`').enumerate() {
            // `…` marks a placeholder, not an example.
            if at % 2 == 0 || code.contains('…') {
                continue;
            }
            let text = match code
                .strip_prefix("{{tine-query ")
                .and_then(|rest| rest.strip_suffix("}}"))
            {
                Some(text) => text.to_string(),
                None if code.starts_with("near(") || code.starts_with("any(") => {
                    format!("@page and {code}")
                }
                None => continue,
            };
            let (query, _) = tine_query::parse_query_input(
                &text,
                tine_query::QueryInput::Tql,
                tine_config::date::JournalDate::from_ordinal(20261018),
                tine_query::registry::Registry::none(),
            );
            assert!(!query.is_invalid(), "{text}: {:?}", query.diagnostics);
            checked += 1;
        }
        assert!(checked >= 6, "only {checked} examples found");
    }

    #[test]
    fn search_fold_and_graph_opt_out_are_documented() {
        let tips = include_str!("templates/tips.md");
        for text in [
            "`cafe` finds `café`",
            "`lodz` finds `Łódź`",
            "`か` and `が` differ",
            ":feature/enable-search-remove-accents? false",
            "Markdown keep their original spelling",
        ] {
            assert!(
                tips.contains(text),
                "missing search Guide explanation: {text}"
            );
        }
        let queries = include_str!("templates/queries.md");
        for contract in [
            "Query text is case-sensitive and accent-sensitive",
            "including property lines and drawers",
            "Ctrl+K, search tabs and in-page Find still ignore case",
            "Commas split values only for",
            ":property/separated-by-commas",
            "tags:: #eng #exec #founder",
            "page and block properties",
            "#[[multi word]]",
            "query-table:: true",
            "a trailing `table`",
            "never adds `query-table`",
        ] {
            assert!(
                queries.contains(contract),
                "missing query Guide contract: {contract}"
            );
        }
    }
    #[test]
    fn reference_panel_controls_are_documented() {
        let tips = include_str!("templates/tips.md");
        for text in [
            "select visible results",
            "Org source stays Org",
            "match every included chip and none of the excluded chips",
            "collapse or expand all source groups",
        ] {
            assert!(
                tips.contains(text),
                "missing reference panel Guide detail: {text}"
            );
        }
    }
    #[test]
    fn table_resize_and_export_are_documented() {
        let sheets = include_str!("templates/sheets.md");
        for text in [
            "right edge to resize",
            "Double-click the handle",
            "tine.table-widths::",
            "+ Add row",
            "produce HTML",
        ] {
            assert!(sheets.contains(text), "missing sheet Guide detail: {text}");
        }
    }
    #[test]
    fn a_cell_preserving_its_authored_spelling_is_documented() {
        let sheets = include_str!("templates/sheets.md");
        for text in [
            "`Ready::` and `ready::` share a column, as do `a_b::` and `a-b::`",
            "the spelling declared in its schema or the first spelling in the rows",
            "Changing it updates every matching line and keeps each key’s spelling",
            "uses the column's spelling when it fits the row's format",
            "`Due Date` adds `due-date::` in Markdown or `:due-date:` in an Org property drawer",
            "The column still reads `Due Date`",
            "A column named `id`, `collapsed`, `logseq.order-list-type` or `tine.*` only shows its value",
        ] {
            assert!(sheets.contains(text), "missing sheet Guide detail: {text}");
        }
    }
}

#[cfg(test)]
mod rename_guide_tests {
    #[test]
    fn default_editor_and_classic_opt_out_are_taught_in_the_guide() {
        let tips = include_str!("templates/tips.md");
        for outcome in [
            "**CodeMirror is the default editor** on desktop and mobile",
            "**Settings → Editor → Advanced → Use classic editor**",
            "Your choice is saved on this device",
            "[report it](https://github.com/martinkoutecky/tine/issues)",
            "the classic editor is planned to be retired",
        ] {
            assert!(tips.contains(outcome), "Guide must explain {outcome}");
        }
    }

    #[test]
    fn editor_gestures_are_documented_in_the_bundled_guide() {
        // Family 19: the code-block editor, nested drop and property autocomplete.
        let tips = include_str!("templates/tips.md");
        assert!(tips.contains("**Code blocks**: type ``` "));
        assert!(tips.contains("only the code itself is in the text box"));
        assert!(tips.contains("clicking a code region edits only that region"));
        assert!(tips.contains("Click or tap the language label"));
        assert!(tips.contains("the whole bullet opens as source, including its fences"));
        assert!(tips.contains("Moving the caret keeps source visible until you leave the bullet"));
        assert!(
            tips.contains("**Drag a bullet onto another bullet and move a little to the right**")
        );
        assert!(tips.contains("that bullet's last child"));
        assert!(
            tips.contains("Typing `::` at the start of a line inside a bullet starts a property")
        );
    }

    #[test]
    fn modified_link_clicks_are_documented_in_the_bundled_guide() {
        // GH #283/#438: one modified-click contract for internal links.
        let tips = include_str!("templates/tips.md");
        assert!(tips.contains("all take the same modified clicks"));
        assert!(tips.contains("opens the right sidebar (also with any other modifier held, where the sidebar is offered)"));
        assert!(include_str!("templates/find-and-revisit.md").contains(
            "A search no query block can hold, for example one containing `}`, is refused"
        ));
        assert!(tips.contains("**Ctrl/Cmd-click** or **middle-click** opens a background tab"));
        assert!(tips.contains("**Alt-click** opens the other pane"));
        assert!(tips.contains("an outline bullet's dot"));
        assert!(tips.contains("a pane's only tab still has a close button"));
        assert!(tips.contains("opens a graph without a saved session"));
        assert!(tips.contains("restores every tab's last page, order and pin state"));
        assert!(tips.contains("the same active tab"));
        let refs = include_str!("templates/pages-links-references-search.md");
        assert!(refs.contains("follows its source's fold state live"));
    }

    #[test]
    fn mod_y_redo_alias_is_documented_in_the_bundled_guide() {
        // GH #491, #1044: both redo chords, the second one on each platform, that
        // remapping Redo replaces both.
        let tips = include_str!("templates/tips.md");
        assert!(tips.contains("redo is Ctrl/Cmd+Shift+Z"));
        assert!(tips.contains("**Ctrl+Y** also redoes on Windows and Linux"));
        assert!(tips.contains("and **Cmd+Y** on macOS, as in Logseq"));
        assert!(tips.contains("remapping Redo replaces both"));
        assert!(tips.contains("names the page where the newer step has to go first"));
        assert!(tips.contains("starts a new range from where you began"));
        assert!(tips.contains("closes an open block menu"));
    }

    #[test]
    fn pdf_export_save_refusal_is_documented_in_the_bundled_guide() {
        let tips = include_str!("templates/tips.md");
        assert!(tips.contains("**Export to PDF…** saves pending page edits"));
        assert!(tips.contains("stops the export and shows an error"));
        assert!(tips.contains("including subfolders and different images that share a filename"));
    }

    #[test]
    fn arrival_output_and_whitespace_limits_are_taught_in_the_guide() {
        let formulas = include_str!("templates/formulas.md");
        assert!(formulas.contains("**262,144 characters**"));
        assert!(formulas.contains("Text concatenation and list joins"));
        let tips = include_str!("templates/tips.md");
        assert!(tips.contains("leading BOM and NEL characters"));
    }

    #[test]
    fn date_formulas_following_the_day_are_taught_in_the_guide() {
        let formulas = include_str!("templates/formulas.md");
        assert!(formulas.contains(
            "A formula that uses `now` or `today` is worked out again when the date changes"
        ));
        assert!(formulas.contains("`now` follows the day, not the minute"));
    }

    #[test]
    fn multiple_shortcuts_are_taught_in_the_onboarding_guide() {
        let tips = include_str!("templates/tips.md");
        assert!(tips.contains("**Add keybinding**"));
        assert!(tips.contains("remove one binding while keeping the others"));
        assert!(tips.contains("saved on this device"));
        assert!(tips.contains(r#":shortcuts {:go/search ["mod+k" "mod+shift+k"]}"#));
    }

    #[test]
    fn concord_conflict_queue_and_resolver_are_documented_in_the_bundled_guide() {
        // og family 8c: the badge, the Conflicts page, the in-page resolver and
        // the marker save refusal are user-visible and named in the Guide.
        let tips = include_str!("templates/tips.md");
        for control in [
            "**N conflicts** badge",
            "**Conflicts** page",
            "**Discard copy**",
            "**Apply resolution**",
            "Tine refuses to save a page that still contains merge markers",
            "the file as it was first goes to the graph trash",
        ] {
            assert!(
                tips.contains(control),
                "missing family-8 Guide control: {control}"
            );
        }
    }

    #[test]
    fn duplicate_journal_days_resolve_from_the_conflict_queue_in_the_guide() {
        // Master 9dc54e4a7: a duplicate journal day is a queue object resolved
        // on the day itself; Settings keeps the per-file list as a fallback.
        let recovery = include_str!("templates/troubleshooting-recovery.md");
        for control in [
            "open the day from the **Duplicate journal days** group",
            "lists each file with **Open**, **Rename**, and **Trash** actions",
            "A Markdown file and an Org file for one day cannot be folded together",
        ] {
            assert!(
                recovery.contains(control),
                "missing duplicate-day Guide control: {control}"
            );
        }
        let files = include_str!("templates/files-external-edits-backups.md");
        assert!(files.contains("the day joins the **N conflicts** queue"));
        assert!(files.contains("neither is text its page never took"));
        assert!(include_str!("templates/journals-tasks-scheduling.md")
            .contains("Tine adds no daily template"));
    }

    #[test]
    fn git_autocommit_is_documented() {
        let files = include_str!("templates/files-external-edits-backups.md");
        for behavior in [
            "**Commit changes to git** → **Commit automatically**",
            "Tine pushes and pulls only with a sync option",
            "**Commit and sync on demand** and **Commit and sync automatically**",
            "press **Sync now**",
            "When this device and the remote **both have new commits**",
            "Tine then stops syncing and changes nothing",
            "Merging inside Tine comes later",
            "press **Sign in**",
            "Tine keeps the token in a private file on this device",
            "needs the graph folder to be the repository's top folder",
            "On Android and iOS git works as on a computer",
            "When you switch to another app, Tine saves your pages and commits pending edits immediately, without waiting for the interval",
            "It never starts bringing in changes while in the background",
            "When you come back to Tine, **Commit and sync automatically** syncs at once",
            "changes you staged elsewhere stay staged",
            "`index.lock`",
            "Tine offers **Remove the stale lock**",
            "a notice (and Settings) offers **Remove the stale lock**",
            "goes through a temporary name in Tine's own `logseq/.tine-respell` folder",
            "the page is back under its new name the next time Tine opens the graph",
            "never removes a lock by itself",
            "from 1 to 1440 minutes",
            "**Make this graph a git repository**",
            "**Clone a graph from a git URL**",
            "without changing any page file",
            "Automatic commits and sync stay **Off**",
            "default branch with the upstream ready for sync",
            "the branch Tine commits to and the last commit",
            "Last attempt failed",
            "Git cleanup is waiting; commits continue. Tine will retry automatically.",
            "`.syncthing.*` for Syncthing's temporary files, `logseq/.tine-*` for Tine's own per-device files, and `logseq/.recycle` for its trash",
            "You can remove a line; Tine will not add it again",
            "Tine's commits always exclude Syncthing temporary files, Tine's own files and new files in `logseq/.recycle`",
            "removes them from git (not from disk) in a separate commit",
            "a sync never writes another device's copies",
            "conflict copies (`*.sync-conflict-*`) are still committed",
        ] {
            assert!(
                files.contains(behavior),
                "missing git Guide text: {behavior}"
            );
        }
        for behavior in [
            "Deleting a page or journal moves the file to `logseq/.recycle/`",
            "Items deleted by an earlier Tine stay untouched in `logseq/.tine-trash/`",
            "Settings counts both `logseq/.recycle/` and `logseq/.tine-trash/`",
            "Logseq's own `.recycle` entries are always kept",
        ] {
            assert!(
                files.contains(behavior),
                "missing trash Guide text: {behavior}"
            );
        }
        let recovery = include_str!("templates/troubleshooting-recovery.md");
        assert!(
            recovery.contains("logseq/.recycle/") && recovery.contains("logseq/.tine-trash/"),
            "troubleshooting-recovery.md must name both trash folders"
        );
    }

    #[test]
    fn seen_changes_are_documented() {
        let files = include_str!("templates/files-external-edits-backups.md");
        for behavior in [
            "## Git: what changed since you last looked",
            "N changes since you last looked",
            "It works only on git graphs",
            "it compares **commits**, not files on disk",
            "invisible until it is committed",
            "Your own commits never count",
            "A block was removed here",
            "**Previous change** and **Next change**",
            "step through them in page order",
            "“3 of 12”",
            "never put a block into edit mode",
            "**Next change since you last looked**",
            "**Mark page seen**",
            "**Mark whole graph seen**",
            "**Forget seen state**",
            "never in the graph and never synced",
            "The journals feed, the sidebar, a zoomed block and references show no bars",
        ] {
            assert!(
                files.contains(behavior),
                "missing seen-changes Guide text: {behavior}"
            );
        }
    }

    #[test]
    fn bullet_last_changed_is_documented() {
        let files = include_str!("templates/files-external-edits-backups.md");
        for behavior in [
            "**bullet**",
            "**Last changed**",
            "local date and time",
            "**Changed, not yet committed**",
            "Rest the pointer on a block's **bullet** for half a second",
            "the box shows only the click hints",
            "**Unknown — history limit reached**",
            "500 first-parent commits",
            "stores no creation or update properties",
            "touch gestures stay the same",
        ] {
            assert!(
                files.contains(behavior),
                "missing bullet history Guide text: {behavior}"
            );
        }
    }

    #[test]
    fn margin_comments_are_documented() {
        assert!(include_str!("templates/pages-links-references-search.md")
            .contains("Comment roots and replies stay in search results, labelled **comment**"));
        for fact in [
            "**Next comment**",
            "**Previous comment**",
            "Steps stop at either end",
            "review stays on the day you last used",
            "Both commands have no default key",
            "If comments were hidden with **Show/Hide comments**, a step shows them again",
            "**Review open comments on this page**",
            "**Review open comments in the graph**",
            "**Collapse all comments on this block**",
            "**N below, M changed**",
            "Older undated threads stay flat and are never rewritten",
            "both see each other's unsigned comments as **you**, because Tine cannot tell them apart",
        ] {
            assert!(include_str!("templates/tips.md").contains(fact));
        }
        let tips = include_str!("templates/tips.md");
        for behavior in [
            "- ## Comment on a passage — Ctrl+R",
            "**Comment on selection**",
            "**Comment on selected text**",
            "**Settings > Editor > Your name**",
            "**quoted text changed**",
            "**Reply…**",
            "`tine.author:: <your name>`",
            "the first comment or reply you write without a name asks **How should your comments be signed?** once",
            "**Ctrl/Cmd+Z** restores them together",
            "The journal feed uses the same width rule, with each day's page owning its margin column; split panes also use their own available width",
            "hover the highlighted words to open their thread in a live popover",
            "**In a popup** works the same at every width, including Wide mode; phones still use the bottom sheet.",
            "press **t** then **m**, run **Show/Hide comments** from the command palette",
            "switch off **Show/Hide comments** in Settings > Appearance",
            "the comments stay in your file and nothing is deleted",
            "opening a link or search result that leads to one, shows them again",
        ] {
            assert!(
                tips.contains(behavior),
                "missing margin-comment Guide text: {behavior}"
            );
        }
    }

    #[test]
    fn referenced_fileless_journal_days_are_documented() {
        let text = include_str!("templates/journals-tasks-scheduling.md");
        for behavior in [
            "even without a journal file",
            "Viewing a fileless day creates no file",
            "Upcoming is off by default",
            "`{{upcoming}}`",
            "query blocks and the Upcoming macro in outline order",
            "removing the last mention updates the feed",
        ] {
            assert!(
                text.contains(behavior),
                "missing journal behavior: {behavior}"
            );
        }
    }

    #[test]
    fn mobile_guide_says_what_a_long_press_does_with_previews_off() {
        // GH #824: switching Reference previews off gives the hold its menu back.
        let mobile = include_str!("templates/platforms-and-mobile.md");
        for detail in [
            "**Long-press a page reference or tag to preview its page**",
            "With **Reference previews** switched off (Settings → **Editor** → **Advanced**), holding a page reference or tag opens its menu instead, as a desktop right-click does",
        ] {
            assert!(mobile.contains(detail), "missing mobile preview guidance: {detail}");
        }
    }

    #[test]
    fn phones_show_page_title_buttons_without_a_tap() {
        // GH #1025: no hover on a phone, so the title's buttons need no tap; one group, menu last. A narrow
        // journal with carry buttons keeps Share and the star in the menu.
        let mobile = include_str!("templates/platforms-and-mobile.md");
        assert!(mobile.contains("**A page title's buttons always show on a phone or tablet.**"));
        assert!(mobile.contains("move as one group below a long title, with **⋯** last"));
        assert!(mobile.contains("keeps Share and the star in its **⋯** menu"));
    }

    #[test]
    fn a_capture_finished_after_a_graph_switch_is_documented() {
        // og H1b: kept in the graph it was started in, never the new one.
        let mobile = include_str!("templates/platforms-and-mobile.md");
        assert!(mobile.contains("saved into the graph it was started in and not inserted"));
    }

    #[test]
    fn desktop_guide_documents_the_system_tray_settings() {
        // GH #625: three off-by-default device switches, the menu, and the
        // no-tray-host fallback have to be findable without reading the code.
        let platforms = include_str!("templates/platforms-and-mobile.md");
        for outcome in [
            "**Show Tine in the system tray**",
            "**Minimize to tray**",
            "**Start minimized to tray**",
            "**Open Tine**, **Quick Capture** and **Quit**",
            "All three are off by default",
            "Closing the main window still quits Tine",
            "has no tray",
            "Starting Tine again shows the main window if the tray had hidden it",
            "If the tray disappears while Tine is running",
            "waits a few seconds for a late tray",
            "`libayatana-appindicator3`",
        ] {
            assert!(
                platforms.contains(outcome),
                "missing system-tray Guide outcome: {outcome}"
            );
        }
    }

    #[test]
    fn desktop_guide_says_a_store_install_updates_through_the_store() {
        // GH #307: an MSIX install is updated by the Microsoft Store; the About text is quoted.
        let platforms = include_str!("templates/platforms-and-mobile.md");
        for outcome in [
            "**Installed from the Microsoft Store (MSIX)?**",
            "\"Updates come from the Microsoft Store.\"",
            "Tine's own update checker and installer stay off",
        ] {
            assert!(
                platforms.contains(outcome),
                "missing Store-update Guide outcome: {outcome}"
            );
        }
        let about = include_str!("../../../../src/i18n/locales/en/settings.ftl");
        assert!(
            about.contains("settings-about-store-updates = Updates come from the Microsoft Store."),
            "the Guide quotes Settings → About's Store line; keep them in step"
        );
    }

    #[test]
    fn desktop_guide_says_a_package_manager_build_has_no_updater() {
        // tine#187: a distribution package turns the updater off at build time.
        let platforms = include_str!("templates/platforms-and-mobile.md");
        for outcome in [
            "**Installed from a distribution's package manager (for example Nixpkgs)?**",
            "`TINE_PACKAGED_BY`",
            "\"This copy of Tine is packaged by <name>. Update it there.\"",
            "shows no update notification and offers no installer",
        ] {
            assert!(
                platforms.contains(outcome),
                "missing package-manager Guide outcome: {outcome}"
            );
        }
        let about = include_str!("../../../../src/i18n/locales/en/about.ftl");
        assert!(
            about.contains(
                "about-packaged-by-update-there = This copy of { $product } is packaged by { $packager }. Update it there."
            ),
            "the Guide quotes Settings → About's packager line; keep them in step"
        );
    }

    #[test]
    fn mobile_guide_names_each_store_as_its_update_channel() {
        // Store builds ship this Guide, so it must not claim a store listing is missing,
        // and each store install updates through its store (the in-app updater is off).
        let platforms = include_str!("templates/platforms-and-mobile.md");
        for outcome in [
            "a Google Play install updates through Google Play",
            "An App Store install updates through the App Store",
        ] {
            assert!(
                platforms.contains(outcome),
                "missing store-update Guide outcome: {outcome}"
            );
        }
        assert!(
            !platforms.contains("no App Store listing"),
            "the App Store build ships this Guide; it must not say there is no listing"
        );
    }

    #[test]
    fn desktop_guide_teaches_export_destination_and_signed_macos_updates() {
        let files = include_str!("templates/files-external-edits-backups.md");
        for outcome in [
            "last successful export destination",
            "**Show in folder**",
            "**Export graph as HTML and read-only app…**",
        ] {
            assert!(
                files.contains(outcome),
                "missing export workflow: {outcome}"
            );
        }
        let platforms = include_str!("templates/platforms-and-mobile.md");
        for outcome in [
            "Windows and Linux",
            "macOS offers Restart",
            "signed macOS updater archives",
            "signed and notarized universal application",
            "download and replace the app manually",
            "(previous version).app",
            "look beside the original app",
            "updater shows the saved location",
        ] {
            assert!(
                platforms.contains(outcome),
                "missing desktop update workflow: {outcome}"
            );
        }
    }

    #[test]
    fn desktop_guide_documents_the_beta_flatpak_download() {
        // The bundle is a manual-update download: the install command, the way to find the app
        // id, side-by-side coexistence and the update path must be on the page.
        let platforms = include_str!("templates/platforms-and-mobile.md");
        for outcome in [
            "**Install as a Flatpak (Linux, Beta).**",
            "`Tine-Beta_<version>_x86_64.flatpak`",
            "`flatpak install --user Tine-Beta_<version>_x86_64.flatpak`",
            "`flatpak list` shows its application id for `flatpak run`",
            "installs next to a stable Tine Flatpak",
            "**Updates are manual**",
            "graph folders **inside your home folder only**",
            "the Flatpak bundle carries its own",
            "**Quick share in the Flatpak bundle.**",
            "Our Flatpak offers **Link** like every other build",
        ] {
            assert!(
                platforms.contains(outcome),
                "missing Flatpak Guide outcome: {outcome}"
            );
        }
        // Link sharing is offered in every build (D-20261117-QSG).
        for stale in ["viewer can read its shares", "keeps quick share off"] {
            assert!(
                !platforms.contains(stale),
                "Flatpak Guide must not say {stale}"
            );
        }
    }

    #[test]
    fn android_guide_requires_a_local_graph_folder() {
        let mobile = include_str!("templates/platforms-and-mobile.md");
        for outcome in [
            "device's own storage",
            "Cloud document providers",
            "sync-to-local-folder",
        ] {
            assert!(
                mobile.contains(outcome),
                "missing Android Guide outcome: {outcome}"
            );
        }
    }

    #[test]
    fn new_graph_naming_is_documented() {
        let guide = include_str!("templates/bring-existing-graph.md");
        for detail in [
            "**Graph name**",
            "`notes`, `notes-2`, `notes-3`",
            "even when the parent is empty",
            "Cancel creates nothing",
            "name prompt stays open",
            "existing empty child folder",
        ] {
            assert!(guide.contains(detail), "missing creation detail: {detail}");
        }
    }

    #[test]
    fn android_guide_says_where_notes_are_and_what_an_uninstall_deletes() {
        let create = include_str!("templates/bring-existing-graph.md");
        assert!(!create.contains("default graph location"));
        assert!(create.contains("asks for file access and proposes your Documents folder"));
        let mobile = include_str!("templates/platforms-and-mobile.md");
        for detail in [
            "if the graph is in a normal folder",
            "another app such as Syncthing cannot sync it",
            "Android deletes when you uninstall Tine",
            "one that starts with `/data/` is inside the app",
            "one with `Android/data`, `Android/media` or `Android/obb` in it is deleted",
            "Any other path that starts with `/storage/` is a normal folder",
            "choose Move graph…",
            "The old copy stays until you choose **Delete old copy**",
            "its backup snapshots",
            "offers to keep the app's data",
        ] {
            assert!(mobile.contains(detail), "missing: {detail}");
        }
        assert!(!mobile.contains("one that starts with `/storage/` is not"));
    }

    #[test]
    fn ios_guide_says_where_graphs_live_and_that_plugins_stay_off() {
        // The iOS picker opens only the app's own On My iPhone / iCloud Drive
        // folders (src/graph.ts switchGraph) and Settings hides Plugins on iOS.
        let mobile = include_str!("templates/platforms-and-mobile.md");
        let identities: serde_json::Value =
            serde_json::from_str(include_str!("../../../../src-tauri/app-identity.json")).unwrap();
        let beta = identities["identities"]["experiment"]["productName"]
            .as_str()
            .unwrap();
        for outcome in [
            format!("separate **{beta}** app"),
            format!("**On My iPhone → {beta}** and **iCloud Drive → {beta}**"),
        ] {
            assert!(
                mobile.contains(&outcome),
                "missing iOS Guide outcome: {outcome}"
            );
        }
        for outcome in [
            "[App Store](https://apps.apple.com/us/app/tineoutline/id6804403687) as **TineOutline**",
            "**amber icon**",
            "installs alongside the stable **TineOutline**",
            "starts on Welcome with fresh settings and no remembered graph",
            "cannot see the stable app's settings or iCloud folder",
            "copy and the original are independent",
            "**On My iPhone → TineOutline** or **iCloud Drive → TineOutline**",
            "refuses folders from other Files providers",
            "a remembered graph reopens after an app update",
            "**Plugins do not run on iOS yet.**",
            // D-20261107-ASL: Betas come through the separate Tine Beta app's public link (GH #890).
            "](https://testflight.apple.com/join/f2HQgJGn)",
        ] {
            assert!(
                mobile.contains(outcome),
                "missing iOS Guide outcome: {outcome}"
            );
        }
        assert!(!mobile.contains("there is no public iOS build yet"));
        assert!(
            !mobile.contains("join/rpGGpTVW"),
            "the retired TestFlight link must not come back"
        );
    }

    #[test]
    fn mobile_guide_says_how_to_capture_from_outside_tine() {
        // GH #608 / ADR 0073: the share target, shortcuts, tile, Spotlight and
        // App Intents are invisible until the Guide names them, and quick
        // capture is no longer desktop-only.
        let mobile = include_str!("templates/platforms-and-mobile.md");
        for outcome in [
            "**Share to Tine from any app.**",
            "a new block at the bottom of today's journal",
            "keeps the item and tries again",
            "Retrying never loses the item",
            "It can add it twice in one rare case",
            "Tine saves a share whole or not at all",
            "On iOS the shared text is kept as it is",
            "**Launcher shortcuts and a Quick Settings tile.**",
            "The sheet confirms **Saved to Tine**.",
            "**Spotlight finds your pages.**",
            "Edits made in Tine update Spotlight titles and excerpts",
            "Hidden pages are never added.",
            "**Add to Tine journal** (it saves without opening Tine, and the block appears the next time you open it)",
            "`:quick-capture-templates`",
            "`**{time}** [[quick capture]]: {text} {url}`",
            "`tine://capture`",
            "never writes to your graph",
        ] {
            assert!(
                mobile.contains(outcome),
                "missing mobile capture Guide outcome: {outcome}"
            );
        }
        assert!(!mobile.contains("Global quick capture is desktop-only"));
    }

    #[test]
    fn mobile_guide_names_the_touch_gestures_and_the_one_back_ladder() {
        // GH #501 / #492: a gesture nothing announces reads as missing, so the
        // mobile page has to say what each swipe does and which one is Back.
        let mobile = include_str!("templates/platforms-and-mobile.md");
        assert!(mobile.contains("## Touch gestures on a phone"));
        for outcome in [
            "Swipe a block **right** to indent it",
            "**left a short way** to outdent it",
            "**left a longer way** to select it and open its action menu",
            "The left-swipe outdent band is 40–139 px; actions start at 140 px",
            "**Swipe in from the left edge** to open the left drawer",
            "**Back is one ladder everywhere.**",
            "snapping back if you let go early",
            "swipe sideways to move between the page's images, and drag up or down to close",
            "A single tap shows or hides the buttons instead of closing",
            ":mobile {:gestures/disabled-in-block-with-tags [",
        ] {
            assert!(
                mobile.contains(outcome),
                "missing touch-gesture Guide outcome: {outcome}"
            );
        }
    }

    #[test]
    fn in_page_find_guide_says_the_match_itself_is_revealed() {
        // GH #253 (master 46a5290a2): Find scrolls to the occurrence, not its block.
        let search = include_str!("templates/pages-links-references-search.md");
        assert!(search.contains("the match itself is scrolled into view"));
    }

    #[test]
    fn pinyin_guide_explains_entry_setting_and_native_priority() {
        let guide = include_str!("templates/pages-links-references-search.md");
        for concept in [
            "Match Chinese page names by Pinyin",
            "`beijing`",
            "`bj`",
            "Native name matches always come first",
            "block text is not transliterated",
            "Turning it off",
            "default dictionary reading",
            "Japanese kanji",
        ] {
            assert!(
                guide.contains(concept),
                "missing onboarding concept: {concept}"
            );
        }
    }

    #[test]
    fn moved_graph_guide_explains_kept_edits_explicit_recovery_and_old_backups() {
        let files = include_str!("templates/files-external-edits-backups.md");
        for concept in [
            "never recreates the old graph folder",
            "Recover into this graph",
            "Not now",
            "notice returns on the next open",
            "moved or unavailable",
            "disconnected drive",
            "only backups of a graph",
            "does not prevent ejecting its drive",
            "recovery refuses",
            "then try again",
            "safety snapshot of the current graph",
            "archives are kept unchanged",
        ] {
            assert!(
                files.contains(concept),
                "missing moved-graph onboarding outcome: {concept}"
            );
        }
    }

    #[test]
    fn unlinked_reference_guide_says_the_highlight_is_clickable() {
        // GH #200 (master 552d988c9): nothing in the UI announces that a
        // highlighted mention is a control, so the Guide has to.
        let search = include_str!("templates/pages-links-references-search.md");
        assert!(search.contains("the highlight is clickable"));
    }

    #[test]
    fn file_link_guide_says_a_file_link_opens_on_desktop() {
        // GH #444 (master c817fb150): a `file:` link opens in the OS default
        // application; nothing else tells the reader which link forms are live.
        let search = include_str!("templates/pages-links-references-search.md");
        assert!(search.contains("A `file:` link"));
        assert!(!search.contains("`file:` links are not opened"));
    }

    #[test]
    fn graph_folder_guide_names_the_settings_entry_and_its_reveal() {
        // GH #447: Settings → Graph names the graph folder and, on desktop,
        // shows it in the file manager.
        let guide = include_str!("templates/bring-existing-graph.md");
        assert!(guide.contains("**Graph folder** shows the current graph path"));
        assert!(guide.contains("**Show in folder**"));
    }

    #[test]
    fn custom_scheme_link_guide_says_it_asks_before_opening_another_app() {
        // GH #503: another app's link opens after a confirm; the Guide must not
        // still say every non-web link is refused.
        let search = include_str!("templates/pages-links-references-search.md");
        assert!(search.contains("A link to another app"));
        assert!(search.contains("first asks whether to open it"));
        assert!(search.contains("**Always open <scheme> links**"));
        assert!(search.contains("Settings → **Editor** → **Remembered app links**"));
        assert!(!search.contains("or any other kind of link, is reported"));
    }

    #[test]
    fn relative_file_link_guide_names_its_base_and_the_graph_boundary() {
        // GH #457: the graph is the base; explicit parent traversal can leave it.
        let search = include_str!("templates/pages-links-references-search.md");
        assert!(search.contains("A file path is read from the graph folder"));
        assert!(search.contains("sibling `files` folder outside the graph"));
        assert!(search.contains("Parent steps such as `../../` are preserved"));
        assert!(!search.contains("shown struck through and never opened"));
    }

    #[test]
    fn outside_file_guide_says_it_asks_first_and_how_long_allow_lasts() {
        // tine#985: a file outside the graph opens only after a prompt naming it;
        // the per-graph allowance is not permanent, and Quick Capture never keeps it.
        let search = include_str!("templates/pages-links-references-search.md");
        assert!(search.contains("is opened only after Tine asks, naming the file"));
        assert!(search.contains("until the graph is closed in this window"));
        assert!(search.contains("Quick Capture asks every time"));
        assert!(search.contains("Files inside the graph open without asking"));
        let pdf = include_str!("templates/pdf.md");
        assert!(pdf.contains("A PDF outside the graph folder asks first"));
    }

    #[test]
    fn empty_html_export_names_the_public_page_rule_in_the_guide() {
        // GH #560 (master 350efef1f): a zero-page export is explained, not silent.
        let files = include_str!("templates/files-external-edits-backups.md");
        assert!(files.contains("A graph with no `public:: true` page exports 0 pages"));
    }

    #[test]
    fn query_export_guide_explains_closed_nested_result_reporting() {
        let files = include_str!("templates/files-external-edits-backups.md");
        for outcome in [
            "published-queries/<folder>/",
            "**Replace**",
            "**Create a separate export**",
            "its path is reported",
            "default **1 GiB**",
            "**Adjust limit in Settings…**",
            "Missing assets are reported",
            "move or share the whole export folder",
        ] {
            assert!(
                files.contains(outcome),
                "query-export onboarding must explain {outcome}"
            );
        }
        assert!(
            files.contains("Queries inside a query export show only results on the exported pages")
        );
        assert!(files.contains("they do not report how many results were left out on other pages"));
    }

    #[test]
    fn share_guide_explains_the_dialog_the_review_and_the_exports_page() {
        // Share step 1 (docs/contracts/export-definitions.md): the Guide moves with the product.
        let share = include_str!("templates/share-pages.md");
        for outcome in [
            "- # Share pages",
            "the share icon in the top bar",
            "**Share…** in a page's **⋯** menu",
            "**This page**",
            "**A query starting at this page**",
            "a page marked `public:: false` and the Exports page are never shared",
            "**Include the query text** is off",
            "`published-queries/<folder>/`",
            "`tine.export:: <folder>`",
            "marked `tine.exports:: true` and `public:: false`",
            "Exports 2",
            "Share pages with a link",
            "The key is in the link, after `#`",
            "GitHub keeps earlier revisions",
            "Re-sharing a generation-2 link updates that link",
            "Re-sharing a generation-1 link creates a new link",
            "+N new / −M gone",
            "**Re-share as a new link**",
            "**Re-export** on a folder definition",
            "**Replace** selected",
            "keeps the previous export in recovery",
            "**Update all** beside the Exports page title prepares folder exports and quick shares together",
            "Nothing is written or uploaded until you confirm",
            "each result is shown even if another export fails",
            "Folder exports work even when quick share is disconnected",
            "**Delete** removes the hosted gist",
            "Delete from a share's query on the **Exports page**",
            "even when its key is on another device",
            "properties hidden from display",
            "Images and other files are not included",
            "it does not delete the gist",
            "**Share this page** in the **···** menu",
            "**Find shares on GitHub**",
            "**Pending in this graph**",
            "**Remove marker**",
            "**Report abuse**",
            "**Forget**",
        ] {
            assert!(
                share.contains(outcome),
                "share onboarding must explain {outcome}"
            );
        }
        // Link sharing is offered in every build (D-20261117-QSG): no Guide wording makes it build-dependent.
        for stale in [
            "Coming soon",
            "compatible reader must be available",
            "shown when sharing is available",
            "quick share is off",
        ] {
            assert!(
                !share.contains(stale),
                "share onboarding must not say {stale}"
            );
        }
        let files = include_str!("templates/files-external-edits-backups.md");
        assert!(files.contains("- ## Share pages"));
        assert!(files.contains("[[Features/Share pages]]"));
        let queries = include_str!("templates/queries.md");
        assert!(queries.contains("**Share…** in a query's **⋯** menu"));
        assert!(queries.contains("[[Features/Share pages]]"));
        let index = include_str!("templates/guide.md");
        assert!(index.contains("[[Features/Share pages]]"));
    }

    #[test]
    fn diagnostics_guide_explains_launch_timings_shape_statistics_and_rescan() {
        // GH #623: the report carries launch timings and graph-shape statistics
        // (numbers only), and Settings has a "Rescan graph" button.
        let recovery = include_str!("templates/troubleshooting-recovery.md");
        for outcome in [
            "`graphs` section",
            "a slow disk or antivirus scan shows up as read time rather than parse time",
            "numbers only: never a page name, any text, or a hash of either",
            "## Rescan the graph on demand",
            "choose **Rescan graph**",
            "reads and parses every file of the open graph again from disk",
            "quick check Tine does whenever you return to the window",
            "**Last rescan finished at**",
        ] {
            assert!(
                recovery.contains(outcome),
                "troubleshooting onboarding must explain {outcome}"
            );
        }
    }

    #[test]
    fn diagnostics_guide_keeps_reporting_and_graph_tools_without_parser_runner() {
        let recovery = include_str!("templates/troubleshooting-recovery.md");
        assert!(recovery.contains("**Create diagnostic report**"));
        assert!(recovery.contains("**Rescan graph**"));
        assert!(recovery.contains("**Create graph verification report**"));
        assert!(!recovery.contains("Help improve Tine's parser"));
        assert!(!recovery.contains("Run comparison"));
    }

    #[test]
    fn the_conflict_review_stays_reachable_while_scrolling_in_the_guide() {
        // Master 61ea6600c: a pinned bar unrolls the review in place.
        let files = include_str!("templates/files-external-edits-backups.md");
        assert!(files.contains("A pinned notice keeps the review reachable while you scroll"));
    }

    #[test]
    fn property_editor_is_documented_in_the_bundled_guide() {
        // GH #164 (family 4): both doors, the add-row, non-ASCII keys, and the
        // read-only refusal; nothing else tells a reader the form exists.
        let tips = include_str!("templates/tips.md");
        let properties = include_str!("templates/pages-links-references-search.md");
        for outcome in [
            "Click a property key to open its page",
            "Shift-click opens it in the right sidebar",
            "before and after editing",
            ":property-pages/enabled? false",
            "it does not remove key links",
        ] {
            assert!(
                properties.contains(outcome),
                "missing property navigation: {outcome}"
            );
        }
        for control in [
            "**Page properties…**",
            "right-click a block for **Properties…**",
            "**Add a property**",
            "does not have to be plain ASCII",
            "stays in the form until Tine can save it",
            "**Escape** to drop it",
            "offers no property editing at all",
        ] {
            assert!(
                tips.contains(control),
                "missing family-4 Guide control: {control}"
            );
        }
    }
}

#[cfg(test)]
mod query_guide_tests {
    /// og 14 Q2: the Guide describes queries as this build runs them — the
    /// OG simple language, the advanced subset with its whole-query refusal, OG's
    /// current-page binding, host-block view properties, visible diagnostics,
    /// the refusal bound, and what is NOT offered here yet.
    #[test]
    fn queries_are_documented_as_this_build_runs_them() {
        let queries = include_str!("templates/queries.md");
        for control in [
            "{{query (task TODO DOING)}}",
            "(page-property type book)",
            "{{tine-query @block scheduled between today and '+7d'}}",
            "Logseq ignores scheduled/deadline date windows",
            "at most 10,000 years",
            "tine.sample:: 10",
            "the whole query is refused",
            ":inputs [:current-page]",
            "The remaining inputs bind in order. Both `[:current-page]` and `(:current-page)` work.",
            "then today's journal. It is not the page the query block sits on",
            "Tine didn't understand part of this query, so it returned no results",
            "more than 20,000 rows",
            "{{tine-query …}}",
        ] {
            assert!(
                queries.contains(control),
                "missing query Guide control: {control}"
            );
        }
        assert!(
            super::GUIDE_TEMPLATES
                .iter()
                .any(|template| template.title == "Features/Queries"),
            "the queries page is in the Guide manifest"
        );
        assert!(include_str!("templates/guide.md").contains("[[Features/Queries]]"));
        assert!(queries.contains("## Publish a query"));
        assert!(queries.contains("whole owner page"));
        assert!(queries.contains("Include all pages"));
    }

    /// og 14 Q4a: the query block's sentence, sheet, text pane, crossing
    /// notice and why-empty are documented, and "Not in this build yet" no
    /// longer lists the text language or the explanation this build ships.
    #[test]
    fn query_sheet_is_documented_as_shipped() {
        let queries = include_str!("templates/queries.md");
        for control in [
            "Type `/query` and choose **Query**",
            "**Find blocks ▾ where …**",
            "**+ Add condition**",
            "**Group selected ▾**",
            "turns it off without removing it",
            "**Save query text**",
            "**Show me**",
            "**Undo that change**",
            "**why empty?**",
            "At rest a query block shows its title, result count and results",
            "**⋯ → Edit**",
            "the real results below it",
            "**Select all** and **Select none**",
            "today±N days",
            "**⋯ → Collapse all / Expand all**",
            "journals use their date titles",
            "A result stays usable while you edit its page in Tine",
            "a block found by its unique `id::` with the same text still works",
            "refuses the whole action",
            "never means a negated date comparison",
            "sortable **Backlinks** column",
        ] {
            assert!(
                queries.contains(control),
                "missing query Guide control: {control}"
            );
        }
        assert!(!queries.contains("## Not in this build yet"));
    }

    /// GH #619 (og-query-ux): the Guide names every sheet capability the
    /// design list added, with the control's own wording.
    #[test]
    fn gh619_query_sheet_ux_is_documented() {
        let queries = include_str!("templates/queries.md");
        for control in [
            "onto another group to move that condition into it",
            "**Any status**",
            "**In a journal page**",
            "*Scheduled: next 7 days*",
            "nothing the builder wrote is labelled *advanced*",
            "follow every change you make, before you save",
            "Matches that share a parent show that parent's breadcrumb once",
            "**⋯ → View → Show breadcrumbs**",
            "`tine.breadcrumbs:: false`",
            "Search and List page results show the page title",
            "**Pages and blocks**",
            "`tine.result-kinds:: pages-and-blocks`",
            "press **Edit as text**",
            "with the page's properties as text underneath; press the pencil beside a result to edit those properties",
            "reveal the pencil (**Edit query**) and **⋯**",
            "**Done** (at the bottom right of the builder)",
            "**Cancel** beside it drops unsaved text",
            "and **Pages and blocks** travel with it",
            "a query whose top level is **Any of** says so above its rows",
            "**Grouped by**",
            "**⋯ → View → Group by → None** to remove grouping",
            "instead of a table containing only `(none)`",
            "the builder then reads *Find pages and blocks*",
            "a section that a **Sample** cut short says *More pages match than are shown*",
        ] {
            assert!(
                queries.contains(control),
                "missing GH #619 query Guide control: {control}"
            );
        }
    }

    /// GH #651: the Guide says why a task nested under a matching task has no
    /// row of its own in the Table (OG's top-level-result rule, ADR 0042).
    #[test]
    fn gh651_guide_states_the_nested_match_rule() {
        let queries = include_str!("templates/queries.md");
        assert!(
            queries.contains(
                "A block that matches directly under another block that also matches is not a result of its own, as in Logseq"
            ),
            "queries.md must state the nested-match rule"
        );
        assert!(
            queries.contains("a match under a block that does not match is its own result"),
            "queries.md must say a match below a non-matching block is its own result"
        );
    }

    /// GH #542 (master c1b14a859): the Guide's advanced-query example is one
    /// Tine runs whole, and the page states the disclosed-superset rule.
    #[test]
    fn gh542_guide_advanced_query_example_runs_whole() {
        let workflow = super::GUIDE_TEMPLATES
            .iter()
            .find(|template| template.title == "Workflows/Find and revisit")
            .expect("the find-and-revisit workflow is registered");
        let start = workflow
            .markdown
            .find("`[:find ")
            .expect("the Guide shows an advanced query");
        let example = &workflow.markdown[start + 1..];
        let example = &example[..example.find('`').expect("closed code span")];
        let today = tine_config::date::JournalDate::today();
        let (query, _) = tine_query::parse_query_input(
            example,
            tine_query::QueryInput::Og,
            today,
            tine_query::registry::Registry::none(),
        );
        let result = tine_query::resolve_for_execution(
            &query,
            &tine_query::ir::ExecutionContext::none(),
            today,
            &tine_config::date::JournalFormat::default(),
        );
        assert!(result.report().supported, "{example}");
        assert!(
            result.report().ignored.is_empty(),
            "{:?}",
            result.report().ignored
        );
        // Audit #1: a part Tine cannot read refuses the whole query (the old
        // "never fewer / left out whole" partial-run rule is retired).
        assert!(workflow.markdown.contains("refuses the whole query"));
        assert!(!workflow.markdown.contains("is left out whole"));
    }

    /// OG parity audit #8/#8a/#9: what a simple query returns and how a legacy
    /// table is laid out are stated where users read them.
    #[test]
    fn query_result_shape_is_documented() {
        let queries = include_str!("templates/queries.md");
        for control in [
            "`(namespace Project)` — blocks on the pages directly under a namespace",
            "journal days newest first, then the other pages by name",
            "`query-properties:: [:block :page :status]`",
            "`query-sort-desc:: false`",
        ] {
            assert!(
                queries.contains(control),
                "missing query Guide control: {control}"
            );
        }
    }

    #[test]
    fn query_display_and_type_declarations_are_documented() {
        let queries = include_str!("templates/queries.md");
        for control in [
            "Open **⋯ → View**",
            "Choosing **Page** shows each block's owning page",
            "**complete sample**",
            "**Count**, **Sum**, **Average**, or **None**",
            "Built-in columns such as Page and State have no property total",
            "leaves the total blank or shows why it is unavailable",
            "With breadcrumbs off, results are evenly spaced across source pages",
            "`tine.fields::` remains the table's schema",
            "number of blocks or pages",
            "**declare type…**",
            "**list of**",
            "mismatches against a declaration",
        ] {
            assert!(
                queries.contains(control),
                "missing Q4b Guide control: {control}"
            );
        }
    }
}

#[cfg(test)]
mod theme_presentation_guide_tests {
    /// Theme API 0.2 (master 1488588b8/c8b18f327, ADR 0059) is documented where
    /// users meet themes: bounded presentation, and a Today summary Tine renders.
    #[test]
    fn declarative_theme_presentation_is_documented_in_the_bundled_guide() {
        let plugins = include_str!("templates/plugins.md");
        assert!(plugins.contains("bounded Tine-owned presentation styles"));
        assert!(plugins.contains("are chosen independently"));
        assert!(plugins.contains("The theme receives neither those tasks"));
        assert!(!plugins.contains("Token themes live under"));
    }
}

#[cfg(test)]
mod customize_look_guide_tests {
    use super::*;

    const TITLE: &str = "Workflows/Customize Tine's look";

    fn page() -> &'static str {
        GUIDE_TEMPLATES
            .iter()
            .find(|t| t.title == TITLE)
            .unwrap_or_else(|| panic!("Guide page {TITLE:?} is not bundled"))
            .markdown
    }

    /// GH #823: the page names the setting and the way to overrule the guess.
    #[test]
    fn the_customize_page_teaches_right_to_left_notes() {
        assert!(page().contains("Right-to-left note layout"));
        assert!(page().contains("Choosing Persian"));
        assert!(page().contains("U+200F"));
    }

    /// GH #610: a user who wants to change one visual detail must be able to
    /// find the page from the Guide index, find the file, open it, recover from
    /// a broken stylesheet, and inspect an element, using the names the app
    /// shows. `src/themeTokens.guard.test.ts` checks the token table and the
    /// control names against the contract and the Settings source.
    #[test]
    fn the_customize_page_is_reachable_and_teaches_the_whole_loop() {
        let index = GUIDE_TEMPLATES
            .iter()
            .find(|t| t.title == "Tine Guide")
            .unwrap()
            .markdown;
        assert!(index.contains("[[Workflows/Customize Tine's look]]"));
        for other in [
            include_str!("templates/extend-tine.md"),
            include_str!("templates/plugins.md"),
        ] {
            assert!(other.contains("[[Workflows/Customize Tine's look]]"));
        }
        let page = page();
        for needed in [
            "logseq/custom.css",
            "--ls-block-properties-background-color",
            "--tine-comment-highlight-bg",
            "--tine-comment-card-bg",
            ".comment-popup-content",
            "data-author",
            // GH #892: the authorship hooks, the thread example and the icon tokens.
            ".author-run-continued",
            "**Author marks**",
            "**Thread**",
            "--author-color",
            "--tine-author-gutter",
            "--tine-author-icon-size",
            "background-image",
            "data:image/svg+xml",
            "`https:` address",
            "does not work in `custom.css`",
            "**Edit global CSS**",
            "**Open in default app**",
            "**Open custom.css in default app**",
            "**Open global CSS (global.css) in default app**",
            "Saves from your external editor apply live",
            "per-user config directory",
            "**Reload**",
            "**Ctrl+K**",
            "Settings",
            "**Edit custom.css**",
            "**Disable custom CSS**",
            "**Developer tools**",
            "**Ctrl+Shift+J**",
            "Soft",
            "--tine-embed-bg: transparent",
            "--tine-bullet-color",
            "--tine-content-width",
            "--tine-content-font",
            "Nord, Solarized, Gruvbox",
            // Style knobs (GH #610 item 3): the Fine-tuning section and its
            // three first rows, named as Settings shows them.
            "**Fine-tuning**",
            "**Embedded blocks**",
            "**Links to the web or a file**",
            "**Links to pages that do not exist yet**",
            // GH #856: indent guides colored by nesting level, with their off switch.
            "**Color indent guides by level**",
            "--guide-hue-1",
            "style.knobs.v1",
            // Discussion #714: the transient toggle class for theme animations.
            "`just-toggled`",
            "never there when a page loads",
            // glyphs by default, the same in the editor; Off shows them as typed.
            "**Typographic replacements**",
            "**On (display only)**, the default",
            "clicking into a block does not change how it looks",
            "**Off** shows them as typed",
            "While Find in page is open, they show as typed",
            // GH #773: individual tags and page links can be themed by name.
            "a.tag[data-ref=\"ai-note\"]",
            "lowercased page name",
            "namespace",
            "alias",
        ] {
            assert!(page.contains(needed), "the page must mention {needed}");
        }
        assert!(
            page.matches("```css").count() >= 10,
            "ten copy-paste recipes"
        );
        assert!(page.contains("What you should see"));
    }
}

#[cfg(test)]
mod og_20d_guide_tests {
    use super::*;

    fn page(title: &str) -> &'static str {
        GUIDE_TEMPLATES
            .iter()
            .find(|t| t.title == title)
            .unwrap_or_else(|| panic!("Guide page {title:?} is not bundled"))
            .markdown
    }

    #[test]
    fn where_things_are_documents_page_width_settings_size_and_region_failures() {
        let map = page("Start/Where things are");
        for detail in [
            "**t w**",
            "**Standard page width**",
            "**Wide page width**",
            "resize any graph window down to 390 pt wide",
            "enlarges the dialog",
            "**Retry**",
        ] {
            assert!(
                map.contains(detail),
                "missing where-things-are detail: {detail}"
            );
        }
    }

    #[test]
    fn where_things_are_documents_the_help_button_switch_and_settings_paths() {
        // GH #926 (D-20261111-QP2): a hideable "?" that leaves help reachable,
        // and Settings two taps away from the "···" menu and the phone drawer.
        let map = page("Start/Where things are");
        for detail in [
            "**Show the help button**",
            "**Toggle help**",
            "Settings → **Help & diagnostics**",
            "**Settings → Appearance → Toolbar**",
            "**Customize toolbar…**",
            "**On the toolbar** and **In the … menu**",
            "the rightmost go into the menu first",
            "Your choice stays on this device and survives a restart",
            "**Reset toolbar** restores the default",
            "fixed **Settings** row",
            "the toolbar has no workspace switcher",
            "the first row of the left drawer",
        ] {
            assert!(
                map.contains(detail),
                "missing where-things-are detail: {detail}"
            );
        }
    }

    #[test]
    fn where_things_are_documents_the_full_all_pages_view() {
        // GH #335: the sidebar entry navigates directly to the full view.
        let map = page("Start/Where things are");
        for detail in [
            "**All pages** entry opens",
            "**Updated** column shows when each page",
            "**Page** (name)",
            "**Show journals**",
            "**Journal date**",
            // D-20261102-CM4: reference-only pages are listed, and the count
            // is the size of the page's Linked References.
            "pages with no file of their own",
            "the number of blocks the page's Linked References lists",
        ] {
            assert!(
                map.contains(detail),
                "missing All pages view detail: {detail}"
            );
        }
    }

    #[test]
    fn where_things_are_documents_the_full_namespaces_view() {
        // GH #335: the sidebar Namespaces section keeps its tree and opens the full view.
        let map = page("Start/Where things are");
        for detail in [
            "**Open the full view…**",
            "full **Namespaces** view",
            "**Expand all** and **Collapse all**",
            "The **Pages** column",
            "each with the path above its name",
        ] {
            assert!(
                map.contains(detail),
                "missing Namespaces view detail: {detail}"
            );
        }
    }

    #[test]
    fn troubleshooting_documents_the_launch_failure_card_and_failed_regions() {
        let recovery = page("Reference/Troubleshooting and recovery");
        for detail in [
            "Tine could not open your last graph",
            "**Try again**",
            "**Copy details**",
            "**Retry**",
            "Changed on disk",
            "A panel says it could not load something",
            "Couldn’t load references to this block",
            "Couldn’t load search results",
            "A red error message appears",
            "stays on screen until you close it",
            "Recent error messages",
            "kept in memory only",
        ] {
            assert!(
                recovery.contains(detail),
                "missing recovery detail: {detail}"
            );
        }
        // og has no search index: no page may describe rebuilding or waiting on one.
        for page in GUIDE_TEMPLATES {
            for forbidden in ["Rebuild the index", "Indexing…", "Managed Storage"] {
                assert!(
                    !page.markdown.contains(forbidden),
                    "{} documents a feature og does not have: {forbidden}",
                    page.title
                );
            }
        }
    }

    /// AP2/D11 (Martin 2026-10-04): the query-model reference states the rule,
    /// names the bare `(task)` / `(priority)` reading (as in Logseq since
    /// GH #422, so the rule has no exception) and the refusals, and is linked
    /// from the Guide index and the Queries page.
    #[test]
    fn query_model_reference_states_the_rule_and_every_divergence_class() {
        let model = page("Reference/Tine query model");
        for promised in [
            "never less",
            "never changes your files",
            "`cafe` does not find `café`",
            "`(task)` with no markers",
            "no datalog engine",
            "`:view` and `:result-transform` never run",
            "`:remove-block-children? false`",
            "Advanced-query shapes that run",
            "Tagged-page name results",
            "numeric `yyyymmdd` inputs",
            "each exactly one of four date sources for `?d`",
            "a comparison on `?d` before the `or` or inside an alternative",
            "strict `>` / `<`",
            "reversed bounds return nothing",
            "`direct_ref('project')`",
            "A reference finds the page by any of its names",
            "A journal answers to every spelling of its date",
            "20,000 rows",
            "Tine 0.6 (stable)",
        ] {
            assert!(
                model.contains(promised),
                "query model page lost: {promised}"
            );
        }
        assert!(page("Tine Guide").contains("[[Reference/Tine query model]]"));
        assert!(page("Features/Queries").contains("[[Reference/Tine query model]]"));
    }

    /// Card BhkrU: the Queries page teaches the "mentions a day after today"
    /// condition, what counts as a mention, and its element fields.
    #[test]
    fn queries_document_the_future_day_mention_condition() {
        let queries = page("Features/Queries");
        for detail in [
            "`{{tine-query any(direct_refs, day > today)}}`",
            "whether or not that day has a journal file yet",
            "Only the block's own links count",
            "a `SCHEDULED:` or `DEADLINE:` date is not a mention",
            "`name`, `journal` (true for a journal day) and `day`",
        ] {
            assert!(queries.contains(detail), "Queries page lost: {detail}");
        }
    }

    /// GH #422, D-18: a bare `(task)` / `(priority)` adds no condition, as in
    /// OG Logseq, and the on-query note's three rewrites are documented with
    /// the open-task rule they write. The retired claim (bare `(task)` means
    /// open tasks, an intentional OG difference) must not come back.
    #[test]
    fn queries_document_bare_task_as_og_and_the_rewrite_hint() {
        let queries = page("Features/Queries");
        assert!(queries.contains("Click **Convert**"));
        assert!(queries.contains("refuses to run those blocks as written"));
        for detail in [
            "`(task)` with no markers",
            "`(priority)` with no levels",
            "add no condition, exactly as in OG Logseq",
            "`(and (task) [[x]])` finds what `[[x]]` finds",
            "**Open tasks**",
            "**Any task**",
            "**A, B or C**",
            "has a task marker",
            "`DONE`",
            "`CANCELED`",
            "`CANCELLED`",
            "`WAITING`",
            "`IN-PROGRESS`",
            "explicit marker lists",
        ] {
            assert!(
                queries.contains(detail),
                "missing bare task detail: {detail}"
            );
        }
        let model = page("Reference/Tine query model");
        assert!(model.contains(
            "`(task)` with no markers and `(priority)` with no levels add no condition."
        ));
        for page_text in [&queries, &model] {
            for retired in [
                "intentionally differs from OG",
                "finds less",
                "one exception",
            ] {
                assert!(
                    !page_text.contains(retired),
                    "the retired bare-task difference is back: {retired}"
                );
            }
        }
    }

    /// tine#1011: a packaged Tine Beta is started as `tine-beta`. A page that tells the
    /// reader to run `tine …` gives that one substitution where its first command stands;
    /// no step spells a second command.
    #[test]
    fn pages_with_tine_commands_give_the_packaged_beta_substitution() {
        // These name a command while describing something else; nobody is told to run it.
        let mentions = [
            "Reference/Files, external edits, and backups",
            "Reference/Platforms and mobile",
        ];
        let mut ruled = 0;
        for t in GUIDE_TEMPLATES.iter() {
            let Some(first) = t.markdown.lines().find(|line| line.contains("`tine ")) else {
                continue;
            };
            assert!(
                !t.markdown.contains("`tine-beta "),
                "{} spells out a Beta command line",
                t.title
            );
            if mentions.contains(&t.title) {
                continue;
            }
            assert!(
                first.contains("type `tine-beta`"),
                "{}: the first `tine` command comes without the packaged Beta's: {first}",
                t.title
            );
            ruled += 1;
        }
        assert_eq!(
            ruled, 3,
            "command line, quick capture, bring an existing graph"
        );
    }

    /// og-D D4 (master e7af4db9c): the command-line reference names every shipped
    /// command and og's create-only export contract, and the guide index links it.
    #[test]
    fn command_line_reference_covers_the_shipped_surface_and_safety_defaults() {
        let cli = page("Reference/Command line");
        for promised in [
            "tine --help",
            "tine --version",
            "has its own command, `tine-beta`, so it can sit next to Tine",
            "tine open GRAPH",
            "tine capture",
            "tine export static GRAPH",
            "tine export live GRAPH",
            "tine doctor GRAPH",
            "tine page current",
            "no-current-page",
            "block_url",
            "block that has an `id::` has focus",
            "has `block_url: null`",
            "Page URLs name their graph with `?graph=UUID`",
            "creates `logseq/tine-graph-id`",
            "command exits 1 with the cause on stderr",
            "--output PARENT",
            "absolute path",
            "refuses to replace",
            "man tine",
            // og I1f (#35): the live export's home choice and doctor's findings.
            "--home \"Page name\"",
            "configured home page when it is exported",
            "every unreadable page",
            "claimed by more than one file",
            "exits with status 1",
            // A date as `add --page`'s name is the day's journal, as a link is.
            "is that day's journal, as `[[2026-10-13]]` is",
        ] {
            assert!(cli.contains(promised), "Guide omitted {promised}");
        }
        for stale in ["--replace", "graph-relative"] {
            assert!(
                !cli.contains(stale),
                "og export has no {stale}; master-only wording leaked in"
            );
        }
        assert!(page("Tine Guide").contains("[[Reference/Command line]]"));
    }

    #[test]
    fn command_line_guide_teaches_read_commands_ownership_and_script_results() {
        let cli = page("Reference/Command line");
        for command in [
            "tine status",
            "tine page show",
            "tine journal",
            "tine block show",
            "tine refs",
            "tine search",
            "tine query",
            "tine pages",
        ] {
            assert!(cli.contains(command), "Guide must teach {command}");
        }
        // Check connected concepts within a teaching block, not exact prose.
        let blocks: Vec<_> = cli.lines().map(str::to_lowercase).collect();
        for concepts in [
            vec!["read commands", "do not change", "notes"],
            vec!["unsaved", "app", "page"],
            vec!["--graph", "tine_graph", "working directory", "logseq/"],
            vec!["id::", "uuid", "descendants"],
            vec!["--namespace", "existing", "pages"],
            vec!["app", "automatically", "tine serve", "30", "idle"],
            vec![
                "tine serve",
                "launch snapshot",
                "newest backup zip",
                "6 hours",
                "future-dated",
                "files, external edits, and backups",
            ],
            vec!["handover", "60", "timeout", "--stop"],
            vec![
                "windows",
                "read and write",
                "handover",
                "--stop",
                "named pipe",
            ],
            vec![
                "tine.exe",
                "path",
                "paths with spaces",
                "owner-unsafe",
                "exit 5",
            ],
            vec!["busy pipe", "waits", "previous owner", "3 seconds"],
            vec!["android", "ios", "no command-line"],
            vec!["--json", "stdout", "tine.cli/1"],
            vec!["stderr", "exit", "diagnostics", "truncation"],
            vec!["cli-output.md", "fields", "exit-code"],
        ] {
            assert!(
                blocks
                    .iter()
                    .any(|block| concepts.iter().all(|concept| block.contains(concept))),
                "Command-line onboarding must connect {concepts:?}"
            );
        }
    }

    /// CLI slice 2: the write commands, how blocks are named, attribution, and
    /// what happens with the app open.
    #[test]
    fn command_line_guide_teaches_write_commands_handles_and_the_open_app() {
        let cli = page("Reference/Command line");
        for command in [
            "tine add",
            "tine edit",
            "tine prop set",
            "tine prop remove",
            "tine move",
            "tine delete",
            "tine page create",
            "tine page rename",
            "tine page delete",
            "tine ref BLOCK",
            "tine embed BLOCK",
            "--rev",
        ] {
            assert!(cli.contains(command), "Guide must teach {command}");
        }
        let blocks: Vec<_> = cli.lines().map(str::to_lowercase).collect();
        for concepts in [
            vec!["handle", "fingerprint", "id::", "stale"],
            vec!["handle", "printed name", "title::", "file you read"],
            vec!["tine page rename", "page name conflicts", "retry"],
            vec!["1 mib", "tine edit", "frame-too-large", "before changing"],
            vec!["tine.author::", "agent", "--author", "tine_author"],
            vec!["by default", "every block", "tine.author::"],
            vec!["tine edit", "tine_author", "commits", "--author"],
            vec![
                "--no-author",
                "personal script",
                "no author property",
                "mcp",
            ],
            // #840: an edit keeps properties; removal has its own verb.
            vec!["tine edit", "properties stay", "tine prop remove"],
            vec![
                "tine prop set --page",
                "tine prop remove --page",
                "--journal",
                "alias",
                "title",
                "--rev",
                "no author property",
            ],
            vec!["app open", "typed", "saved first", "window", "stale"],
            vec!["--journal", "creating", "standard input"],
            vec!["broken", "references", "delete"],
            vec![
                "tine delete",
                "refuses",
                "--yes",
                "--force",
                "nothing changed",
            ],
            vec![
                "removed text",
                "children",
                "properties",
                "65,536",
                "truncated",
            ],
            vec!["exits 6", "nothing changed", "exits 8"],
        ] {
            assert!(
                blocks
                    .iter()
                    .any(|block| concepts.iter().all(|concept| block.contains(concept))),
                "Command-line onboarding must connect {concepts:?}"
            );
        }
    }

    /// CLI slice 3 (D-20261019-CL1…CL4): git runs, the user's snapshot first,
    /// the squash conditions and a revert that keeps the user's later edits.
    #[test]
    fn command_line_guide_teaches_git_runs() {
        let cli = page("Reference/Command line");
        for command in [
            "tine run begin",
            "--run",
            "TINE_RUN",
            "tine run show",
            "tine run end",
            "tine run revert",
        ] {
            assert!(cli.contains(command), "Guide must teach {command}");
        }
        let blocks: Vec<_> = cli.lines().map(str::to_lowercase).collect();
        for concepts in [
            vec![
                "git repository",
                "committed",
                "your own git name",
                "agent's commit",
            ],
            vec!["squashes", "pushed", "left as they are"],
            vec!["revert", "you changed since", "keeps your text", "listed"],
            vec!["merge or rebase", "detached", "not committed"],
        ] {
            assert!(
                blocks
                    .iter()
                    .any(|block| concepts.iter().all(|concept| block.contains(concept))),
                "Command-line onboarding must connect {concepts:?}"
            );
        }
    }

    /// og 21a: a live-draft conflict is merged at the page and survives a
    /// restart; a rename leaves a mid-merge referrer alone and says so.
    #[test]
    fn guide_describes_live_conflict_review_and_marker_referrers() {
        let recovery = include_str!("templates/troubleshooting-recovery.md");
        assert!(recovery.contains("compares **Your unsaved edits** with **The file on disk now**"));
        assert!(recovery.contains("If the file changes again before you apply, nothing is written"));
        assert!(recovery.contains("the same comparison appears on that page after the next start"));
        let files = include_str!("templates/files-external-edits-backups.md");
        assert!(files.contains("never rewritten by a rename"));
    }

    /// og 22a: external-change freshness is user-visible — always ask, the
    /// focus pass, bulk grouping, ignored noise folders, the polling fallback
    /// and the Review-only banner for a live draft.
    #[test]
    fn guide_describes_external_change_freshness() {
        let files = include_str!("templates/files-external-edits-backups.md");
        for control in [
            "**Always ask before applying an external change**",
            "**Keep mine** / **Use disk version**",
            "Selected blocks stay selected when Tine can still identify them",
            "Returning to Tine asks the watcher for a fresh pass",
            "grouped into one external revision",
            "`.git/`",
            "checks for external changes every 3 seconds instead",
            "shows a banner with **Review**",
            "under **Unsaved drafts**",
        ] {
            assert!(
                files.contains(control),
                "missing 22a Guide control: {control}"
            );
        }
        let recovery = include_str!("templates/troubleshooting-recovery.md");
        assert!(recovery.contains("offers only **Review**"));
    }

    #[test]
    fn guide_says_where_text_waits_while_the_disk_is_full() {
        let files = include_str!("templates/files-external-edits-backups.md");
        assert!(files
            .contains("**Unsaved changes** says that only the running Tine has it. Tine goes on"));
    }

    /// og 22c: sheets in an export are computed by the app; the command-line
    /// export keeps the plain outline (a named divergence) and a sheet that
    /// cannot be computed degrades to the outline with a note.
    #[test]
    fn guide_describes_sheets_in_export_and_the_cli_divergence() {
        let files = include_str!("templates/files-external-edits-backups.md");
        assert!(files.contains("`tine export query`"));
        let cli = include_str!("templates/command-line.md");
        for detail in [
            "tine export query GRAPH '((UUID))'",
            "--name",
            "--force",
            "--query '(page-property tags gptpro)' --name gptpro",
            "--page \"Project queries\"",
            "parent before nested children",
            "Inline queries require `--name`",
            "exactly one source",
            "exactly one query",
            "previous export in recovery",
            "plain row outlines",
        ] {
            assert!(
                cli.contains(detail),
                "missing query export instruction: {detail}"
            );
        }
        assert!(files.contains(
            "Tine computes them with the app's own sheet code before it writes the export"
        ));
        assert!(files.contains(
            "has no app to compute them, so it writes a sheet as the plain outline of its rows"
        ));
        assert!(files.contains("A sheet that cannot be computed"));
        assert!(files.contains("the export still succeeds"));
        // A query-backed table or board exports as a sheet; the old "result list for now" is gone.
        assert!(
            files.contains("A table or board that shows a query's results is written the same way")
        );
        assert!(!files.contains("result list for now"));
        // A row on an unpublished page is left out, not the whole sheet.
        assert!(files
            .contains("a result on a page the export does not publish is left out of the table"));
        assert!(!files.contains("if any result sits on a page the export does not publish"));
        // og E: a query board can be ungrouped.
        assert!(include_str!("templates/sheets.md").contains("also offers **No grouping**"));
    }

    /// og-D: the cross-device graph verifier is user-visible: create, copy or
    /// save, compare, name the differing paths, and refuse to confirm a match
    /// from an incomplete report.
    #[test]
    fn troubleshooting_documents_cross_device_graph_verification() {
        let recovery = page("Reference/Troubleshooting and recovery");
        for detail in [
            "**Create graph verification report**",
            "**Copy graph report**",
            "**Save graph report…**",
            "**Compare reports**",
            "**Only on this device**",
            "**Different bytes**",
            "never file contents",
            "no match is confirmed",
        ] {
            assert!(
                recovery.contains(detail),
                "missing graph verification detail: {detail}"
            );
        }
    }

    /// GH #623: the Windows Defender hint and its opt-in exclusion are
    /// user-visible: what triggers it, the click that is required, and each
    /// outcome the user can see.
    #[test]
    fn troubleshooting_documents_the_windows_defender_hint() {
        let recovery = page("Reference/Troubleshooting and recovery");
        for detail in [
            "Opening a large graph is slow on Windows",
            "**Add an exclusion for this graph folder**",
            "Windows asks for administrator approval",
            "Tine never changes Defender without that choice",
            "the notice returns the next time this graph opens slowly",
            "`windowsDefenderRealtime`",
            "never any path",
        ] {
            assert!(
                recovery.contains(detail),
                "missing Windows Defender hint detail: {detail}"
            );
        }
    }

    #[test]
    fn guide_says_public_false_pages_are_never_exported() {
        let files = include_str!("templates/files-external-edits-backups.md");
        assert!(files.contains("A page marked `public:: false` is never exported"));
        assert!(files.contains("`:publishing/all-pages-public? true`"));
        let queries = include_str!("templates/queries.md");
        assert!(queries.contains("it still leaves out pages marked `public:: false`"));
        // REG-QUERY-EXPORT-PRIVATE-PAGES: a query export leaves them out too.
        assert!(files.contains(
            "Pages marked `public:: false` and the exports page stay out even when the query matches them"
        ));
        assert!(!files.contains("whatever their `public::` setting"));
    }
}

/// og-I2: three master Guide sentences (GH #468/#464 sidebar link areas,
/// GH #514/#516 embed root bullet, search-fold mark examples) and the checks
/// that keep them true.
#[cfg(test)]
mod i2_guide_sentence_tests {
    #[test]
    fn sidebar_link_areas_are_named_for_both_sidebars() {
        let page = super::GUIDE_TEMPLATES
            .iter()
            .find(|template| template.title == "Workflows/Find and revisit")
            .expect("find-and-revisit workflow is registered");
        assert!(page
            .markdown
            .contains("In the left sidebar the whole row is the link"));
        assert!(page
            .markdown
            .contains("In the right sidebar, where items are parked pages"));
    }

    #[test]
    fn embed_host_and_source_bullet_ownership_is_documented() {
        let page = include_str!("templates/pages-links-references-search.md");
        for outcome in [
            // D-20261030-EMB: a block embed's one bullet is the host's position.
            "Where a block sits is per page; what it says is shared",
            "A block embed shows one bullet, the embedded block's own",
            "dragging that bullet, **Tab**/**Shift+Tab**, **Move block up/down** and selecting it act on the block containing `{{embed ...}}`",
            // GH #641's source move and notice stay for page embeds only.
            "**Move block up/down** on a page embed's top-level block moves the source block among its own siblings",
            "its text and children are the source's, so editing them edits the source",
            "A block that has its own text besides the embed keeps its own bullet",
            "A page embed has its own host bullet",
            "Every other bullet inside an embed acts on its source block",
            "Folding a block further inside the embed folds that source block itself",
            "Cutting and pasting inside an embed really moves the source block",
            "Deleting inside an embed deletes the source",
            "**Undo** restores these changes",
            "Clicking an embedded bullet zooms into the source block",
            "extending it across the host/source boundary is refused",
        ] {
            assert!(
                page.contains(outcome),
                "embed onboarding must explain {outcome}"
            );
        }
    }

    #[test]
    fn search_guide_mark_examples_are_what_search_does() {
        use tine_base::search_fold::fold;
        let page = include_str!("templates/pages-links-references-search.md");
        for (query, text) in [
            ("cafe", "café"),
            ("lodz", "Łódź"),
            ("Tine", "Ｔｉｎｅ"),
            ("елка", "ёлка"),
        ] {
            assert!(page.contains(&format!("`{query}` finds `{text}`")));
            assert_eq!(fold(query, true), fold(text, true), "{query} finds {text}");
        }
        for (query, text) in [("か", "が"), ("и", "й"), ("क", "कु")] {
            assert!(page.contains(&format!("`{query}` does not find `{text}`")));
            assert_ne!(
                fold(query, true),
                fold(text, true),
                "{query} must not find {text}"
            );
        }
    }
}

#[cfg(test)]
mod external_link_guide_tests {
    #[test]
    fn guide_explains_external_copy_lazy_identity_and_missing_targets() {
        let guide = include_str!("templates/find-and-revisit.md");
        for outcome in [
            "**Copy link**",
            "`tine://`",
            "`logseq/tine-graph-id`",
            "saved ID alone",
            "missing graph or target",
            "remembers that choice",
        ] {
            assert!(
                guide.contains(outcome),
                "GH #181 Guide is missing {outcome}"
            );
        }
    }

    #[test]
    fn guide_explains_reference_breadcrumb_context() {
        // GH #526: a clickable breadcrumb nobody is told about reads as missing.
        let guide = include_str!("templates/find-and-revisit.md");
        for outcome in [
            "Click an ancestor in a **Linked References** or **Unlinked References** breadcrumb",
            "**Shift+click** opens the ancestor in the right sidebar",
            "leaving and returning resets it",
        ] {
            assert!(
                guide.contains(outcome),
                "GH #526 Guide is missing {outcome}"
            );
        }
    }
}

#[cfg(test)]
mod tql_assistant_guide_tests {
    /// GH #551 (EllisMorrow): TQL's learning barrier is mostly gone when an assistant writes the query, so the
    /// Guide says so and gives a prompt to copy: what TQL is, where the reference lives, and the ask.
    #[test]
    fn guide_offers_a_copyable_prompt_for_an_assistant_to_write_tql() {
        let guide = include_str!("templates/find-and-revisit.md");
        for outcome in [
            "Let an AI assistant write the query",
            "Its queries are written in TQL",
            "https://tine.page/guide/workflows-find-and-revisit.html",
            "\"Query text (TQL)\" section",
            "What I want to find:",
            "before you press **Save query text**",
        ] {
            assert!(
                guide.contains(outcome),
                "GH #551 Guide is missing {outcome}"
            );
        }
        let prompt = guide
            .split("```text\n")
            .nth(1)
            .and_then(|rest| rest.split("```").next())
            .expect("the prompt is a fenced block");
        assert!(
            prompt.contains("@block or @page"),
            "the prompt names the two row kinds"
        );
        assert!(
            prompt.trim_start().starts_with("I use Tine"),
            "the prompt opens by saying what Tine is"
        );
    }
}

#[cfg(test)]
mod asset_manifest_tests {
    use super::*;

    #[test]
    fn capture_guide_explains_snapshot_remainders_and_unconfirmed_exit() {
        let guide = GUIDE_TEMPLATES
            .iter()
            .find(|page| page.title == "Features/Quick capture")
            .unwrap()
            .markdown;
        assert!(guide.contains("additions stay for your next capture"));
        assert!(guide.contains("plain retry"));
        assert!(guide.contains("says it can't confirm the capture and keeps the text"));
        assert!(guide.contains("**Add text** reminder"));
        assert!(guide.contains("never reached a graph"));
        assert!(guide.contains("After a refused filing, **Esc** keeps the text too"));
        assert!(guide.contains("reopen the capture box to file it into the current graph"));
        assert!(guide.contains("previous graph"));
        assert!(guide.contains("without clearing its text or retry identity"));
        assert!(guide.contains("does not survive quitting"));
    }

    /// GH #807: a reader pressed the filing key (Ctrl+Shift+Enter) in another app and
    /// expected a capture box. Tine registers no system-wide hotkey; the Guide must say
    /// so, say what that key is, and give the OS-side setup on every desktop platform.
    #[test]
    fn capture_guide_says_there_is_no_builtin_hotkey_and_covers_every_desktop_setup() {
        let guide = GUIDE_TEMPLATES
            .iter()
            .find(|page| page.title == "Features/Quick capture")
            .unwrap()
            .markdown;
        assert!(guide.contains("Tine does not register a system-wide hotkey itself"));
        assert!(guide.contains("Keep Quick Capture ready"));
        assert!(guide.contains("hides the box and keeps the draft"));
        assert!(guide.contains("first time you open"));
        assert!(guide.contains("does nothing"));
        assert!(guide.contains("works *inside* the capture box"));
        for platform in ["**Linux**", "**Windows**", "**macOS**"] {
            assert!(guide.contains(platform), "missing setup for {platform}");
        }
        assert!(!guide.contains("Set it up (Linux"));
        assert!(guide.contains("**Shortcut key**"));
        assert!(guide.contains("` --capture` after the closing quote"));
        assert!(guide.contains("**Run Shell Script**"));
        assert!(guide.contains("Show Tine in the system tray"));
    }

    fn collect_guide_asset_refs(markdown: &str, into: &mut std::collections::HashSet<String>) {
        let mut rest = markdown;
        while let Some(i) = rest.find("../assets/") {
            let after = &rest[i + "../assets/".len()..];
            let end = after
                .find(|c: char| {
                    matches!(
                        c,
                        ')' | ']' | '"' | '\'' | '<' | '>' | '|' | '\n' | '\r' | '\t'
                    )
                })
                .unwrap_or(after.len());
            let name = after[..end].trim();
            if !name.is_empty() {
                into.insert(name.to_string());
            }
            rest = &after[end..];
        }
    }

    #[test]
    fn guide_assets_are_exactly_the_sorted_top_level_assets_the_templates_reference() {
        let mut referenced = std::collections::HashSet::new();
        for template in GUIDE_TEMPLATES {
            collect_guide_asset_refs(template.markdown, &mut referenced);
        }
        let mut referenced: Vec<String> = referenced.into_iter().collect();
        referenced.sort();
        let manifest: Vec<&str> = GUIDE_ASSETS.iter().map(|asset| asset.name).collect();
        assert_eq!(
            manifest, referenced,
            "GUIDE_ASSETS must list every referenced asset, sorted, once"
        );
        assert_eq!(manifest, ["quick-capture.png"]);
        for asset in GUIDE_ASSETS {
            assert!(
                !asset.name.contains('/') && !asset.name.contains('\\'),
                "guide assets must be top-level files: {}",
                asset.name
            );
            assert!(!asset.bytes.is_empty(), "{}", asset.name);
        }
    }
}

#[cfg(test)]
#[path = "rename_merge_guide_tests.rs"]
mod rename_merge_guide_tests;

#[cfg(test)]
mod guide_wire_tests {
    #[test]
    fn bundled_guide_serializes_its_page_dto() {
        let page = super::bundled_guide_pages().into_iter().next().unwrap();
        let payload = serde_json::to_value(&page).unwrap();
        assert_eq!(payload["title"], page.title);
        assert_eq!(payload["markdown"], page.markdown);
        assert_eq!(payload["page"], serde_json::to_value(&page.page).unwrap());
        assert_eq!(payload["page"]["format"], "md");
        assert_eq!(payload["page"]["guide"], true);
        assert!(payload["page"]["blocks"].is_array());
    }
}
