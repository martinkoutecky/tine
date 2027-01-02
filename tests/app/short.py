"""The short run of the real window that a train makes (bin/join, through bin/check and bin/window): which tests, by what
changed. This is the one place that says so.

`ALWAYS` runs whenever the window may have changed (`WINDOW`). Each row of `BY` is one file of tests/app/thread: the
beginnings of the paths whose change brings it, and the few of its tests that are short and steady under load. A test
file with neither a row nor a reason in `NOT_HERE` is named by every run until somebody gives it one; it stops nothing.
A test joins only after ten runs in a row on the second computer under load; one that fails by chance leaves, into
`UNSTEADY` with what was seen: it is work for somebody, not forgotten.
"""
import pathlib

# A change under one of these may change what one sees or does in the window: what draws it, what core and window say to
# each other, its words, and these tests.
WINDOW = ("ui/", "crates/near/", "crates/doors/", "app/", "words/", "tools/make/", "tests/app/", "tests/glass/")

# typing, Enter, Undo, two windows, closing, a page that another program writes
ALWAYS = (
    "windows::test_s105_undo_word_by_word[300]",
    "windows::test_tab_and_shift_tab",
    "windows::test_two_windows_type_at_one_spot[300-word by word]",
    "windows::test_s065_two_windows_two_places",
    "windows::test_s108_two_windows_one_history",
    "windows::test_two_windows_quit_right_behind_the_last_letters",
    "windows::test_closed_right_behind_the_last_letter",
    "windows::test_a_window_whose_page_has_died_closes",
    "outside::test_s001_an_agent_appends_while_i_type",
    "outside::test_s002_different_words_of_my_line",
    "late::test_letters_behind_it[redo-300]",
    "writing::test_brackets",
)

GLASS = "ui/src/surface/glass/"
NEAR = ("ui/src/surface/column", "ui/src/surface/act.ts", "ui/src/surface/window.ts", "ui/src/surface/index.ts", "ui/src/surface/web.ts", "crates/near/")
CORE = ("crates/doors/", "app/", "ui/src/channel/")
SHELL = "ui/src/shell/"

