//! Opens the trial page in a real Tauri window: `composition-host URL`. PREEDIT=on turns on again what wry turns off, the composition inside the page.
fn main() {
    let url = std::env::args().nth(1).expect("a url");
    tauri::Builder::default()
        .setup(move |app| {
            let w = tauri::WebviewWindowBuilder::new(
                app,
                "main",
                tauri::WebviewUrl::External(url.parse()?),
            )
            .title("composition")
            .inner_size(1200.0, 900.0)
            .build()?;
            if std::env::var("PREEDIT").is_ok() {
                w.with_webview(|v| {
                    use webkit2gtk::{InputMethodContextExt, WebViewExt};
                    v.inner()
                        .input_method_context()
                        .unwrap()
                        .set_enable_preedit(true);
                })?;
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .unwrap()
}
