//! A website from the window (chapter 15): what would be published, and that it is done. A refusal is a sentence to be shown.
use crate::graphs::{Own, aside};
use doors::{LiveFiles, PublishChoice, PublishRequest, PublishedSite, SitePlace, ToPublish};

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

/// What a published site has beside its pages, by the list that the window's build has made. Its page is called `index.html` there.
pub(crate) fn live_files() -> LiveFiles {
    let context = crate::context();
    let file = |way: &str| context.assets().get(&way.into()).map(|bytes| bytes.into_owned());
    let list = String::from_utf8(file("live.txt").unwrap_or_default()).unwrap_or_default();
    let called = |way: &str| if way == "live.html" { "index.html".to_owned() } else { way.to_owned() };
    list.lines().filter_map(|way| Some((called(way), file(way)?.into()))).collect()
}
