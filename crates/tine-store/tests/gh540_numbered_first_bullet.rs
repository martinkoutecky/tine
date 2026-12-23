//! GH #540 (port of master 80fa6e225) — an empty numbered-list item as the
//! first bullet of a new page.
//!
//! The numbered-list command leaves an empty first bullet whose raw is exactly
//! `logseq.order-list-type:: number`. The save path took that for page-header
//! properties and wrote it as the unbulleted preamble; once the user typed the
//! item's text, the next save moved that "header" property back into the
//! outline, the GH #163 firewall refused it, and the page stopped saving.

use std::fs;
use tine_base::format::Format;
use tine_index::model::{BlockDto, PageDto};
use tine_names::{PageId, PageKind};
use tine_store::{SaveBase, Store};

fn block(id: &str, raw: &str, children: Vec<BlockDto>) -> BlockDto {
    BlockDto {
        id: id.into(),
        raw: raw.into(),
        children,
        ..Default::default()
    }
}

fn page(name: &str, blocks: Vec<BlockDto>) -> PageDto {
    PageDto {
        stamp: None,
        name: name.into(),
        kind: PageKind::Page,
        title: name.into(),
        pre_block: None,
        blocks,
        rev: None,
        format: Format::Md,
        read_only: false,
        guide: false,
    }
}

fn scratch(tag: &str) -> std::path::PathBuf {
    let root = crate::test_support::fresh_dir(&format!("tine-gh540-{tag}-"));
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::create_dir_all(root.join("journals")).unwrap();
    root
}

#[test]
fn an_empty_numbered_first_bullet_stays_a_list_item_and_the_page_keeps_saving() {
    let _integration_guard = crate::integration_lock();
    let root = scratch("numbered");
    let store = Store::open(&root, Default::default()).unwrap().0;
    let store = std::sync::Arc::new(store);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    let id = PageId::from("pages/Dosa.md");
    let first = host_writer.save(
        tine_store::EditKind::ReplacePage,
        &id,
        SaveBase::CreateNew,
        &page(
            "Dosa",
            vec![block("b1", "logseq.order-list-type:: number", vec![])],
        ),
    );
    assert!(matches!(first, Ok(_)), "first save: {first:?}");
    let read = store.page(&id).unwrap();
    assert_eq!(
        read.doc.pre_block,
        None,
        "an empty numbered item must not become page properties: {:?}",
        fs::read_to_string(root.join("pages/Dosa.md")).unwrap()
    );

    // Then the item's text and a child, exactly as typed.
    let mut next = read.doc.clone();
    next.blocks = vec![block(
        "b1",
        "Dosa\nlogseq.order-list-type:: number",
        vec![block("c1", "crispy", vec![])],
    )];
    let second = host_writer.save(
        tine_store::EditKind::ReplacePage,
        &id,
        SaveBase::Existing(read.rev),
        &next,
    );
    assert!(
        matches!(second, Ok(_)),
        "typing into the numbered item must keep saving: {second:?}"
    );
    let reread = store.page(&id).unwrap().doc;
    assert_eq!(reread.pre_block, None);
    assert_eq!(
        reread
            .blocks
            .first()
            .map(|b| (b.raw.as_str(), b.children.len())),
        Some(("Dosa\nlogseq.order-list-type:: number", 1)),
    );
    store.close();
    fs::remove_dir_all(root).unwrap();
}

/// A block's own property written with `_` is the same property: its bullet
/// stays a bullet, byte for byte. A page's property still becomes the page's.
#[test]
fn a_first_bullet_with_an_underscored_block_property_stays_a_bullet() {
    let _integration_guard = crate::integration_lock();
    let root = scratch("underscore");
    let cases = [
        ("Colour", "background_color:: red", true),
        ("List", "logseq.order_list_type:: number", true),
        ("Group", "tine.group_by:: status", true),
        ("Title", "title:: Title", false),
        ("Alias", "alias:: Other", false),
        ("Tags", "tags:: x", false),
    ];
    let text = |raw: &str| format!("- {raw}\n- below");
    for (name, raw, _) in cases {
        fs::write(root.join(format!("pages/{name}.md")), text(raw)).unwrap();
    }
    let store = std::sync::Arc::new(Store::open(&root, Default::default()).unwrap().0);
    let host_writer = crate::test_host_writer::HostWriter::start(&store);
    for (name, raw, bullet) in cases {
        let id = PageId::from(format!("pages/{name}.md").as_str());
        let read = store.page(&id).unwrap();
        let mut next = read.doc.clone();
        next.blocks.last_mut().unwrap().raw = "edited".into();
        let base = SaveBase::Existing(read.rev);
        let saved = host_writer.save(tine_store::EditKind::ReplacePage, &id, base, &next);
        assert!(saved.is_ok(), "{name}: {saved:?}");
        let written = fs::read_to_string(root.join(format!("pages/{name}.md"))).unwrap();
        assert_eq!(written.starts_with("- "), bullet, "{name}: {written:?}");
        if bullet {
            assert_eq!(written.trim_end(), text(raw).replace("below", "edited"));
        }
    }
    store.close();
    fs::remove_dir_all(root).unwrap();
}
