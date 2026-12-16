//! Link classification, scheme policy, local-file resolution, export asset
//! identities, and Org file-reference stems: the single owner under
//! `tine_names::link`.

mod file_ref;
mod scheme;
mod target;

pub use file_ref::{file_reference, FileReference};
pub use scheme::{
    anchor_route, anchor_route_code, browser_handoff, has_web_url_prefix, html_schemes,
    link_scheme, media_http_allowed, preview_resource, preview_resource_code, refused_scheme,
    scheme_route, AnchorRoute, BrowserHandoffError, ExportUrl, PreviewResource, SchemeRoute,
    ROUTE_PREFIX_BYTES,
};
pub use target::{
    asset_destination, before_suffix, classify, complex_destination, external_pdf_path,
    file_link_target, file_path_url, icon_asset, is_pdf, pdf_asset_file, percent_decode,
    push_segments, relative_pdf_file_url, relative_pdf_url_parts, resolve_file,
    resolve_file_target, resolve_target_path, AssetName, Destination, FileTarget, Link, Origin,
    OutsideReason, Pdf, Route,
};
