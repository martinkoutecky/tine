//! Bundled Guide creation and copying. A demo graph writes O(seed bytes);
//! copying performs one transaction per page and asset, O(copied bytes plus
//! each logical page lookup). Existing files are left untouched. An unknown
//! title and graph I/O errors are returned as I/O errors. Callers need no
//! graph path, name encoding, or transaction details.

use std::io;
use tine_engine::WriteEngine;

mod content;
pub use content::*;

use tine_config::NEW_GRAPH_CONFIG_EDN as CONFIG_EDN;
use tine_engine::{Content, Input, TxOutcome};
use tine_pagehost::PageHost;
use tine_store::{Area, OpenError, Store, Why};

use tine_engine::io_error::tx_error;

#[derive(Debug, Clone, serde::Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GuideCopyResult {
    pub name: String,
    pub created: bool,
    pub created_pages: Vec<String>,
    pub skipped_pages: Vec<String>,
    pub copied_assets: Vec<String>,
}

/// Seed and scaffold the onboarding graph; returns its chosen root.
pub fn create_demo_graph(
    parent: &std::path::Path,
    name: &str,
) -> Result<std::path::PathBuf, OpenError> {
    let config = tine_config::Config::parse(CONFIG_EDN);
    let mut seed = vec![
        (
            Area::Meta,
            "config.edn".to_string(),
            CONFIG_EDN.as_bytes().to_vec(),
        ),
        (
            Area::Assets,
            "quick-capture.png".to_string(),
            QUICK_CAPTURE_PNG.to_vec(),
        ),
        // A graph made in a folder that another graph used is told from it at once.
        tine_engine::link_identity::new_link_identity(),
    ];
    let format = config.journal_format();
    for template in GUIDE_TEMPLATES {
        seed.push((
            Area::Pages,
            tine_names::propose(
                &config,
                &format,
                tine_names::ProposalOp::Guide(template.title),
            )
            .leaf()
            .to_owned(),
            template.markdown.as_bytes().to_vec(),
        ));
    }
    Store::create_graph(parent, name, &seed)
}

/// An asset Guide file: no page (`Store::as_page`), so its own guarded
/// transaction with no host fence. `false` when it already exists.
fn create_asset_if_absent(tx: tine_engine::OneChange<'_>) -> io::Result<bool> {
    let outcome = tx.commit();
    match &outcome {
        TxOutcome::Committed { .. } => Ok(true),
        TxOutcome::Overtaken { disk: Some(_), .. } => Ok(false),
        TxOutcome::NotCommitted {
            why: Why::Conflict { .. } | Why::Refused(tine_store::Refusal::Twin { .. }),
            ..
        } => Ok(false),
        TxOutcome::NotCommitted {
            why: Why::Failed(error),
            ..
        } if error.kind == io::ErrorKind::IsADirectory => Ok(false),
        _ => tx_error(outcome).map(|_| true),
    }
}

/// A Guide page is one host operation (STEP3 §7, A-K2): a page the host
/// holds as a fileless draft is saved first, so the Guide meets it as an
/// existing page and skips it. An asset is [`create_asset_if_absent`].
fn create_if_absent(
    store: &Store,
    host: &PageHost,
    area: Area,
    rel: &str,
    bytes: &[u8],
) -> io::Result<bool> {
    let id = store.file_id(area, rel)?;
    let Some(page) = store.as_page(&id) else {
        let tx = store.transaction(None);
        return create_asset_if_absent(tx.create(&id, Content::Bytes(bytes.to_vec())));
    };
    let transaction = || {
        let mut tx = store.page_plan(Some(tine_store::EditKind::ReplacePage));
        tx.create(&id, Content::Bytes(bytes.to_vec()));
        tx
    };
    let mut created = false;
    let plan = || match transaction().plan() {
        Ok(op) => {
            created = true;
            Ok(Some(op))
        }
        Err(Why::Conflict { .. } | Why::Refused(tine_store::Refusal::Twin { .. })) => {
            created = false;
            Ok(None)
        }
        Err(Why::Failed(error)) if error.kind == io::ErrorKind::IsADirectory => {
            created = false;
            Ok(None)
        }
        Err(why) => Err(std::io::Error::from(why)),
    };
    tine_pagehost::host_write::operation(
        host,
        Input::Flush,
        std::slice::from_ref(&page),
        "copying the Guide",
        "a Guide page changed repeatedly during the copy",
        plan,
    )?;
    Ok(created)
}

/// Copy every Guide page in template order and the bundled assets in manifest
/// (sorted) order. Each file commits independently; an existing page or asset is skipped.
/// The answer names the copy of `title`, a Guide's title or the name of the page that shows it.
/// Each page is decided, and its file named, from a walked view ([`Store::plan_view`]).
pub fn copy_guide_into_graph(
    store: &Store,
    host: &PageHost,
    title: &str,
) -> io::Result<GuideCopyResult> {
    let Some(viewed) = GUIDE_TEMPLATES.iter().find(|template| {
        [template.title, &guide_page_name(template.title)]
            .iter()
            .any(|name| tine_names::refs::same_page(name, title))
    }) else {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "unknown bundled guide page",
        ));
    };
    let renames = guide_link_renames();
    let mut created_pages = Vec::new();
    let mut skipped_pages = Vec::new();
    for template in GUIDE_TEMPLATES {
        let graph = store.plan_view()?;
        let name = guide_copy_page_name(template.title);
        let dest = graph
            .names()
            .destination(&tine_names::Operation::GeneratedGuide { title: &name })
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error.to_string()))?;
        if dest.claimant().is_some() {
            skipped_pages.push(name);
            continue;
        }
        let rel = dest
            .proposal()
            .expect("absent guide has proposal")
            .leaf()
            .to_owned();
        let q = tine_store::query_rename_macros();
        let markdown = rewrite_bundled_guide_links(template.markdown, &renames, q);
        let markdown = markdown
            .strip_prefix(&format!("title:: {}\n", template.title))
            .map(|rest| format!("title:: {name}\n{rest}"))
            .unwrap_or(markdown);
        if create_if_absent(store, host, Area::Pages, &rel, markdown.as_bytes())? {
            created_pages.push(name);
        } else {
            skipped_pages.push(name);
        }
    }
    let mut copied_assets = Vec::new();
    for asset in GUIDE_ASSETS {
        if create_if_absent(store, host, Area::Assets, asset.name, asset.bytes)? {
            copied_assets.push(asset.name.to_string());
        }
    }
    Ok(GuideCopyResult {
        name: guide_copy_page_name(viewed.title),
        created: !created_pages.is_empty() || !copied_assets.is_empty(),
        created_pages,
        skipped_pages,
        copied_assets,
    })
}