BY = {
    "all_pages": ((SHELL + "views/all-pages", SHELL + "arranged"), ("test_all_pages_in_the_order_of_the_language_and_as_a_tree",)),
    "arranging": ((SHELL + "commands/blocks",) + NEAR, ("test_several_become_one",)),
    "backup": ((SHELL + "backups",), ("test_they_are_listed_with_what_is_wrong_with_them",)),
    "blockrefs": ((SHELL + "quote", SHELL + "missing", GLASS + "slots", GLASS + "still"), ("test_what_comes_later_moves_nothing_and_comes_once",)),
    "box_by_click": ((SHELL + "renaming", SHELL + "title", GLASS + "keys"), ("test_a_name_typed_right_behind_the_click_on_the_title[0-quiet]",)),
    "clipboard": (("ui/src/surface/clipboard.ts",) + NEAR, ("test_cut_in_one_window_and_pasted_in_two", "test_letters_right_behind_cut_and_paste[300]")),
    "commands": (CORE, ("test_search_finds_what_was_just_written_and_names_it_for_the_next_command",)),
    "contrast": ((SHELL + "look.css", SHELL + "themes.css", SHELL + "common.css", GLASS + "glass.css"), ("test_what_is_to_be_read_stands_out[Tine]", "test_what_is_to_be_read_stands_out[Soft]")),
    "adjustments": ((GLASS + "thread", GLASS + "glass.css", SHELL + "themes.css", SHELL + "settings/list", SHELL + "missing"), ("test_the_path_up_to_the_top", "test_small_adjustments_and_back")),
    "themes": ((SHELL + "look.css", SHELL + "themes.css", SHELL + "wears", "app/src/looks", "app/src/wears", "crates/doors/src/device"), ("test_a_theme_and_an_accent_hold_in_every_window_and_after_a_start", "test_a_window_is_never_bright_in_the_dark[Soft]")),
    "crash": (CORE, ("test_s054_a_crash_just_after_a_save[both add]", "test_the_core_breaks_down_under_a_window")),
    "dates": ((SHELL + "calendar", SHELL + "days", SHELL + "priority"), ("test_a_date_by_key_and_one_undo", "test_a_click_on_the_date_changes_and_clears_it")),
    "delete": ((SHELL + "deleting",), ("test_a_page_goes_to_the_trash_and_undo_brings_it_back",)),
    "drawings": ((SHELL + "drawings", SHELL + "slots", "crates/doors/src/windows"), ()),
    "embeds": ((GLASS + "copies", GLASS + "slots") + NEAR, ("test_it_is_written_in_like_the_page",)),
    "everyday": ((SHELL, GLASS), ("test_blocks_pasted_onto_an_empty_one_take_its_place", "test_end_after_a_click_is_the_end_one_saw")),
    "favourites": ((SHELL + "favourites", SHELL + "left"), ("test_a_page_becomes_a_favourite_and_the_home_page_and_no_more",)),
    "folding": ((SHELL + "commands/folding", SHELL + "commands/headings", GLASS + "guides") + NEAR, ("test_a_guide_line_folds_all_under_its_block_and_opens_it_again", "test_undo_of_a_fold_brings_the_cursor_back_into_the_embed")),
    "formulas": ((SHELL + "formula", SHELL + "katex", SHELL + "slots", GLASS + "slots", GLASS + "table"), ("test_typeset_wherever_it_stands[light]", "test_a_long_one_breaks_and_what_can_not_break_scrolls")),
    "files": ((SHELL + "files", "ui/src/surface/clipboard.ts", "ui/src/surface/dropping.ts", "app/src/pasted", "crates/doors/src/bringing"), ("test_a_picture_is_pasted", "test_a_line_shows_where_a_file_comes")),
    "frame": ((SHELL,), ("test_back_leads_to_the_same_place_with_the_words_written_there", "test_one_page_in_three_places", "test_a_command_from_the_list_acts_where_one_was", "test_delete_straight_after_changing_the_tab", "test_what_is_folded_in_the_side_bar_or_shut_with_it_is_not_drawn")),
    "lists": ((GLASS,) + NEAR, ("test_a_list_goes_on_and_ends",)),
    "menu": ((SHELL + "completing", SHELL + "offers", SHELL + "keys", GLASS), ("test_a_page_is_chosen_and_the_words_behind_stay", "test_keys_that_wait_for_enter[300]")),
    "menus": ((SHELL + "menus", SHELL + "tabs", SHELL + "parts/"), ("test_the_menu_of_a_block", "test_a_menu_higher_than_the_window")),
    "menus_of_things": ((SHELL + "menus", SHELL + "commands/", SHELL + "parts/"), ("test_of_a_row_of_a_query", "test_of_the_favourites")),
    "templates": ((SHELL + "templates", SHELL + "menus", SHELL + "parts/"), ("test_the_other_template_of_that_name",)),
    "moving": (NEAR + (GLASS,), ("test_every_press_right_after_typing[300]", "test_letters_behind_the_undo_of_a_move[300]")),
    "opening": (CORE + (SHELL + "main", SHELL + "frame"), ("test_who_opens_tine_writes_in_today[deep]", "test_what_the_user_does_meanwhile_wins")),
    "pdf": ((SHELL + "pdf", SHELL + "views/pdf", "ui/large-pictures", "ui/vite", "app/src/hand", "app/src/views", "crates/doors/src/pdf"), ("test_large_scans_are_shown_and_what_can_not_be_says_so", "test_undo_in_a_pdf_is_for_the_notes", "test_a_dialog_stands_in_the_middle_of_the_window", "test_a_key_is_for_the_pdf_in_the_side_bar_when_that_has_the_keyboard")),
    "picture_acts": ((SHELL + "pictures", SHELL + "commands/pictures", GLASS + "picture", "crates/authority/src/unused", "crates/store/src/unused"), ("test_pulled_to_another_size", "test_removed_with_its_file")),
    "pictures": ((GLASS + "fit", GLASS + "layout"), ("test_a_picture_among_the_words",)),
    "places": ((GLASS,) + NEAR, ("test_enter_in_code_and_out_of_it", "test_deleting_by_word_stops_at_the_blocks_edge")),
    # the locked ways out and all floods, with every change to what runs a plugin
    "plugins": (("app/src/plugins", "app/capabilities/", "app/permissions/", "app/tauri.conf", "crates/doors/src/plugins/", "ui/plugin.html", "ui/src/shell/plugin/", "ui/src/channel/plugin"), ("test_ways_out[locked]", "test_a_flood_waits_with_the_plugin", "test_who_ate_stays_off_and_he_is_told", "test_two_windows_have_one", "test_it_rests_and_comes_back")),
    "plugin_commands": ((SHELL + "commands/index", SHELL + "commands/words", SHELL + "keys", SHELL + "plugins", SHELL + "slash", SHELL + "settings/shortcuts"), ("test_an_open_list_and_a_command_that_goes", "test_a_key_of_his_own_over_going_and_coming_and_a_restart")),
    "plugin_door": (("app/src/plugins", "crates/doors/src/plugins/"), ("test_note_the_date_it_was_done", "test_closing_over_one_that_loops")),
    "queries": ((SHELL + "queries",) + NEAR, ("test_very_many_results",)),
    "references": ((SHELL + "references", SHELL + "filters"), ("test_written_where_it_is_shown", "test_folded_it_still_counts")),
    "rename": ((SHELL + "renaming", SHELL + "name-line", SHELL + "names"), ("test_links_file_tabs_and_what_is_under_it_follow_and_undo",)),
    "own_face": ((GLASS + "look", GLASS + "glass.css", SHELL + "renaming", SHELL + "notices", SHELL + "names") + NEAR + CORE, ("test_a_heading_that_ends_with_a_link", "test_a_title_property_is_the_name_once_it_is_left",)),
    "repeat": ((SHELL + "calendar", SHELL + "days"), ("test_s113_the_key_moves_the_date_on_and_one_undo_takes_it_back",)),
    "search": ((SHELL + "search", SHELL + "palette", SHELL + "recent"), ("test_pages_first_then_blocks_with_the_words_marked", "test_what_is_typed_right_after_enter_goes_to_the_page")),
    "rests": ((GLASS, SHELL + "references", "ui/src/channel/index") + NEAR, ("test_a_page_with_many_links_to_it_is_drawn_in_few_goes",)),
    "selecting": ((GLASS, SHELL + "menus", SHELL + "drag") + NEAR, ("test_a_range_grows_and_shrinks_by_whole_blocks", "test_the_menu_is_for_all_that_are_chosen")),
    "settings": ((SHELL + "settings", SHELL + "main"), ("test_a_setting_of_the_graph_holds_at_once_in_every_window",)),
    "slash": ((SHELL + "slash", SHELL + "completing", SHELL + "commands"), ("test_a_task_in_one_step", "test_enter_before_the_menu_was_seen")),
    "tray": (("app/src/tray", "app/src/graphs", SHELL + "settings/tray", SHELL + "main", SHELL + "notices"), ("test_host_disappears_while_hidden_restores_window[host_unregisters]",)),
    "sorting": ((SHELL + "commands/blocks", SHELL + "language"), ()),
    "sound": ((SHELL + "media", SHELL + "play", SHELL + "wave", SHELL + "placement", SHELL + "slots", GLASS + "slots", "app/src/stream", "app/src/player", "crates/page/src/players"), ("test_sound", "test_goes_on_playing_out_of_sight", "test_isolated")),
    "under": ((GLASS, SHELL + "references"), ("test_between_the_last_block_and_the_references[3]", "test_under_the_last_block_of_a_day[8]", "test_ctrl_end_and_ctrl_home")),
    "undone": (NEAR, ("test_blocks_are_selected_again_only_where_they_were[Delete]",)),
    "views": ((SHELL + "views", SHELL + "names", "crates/doors/src/arrangement"), ("test_what_an_earlier_tine_has_left_opens_as_it_was", "test_a_view_of_an_unknown_name_is_kept")),
    "waiting": (CORE + NEAR, ("test_an_act_that_waits_says_so_and_is_called_off",)),
    "zoom": ((SHELL + "way", SHELL + "leading"), ("test_in_by_the_bullet_and_out_again", "test_enter_makes_a_child_and_undo_takes_it_back")),
    "journal": ((SHELL + "journal", SHELL + "days", SHELL + "frame", "ui/src/surface/column"), ("test_from_day_to_day", "test_a_day_that_is_only_mentioned_has_its_place")),
    "ways": ((SHELL + "do", SHELL + "commands", SHELL + "completing"), ("test_every_way_is_one",)),
    "worked": ((SHELL + "worked", SHELL + "commands"), ("test_a_wrong_time_is_put_right_and_undo", "test_by_command_and_none_for_a_block_without_hours")),
    "looks": ((GLASS,) + NEAR, ("test_what_is_seen", "test_a_box_of_a_list_is_ticked", "test_a_table_is_written_in_as_text")),
    "read_day": ((SHELL, GLASS), ("test_a_running_clock_is_seen", "test_a_box_to_tick_stands_on_its_line_in_the_colour_of_its_state", "test_what_is_wider_than_its_place_fades_where_it_goes_on", "test_no_line_ends_between_a_link_and_its_brackets")),
    "same_look": ((SHELL, GLASS), ("test_code_and_formula_are_drawn_without_a_touch", "test_the_star_beside_the_title")),
    "scrollbar": ((GLASS, SHELL + "frame", SHELL + "do", SHELL + "split"), ("test_the_keyboard_stays_with_the_text[own]", "test_commands_work_from_a_button_in_the_page")),
    "where": ((SHELL, "ui/src/surface/"), ("test_the_bar_at_a_selection", "test_the_list_of_commands", "test_the_page_one_is_on", "test_the_keys_go_on_when_the_page_goes[close]")),
    "day_begins": ((SHELL + "journal", SHELL + "days", SHELL + "settings"), ("test_today_begins_with_its_template_which_is_no_doing_of_his",)),
    "grids": ((GLASS, SHELL + "grid") + NEAR, ("test_who_presses_a_cell_writes_there",)),
    "habits": ((GLASS, SHELL + "settings"), ("test_pairs_and_links", "test_arrows_are_turned_or_left_alone")),
    # a day by chance, always the same one here (18 s); others run beside
    "lived": ((SHELL, "ui/src/surface/") + CORE, ("test_a_window_that_has_lived[6]",)),
    "links": ((GLASS, SHELL + "commands", SHELL + "do") + NEAR, ("test_the_only_link_of_a_selected_block", "test_in_an_embed_it_is_the_link_one_sees", "test_in_the_side_bar_it_is_the_link_selected_there")),
    # in ALWAYS; the rows bring a little more
    "late": (NEAR + CORE, ("test_letters_behind_it[again-0]",)),
    "on_its_way": (("ui/src/surface/", SHELL + "notices"), ("test_letters_find_their_page_when_he_has_gone_on_to_another",)),
    "outside": ((GLASS,) + CORE, ("test_s024_my_own_save_comes_back", "test_a_line_taken_away_under_the_cursor", "test_home_and_end_stay_in_the_row_that_was_clicked[End-two!]", "test_end_stays_in_its_row_when_references_come_under_it[a link]")),
    "windows": (CORE + NEAR, ("test_s066_deleted_in_the_other_window[300]", "test_all_that_was_written_is_there_when_opened_again[cross]", "test_all_that_was_written_is_there_when_opened_again[signal]")),
    "writing": ((GLASS, SHELL + "bar"), ("test_the_bar_at_a_selection",)),
}

