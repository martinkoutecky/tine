//! A player of another site: a child view that no capability names, so it may call nothing (design/24-pdf.md, "Who may call what").
//! It tells the note one thing, by its title: at which second it plays.
use crate::stream::Streams;
use doors::ReaderBounds;
use tauri::{Manager, Webview, ipc::Channel};

pub(crate) const PREFIX: &str = "player-";

fn label(view: &Webview, number: u32) -> String {
    format!("{PREFIX}{}-{number}", view.label())
}

#[cfg(desktop)]
#[tauri::command]
pub(crate) async fn player_open(
    webview: Webview,
    number: u32,
    bounds: ReaderBounds,
    address: String,
    time: Channel<(bool, u32)>,
) -> Result<(), String> {
    use tauri::webview::{NewWindowResponse, WebviewBuilder};
    use tauri::{LogicalPosition, LogicalSize, Url, WebviewUrl};

    let url = Url::parse(&address).map_err(|e| e.to_string())?;
    if url.scheme() != "https" || url.host_str().is_none() {
        return Err("secure addresses only".into());
    }
    let youtube = url.origin().ascii_serialization() == "https://www.youtube.com" && url.path().starts_with("/embed/");
    let source = url.to_string();
    // Only the offline app trial substitutes its own web server.
    #[cfg(debug_assertions)]
    let source = if (url.host_str() == Some("player.invalid") || youtube)
        && let Some(port) = std::env::var("TINE_TEST_PLAYER").ok().and_then(|s| s.parse::<u16>().ok())
    {
        format!("http://127.0.0.1:{port}{}", url.path())
    } else {
        source
    };
    let mut encoded = Url::parse("https://localhost/").expect("literal");
    encoded.query_pairs_mut().append_pair("src", &source);
    let query = encoded.query().unwrap_or_default();
    let script = format!("window.playerSource = new URLSearchParams('{query}').get('src'); window.youtube = {youtube}");
    let page = match webview.state::<Streams>().player_page(webview.app_handle()) {
        Some(page) => WebviewUrl::External(page),
        None => WebviewUrl::App("player.html".into()),
    };
    let builder = WebviewBuilder::new(label(&webview, number), page)
        .disable_drag_drop_handler()
        .focused(false)
        .initialization_script(script)
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_document_title_changed(move |_, title| {
            if youtube
                && let Some((state, seconds)) = title.split_once(':')
                && matches!(state, "play" | "time")
                && let Ok(seconds) = seconds.parse::<u32>()
            {
                let _ = time.send((state == "play", seconds));
            }
        });
    let bounds = crate::views::in_window(&webview, bounds);
    let pos = LogicalPosition::new(bounds.x, bounds.y);
    let size = LogicalSize::new(bounds.width.max(1.0), bounds.height.max(1.0));
    webview.window().add_child(builder, pos, size).map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(not(desktop))]
#[tauri::command]
pub(crate) async fn player_open(
    _webview: Webview,
    _number: u32,
    _bounds: ReaderBounds,
    _address: String,
    _time: Channel<(bool, u32)>,
) -> Result<(), String> {
    Err("desktop only".into())
}

#[tauri::command]
pub(crate) fn player_change(
    webview: Webview,
    number: u32,
    bounds: Option<ReaderBounds>,
    seek: Option<u32>,
    close: bool,
) -> Result<(), String> {
    let child = webview.app_handle().get_webview(&label(&webview, number)).ok_or("closed")?;
    if close {
        child.close()
    } else if let Some(seconds) = seek {
        child.eval(format!("window.seek?.({seconds})"))
    } else if let Some(bounds) = bounds {
        crate::views::place(&child, crate::views::in_window(&webview, bounds))?;
        child.show()
    } else {
        child.hide()
    }
    .map_err(|e| e.to_string())
}
