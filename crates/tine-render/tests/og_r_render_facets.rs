//! Checkpoint-5 packet R (I-12): the render facts shared with the app.
use tine_render::render_facets::{
    is_render_hidden_page_prop, is_render_hidden_prop, task_checkbox_state,
};
use tine_text::property_keys::HIDDEN_BUILT_IN_PROPERTY_KEYS;

#[test]
fn built_in_keys_tine_and_table_settings_are_hidden() {
    let _integration_guard = crate::integration_lock();
    for key in [
        "id",
        "Collapsed",
        "Created_At",
        "hl color",
        "tine.view",
        "logseq.table.version",
        "logseq.color",
    ] {
        assert!(is_render_hidden_prop(key, &[]), "{key}");
    }
    for key in [
        "logseq.custom",
        "status",
        "tags",
        "alias",
        "public",
        "title",
        "filters",
        "icon",
    ] {
        assert!(!is_render_hidden_prop(key, &[]), "{key}");
    }
}

#[test]
fn og_page_and_block_surfaces_filter_even_without_a_property_order() {
    let _integration_guard = crate::integration_lock();
    for key in HIDDEN_BUILT_IN_PROPERTY_KEYS {
        assert!(is_render_hidden_prop(key, &[]));
        assert!(is_render_hidden_page_prop(key, &[]));
    }
    for key in ["title", "icon", "filters"] {
        assert!(!is_render_hidden_prop(key, &[]));
        assert!(is_render_hidden_page_prop(key, &[]));
    }
    for key in [
        "logseq.color",
        "logseq.query/nlp-date",
        "logseq.table.compact",
    ] {
        assert!(is_render_hidden_prop(key, &[]));
        assert!(!is_render_hidden_page_prop(key, &[]));
    }
    assert!(is_render_hidden_page_prop("secret", &["secret".into()]));
}

#[test]
fn the_graphs_hidden_list_applies_after_normalization() {
    let _integration_guard = crate::integration_lock();
    let user = vec!["My_Prop".to_owned()];
    assert!(is_render_hidden_prop("my-prop", &user));
    assert!(!is_render_hidden_prop("other", &user));
}

/// The same table `src/markers.test.ts` asserts for `taskCheckboxState`.
#[test]
fn task_checkbox_state_covers_exactly_the_document_markers() {
    let _integration_guard = crate::integration_lock();
    for marker in tine_base::MARKERS {
        let expected = match *marker {
            "DONE" => Some(true),
            "CANCELED" | "CANCELLED" => None,
            _ => Some(false),
        };
        assert_eq!(task_checkbox_state(marker), expected, "{marker}");
    }
    assert_eq!(task_checkbox_state(""), None);
    assert_eq!(task_checkbox_state("done"), None);
    assert_eq!(task_checkbox_state("NOT-A-MARKER"), None);
}