NOT_HERE = {
    "everywhere": "every command in every kind of place: half an hour; runs beside",
    "code": "new: gets its row after ten steady runs under load",
    "kept_search": "new: gets its row after ten steady runs under load",
    "git_history": "new: gets its row after ten steady runs under load",
    "dragging": "new: gets its row after ten steady runs under load",
    "going_on": "new on 2 January: gets its row after ten steady runs under load",
    "behind": "new on 2 January: gets its row after ten steady runs under load",
    "still_rows": "new on 1 January: gets its row after ten steady runs under load",
    "day_keys": "new on 2 January: gets its row after ten steady runs under load",
    "field": "new on 1 January: gets its row after ten steady runs under load",
    "closing": "every small window in each of its endings: minutes; runs beside",
    "escape": "opens and closes what every command opens: minutes; runs beside",
    "fields": "new on 1 January: gets its row after ten steady runs under load",
    "apart": "needs strace (perf/composition/input-methods.sh); runs beside",
    "composition": "needs real input methods, which the second computer has not; runs beside",
    "judges": "judges the tests' own judges, no window",
    "offers": "asks what the program offers; the other tests ask it themselves",
    "splits": "new on 31 December: gets its row after ten steady runs under load",
    "order": "needs real input methods, as composition; runs beside",
    "short_names": "new on 30 December: gets its row after ten runs in a row on the second computer",
    "random": "long runs by chance; run beside",
}

