//! The driver's test app: `probe GRAPH`. It saves what is typed, opens more windows, notes a polite close.
use std::{fs, io::Write, path::PathBuf};
use tauri::{Manager, State, WebviewUrl, WebviewWindowBuilder};

struct Graph(PathBuf);

#[tauri::command]
fn save(graph: State<Graph>, name: &str, text: &str) -> Result<(), String> {
    fs::write(graph.0.join(name), text).map_err(|e| e.to_string())
}

#[tauri::command]
fn load(graph: State<Graph>, name: &str) -> String {
    fs::read_to_string(graph.0.join(name)).unwrap_or_default()
}

#[tauri::command]
async fn open_window(app: tauri::AppHandle) -> Result<(), String> {
    let n = app.webview_windows().len() + 1;
    WebviewWindowBuilder::new(&app, format!("w{n}"), WebviewUrl::default())
        .title(format!("probe {n}"))
        .inner_size(500.0, 400.0)
        .disable_drag_drop_handler()
        .build()
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn note(graph: &Graph, line: &str) {
    let path = graph.0.join("events.log");
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{line}");
    }
}

fn main() {
    let graph = PathBuf::from(std::env::args().nth(1).expect("usage: probe GRAPH"));
    tauri::Builder::default()
        .manage(Graph(graph))
        .invoke_handler(tauri::generate_handler![save, load, open_window])
        .setup(|app| {
            note(
                &app.state::<Graph>(),
                &format!("start {}", std::process::id()),
            );
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { .. } = event {
                note(
                    &window.state::<Graph>(),
                    &format!("close {}", window.label()),
                );
            }
        })
        .run(tauri::generate_context!())
        .expect("probe failed");
}
