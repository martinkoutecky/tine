//! Link classification, scheme policy, local-file resolution, export asset
//! identities, and links to moved files: the single owner under
//! `tine_names::link`.

mod file_ref;
mod scheme;
mod target;

pub use file_ref::FileLink;
pub(crate) use scheme::browser_href;
pub use scheme::{
    anchor_route, anchor_route_code, browser_handoff, has_web_url_prefix, html_schemes,
    is_ambiguous_drive, link_scheme, media_http_allowed, preview_resource, refused_scheme,
    scheme_route, AnchorRoute, PreviewResource, SchemeRoute, ROUTE_PREFIX_BYTES,
};
pub use target::{
    asset_destination, before_suffix, classify, classify_in, complex_destination, file_path_url,
    icon_asset, is_pdf, pdf_asset_file, percent_decode, push_segments, resolve_file, AssetName,
    Destination, Link, Origin, OutsideReason, Pdf, Route, Unexported,
};
