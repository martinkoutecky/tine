//! A website from the window (chapter 15): what would be published, and that it is done. A refusal is a sentence to be shown.
use crate::graphs::{Own, aside};
use doors::{PublishChoice, PublishRequest, PublishedSite, SitePlace, ToPublish};

#[tauri::command]
pub(crate) async fn to_publish(windows: Own, choice: PublishChoice, place: SitePlace) -> Result<ToPublish, String> {
    aside(move || windows.to_publish(choice, place)).await
}

#[tauri::command]
pub(crate) async fn published_last(windows: Own) -> Result<SitePlace, String> {
    aside(move || Ok(windows.published_last())).await
}

#[tauri::command]
pub(crate) async fn publish_site(windows: Own, request: PublishRequest) -> Result<PublishedSite, String> {
    aside(move || windows.publish(request)).await
}
