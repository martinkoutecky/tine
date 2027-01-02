//! Drawings through `Windows::drawing` and `Windows::asset`: M2 symlink protection, kind classification, and device settings.
#![allow(clippy::disallowed_methods, clippy::disallowed_types)]
use authority::Running;
use doors::{Begin, DeviceSetting, DrawingKind, FromWindow, Show, ToWindow, Windows};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const LONG: Duration = Duration::from_secs(10);

fn place(name: &str) -> PathBuf {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("drawings-{name}-{now}"));
    for folder in ["graph/pages", "graph/journals", "graph/logseq", "graph/assets", "drawers"] {
        fs::create_dir_all(root.join(folder)).unwrap();
    }
    root
}

#[test]
fn drawing_accepts_regular_drawings_and_rejects_symlinks_or_non_drawings() {
    let root = place("m2");
    let (graph_dir, drawers) = (root.join("graph"), root.join("drawers"));
    fs::write(graph_dir.join("assets/plan.drawio.svg"), "<svg/>").unwrap();
    fs::write(graph_dir.join("assets/sketch.excalidraw.png"), "png").unwrap();
    fs::write(graph_dir.join("assets/photo.png"), "png").unwrap();
    fs::write(graph_dir.join("assets/plain.svg"), "<svg/>").unwrap();
    fs::write(graph_dir.join("pages/note.drawio.svg"), "<svg/>").unwrap();
    fs::write(root.join("secret.drawio.svg"), "<svg/>").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(root.join("secret.drawio.svg"), graph_dir.join("assets/escape.drawio.svg")).unwrap();

    let graph = Running::open(&graph_dir, &drawers, false).unwrap();
    let windows = Windows::new(graph.clone(), &graph_dir, drawers);
    let win = windows.planned(Begin::With(Show::Journal)).name;
    let _ = windows.opened(&win).unwrap();

    let (path, kind, program) = windows.drawing("assets/plan.drawio.svg").unwrap();
    assert!(path.is_absolute() && path.ends_with("assets/plan.drawio.svg"), "{path:?}");
    assert_eq!((kind, program), (DrawingKind::Drawio, None));

    let (path, kind, program) = windows.drawing("assets/sketch.excalidraw.png").unwrap();
    assert!(path.is_absolute() && path.ends_with("assets/sketch.excalidraw.png"), "{path:?}");
    assert_eq!((kind, program), (DrawingKind::Excalidraw, None));

    windows.hear(&win, vec![FromWindow::SetDevice(DeviceSetting::DrawioProgram("/opt/drawio".into()))]);
    windows.hear(&win, vec![FromWindow::SetDevice(DeviceSetting::ExcalidrawProgram("code".into()))]);
    assert_eq!(windows.drawing("assets/plan.drawio.svg").unwrap().2.as_deref(), Some("/opt/drawio"));
    assert_eq!(windows.drawing("assets/sketch.excalidraw.png").unwrap().2.as_deref(), Some("code"));

    for refused in [
        "assets/photo.png",
        "assets/plain.svg",
        "assets/missing.drawio.svg",
        "assets/escape.drawio.svg",
        "pages/note.drawio.svg",
        "assets/../pages/note.drawio.svg",
        "../secret.drawio.svg",
    ] {
        assert_eq!(windows.drawing(refused), None, "{refused} must be refused");
    }
    assert_eq!(windows.asset("assets/escape.drawio.svg"), None);
    assert!(windows.asset("assets/photo.png").is_some());

    graph.close(LONG);
}

#[cfg(unix)]
#[test]
fn drawing_in_symlinked_assets_waits_for_approval() {
    let root = place("symlink-assets");
    let (graph_dir, drawers, outside) = (root.join("graph"), root.join("drawers"), root.join("outside-assets"));
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("plan.drawio.svg"), "<svg/>").unwrap();
    fs::remove_dir(graph_dir.join("assets")).unwrap();
    std::os::unix::fs::symlink(&outside, graph_dir.join("assets")).unwrap();

    let graph = Running::open(&graph_dir, &drawers, false).unwrap();
    let windows = Windows::new(graph.clone(), &graph_dir, drawers);
    let win = windows.planned(Begin::With(Show::Journal)).name;
    let (_, messages) = windows.opened(&win).unwrap();

    assert_eq!(windows.drawing("assets/plan.drawio.svg"), None, "unapproved symlinked assets refused");
    let approved = fs::canonicalize(&outside).unwrap().display().to_string();
    windows.hear(&win, vec![FromWindow::Approve(approved)]);
    let start = Instant::now();
    while start.elapsed() < LONG {
        if matches!(messages.recv_timeout(Duration::from_millis(20)), Ok(ToWindow::Attachments(None))) {
            break;
        }
    }
    let (path, kind, _) = loop {
        if let Some(found) = windows.drawing("assets/plan.drawio.svg") {
            break found;
        }
        assert!(start.elapsed() < LONG, "approved symlinked assets should become readable");
        std::thread::sleep(Duration::from_millis(10));
    };
    assert!(path.is_absolute() && path.ends_with("assets/plan.drawio.svg"), "{path:?}");
    assert_eq!(kind, DrawingKind::Drawio);

    graph.close(LONG);
}