UNSTEADY = {  # "file::test": what was seen
}
# trials of tests/glass that are left out: the beginning of the name: what was seen
GLASS_UNSTEADY = {
}


def test_files(root):
    return sorted(p.stem.removeprefix("test_") for p in pathlib.Path(root, "tests/app/thread").glob("test_*.py"))


def unlisted(root):
    """test files that have neither a row nor a reason"""
    return [f for f in test_files(root) if f not in BY and f not in NOT_HERE]


def rows_for(changed):
    """the rows of BY that these changed files bring; `glass` for the trials of glass. None: the window has not changed."""
    mine = [f for f in changed if f.startswith(WINDOW) and not f.endswith(".md")]
    if not mine:
        return None
    found = {name for name, (paths, _) in BY.items() for f in mine if f.startswith(paths)}
    brought = {f.removeprefix("tests/app/thread/test_").removesuffix(".py") for f in mine if f.startswith("tests/app/thread/test_")}
    found |= brought & set(BY)
    if any(f.startswith((GLASS, "tests/glass/")) for f in mine):
        found.add("glass")
    return sorted(found)


def ids(rows):
    """pytest's names of ALWAYS and of these rows, in that order"""
    names = list(ALWAYS) + [f"{row}::{t}" for row in rows if row in BY for t in BY[row][1]]
    out = []
    for n in dict.fromkeys(names):
        if n not in UNSTEADY:
            file, test = n.split("::", 1)
            out.append(f"tests/app/thread/test_{file}.py::{test}")
    return out
